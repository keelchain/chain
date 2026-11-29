//! Keeping the database the size of what is asked of it.
//!
//! The indexer answers two kinds of question. "What is true now" (balances,
//! open orders, offers, trades, markets) is answered from tables that grow
//! with accounts, not with time. "What happened" (blocks, transactions,
//! events, transfers, fills) grows by every action for ever, and almost
//! every question about it is about the last days or weeks.
//!
//! With a retention window set, history older than the window is written
//! out as compressed files, one per table per range of heights, and then
//! deleted from the database. Nothing is lost: the files hold the same
//! rows as JSON lines, are listed by `GET /v1/archive` with their size and
//! SHA-256, and the chain itself can always re-derive them. Recent history
//! stays in Postgres and is as fast as before.
//!
//! A range is archived only once every block in it is older than the
//! window, and its rows are deleted only after every file of the range is
//! on disk, in the same transaction that records the files.

use crate::db::Db;
use anyhow::{Context as _, Result};
use futures::TryStreamExt as _;
use sha2::{Digest as _, Sha256};
use sqlx::Row as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The tables that grow with every action, and the order their rows are
/// written in.
pub const TABLES: [(&str, &str); 5] = [
    ("blocks", "height"),
    ("txs", "height, index"),
    ("events", "height, tx_index, event_index"),
    ("transfers", "height, tx_index, event_index, leg"),
    ("fills", "height, tx_index, event_index"),
];

/// Blocks per archive file by default: about six days at five-second blocks.
pub const DEFAULT_CHUNK: u64 = 100_000;

#[derive(Clone, Debug)]
pub struct Retention {
    /// History older than this many seconds leaves the database.
    pub keep_secs: u64,
    pub dir: PathBuf,
    pub chunk: u64,
}

/// The ranges `[from, to)` to archive now: whole chunks, aligned to the
/// chunk size, that start at or after what was archived before and end at
/// or below `cutoff` (the first height that must stay).
pub fn plan(history_from: u64, cutoff: u64, chunk: u64) -> Vec<(u64, u64)> {
    let chunk = chunk.max(1);
    let mut from = history_from - history_from % chunk;
    let mut out = Vec::new();
    while from + chunk <= cutoff {
        out.push((from.max(history_from), from + chunk));
        from += chunk;
    }
    out
}

/// Where one table's file for a range goes.
pub fn file_name(table: &str, from: u64, to: u64) -> String {
    format!("{table}/{table}-{from:012}-{to:012}.jsonl.zst")
}

/// Writes the rows of `table` in `[from, to)` to a compressed file, one
/// JSON object per line. Returns (rows, bytes on disk, sha256 of the file).
async fn write_table(
    db: &Db,
    dir: &Path,
    table: &str,
    order: &str,
    from: u64,
    to: u64,
) -> Result<(u64, u64, String)> {
    let path = dir.join(file_name(table, from, to));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let file = std::fs::File::create(&tmp).with_context(|| format!("create {}", tmp.display()))?;
    let mut encoder = zstd::Encoder::new(file, 9)?;
    let sql = format!(
        "SELECT to_jsonb(t)::text AS j FROM {table} t WHERE height >= $1 AND height < $2 ORDER BY {order}"
    );
    let mut rows = sqlx::query(&sql)
        .bind(from as i64)
        .bind(to as i64)
        .fetch(&db.pool);
    let mut count = 0u64;
    while let Some(row) = rows.try_next().await? {
        let line: String = row.get("j");
        encoder.write_all(line.as_bytes())?;
        encoder.write_all(b"\n")?;
        count += 1;
    }
    let file = encoder.finish()?;
    file.sync_all()?;
    drop(file);
    let bytes = std::fs::read(&tmp)?;
    let sha = hex::encode(Sha256::digest(&bytes));
    std::fs::rename(&tmp, &path)?;
    Ok((count, bytes.len() as u64, sha))
}

