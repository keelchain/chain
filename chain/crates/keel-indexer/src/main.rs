//! `keel-indexer`: follow an Keel node, keep full history in Postgres, serve
//! the explorer API (`docs/explorer-api.md`).
//!
//! ```text
//! keel-indexer --network testnet --node-rpc http://127.0.0.1:5000 \
//!   --database-url postgres://keel:keel@localhost:5434/keel_indexer_testnet --listen 127.0.0.1:6100
//! ```

#![forbid(unsafe_code)]
#![allow(clippy::disallowed_types, clippy::disallowed_methods)]

use anyhow::{Context, Result};
use clap::Parser;
use keel_indexer::api::{router, AppState};
use keel_indexer::db::Db;
use keel_indexer::node::{HttpNodeClient, Node};
use keel_indexer::sync::Indexer;
use keel_indexer::{Config, SyncStatus};
use std::sync::Arc;
use tracing::info;

#[derive(Parser, Debug)]
#[command(
    name = "keel-indexer",
    version,
    about = "Keelchain indexer + explorer API"
)]
struct Cli {
    /// Network label reported on /v1/health (`testnet`, `mainnet`, `devnet`).
    #[arg(long, env = "KEEL_NETWORK", default_value = "testnet")]
    network: String,
    /// Node RPC base URL.
    #[arg(long, env = "KEEL_NODE_RPC", default_value = "http://127.0.0.1:5000")]
    node_rpc: String,
    /// Node WebSocket URL (defaults to `<node-rpc>/v1/ws` with the ws scheme).
    #[arg(long, env = "KEEL_NODE_WS")]
    node_ws: Option<String>,
    /// Postgres URL.
    #[arg(long, env = "DATABASE_URL")]
    database_url: String,
    /// API listen address.
    #[arg(long, env = "KEEL_INDEXER_LISTEN", default_value = "127.0.0.1:6100")]
    listen: String,
    /// External network label for links (`regtest`, `testnet`, `mainnet`).
    #[arg(long, env = "KEEL_EXTERNAL_NETWORK", default_value = "testnet")]
    external_network: String,
    /// Backfill fetch concurrency.
    #[arg(long, default_value_t = 16)]
    concurrency: usize,
    /// Blocks per write transaction during backfill.
    #[arg(long, default_value_t = 256)]
    batch: usize,
    /// Re-scan for missing blocks from this height before following.
    #[arg(long)]
    backfill_from: Option<u64>,
    /// Keep this many days of history (blocks, transactions, events,
    /// transfers, fills) in the database; older ranges are written to
    /// compressed files under `--archive-dir` and deleted. 0 keeps
    /// everything. Balances, orders, offers, trades and markets are not
    /// history and are never removed.
    #[arg(long, env = "KEEL_INDEXER_RETAIN_DAYS", default_value_t = 0)]
    retain_days: u64,
    /// The same window in seconds, for a test that cannot wait days.
    #[arg(long, env = "KEEL_INDEXER_RETAIN_SECS", hide = true)]
    retain_secs: Option<u64>,
    /// Where archived history goes. Needed with a retention window.
    #[arg(long, env = "KEEL_INDEXER_ARCHIVE_DIR")]
    archive_dir: Option<std::path::PathBuf>,
    /// Blocks per archive file.
    #[arg(long, env = "KEEL_INDEXER_ARCHIVE_CHUNK", default_value_t = keel_indexer::retention::DEFAULT_CHUNK)]
    archive_chunk: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();
    let cli = Cli::parse();
    let keep_secs = cli.retain_secs.unwrap_or(cli.retain_days * 86_400);
    let retention = match (keep_secs, cli.archive_dir.clone()) {
        (0, _) => None,
        (_, None) => anyhow::bail!(
            "a retention window needs --archive-dir: history is moved to files, never just deleted"
        ),
        (secs, Some(dir)) => Some(keel_indexer::retention::Retention {
            keep_secs: secs,
            dir,
            chunk: cli.archive_chunk.max(1),
        }),
    };
    let cfg = Config {
        network: cli.network,
        node_ws: cli
            .node_ws
            .unwrap_or_else(|| Config::ws_url_for(&cli.node_rpc)),
        node_rpc: cli.node_rpc,
        database_url: cli.database_url,
        listen: cli.listen,
        external_network: cli.external_network,
        concurrency: cli.concurrency.max(1),
        batch: cli.batch.max(1),
        backfill_from: cli.backfill_from,
        faucet: faucet_from_env(),
        retention,
    };
    let db = Db::connect(&cfg.database_url).await?;
    let node: Node = Arc::new(HttpNodeClient::new(&cfg.node_rpc, &cfg.node_ws)?);
    let status = SyncStatus::new();
    let indexer = Indexer::new(cfg.clone(), db.clone(), node.clone(), status.clone());
    indexer.init().await.context("indexer init")?;
    let app = Arc::new(AppState {
        faucet_lock: tokio::sync::Mutex::new(()),
        website_checks: Default::default(),
        cfg: cfg.clone(),
        db,
        node,
        status,
        ws_tx: indexer.ws_tx.clone(),
    });
    let listener = tokio::net::TcpListener::bind(&cfg.listen)
        .await
        .with_context(|| format!("bind {}", cfg.listen))?;
    info!(listen = %cfg.listen, node = %cfg.node_rpc, network = %cfg.network, "explorer API listening");
    let sync = tokio::spawn(indexer.run());
    let serve = axum::serve(
        listener,
        router(app).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    );
    tokio::select! {
        r = serve => r.context("api server")?,
        r = sync => r.context("sync task")??,
    }
    Ok(())
}

/// `KEEL_FAUCET_SECRET` (64 hex) turns the faucet on; the amounts and limits
/// have defaults a public testnet can live with.
fn faucet_from_env() -> Option<keel_indexer::FaucetConfig> {
    let secret = std::env::var("KEEL_FAUCET_SECRET").ok()?;
    let bytes = hex::decode(secret.trim()).ok()?;
    let secret: [u8; 32] = bytes.try_into().ok()?;
    let num = |k: &str, d: i64| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(d)
    };
    Some(keel_indexer::FaucetConfig {
        secret,
        keel: num("KEEL_FAUCET_KEEL", 100) as u64,
        kusd: num("KEEL_FAUCET_USDT", 100) as u64,
        cooldown_secs: num("KEEL_FAUCET_COOLDOWN_SECS", 86_400),
        ip_per_day: num("KEEL_FAUCET_IP_PER_DAY", 5),
        explorer_url: std::env::var("KEEL_EXPLORER_URL")
            .unwrap_or_else(|_| "https://testnet.keelchain.com".into()),
    })
}
