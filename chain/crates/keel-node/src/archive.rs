//! Random access to the node's own history for the RPC (explorers, the
//! indexer). Append-only files under the storage dir, cut into segments
//! at every snapshot (`machine.rs` owns the writes):
//!
//! - `journal-<from>.bin`: `u32 len | borsh JournalEntry` per block —
//!   height, timestamp, payload — for the blocks from height `from` up to
//!   the next segment's start.
//! - `receipts-<from>.jsonl`: one JSON line per receipt, `{height, receipt}`,
//!   appended per block in order, same segmentation.
//! - `hashes.bin` (owned here): 40 bytes per block, `u64 height | [u8;32]
//!   state hash`, so the hash after every block survives restarts.
//!
//! A closed segment may be compressed in place (`journal-<from>.bin.zst`,
//! `receipts-<from>.jsonl.zst`): old history is read rarely and its
//! receipts are repetitive JSON, so it shrinks several times over. A read
//! from a compressed segment decompresses the whole segment once and keeps
//! it for the next reads; offsets always refer to the uncompressed bytes.
//!
//! A pruning node deletes whole segments below its retention line; the
//! archive then serves a suffix of the chain and `oldest()` says where it
//! starts. At startup the journals are scanned once to build height → byte
//! range indexes in memory (a few MB per million blocks); after that each
//! read is one seek. Nothing here is on the consensus path.
#![allow(clippy::disallowed_types, clippy::disallowed_methods)]

use anyhow::Context as _;
use borsh::BorshDeserialize;
use keel_actions::{decode_payload, SignedAction};
use keel_vm::receipt::Receipt;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read as _, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
};

#[derive(BorshDeserialize)]
struct JournalEntry {
    height: u64,
    timestamp: u64,
    #[allow(dead_code)]
    proposer: [u8; 32],
    payload: Vec<u8>,
}

pub fn journal_path(dir: &Path, from: u64) -> PathBuf {
    dir.join(format!("journal-{from}.bin"))
}

pub fn receipts_path(dir: &Path, from: u64) -> PathBuf {
    dir.join(format!("receipts-{from}.jsonl"))
}

/// Where the compressed form of a segment file lives.
pub fn compressed(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".zst");
    PathBuf::from(name)
}

/// The uncompressed bytes of a segment file, whichever form is on disk.
pub fn read_segment_file(path: &Path) -> std::io::Result<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            zstd::decode_all(File::open(compressed(path))?)
        }
        Err(e) => Err(e),
    }
}

/// Deletes a segment file in whichever form it is in.
pub fn remove_segment_file(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(compressed(path));
}

/// Compresses one segment file in place and returns its size before and
/// after, or `None` when there is nothing to do. The original is removed
/// only after the compressed file is on disk and decodes back to the same
/// bytes, so a crash at any point leaves at least one good copy.
fn compress_file(path: &Path) -> anyhow::Result<Option<(u64, u64)>> {
    let Ok(plain) = fs::read(path) else {
        return Ok(None);
    };
    let target = compressed(path);
    let packed = zstd::encode_all(&plain[..], 9).context("compress")?;
    let tmp = compressed(path).with_extension("zst.tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(&packed)?;
        f.sync_all()?;
    }
    anyhow::ensure!(
        zstd::decode_all(&packed[..]).is_ok_and(|back| back == plain),
        "{} did not decode back to itself",
        target.display()
    );
    fs::rename(&tmp, &target)?;
    fs::remove_file(path)?;
    Ok(Some((plain.len() as u64, packed.len() as u64)))
}

/// Compresses both files of a closed segment; returns bytes before and
/// after. Never call it on the segment being written.
pub fn compress_segment(dir: &Path, from: u64) -> anyhow::Result<(u64, u64)> {
    let mut total = (0u64, 0u64);
    for path in [journal_path(dir, from), receipts_path(dir, from)] {
        if let Some((before, after)) = compress_file(&path)? {
            total = (total.0 + before, total.1 + after);
        }
    }
    Ok(total)
}

/// Whether a segment is stored compressed.
pub fn is_compressed(dir: &Path, from: u64) -> bool {
    !journal_path(dir, from).exists() && compressed(&journal_path(dir, from)).exists()
}