/// Archives one range: every table's file first, then one transaction that
/// records the files, deletes the rows and moves `history_from_height`.
pub async fn archive_range(
    db: &Db,
    network: &str,
    r: &Retention,
    from: u64,
    to: u64,
) -> Result<u64> {
    let mut files = Vec::new();
    for (table, order) in TABLES {
        let (rows, bytes, sha) = write_table(db, &r.dir, table, order, from, to).await?;
        files.push((table, rows, bytes, sha));
    }
    let mut tx = db.pool.begin().await?;
    let mut removed = 0u64;
    for (table, rows, bytes, sha) in &files {
        sqlx::query(
            "INSERT INTO archive_files (table_name, from_height, to_height, rows, bytes, sha256, file)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (table_name, from_height) DO UPDATE SET to_height = EXCLUDED.to_height, rows = EXCLUDED.rows,
               bytes = EXCLUDED.bytes, sha256 = EXCLUDED.sha256, file = EXCLUDED.file, created_at = now()",
        )
        .bind(*table)
        .bind(from as i64)
        .bind(to as i64)
        .bind(*rows as i64)
        .bind(*bytes as i64)
        .bind(sha)
        .bind(file_name(table, from, to))
        .execute(&mut *tx)
        .await?;
        let deleted = sqlx::query(&format!(
            "DELETE FROM {table} WHERE height >= $1 AND height < $2"
        ))
        .bind(from as i64)
        .bind(to as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        // What was deleted is exactly what was written.
        anyhow::ensure!(
            deleted == *rows,
            "{table}: wrote {rows} rows for {from}..{to} but the range now holds {deleted}; nothing was deleted"
        );
        removed += deleted;
    }
    sqlx::query("UPDATE sync_state SET history_from_height = GREATEST(history_from_height, $2) WHERE network = $1")
        .bind(network)
        .bind(to as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(removed)
}

/// One pass: archives every range that is wholly older than the window.
/// Returns the new `history_from_height` when anything moved.
pub async fn run_once(db: &Db, network: &str, r: &Retention, now_ms: u64) -> Result<Option<u64>> {
    let keep_from_ts = now_ms.saturating_sub(r.keep_secs.saturating_mul(1_000));
    // The first height that must stay: the oldest block inside the window.
    let cutoff: Option<i64> =
        sqlx::query("SELECT MIN(height) AS h FROM blocks WHERE timestamp >= $1")
            .bind(keep_from_ts as i64)
            .fetch_one(&db.pool)
            .await?
            .try_get("h")?;
    let Some(cutoff) = cutoff else {
        return Ok(None);
    };
    let row = sqlx::query(
        "SELECT history_from_height, COALESCE((SELECT MIN(height) FROM blocks), 0) AS oldest FROM sync_state WHERE network = $1",
    )
    .bind(network)
    .fetch_optional(&db.pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let history_from: i64 = row.get("history_from_height");
    let oldest: i64 = row.get("oldest");
    let start = history_from.max(oldest).max(0) as u64;
    let mut moved = None;
    for (from, to) in plan(start, cutoff as u64, r.chunk) {
        let removed = archive_range(db, network, r, from, to).await?;
        tracing::info!(from, to, removed, dir = %r.dir.display(), "archived a range of history");
        moved = Some(to);
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_chunks_older_than_the_window_are_planned() {
        // Nothing until a whole chunk is below the cutoff.
        assert!(plan(0, 99, 100).is_empty());
        assert_eq!(plan(0, 100, 100), vec![(0, 100)]);
        assert_eq!(plan(0, 350, 100), vec![(0, 100), (100, 200), (200, 300)]);
        // It continues where the last pass stopped.
        assert_eq!(plan(200, 350, 100), vec![(200, 300)]);
        assert!(plan(300, 350, 100).is_empty());
        // A database whose history starts mid-chunk archives from there,
        // and the next range is aligned again.
        assert_eq!(plan(42, 250, 100), vec![(42, 100), (100, 200)]);
        // A chunk of zero would never end: treated as one.
        assert_eq!(plan(0, 2, 0), vec![(0, 1), (1, 2)]);
    }

    #[test]
    fn files_sort_by_height() {
        assert_eq!(
            file_name("txs", 100_000, 200_000),
            "txs/txs-000000100000-000000200000.jsonl.zst"
        );
        assert!(file_name("txs", 900_000, 1_000_000) < file_name("txs", 1_000_000, 1_100_000));
    }
}