/// Segment start heights present on disk, ascending, in either form.
pub fn segments(dir: &Path) -> anyhow::Result<Vec<u64>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name().to_string_lossy().to_string();
        if let Some(h) = name.strip_prefix("journal-").and_then(|s| {
            s.strip_suffix(".bin")
                .or_else(|| s.strip_suffix(".bin.zst"))
        }) {
            if let Ok(h) = h.parse::<u64>() {
                out.push(h);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// Storage written before segmentation had one `journal.bin` and one
/// `receipts.jsonl`; they become the segment starting at height 1.
pub fn migrate_legacy(dir: &Path) -> anyhow::Result<()> {
    let legacy = dir.join("journal.bin");
    if legacy.exists() && !journal_path(dir, 1).exists() {
        fs::rename(&legacy, journal_path(dir, 1)).context("rename journal.bin")?;
        let receipts = dir.join("receipts.jsonl");
        if receipts.exists() {
            fs::rename(&receipts, receipts_path(dir, 1)).context("rename receipts.jsonl")?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct BlockMeta {
    pub height: u64,
    pub timestamp: u64,
    pub state_hash: Option<[u8; 32]>,
    pub tx_count: u32,
}

pub struct Archive {
    dir: PathBuf,
    /// height -> (segment, offset of the entry body, length)
    journal_index: BTreeMap<u64, (u64, u64, u32)>,
    /// height -> (segment, start, end) byte range of that block's receipt lines
    receipts_index: BTreeMap<u64, (u64, u64, u64)>,
    hashes: BTreeMap<u64, [u8; 32]>,
    hashes_file: File,
    /// Bytes written so far per receipts segment.
    receipts_len: BTreeMap<u64, u64>,
    /// Cached tx counts from the index scan (payload decode is lazy).
    tx_counts: BTreeMap<u64, u32>,
    /// The last compressed segment files read, decompressed: a page of old
    /// blocks comes from one segment, so two entries serve it.
    unpacked: std::sync::Mutex<Vec<(PathBuf, std::sync::Arc<Vec<u8>>)>>,
}

impl Archive {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        migrate_legacy(dir)?;
        let mut journal_index = BTreeMap::new();
        let mut tx_counts = BTreeMap::new();
        let mut receipts_index = BTreeMap::new();
        let mut receipts_len = BTreeMap::new();
        for seg in segments(dir)? {
            if let Ok(buf) = read_segment_file(&journal_path(dir, seg)) {
                let mut pos = 0usize;
                while pos + 4 <= buf.len() {
                    let len =
                        u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]])
                            as usize;
                    pos += 4;
                    if pos + len > buf.len() {
                        break;
                    }
                    if let Ok(e) = JournalEntry::try_from_slice(&buf[pos..pos + len]) {
                        journal_index.insert(e.height, (seg, pos as u64, len as u32));
                        tx_counts.insert(
                            e.height,
                            decode_payload(&e.payload)
                                .map(|a| a.len() as u32)
                                .unwrap_or(0),
                        );
                    }
                    pos += len;
                }
            }
            let mut offset = 0u64;
            if let Ok(bytes) = read_segment_file(&receipts_path(dir, seg)) {
                let buf = String::from_utf8_lossy(&bytes);
                for line in buf.split_inclusive('\n') {
                    let len = line.len() as u64;
                    if let Some(h) = height_of_line(line) {
                        receipts_index
                            .entry(h)
                            .and_modify(|(_, _, end)| *end = offset + len)
                            .or_insert((seg, offset, offset + len));
                    }
                    offset += len;
                }
            }
            receipts_len.insert(seg, offset);
        }
        let mut hashes = BTreeMap::new();
        let mut hashes_file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(dir.join("hashes.bin"))?;
        {
            let mut buf = Vec::new();
            hashes_file.seek(SeekFrom::Start(0))?;
            hashes_file.read_to_end(&mut buf)?;
            for rec in buf.as_chunks::<40>().0 {
                let mut h8 = [0u8; 8];
                h8.copy_from_slice(&rec[..8]);
                let mut hash = [0u8; 32];
                hash.copy_from_slice(&rec[8..]);
                hashes.insert(u64::from_le_bytes(h8), hash);
            }
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            journal_index,
            receipts_index,
            hashes,
            hashes_file,
            receipts_len,
            tx_counts,
            unpacked: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// `len` bytes at `start` of a segment file: one seek when the file is
    /// plain, a slice of the decompressed segment when it is compressed.
    fn slice(&self, path: &Path, start: u64, len: usize) -> Option<Vec<u8>> {
        if let Ok(mut f) = File::open(path) {
            f.seek(SeekFrom::Start(start)).ok()?;
            let mut buf = vec![0u8; len];
            f.read_exact(&mut buf).ok()?;
            return Some(buf);
        }
        let mut cache = self.unpacked.lock().ok()?;
        let bytes = match cache.iter().find(|(p, _)| p == path) {
            Some((_, bytes)) => bytes.clone(),
            None => {
                let bytes = std::sync::Arc::new(read_segment_file(path).ok()?);
                if cache.len() >= 2 {
                    cache.remove(0);
                }
                cache.push((path.to_path_buf(), bytes.clone()));
                bytes
            }
        };
        let start = usize::try_from(start).ok()?;
        bytes
            .get(start..start.checked_add(len)?)
            .map(<[u8]>::to_vec)
    }

    /// A segment `machine.rs` just compressed: drop any stale copy of it.
    pub fn forget_unpacked(&self) {
        if let Ok(mut cache) = self.unpacked.lock() {
            cache.clear();
        }
    }

    /// Record a block that `machine.rs` just journaled into segment
    /// `journal_seg`; `receipt_bytes` is what was appended to the receipts
    /// file of `receipt_seg` for it.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        height: u64,
        tx_count: u32,
        state_hash: [u8; 32],
        journal_seg: u64,
        journal_body_offset: u64,
        journal_body_len: u32,
        receipt_seg: u64,
        receipt_bytes: u64,
    ) -> anyhow::Result<()> {
        self.journal_index
            .insert(height, (journal_seg, journal_body_offset, journal_body_len));
        self.tx_counts.insert(height, tx_count);
        let len = self.receipts_len.entry(receipt_seg).or_insert(0);
        if receipt_bytes > 0 {
            self.receipts_index
                .insert(height, (receipt_seg, *len, *len + receipt_bytes));
        }
        *len += receipt_bytes;
        let mut rec = [0u8; 40];
        rec[..8].copy_from_slice(&height.to_le_bytes());
        rec[8..].copy_from_slice(&state_hash);
        self.hashes_file
            .write_all(&rec)
            .context("hashes.bin append")?;
        self.hashes_file.flush()?;
        self.hashes.insert(height, state_hash);
        Ok(())
    }

    /// Forget the blocks of segments that `machine.rs` deleted. Hashes are
    /// kept: they are 40 bytes per block and let the RPC answer
    /// `/v1/blocks/{h}` state hashes for pruned heights.
    pub fn prune_segments(&mut self, removed: &[u64]) {
        self.journal_index
            .retain(|_, (seg, _, _)| !removed.contains(seg));
        self.receipts_index
            .retain(|_, (seg, _, _)| !removed.contains(seg));
        for seg in removed {
            self.receipts_len.remove(seg);
        }
        let keep: Vec<u64> = self.journal_index.keys().copied().collect();
        self.tx_counts.retain(|h, _| keep.binary_search(h).is_ok());
    }

    pub fn tip(&self) -> u64 {
        self.journal_index.keys().next_back().copied().unwrap_or(0)
    }

    /// Lowest height still on disk (a pruning node serves a suffix).
    pub fn oldest(&self) -> Option<u64> {
        self.journal_index.keys().next().copied()
    }

    pub fn meta(&self, height: u64) -> Option<BlockMeta> {
        let &(seg, off, len) = self.journal_index.get(&height)?;
        let entry = self.read_entry(seg, off, len)?;
        Some(BlockMeta {
            height,
            timestamp: entry.timestamp,
            state_hash: self.hashes.get(&height).copied(),
            tx_count: self.tx_counts.get(&height).copied().unwrap_or(0),
        })
    }

    /// Newest-first page of block metadata ending at `before` (exclusive).
    pub fn metas(&self, before: Option<u64>, limit: usize) -> Vec<BlockMeta> {
        let end = before.unwrap_or(u64::MAX);
        self.journal_index
            .range(..end)
            .rev()
            .take(limit)
            .filter_map(|(h, _)| self.meta(*h))
            .collect()
    }

    pub fn actions(&self, height: u64) -> Option<Vec<SignedAction>> {
        let &(seg, off, len) = self.journal_index.get(&height)?;
        let entry = self.read_entry(seg, off, len)?;
        decode_payload(&entry.payload)
    }

    pub fn receipts(&self, height: u64) -> Option<Vec<Receipt>> {
        if !self.journal_index.contains_key(&height) {
            return None;
        }
        let Some(&(seg, start, end)) = self.receipts_index.get(&height) else {
            return Some(Vec::new());
        };
        let buf = self.slice(
            &receipts_path(&self.dir, seg),
            start,
            (end - start) as usize,
        )?;
        let text = String::from_utf8_lossy(&buf);
        Some(
            text.lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .filter(|v| v["height"].as_u64() == Some(height))
                .filter_map(|v| serde_json::from_value::<Receipt>(v["receipt"].clone()).ok())
                .collect(),
        )
    }

    fn read_entry(&self, seg: u64, off: u64, len: u32) -> Option<JournalEntry> {
        let buf = self.slice(&journal_path(&self.dir, seg), off, len as usize)?;
        JournalEntry::try_from_slice(&buf).ok()
    }
}

/// `{"height":N,` prefix parse without a full JSON decode.
fn height_of_line(line: &str) -> Option<u64> {
    let rest = line.strip_prefix("{\"height\":")?;
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    rest[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::BorshSerialize;

    #[derive(BorshSerialize)]
    struct Entry {
        height: u64,
        timestamp: u64,
        proposer: [u8; 32],
        payload: Vec<u8>,
    }

    /// Write two blocks the way machine.rs does, reopen, and read them back.
    #[test]
    fn indexes_journal_receipts_and_hashes() {
        let dir = std::env::temp_dir().join(format!("keel-archive-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut journal = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("journal.bin"))
            .unwrap();
        let mut receipts = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("receipts.jsonl"))
            .unwrap();
        let mut offsets = Vec::new();
        for h in 1..=2u64 {
            let bytes = borsh::to_vec(&Entry {
                height: h,
                timestamp: 1_000 * h,
                proposer: [1u8; 32],
                payload: Vec::new(),
            })
            .unwrap();
            let start = std::fs::metadata(dir.join("journal.bin")).unwrap().len();
            journal
                .write_all(&(bytes.len() as u32).to_le_bytes())
                .unwrap();
            journal.write_all(&bytes).unwrap();
            offsets.push((start + 4, bytes.len() as u32));
        }
        let r = Receipt {
            index: 0,
            height: 2,
            timestamp: 2_000,
            tx_id: [7; 32],
            signer: keel_types::Address::tagged(1),
            ok: true,
            error: None,
            events: vec![],
        };
        let line = serde_json::json!({ "height": 2, "receipt": r }).to_string();
        receipts.write_all(line.as_bytes()).unwrap();
        receipts.write_all(b"\n").unwrap();
        // Record hashes through the API (as the node would), then reopen.
        {
            let mut a = Archive::open(&dir).unwrap();
            a.record(3, 0, [9; 32], 1, 0, 0, 1, 0).unwrap();
        }
        let a = Archive::open(&dir).unwrap();
        // `tip` follows the journal; a hash alone (height 3) is not a block.
        assert_eq!(a.tip(), 2);
        assert_eq!(a.meta(1).unwrap().timestamp, 1_000);
        assert!(a.meta(3).is_none());
        assert_eq!(a.hashes.get(&3), Some(&[9; 32]));
        assert_eq!(a.receipts(2).unwrap().len(), 1);
        assert_eq!(a.receipts(2).unwrap()[0].tx_id, [7; 32]);
        assert!(a.receipts(1).unwrap().is_empty());
        assert!(a.receipts(99).is_none());
        assert_eq!(
            a.metas(None, 10)
                .iter()
                .map(|m| m.height)
                .collect::<Vec<_>>(),
            vec![2, 1]
        );
        assert_eq!(a.metas(Some(2), 1)[0].height, 1);
        assert!(a.actions(1).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A compressed segment reads back exactly as it did plain, after a
    /// reopen as well, and takes less room.
    #[test]
    fn a_compressed_segment_reads_the_same() {
        let dir = std::env::temp_dir().join(format!("keel-archive-zst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut journal = Vec::new();
        let mut receipts = String::new();
        for h in 1..=50u64 {
            let bytes = borsh::to_vec(&Entry {
                height: h,
                timestamp: 1_000 * h,
                proposer: [1u8; 32],
                payload: Vec::new(),
            })
            .unwrap();
            journal.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            journal.extend_from_slice(&bytes);
            let r = Receipt {
                index: 0,
                height: h,
                timestamp: 1_000 * h,
                tx_id: [h as u8; 32],
                signer: keel_types::Address::tagged(1),
                ok: true,
                error: None,
                events: vec![],
            };
            receipts.push_str(&serde_json::json!({ "height": h, "receipt": r }).to_string());
            receipts.push('\n');
        }
        std::fs::write(journal_path(&dir, 1), &journal).unwrap();
        std::fs::write(receipts_path(&dir, 1), &receipts).unwrap();
        let read = |a: &Archive| {
            (1..=50u64)
                .map(|h| {
                    (
                        a.meta(h).unwrap().timestamp,
                        a.receipts(h).unwrap()[0].tx_id,
                    )
                })
                .collect::<Vec<_>>()
        };
        let plain = read(&Archive::open(&dir).unwrap());
        let (before, after) = compress_segment(&dir, 1).unwrap();
        assert!(after < before / 2, "{before} -> {after}");
        assert!(is_compressed(&dir, 1));
        assert!(!journal_path(&dir, 1).exists() && !receipts_path(&dir, 1).exists());
        assert_eq!(segments(&dir).unwrap(), vec![1]);
        // A second pass has nothing left to do.
        assert_eq!(compress_segment(&dir, 1).unwrap(), (0, 0));
        let a = Archive::open(&dir).unwrap();
        assert_eq!(read(&a), plain);
        assert_eq!((a.oldest(), a.tip()), (Some(1), 50));
        // Removing a segment removes it in whichever form it is in.
        remove_segment_file(&journal_path(&dir, 1));
        assert!(segments(&dir).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn height_prefix_parses() {
        assert_eq!(height_of_line("{\"height\":42,\"receipt\":{}}\n"), Some(42));
        assert_eq!(height_of_line("nope"), None);
    }
}
