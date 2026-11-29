//! HTTP + WebSocket API. The node implements [`NodeApi`]; this crate only
//! reads state and forwards signed actions. See API.md.
//!
//! This crate sits above the VM: tokio, HashMap and wall clock are fine
//! here (dev-rules.md applies to `keel-vm` and below).
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used))]
#![allow(clippy::disallowed_types, clippy::disallowed_methods)]

use axum::{
    extract::{Path, Query, State as AxumState},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use keel_actions::SignedAction;
use keel_types::{Address, OrderId, Side};
use keel_vm::{receipt::Receipt, Event, State, VmError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;

/// One applied block, streamed to WebSocket subscribers.
pub mod ws;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockUpdate {
    pub height: u64,
    pub timestamp: u64,
    pub state_hash: String,
    pub receipts: Vec<Receipt>,
    pub events: Vec<Event>,
}

/// One block's summary as the archive keeps it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockMeta {
    pub height: u64,
    pub timestamp: u64,
    pub state_hash: Option<String>,
    pub tx_count: u32,
}

/// The last block of an epoch, as recorded by the node that finalized it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncBoundary {
    pub epoch: u64,
    pub height: u64,
    /// Block digest, hex.
    pub digest: String,
}

/// What a new node needs to start from this node's newest snapshot.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncMeta {
    pub height: u64,
    /// Full-state hash of the snapshot (`State::compute_hash`), hex.
    pub state_hash: String,
    /// Per-block chained hash after `height` (the tip digest), hex.
    pub last_hash: String,
    /// Snapshot schema (`keel_vm::migrate::SCHEMA` of the writer).
    pub schema: u32,
    /// Every recorded epoch boundary at or below `height`.
    pub boundaries: Vec<SyncBoundary>,
}

/// What the RPC needs from the node.
pub trait NodeApi: Send + Sync + 'static {
    fn state(&self) -> Arc<Mutex<State>>;
    /// Admit into the mempool (and gossip). Returns the tx id.
    fn submit(&self, action: SignedAction) -> Result<[u8; 32], VmError>;
    fn mempool_len(&self) -> usize;
    fn receipt(&self, tx_id: &[u8; 32]) -> Option<Receipt>;
    fn receipts_at(&self, height: u64) -> Option<Vec<Receipt>>;
    /// End-of-block events of `height` (batches, releases, invariants).
    fn events_at(&self, height: u64) -> Option<Vec<Event>> {
        let _ = height;
        None
    }
    /// Block metadata from durable history (any height). `None` = unknown height.
    fn block_meta(&self, height: u64) -> Option<BlockMeta> {
        let _ = height;
        None
    }
    /// Newest-first page of block metadata before `before` (exclusive).
    fn block_metas(&self, before: Option<u64>, limit: usize) -> Vec<BlockMeta> {
        let _ = (before, limit);
        Vec::new()
    }
    /// The signed actions of a block from durable history.
    fn block_actions(&self, height: u64) -> Option<Vec<SignedAction>> {
        let _ = height;
        None
    }
    /// Receipts from durable history when the in-memory window has moved on.
    fn receipts_archived(&self, height: u64) -> Option<Vec<Receipt>> {
        let _ = height;
        None
    }
    /// Which external network the vault addresses are encoded for
    /// (mainnet on a real chain, regtest on a devnet).
    fn external_network(&self) -> keel_chains::Network {
        keel_chains::Network::Mainnet
    }
    fn subscribe(&self) -> broadcast::Receiver<BlockUpdate>;
    fn validators(&self) -> Vec<String>;
    /// Height and block time (ms) of the last `DepositCredited` this node
    /// applied on `chain` ("BTC", "ETH", "TRON", "BSC", "SOL"); node-local bookkeeping.
    fn last_credit(&self, chain: &str) -> Option<(u64, u64)> {
        let _ = chain;
        None
    }
    /// Proofs of conflicting consensus votes this node has seen and the
    /// chain has not punished yet (`ReportConsensusFault` evidence).
    fn consensus_faults(&self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    /// The node binary's version (`SoftwareUpgrade` proposals name it).
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }
    /// Lowest block height this node still serves (`None` = no blocks yet).
    /// Equals 1 on an archive node; higher on a pruning follower.
    fn oldest_block(&self) -> Option<u64> {
        None
    }
    /// Metadata of the newest snapshot for state sync; `None` = no snapshot yet.
    fn sync_meta(&self) -> Option<SyncMeta> {
        None
    }
    /// The newest snapshot's bytes (framed, see `keel_vm::migrate`).
    fn sync_snapshot(&self) -> Option<Vec<u8>> {
        None
    }
}

type Node = Arc<dyn NodeApi>;

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: String,
    code: &'static str,
}

fn err(
    status: StatusCode,
    code: &'static str,
    msg: impl Into<String>,
) -> (StatusCode, Json<ErrorBody>) {
    (
        status,
        Json(ErrorBody {
            error: msg.into(),
            code,
        }),
    )
}

fn not_found(what: &str) -> (StatusCode, Json<ErrorBody>) {
    err(
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
        format!("{what} not found"),
    )
}

fn parse_address(s: &str) -> Result<Address, (StatusCode, Json<ErrorBody>)> {
    Address::from_hex(s).ok_or_else(|| {
        err(
            StatusCode::BAD_REQUEST,
            "BAD_ADDRESS",
            "address must be 64 hex chars",
        )
    })
}

fn to_json<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

pub fn router(node: Node) -> Router {
    Router::new()
        .route("/v1/actions", post(submit_action))
        .route("/v1/status", get(status))
        .route("/v1/consensus/faults", get(consensus_faults))
        .route("/v1/params", get(params))
        .route("/v1/lightning", get(lightning))
        .route("/v1/accounts/{addr}", get(account))
        .route("/v1/accounts/{addr}/orders", get(account_orders))
        .route("/v1/accounts/{addr}/trades", get(account_trades))
        .route("/v1/markets", get(markets))
        .route("/v1/markets/{pair}", get(market))
        .route("/v1/markets/{pair}/book", get(book))
        .route("/v1/orders/{id}", get(order))
        .route("/v1/offers", get(offers))
        .route("/v1/offers/{id}", get(offer))
        .route("/v1/trades/{id}", get(trade))
        .route("/v1/vaults/outbounds", get(outbounds))
        .route("/v1/vaults/outbounds/{id}", get(outbound))
        .route("/v1/vaults/deposits", get(deposits))
        .route(
            "/v1/vaults/{chain}/addresses/lookup",
            get(vault_address_lookup),
        )
        .route("/v1/vaults/{chain}/addresses/{index}", get(vault_address))
        .route("/v1/vaults/{chain}", get(vault))
        .route("/v1/vaults/{chain}/addresses", get(vault_addresses))
        .route("/v1/gov/proposals", get(proposals))
        .route("/v1/gov/roles", get(roles))
        .route("/v1/gov/proposals/{id}", get(proposal))
        .route("/v1/staking/validators", get(validators))
        .route("/v1/receipts/{tx_id}", get(receipt))
        .route("/v1/blocks", get(blocks))
        .route("/v1/blocks/{height}", get(block))
        .route("/v1/blocks/{height}/actions", get(block_actions))
        .route("/v1/blocks/{height}/receipts", get(block_receipts))
        .route("/v1/ready/{chain}", get(ready))
        .route("/v1/clients", get(clients))
        .route("/v1/clients/{addr}", get(client))
        .route("/v1/custody", get(custody_list))
        .route("/v1/custody/{addr}", get(custody_client))
        .route(
            "/v1/custody/{addr}/{chain}/addresses/lookup",
            get(custody_address_lookup),
        )
        .route(
            "/v1/custody/{addr}/{chain}/addresses",
            get(custody_addresses),
        )
        .route("/v1/treasury", get(treasury))
        .route("/v1/stable", get(stable_status))
        .route("/v1/supply", get(supply))
        .route("/v1/liquidity", get(liquidity))
        .route("/v1/liquidity/{addr}", get(liquidity_position))
        .route("/v1/recovery", get(recoveries))
        .route("/v1/recovery/{id}", get(recovery_one))
        .route("/v1/sync/meta", get(sync_meta))
        .route("/v1/sync/snapshot", get(sync_snapshot))
        .route("/v1/ws", get(ws::ws))
        .layer(tower_http::cors::CorsLayer::permissive())
        .with_state(node)
}

/// Serve until the listener fails. Meant to be spawned by the node.
pub async fn serve(node: Node, addr: SocketAddr) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "rpc listening");
    axum::serve(listener, router(node)).await
}

// ---------------- handlers ----------------

async fn submit_action(
    AxumState(node): AxumState<Node>,
    Json(sa): Json<SignedAction>,
) -> impl IntoResponse {
    match node.submit(sa) {
        Ok(id) => (
            StatusCode::ACCEPTED,
            Json(json!({ "tx_id": hex::encode(id), "admitted": true })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "admitted": false, "error": e.to_string(), "code": e.code() })),
        )
            .into_response(),
    }
}

async fn status(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    Json(json!({
        "chain_id": s.chain_id,
        "height": s.height,
        "timestamp": s.timestamp,
        "state_hash": hex::encode(s.last_hash),
        "oldest_block": node.oldest_block(),
        "version": node.version(),
        "upgrades": s.gov.upgrades.iter().map(|(v, h)| json!({ "version": v, "height": h })).collect::<Vec<_>>(),
        "validators": node.validators(),
        "mempool": node.mempool_len(),
        "accounts": s.accounts.len(),
        "orders": s.markets.orders.len(),
    }))
}

/// Every governance parameter: the scalar `Params` plus the module-owned
/// `clients.*` and `liquidity.*` knobs as nested objects, so a one-level
/// flatten yields the same dotted keys `ParamChange` takes.
async fn params(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let mut v = to_json(&s.params);
    if let Value::Object(map) = &mut v {
        map.insert("clients".into(), to_json(&s.clients.params));
        map.insert("liquidity".into(), to_json(&s.liquidity.params));
        map.insert("recovery".into(), to_json(&s.recovery.params));
        map.insert("prices".into(), to_json(&s.prices.params));
        map.insert("stable".into(), to_json(&s.stable_conversion.params));
        map.insert(
            "faults.jail_blocks".into(),
            json!(keel_vm::modules::faults::jail_blocks(&s).to_string()),
        );
        // Limits that were constants: already dotted, listed flat.
        for key in keel_vm::modules::limits::PARAM_KEYS {
            if let Some(v) = keel_vm::modules::limits::get_param(&s, key) {
                map.insert((*key).into(), json!(v.to_string()));
            }
        }
    }
    Json(v)
}

#[derive(Serialize)]
struct BalanceRow {
    asset: String,
    account_type: String,
    balance: String,
}

async fn account(
    AxumState(node): AxumState<Node>,
    Path(addr): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let address = parse_address(&addr)?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let meta = s.account_ref(&address).cloned().unwrap_or_default();
    let p = &s.params.budget;
    let balances: Vec<BalanceRow> = s
        .ledger
        .accounts_of(address)
        .map(|(k, st)| BalanceRow {
            asset: k.asset.to_string(),
            account_type: k.account_type.to_string(),
            balance: st.balance.to_string(),
        })
        .collect();
    let tier = if meta.tier_expires_at > s.timestamp / 1000 {
        meta.tier
    } else {
        0
    };
    // Lock pool as it would be at the current block time (regen is lazy).
    let lock_pool = {
        let mut b = meta.budget.clone();
        b.regen(p, s.timestamp);
        b.lock_pool
    };
    let sessions: Vec<Value> = keel_vm::modules::sessions::sessions_of(&s, address, s.timestamp / 1000)
        .iter()
        .map(|(k, sess)| json!({ "key": k.to_hex(), "scope": sess.scope, "expires_at": sess.expires_at }))
        .collect();
    let session_of: Option<Value> = s.sessions.by_key.get(&address).map(|sess| json!({ "principal": sess.principal.to_hex(), "scope": sess.scope, "expires_at": sess.expires_at }));
    let sponsor: Option<Value> = {
        use keel_vm::modules::clients;
        let now = s.timestamp / 1000;
        let day = now / 86_400;
        clients::sponsor_of(&s, &address, now).and_then(|client| {
            let plan = s.clients.plans.get(&client)?;
            let pool_used = if plan.user_actions_day == day {
                plan.user_actions_used
            } else {
                0
            };
            let pool_left = plan.user_actions_per_day.saturating_sub(pool_used);
            let own_left = s
                .clients
                .params
                .user_actions_per_user_per_day
                .saturating_sub(meta.budget.sponsored_on(day));
            Some(json!({ "client": client.to_hex(), "left_today": pool_left.min(own_left) }))
        })
    };
    let unlocking: Vec<Value> = keel_vm::modules::budgets::pending_unlocks(&s, address)
        .iter()
        .map(|(t, a)| json!({ "ready_at": t, "amount": a.to_string() }))
        .collect();
    Ok(Json(json!({
        "address": addr,
        "nonce": meta.nonce,
        "activated": keel_vm::modules::budgets::is_activated(&s, address),
        "sessions": sessions,
        "session_of": session_of,
        "budget": {
            "activation_keel": s.limits.activation_keel.to_string(),
            "activation_balance": keel_vm::modules::budgets::activation_balance(&s, address).to_string(),
            "fee_mode": keel_vm::modules::limits::fee_mode(&s),
            "action_fee_keel": s.limits.action_fee_keel.to_string(),
            "free_lock_min_keel": s.limits.free_lock_min_keel.to_string(),
            "used": meta.budget.used,
            "limit": meta.budget.limit(p),
            "cancel_limit": meta.budget.cancel_limit(p),
            "remaining": meta.budget.remaining(p),
            "earned": meta.budget.earned,
            "locked": meta.budget.locked.to_string(),
            "lock_cap_per_day": meta.budget.lock_cap(p),
            "lock_pool": lock_pool,
            "unlocking": unlocking,
            // The client whose plan pays for this account's actions once
            // its own capacity is used up, and what is left of its share
            // today.
            "sponsor": sponsor,
        },
        "tier": tier,
        "tier_expires_at": meta.tier_expires_at,
        // The client that attested this account, and the custodian whose
        // vault backs its custody balances (docs/models.md): what a wallet
        // needs to route a deposit address or a withdrawal.
        "attester": keel_vm::modules::clients::client_of(&s, &address).map(|a| a.to_hex()),
        "custodian": s.custody.custodian_of.get(&address).map(|a| a.to_hex()),
        "balances": balances,
    })))
}

async fn account_orders(
    AxumState(node): AxumState<Node>,
    Path(addr): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let address = parse_address(&addr)?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let open: Vec<Value> = s
        .markets
        .open_orders_of(&address)
        .into_iter()
        .map(to_json)
        .collect();
    Ok(Json(json!({ "open": open })))
}

async fn account_trades(
    AxumState(node): AxumState<Node>,
    Path(addr): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let _ = parse_address(&addr)?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let p2p = to_json(&s.p2p);
    let trades = collection(&p2p, "trades")
        .into_iter()
        .filter(|t| field_str(t, "buyer") == Some(&addr) || field_str(t, "seller") == Some(&addr))
        .collect::<Vec<_>>();
    Ok(Json(json!({ "trades": trades })))
}

async fn markets(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let list: Vec<Value> = s
        .markets
        .pairs
        .values()
        .map(|m| market_summary(&s, m))
        .collect();
    Json(json!({ "markets": list }))
}

/// KEEL supply: the cap, what genesis issued, what the block and community
/// rewards have minted and may still mint, the burn, and the block-reward
/// schedule as it stands now.
async fn supply(AxumState(node): AxumState<Node>) -> Json<Value> {
    use keel_vm::modules::rewards;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let native = &s.tokens.native;
    let issued = s
        .ledger
        .balance(&keel_vm::modules::tokens::system_key(native, "issuance"))
        .max(0) as u128;
    let burned = s
        .ledger
        .balance(&keel_vm::modules::tokens::system_key(native, "burn"))
        .max(0) as u128;
    let r = &s.rewards;
    Json(json!({
        "asset": native.to_string(),
        "cap": rewards::KEEL_CAP.to_string(),
        "issued": issued.to_string(),
        "burned": burned.to_string(),
        "block_reward": {
            "cap": r.validator_cap.to_string(),
            "minted": r.validator_minted.to_string(),
            "remaining": r.validator_remaining().to_string(),
            "rate_per_year": rewards::rate_per_year(&s, s.timestamp).to_string(),
            "proposer_bps": rewards::PROPOSER_BPS,
            "halving_ms": rewards::HALVING_MS,
            "started_ms": r.start_ms,
            "next_halving_ms": rewards::next_halving_ms(&s, s.timestamp),
        },
        "community_reward": {
            "cap": r.community_cap.to_string(),
            "minted": r.community_minted.to_string(),
            "remaining": r.community_remaining().to_string(),
            "keel_per_fee_usd": rewards::COMMUNITY_KEEL_PER_USD.to_string(),
        },
    }))
}

/// The dollar: supply, the rebalancing pool, and per basket asset its
/// reserve, cap, target and actual share, and the premium a withdrawal
/// through it pays now (the rebate a deposit of it earns).
async fn stable_status(AxumState(node): AxumState<Node>) -> Json<Value> {
    use keel_vm::modules::stable;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let basket: Vec<Value> = s
        .stable
        .basket
        .iter()
        .map(|(asset, e)| {
            let (target, share) = stable::shares_ppm(&s, asset).unwrap_or((0, 0));
            json!({
                "asset": asset.to_string(),
                "chain": asset.as_str().split_once('.').map(|(c, _)| c),
                "enabled": e.enabled,
                "reserve": e.reserve.to_string(),
                "cap": e.cap.to_string(),
                "decimals": s.tokens.decimals(asset),
                "target_ppm": target,
                "share_ppm": share,
                "premium_bps": stable::premium_bps(&s, asset),
            })
        })
        .collect();
    Json(json!({
        "asset": s.tokens.stable.to_string(),
        "supply": s.stable.supply.to_string(),
        "reserves_in_stable": stable::reserves_in_stable(&s).to_string(),
        "rebalance_pool": stable::rebalance_pool(&s).to_string(),
        "params": to_json(&s.stable_conversion.params),
        "basket": basket,
    }))
}

fn market_summary(s: &keel_vm::State, m: &keel_vm::modules::markets::Market) -> Value {
    json!({
        "symbol": m.cfg.symbol,
        "cfg": to_json(&m.cfg),
        "house": to_json(&m.house),
        "last_price": m.last_price.map(|p| p.to_string()),
        "reference_price": keel_vm::modules::prices::reference(s, &m.cfg.symbol).map(|p| p.to_string()),
        "twap_window_secs": s.prices.params.twap_window_secs,
        "best_bid": m.book.best_price(Side::Buy).map(|p| p.to_string()),
        "best_ask": m.book.best_price(Side::Sell).map(|p| p.to_string()),
        "volume_base": m.volume_base.to_string(),
        "volume_quote": m.volume_quote.to_string(),
        "open_orders": m.book.order_count(),
    })
}

async fn market(
    AxumState(node): AxumState<Node>,
    Path(pair): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let m = s
        .markets
        .pairs
        .get(&pair)
        .ok_or_else(|| not_found("pair"))?;
    Ok(Json(market_summary(&s, m)))
}

#[derive(Deserialize)]
struct DepthQuery {
    depth: Option<usize>,
}

async fn book(
    AxumState(node): AxumState<Node>,
    Path(pair): Path<String>,
    Query(q): Query<DepthQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let depth = q.depth.unwrap_or(20).clamp(1, 200);
    let state = node.state();
    let s = state.lock().expect("state lock");
    let m = s
        .markets
        .pairs
        .get(&pair)
        .ok_or_else(|| not_found("pair"))?;
    let levels = |side: Side| -> Vec<Value> {
        m.book
            .levels(side, depth)
            .into_iter()
            .map(|l| json!({ "price": l.price.to_string(), "size": l.size.to_string(), "orders": l.orders }))
            .collect()
    };
    Ok(Json(json!({
        "symbol": pair,
        "height": s.height,
        "bids": levels(Side::Buy),
        "asks": levels(Side::Sell),
        "house": to_json(&m.house),
    })))
}

async fn order(
    AxumState(node): AxumState<Node>,
    Path(id): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let o = s
        .markets
        .orders
        .get(&OrderId(id))
        .ok_or_else(|| not_found("order"))?;
    Ok(Json(to_json(o)))
}

// ---- generic sub-state navigation (other modules evolve independently) ----

/// Values of a map-like field (`{"1": {...}, "2": {...}}` or a list).
fn collection(root: &Value, key: &str) -> Vec<Value> {
    match root.get(key) {
        Some(Value::Object(m)) => m.values().cloned().collect(),
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    }
}

fn field_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn item_by_id(root: &Value, key: &str, id: u64) -> Option<Value> {
    match root.get(key) {
        Some(Value::Object(m)) => m.get(&id.to_string()).cloned(),
        Some(Value::Array(a)) => a
            .iter()
            .find(|x| x.get("id").and_then(Value::as_u64) == Some(id))
            .cloned(),
        _ => None,
    }
}

#[derive(Deserialize)]
struct OfferQuery {
    asset: Option<String>,
    side: Option<String>,
    fiat: Option<String>,
    /// Address of the client the offers are listed under.
    client: Option<String>,
}

async fn offers(AxumState(node): AxumState<Node>, Query(q): Query<OfferQuery>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let p2p = to_json(&s.p2p);
    let client = q
        .client
        .as_deref()
        .map(|c| c.trim_start_matches("0x").to_ascii_lowercase());
    let list: Vec<Value> = collection(&p2p, "offers")
        .into_iter()
        .filter(|o| {
            client
                .as_deref()
                .is_none_or(|c| field_str(o, "client") == Some(c))
        })
        .filter(|o| {
            let spec = o.get("spec").cloned().unwrap_or(Value::Null);
            let closed = o.get("closed").and_then(Value::as_bool).unwrap_or(false);
            !closed
                && q.asset
                    .as_deref()
                    .is_none_or(|a| field_str(&spec, "asset") == Some(a))
                && q.side
                    .as_deref()
                    .is_none_or(|sd| field_str(&spec, "side") == Some(sd))
                && q.fiat
                    .as_deref()
                    .is_none_or(|f| field_str(&spec, "fiat_currency") == Some(f))
        })
        .map(|mut o| {
            if let Some(id) = o.get("id").and_then(Value::as_u64) {
                o["arbitrators"] = offer_arbitrators_json(&s, id);
            }
            o
        })
        .collect();
    Json(json!({ "offers": list }))
}

async fn offer(
    AxumState(node): AxumState<Node>,
    Path(id): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let p2p = to_json(&s.p2p);
    let mut o = item_by_id(&p2p, "offers", id).ok_or_else(|| not_found("offer"))?;
    o["arbitrators"] = offer_arbitrators_json(&s, id);
    Ok(Json(o))
}

/// The arbitrators an offer names (`SetOfferArbitrators`), as hex.
fn offer_arbitrators_json(s: &keel_vm::State, offer_id: u64) -> Value {
    json!(s
        .arbitration
        .offer_arbitrators
        .get(&offer_id)
        .map(|v| v.iter().map(|a| a.to_hex()).collect::<Vec<_>>())
        .unwrap_or_default())
}

async fn trade(
    AxumState(node): AxumState<Node>,
    Path(id): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let p2p = to_json(&s.p2p);
    let mut t = item_by_id(&p2p, "trades", id).ok_or_else(|| not_found("trade"))?;
    let disputes = to_json(&s.disputes);
    if let Some(d) = item_by_id(&disputes, "disputes", id) {
        t["dispute"] = d;
    }
    t["arbitrator"] = json!(s.arbitration.trade_arbitrator.get(&id).map(|a| a.to_hex()));
    t["arbitrator_candidates"] = json!(s
        .arbitration
        .trade_candidates
        .get(&id)
        .map(|v| v.iter().map(|a| a.to_hex()).collect::<Vec<_>>())
        .unwrap_or_default());
    Ok(Json(t))
}

fn vault_json(v: &keel_vm::modules::vaults::Vault) -> Value {
    json!({
        "chain": v.chain.as_str(),
        "epoch": v.epoch,
        "public_key": hex::encode(&v.public_key),
        "chain_code": v.chain_code.map(hex::encode),
        "signers": v.signers.iter().map(Address::to_hex).collect::<Vec<_>>(),
        "threshold": v.threshold,
        "registered_height": v.registered_height,
    })
}

fn parse_chain(chain: &str) -> Result<keel_actions::Chain, (StatusCode, Json<ErrorBody>)> {
    keel_actions::Chain::parse(chain)
        .or(match chain {
            "Bitcoin" => Some(keel_actions::Chain::Bitcoin),
            "Ethereum" => Some(keel_actions::Chain::Ethereum),
            "Tron" => Some(keel_actions::Chain::Tron),
            "Bsc" => Some(keel_actions::Chain::Bsc),
            "Solana" => Some(keel_actions::Chain::Solana),
            _ => None,
        })
        .ok_or_else(|| {
            err(
                StatusCode::BAD_REQUEST,
                "INVALID",
                "unknown chain (BTC, ETH, TRON, BSC, SOL)",
            )
        })
}

/// The active vault of a chain, its deposit-index owner map and the
/// observers' fee median. Typed view: the vault state has tuple-keyed
/// maps that generic JSON cannot express.
async fn vault(
    AxumState(node): AxumState<Node>,
    Path(chain): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let chain = parse_chain(&chain)?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let v = &s.vaults;
    let owners: serde_json::Map<String, Value> = v
        .deposit_owner
        .range((chain, 0)..=(chain, u64::MAX))
        .map(|((_, i), a)| (i.to_string(), Value::String(a.to_hex())))
        .collect();
    let epochs: Vec<Value> = v
        .vaults
        .range((chain, 0)..=(chain, u64::MAX))
        .map(|(_, x)| vault_json(x))
        .collect();
    Ok(Json(json!({
        "chain": chain.as_str(),
        "vault": v.active_vault(chain).map(vault_json),
        "epochs": epochs,
        "next_deposit_index": v.next_deposit_index.get(&chain).copied().unwrap_or(1),
        "deposit_owners": owners,
        "fee_rate": v.fee_rate(chain),
        "halted": v.halted.iter().filter(|a| a.chain() == Some(chain.as_str())).map(|a| a.to_string()).collect::<Vec<_>>(),
    })))
}

/// One custody vault in the shape of `/v1/vaults/{chain}` (`vault`,
/// `next_deposit_index`, `deposit_owners`), plus `custodian` and
/// `signer_url`, so the observers derive its address book the same way.
/// One entry per live generation of a client's vault on a chain: the
/// active one first (the key `custody.vaults` carries), then the draining
/// ones the observers keep watching. Every entry carries the whole
/// deposit-index map, since an index means the same account under every
/// generation; only the key, and so the addresses, differ.
fn custody_entries(
    s: &keel_vm::State,
    v: &keel_vm::modules::custody::CustodyVault,
    network: keel_chains::Network,
) -> Vec<Value> {
    use keel_vm::modules::pools;
    let owners: serde_json::Map<String, Value> = s
        .custody
        .deposit_owner
        .range((v.chain, v.custodian, 0)..=(v.chain, v.custodian, u64::MAX))
        .map(|((_, _, i), a)| (i.to_string(), Value::String(a.to_hex())))
        .collect();
    let reserves: Vec<Value> = s
        .custody
        .liabilities
        .iter()
        .filter(|((c, a), _)| *c == v.custodian && a.chain() == Some(v.chain.as_str()))
        .map(|((_, a), l)| {
            json!({
                "asset": a.to_string(),
                "reserve": s.custody.reserve(s, v.custodian, a).max(0).to_string(),
                "liabilities": l.to_string(),
                "halted": s.custody.halted.contains(&(v.custodian, a.clone())),
            })
        })
        .collect();
    let next = s
        .custody
        .next_deposit_index
        .get(&(v.chain, v.custodian))
        .copied()
        .unwrap_or(1);
    let mut gens = pools::live(s, v.chain, v.custodian);
    gens.sort_by_key(|g| {
        (
            g.status != pools::GenStatus::Active,
            std::cmp::Reverse(g.gen),
        )
    });
    gens.iter()
        .map(|g| {
            let own_address =
                keel_chains::deposit_address(v.chain, network, &g.public_key, &g.chain_code, 0)
                    .ok();
            json!({
                "custodian": v.custodian.to_hex(),
                "chain": v.chain.as_str(),
                "gen": g.gen,
                "status": g.status.as_str(),
                "opened_height": g.opened_height,
                "drain_until": g.drain_until,
                "reported_empty": g.reported_empty,
                "vault": {
                    "chain": v.chain.as_str(),
                    "epoch": if g.status == pools::GenStatus::Active { v.epoch } else { g.gen },
                    "public_key": hex::encode(&g.public_key),
                    "chain_code": Some(hex::encode(g.chain_code)),
                    "signers": Vec::<String>::new(),
                    "threshold": 1,
                    "registered_height": g.opened_height,
                },
                "signer_url": g.signer_url,
                "address": own_address,
                "next_deposit_index": next,
                "deposit_owners": owners,
                "reserves": reserves,
            })
        })
        .collect()
}

fn rotation_json(s: &keel_vm::State, chain: keel_actions::Chain, custodian: Address) -> Value {
    match keel_vm::modules::pools::rotation(s, chain, custodian) {
        Some(r) => json!({
            "chain": chain.as_str(),
            "gen": r.gen,
            "public_key": hex::encode(&r.public_key),
            "chain_code": hex::encode(r.chain_code),
            "signer_url": r.signer_url,
            "activate_at": r.activate_at,
        }),
        None => Value::Null,
    }
}

/// Every client-owned custody vault (the observers watch all of them).
async fn custody_list(AxumState(node): AxumState<Node>) -> Json<Value> {
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    let vaults: Vec<Value> = s
        .custody
        .vaults
        .values()
        .flat_map(|v| custody_entries(&s, v, network))
        .collect();
    Json(json!({ "vaults": vaults }))
}

/// A client's custody vaults with, per asset, the reserve its vault holds
/// against the custody balances it backs: its proof of reserves.
async fn custody_client(
    AxumState(node): AxumState<Node>,
    Path(addr): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let custodian = parse_address(&addr)?;
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    let vaults: Vec<Value> = s
        .custody
        .vaults
        .values()
        .filter(|v| v.custodian == custodian)
        .flat_map(|v| custody_entries(&s, v, network))
        .collect();
    let rotations: Vec<Value> = s
        .custody
        .vaults
        .values()
        .filter(|v| v.custodian == custodian)
        .map(|v| rotation_json(&s, v.chain, custodian))
        .filter(|r| !r.is_null())
        .collect();
    let accounts = s
        .custody
        .custodian_of
        .iter()
        .filter(|(_, c)| **c == custodian)
        .count();
    // The custodian's two floats per bridged asset: what a float swap
    // (`SwapCustody`) can draw on in each direction.
    let floats: Vec<Value> = s
        .tokens
        .assets
        .keys()
        .filter(|a| a.chain().is_some() || **a == s.tokens.stable)
        .map(|a| {
            json!({
                "asset": a.to_string(),
                "custody": keel_vm::modules::custody::balance(&s, custodian, a).to_string(),
                "deposit": s
                    .ledger
                    .balance(&keel_vm::modules::tokens::deposit_key(custodian, a))
                    .max(0)
                    .to_string(),
            })
        })
        .collect();
    Ok(Json(json!({
        "custodian": custodian.to_hex(),
        "vaults": vaults,
        "rotations": rotations,
        "accounts": accounts,
        // Whether deposits to this client's users are credited on hold
        // until it releases them (`SetCustodyOptions`).
        "hold_deposits": s.custody.hold_deposits.contains(&custodian),
        "floats": floats,
        // One USDT in custody: what the accounts hold, and the dollar
        // stablecoins in this vault that back it, per network.
        "stable": {
            "asset": s.tokens.stable.to_string(),
            "liabilities": s.custody.liabilities.get(&(custodian, s.tokens.stable.clone())).copied().unwrap_or(0).to_string(),
            "backing_total": keel_vm::modules::custody::stable_backing(&s, custodian).to_string(),
            "backing": s.custody.stable_backing.iter().filter(|((c, _), _)| *c == custodian).map(|((_, a), v)| json!({ "asset": a.to_string(), "amount": v.to_string() })).collect::<Vec<_>>(),
            "halted": s.custody.halted.contains(&(custodian, s.tokens.stable.clone())),
        },
    })))
}

/// Deposit addresses of a client's vault on a chain, with their owners.
async fn custody_addresses(
    AxumState(node): AxumState<Node>,
    Path((addr, chain)): Path<(String, String)>,
    Query(q): Query<FromQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let custodian = parse_address(&addr)?;
    let chain = parse_chain(&chain)?;
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    // The active generation by default, any live one with `?gen=`.
    let gens = keel_vm::modules::pools::live(&s, chain, custodian);
    let g = match q.gen {
        Some(n) => gens.iter().find(|g| g.gen == n),
        None => gens
            .iter()
            .find(|g| g.status == keel_vm::modules::pools::GenStatus::Active),
    }
    .ok_or_else(|| {
        err(
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "no custody vault (or no such live generation) on this chain",
        )
    })?;
    if g.public_key.len() != chain.key_length() {
        return Err(err(
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "vault key is not usable",
        ));
    }
    let pk = g.public_key.clone();
    let cc = g.chain_code;
    let gen = g.gen;
    let from = q.from.unwrap_or(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let owner = q.owner.as_deref().map(parse_address).transpose()?;
    let rows: Vec<Value> = s
        .custody
        .deposit_owner
        .range((chain, custodian, from)..=(chain, custodian, u64::MAX))
        .filter(|(_, a)| owner.is_none_or(|o| **a == o))
        .take(limit)
        .map(|((_, _, i), a)| json!({ "index": i, "owner": a.to_hex(), "gen": gen, "address": keel_chains::deposit_address(chain, network, &pk, &cc, *i).ok() }))
        .collect();
    Ok(Json(json!({
        "custodian": custodian.to_hex(),
        "chain": chain.as_str(),
        "gen": gen,
        "next_deposit_index": s.custody.next_deposit_index.get(&(chain, custodian)).copied().unwrap_or(1),
        "addresses": rows,
    })))
}

/// Reverse lookup of a custody deposit address across every live
/// generation of the client's vault on that chain.
async fn custody_address_lookup(
    AxumState(node): AxumState<Node>,
    Path((addr, chain)): Path<(String, String)>,
    Query(q): Query<LookupQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let custodian = parse_address(&addr)?;
    let chain = parse_chain(&chain)?;
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    let wanted = q.address.trim();
    for g in keel_vm::modules::pools::live(&s, chain, custodian) {
        if g.public_key.len() != chain.key_length() {
            continue;
        }
        let pk = g.public_key.clone();
        let hit = s
            .custody
            .deposit_owner
            .range((chain, custodian, 0)..=(chain, custodian, u64::MAX))
            .find_map(|((_, _, i), owner)| {
                let a = keel_chains::deposit_address(chain, network, &pk, &g.chain_code, *i).ok()?;
                a.eq_ignore_ascii_case(wanted).then(|| {
                    json!({ "custodian": custodian.to_hex(), "chain": chain.as_str(), "gen": g.gen, "status": g.status.as_str(), "index": i, "owner": owner.to_hex(), "address": a })
                })
            });
        if let Some(h) = hit {
            return Ok(Json(h));
        }
    }
    Err(not_found("custody deposit address"))
}

#[derive(Deserialize)]
struct FromQuery {
    from: Option<u64>,
    limit: Option<usize>,
    /// Only this account's deposit indexes (64 hex).
    owner: Option<String>,
    /// A custody vault's generation (default: the active one).
    gen: Option<u64>,
}

/// Deposit indexes of a chain from `from`, with their owners.
async fn vault_addresses(
    AxumState(node): AxumState<Node>,
    Path(chain): Path<String>,
    Query(q): Query<FromQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let chain = parse_chain(&chain)?;
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    let from = q.from.unwrap_or(0);
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let owner = q.owner.as_deref().map(parse_address).transpose()?;
    let rows: Vec<Value> = s
        .vaults
        .deposit_owner
        .range((chain, from)..=(chain, u64::MAX))
        .filter(|(_, a)| owner.is_none_or(|o| **a == o))
        .take(limit)
        .map(|((_, i), a)| json!({ "index": i, "owner": a.to_hex(), "address": derive(&s.vaults, chain, network, *i) }))
        .collect();
    Ok(Json(json!({
        "chain": chain.as_str(),
        "next_deposit_index": s.vaults.next_deposit_index.get(&chain).copied().unwrap_or(1),
        "addresses": rows,
    })))
}

/// The deposit address string of `index` under the active vault, or null
/// when no vault is registered for the chain.
fn derive(
    v: &keel_vm::modules::vaults::VaultsState,
    chain: keel_actions::Chain,
    network: keel_chains::Network,
    index: u64,
) -> Option<String> {
    let vault = v.active_vault(chain)?;
    let cc = vault.chain_code?;
    keel_chains::deposit_address(chain, network, &vault.public_key, &cc, index).ok()
}

/// One assigned deposit index: owner and derived address.
async fn vault_address(
    AxumState(node): AxumState<Node>,
    Path((chain, index)): Path<(String, u64)>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let chain = parse_chain(&chain)?;
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    let owner = s
        .vaults
        .deposit_owner
        .get(&(chain, index))
        .ok_or_else(|| not_found("deposit index"))?;
    let address = derive(&s.vaults, chain, network, index).ok_or_else(|| {
        err(
            StatusCode::CONFLICT,
            "NO_VAULT",
            "no vault registered for this chain yet",
        )
    })?;
    Ok(Json(
        json!({ "chain": chain.as_str(), "index": index, "owner": owner.to_hex(), "address": address }),
    ))
}

#[derive(Deserialize)]
struct LookupQuery {
    address: String,
}

/// Reverse lookup: which assigned index encodes to `address`.
async fn vault_address_lookup(
    AxumState(node): AxumState<Node>,
    Path(chain): Path<String>,
    Query(q): Query<LookupQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let chain = parse_chain(&chain)?;
    let network = node.external_network();
    let state = node.state();
    let s = state.lock().expect("state lock");
    let wanted = q.address.trim();
    let hit = s
        .vaults
        .deposit_owner
        .range((chain, 0)..=(chain, u64::MAX))
        .find_map(|((_, i), owner)| {
            let a = derive(&s.vaults, chain, network, *i)?;
            (a.eq_ignore_ascii_case(wanted)).then(|| json!({ "chain": chain.as_str(), "index": i, "owner": owner.to_hex(), "address": a }))
        });
    hit.map(Json).ok_or_else(|| not_found("deposit address"))
}

#[derive(Deserialize)]
struct DepositsQuery {
    status: Option<String>,
    owner: Option<String>,
}

/// Pending, credited (held) and rejected deposits as the chain knows them.
async fn deposits(
    AxumState(node): AxumState<Node>,
    Query(q): Query<DepositsQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let network = node.external_network();
    let owner_filter = match &q.owner {
        Some(h) => Some(Address::from_hex(h).ok_or_else(|| {
            err(
                StatusCode::BAD_REQUEST,
                "INVALID",
                "owner must be 64 hex chars",
            )
        })?),
        None => None,
    };
    let state = node.state();
    let s = state.lock().expect("state lock");
    let v = &s.vaults;
    let mut rows = Vec::new();
    for (digest, p) in &v.pending {
        let a = &p.attestation;
        let owner = v.deposit_owner.get(&(a.chain, a.deposit_index)).copied();
        if owner_filter.is_some() && owner != owner_filter {
            continue;
        }
        let status = format!("{:?}", p.status);
        if q.status
            .as_deref()
            .is_some_and(|st| !status.eq_ignore_ascii_case(st))
        {
            continue;
        }
        rows.push(json!({
            "chain": a.chain.as_str(),
            "asset": a.asset.to_string(),
            "tx_hash": hex::encode(a.tx_hash),
            "external_tx": a.external_tx,
            "index": a.index,
            "deposit_index": a.deposit_index,
            "owner": owner.map(|o| o.to_hex()),
            "address": derive(v, a.chain, network, a.deposit_index),
            "amount": a.amount.to_string(),
            "external_height": a.external_height,
            "votes": p.quorum.count(),
            "status": status,
            "first_height": p.first_height,
            "last_height": p.last_height,
            "digest": hex::encode(digest),
        }));
    }
    for h in &v.held {
        if owner_filter.is_some_and(|o| o != h.owner) {
            continue;
        }
        if q.status
            .as_deref()
            .is_some_and(|st| !st.eq_ignore_ascii_case("held"))
        {
            continue;
        }
        rows.push(json!({
            "asset": h.asset.to_string(),
            "owner": h.owner.to_hex(),
            "amount": h.amount.to_string(),
            "status": "Held",
            "release_height": h.release_height,
            "external_id": h.external_id,
        }));
    }
    Ok(Json(json!({ "deposits": rows })))
}

#[derive(Deserialize)]
struct StatusQuery {
    status: Option<String>,
    /// Only outbounds of this account.
    owner: Option<String>,
    /// Only outbounds paid from this client's vault.
    custodian: Option<String>,
    /// Only outbounds with an id above this one (ids ascend).
    after: Option<u64>,
    /// At most this many (the list is unbounded without it).
    limit: Option<usize>,
}

/// One outbound with its custodian and generation, as the list shows it.
fn outbound_row(s: &keel_vm::State, o: &keel_vm::modules::vaults::Outbound) -> Value {
    let mut v = outbound_json(o);
    v["custodian"] = json!(s.custody.outbound_vault.get(&o.id).map(Address::to_hex));
    // The custody generation its batch should be paid from.
    v["gen"] = json!(o.batch_id.and_then(|b| s.pools.batch_gen.get(&b).copied()));
    v
}

/// A single outbound by id: the status of one withdrawal.
async fn outbound(
    AxumState(node): AxumState<Node>,
    Path(id): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    s.vaults
        .outbounds
        .get(&id)
        .map(|o| Json(outbound_row(&s, o)))
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "NOT_FOUND", "no such outbound"))
}

fn outbound_json(o: &keel_vm::modules::vaults::Outbound) -> Value {
    json!({
        "id": o.id,
        "owner": o.owner.to_hex(),
        "asset": o.asset.to_string(),
        "chain": o.chain.as_str(),
        "to": o.to,
        "amount": o.amount.to_string(),
        "fee_asset": o.fee_asset.to_string(),
        "fee_estimate": o.fee_estimate.to_string(),
        "status": format!("{:?}", o.status),
        "batch_id": o.batch_id,
        "created_height": o.created_height,
        "tx_hash": o.tx_hash.map(hex::encode),
        "external_tx": o.external_tx,
        "votes": o.quorum.count(),
    })
}

/// Outbound withdrawals, optionally filtered by status
/// (`Queued|Batched|Confirmed|Failed`), plus the batches they belong to.
/// Lightning pools per observer and the limits in force (2026-09-10).
async fn lightning(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let p = &s.params;
    let pools: Vec<Value> = keel_vm::modules::lightning::pools_view(&s)
        .iter()
        .map(|(a, pool)| {
            json!({
                "observer": a.to_hex(),
                "node_id": hex::encode(&pool.node_id),
                "balance": pool.balance.to_string(),
                "pending_out": pool.pending_out.to_string(),
                "available": pool.available().to_string(),
                "credited_today": pool.credited_today.1.to_string(),
                "registered_height": pool.registered_height,
            })
        })
        .collect();
    let assignments: Vec<Value> = s
        .lightning
        .assignments
        .iter()
        .map(|(id, a)| {
            let ob = s.vaults.outbounds.get(id);
            json!({
                "outbound_id": id,
                "observer": a.observer.to_hex(),
                "deadline_height": a.deadline_height,
                "fee_allowance": a.fee_allowance.to_string(),
                "invoice": ob.map(|o| o.to.clone()),
                "amount": ob.map(|o| o.amount.to_string()),
                "owner": ob.map(|o| o.owner.to_hex()),
            })
        })
        .collect();
    let sweeps: Vec<Value> = s.lightning.sweeps.iter().map(|(h, (o, amt))| json!({ "tx_hash": hex::encode(h), "observer": o.to_hex(), "amount": amt.to_string() })).collect();
    Json(json!({
        "enabled": p.lightning_enabled != 0,
        "params": {
            "pool_cap_sats": p.lightning_pool_cap_sats,
            "max_deposit_sats": p.lightning_max_deposit_sats,
            "max_withdraw_sats": p.lightning_max_withdraw_sats,
            "max_fee_bps": p.lightning_max_fee_bps,
            "min_fee_sats": p.lightning_min_fee_sats,
            "payout_timeout_blocks": p.lightning_payout_timeout_blocks,
            "daily_cap_sats": p.lightning_daily_cap_sats,
        },
        "pools": pools,
        "assignments": assignments,
        "sweeps": sweeps,
        "pool_total": s.ledger.balance(&keel_ledger::AccountKey::new(keel_types::Address::SYSTEM, keel_vm::modules::vaults::native_asset(keel_actions::Chain::Bitcoin), "lightning_pool").expect("catalog")).to_string(),
    }))
}

async fn outbounds(AxumState(node): AxumState<Node>, Query(q): Query<StatusQuery>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let hex = |a: &Option<String>| a.as_deref().map(|x| x.trim().to_ascii_lowercase());
    let (owner, custodian) = (hex(&q.owner), hex(&q.custodian));
    let list: Vec<Value> = s
        .vaults
        .outbounds
        .range(q.after.map_or(0, |a| a.saturating_add(1))..)
        .map(|(_, o)| o)
        .filter(|o| {
            q.status
                .as_deref()
                .is_none_or(|st| format!("{:?}", o.status).eq_ignore_ascii_case(st))
                && owner.as_deref().is_none_or(|a| o.owner.to_hex() == a)
                && custodian.as_deref().is_none_or(|c| {
                    s.custody
                        .outbound_vault
                        .get(&o.id)
                        .is_some_and(|x| x.to_hex() == c)
                })
        })
        .take(q.limit.unwrap_or(usize::MAX))
        .map(|o| outbound_row(&s, o))
        .collect();
    let batches: Vec<Value> = s
        .vaults
        .batches
        .values()
        .map(|b| json!({ "id": b.id, "chain": b.chain.as_str(), "outbound_ids": b.outbound_ids, "created_height": b.created_height, "custodian": s.custody.batch_vault.get(&b.id).map(Address::to_hex), "gen": s.pools.batch_gen.get(&b.id).copied() }))
        .collect();
    Json(json!({ "outbounds": list, "batches": batches }))
}

async fn proposals(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let gov = to_json(&s.gov);
    Json(
        json!({ "proposals": collection(&gov, "proposals"), "house_operator": s.gov_house_operator.map(|a| a.to_hex()) }),
    )
}

/// Governance-elected role sets: who attests, observes, arbitrates, and
/// who may `SetParam` directly. Clients onboarding (see
/// infra/testnet/onboard-client.sh) read the current members here before
/// proposing a replacement set.
async fn roles(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let hex = |set: &std::collections::BTreeSet<Address>| {
        set.iter().map(|a| a.to_hex()).collect::<Vec<_>>()
    };
    Json(json!({
        "attesters": hex(&s.attest.attesters),
        "observers": hex(&s.staking.observers),
        "observer_threshold": s.staking.observer_threshold,
        "arbitrators": hex(&s.staking.arbitrators),
        // Eligible to be named in an offer: bonded at least the minimum.
        "arbitrators_bonded": s
            .staking
            .arbitrator_bonds
            .keys()
            .filter(|a| keel_vm::modules::arbitration::eligible(&s, a))
            .map(|a| a.to_hex())
            .collect::<Vec<_>>(),
        "arbitrators_banned": hex(&s.arbitration.banned),
        "house_operator": s.gov_house_operator.map(|a| a.to_hex()),
    }))
}

async fn proposal(
    AxumState(node): AxumState<Node>,
    Path(id): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let gov = to_json(&s.gov);
    item_by_id(&gov, "proposals", id)
        .map(Json)
        .ok_or_else(|| not_found("proposal"))
}

/// What an observer hands to the chain as `ReportConsensusFault`: each
/// entry is the hex of one proof.
async fn consensus_faults(AxumState(node): AxumState<Node>) -> Json<Value> {
    let faults: Vec<String> = node.consensus_faults().iter().map(hex::encode).collect();
    Json(json!({ "faults": faults }))
}

async fn validators(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let set: Vec<Value> = keel_vm::modules::staking::validator_set(&s)
        .into_iter()
        .map(
            |(key, power)| json!({ "consensus_key": hex::encode(key), "power": power.to_string() }),
        )
        .collect();
    Json(json!({ "consensus": node.validators(), "staked": set, "staking": to_json(&s.staking) }))
}

async fn receipt(
    AxumState(node): AxumState<Node>,
    Path(tx_id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let bytes = hex::decode(&tx_id)
        .ok()
        .and_then(|v| <[u8; 32]>::try_from(v).ok())
        .ok_or_else(|| {
            err(
                StatusCode::BAD_REQUEST,
                "BAD_TX_ID",
                "tx id must be 64 hex chars",
            )
        })?;
    node.receipt(&bytes).map(|r| Json(receipt_json(&r))).ok_or_else(|| {
        err(
            StatusCode::NOT_FOUND,
            "RECEIPT_NOT_FOUND",
            format!(
                "no receipt for {tx_id} among this node's recent blocks; the indexer keeps the full history at /v1/txs/{tx_id}"
            ),
        )
    })
}

fn receipt_json(r: &Receipt) -> Value {
    json!({
        "index": r.index,
        "height": r.height,
        "timestamp": r.timestamp,
        "tx_id": hex::encode(r.tx_id),
        "signer": r.signer.to_hex(),
        "ok": r.ok,
        "error": r.error.as_ref().map(|e| json!({ "code": e.code(), "message": e.to_string() })),
        "events": to_json(&r.events),
    })
}

#[derive(Deserialize)]
struct BlocksQuery {
    before: Option<u64>,
    limit: Option<usize>,
}

/// Newest-first block list from durable history.
/// Every client (attester), named ones first: its profile, how many
/// accounts it vouches for and how many open offers are listed under it.
async fn clients(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let c = &s.clients;
    let now = s.timestamp / 1000;
    let mut list: Vec<(bool, String, Value)> = s
        .attest
        .attesters
        .iter()
        .map(|address| {
            let profile = c.profiles.get(address);
            let open_offers = s
                .p2p
                .offers
                .values()
                .filter(|o| !o.closed && o.client.as_ref() == Some(address))
                .count();
            let row = json!({
                "address": address.to_hex(),
                "profile": profile.map(to_json),
                "attested_accounts": c.attested_by.values().filter(|a| *a == address).count(),
                "open_offers": open_offers,
                "plan_active": keel_vm::modules::clients::active_plan(&s, address, now).is_some(),
                "fee": c.fees.get(address).map(to_json),
            });
            let name = profile.map(|p| p.name.to_ascii_lowercase());
            (
                name.is_none(),
                name.unwrap_or_else(|| address.to_hex()),
                row,
            )
        })
        .collect();
    list.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    Json(json!({ "clients": list.into_iter().map(|(_, _, row)| row).collect::<Vec<_>>() }))
}

/// A client (attester): its retail schedule, what it earned and paid, and
/// how many accounts it vouches for.
async fn client(
    AxumState(node): AxumState<Node>,
    Path(addr): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let address = parse_address(&addr)?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let c = &s.clients;
    let sum = |m: &std::collections::BTreeMap<(Address, keel_types::Asset), u128>| -> Vec<Value> {
        m.iter()
            .filter(|((who, _), _)| *who == address)
            .map(|((_, asset), amount)| json!({ "asset": asset.to_string(), "amount": amount.to_string() }))
            .collect()
    };
    let now = s.timestamp / 1000;
    let locked = s
        .account_ref(&address)
        .map(|m| m.budget.locked)
        .unwrap_or(0);
    let plan = c.plans.get(&address);
    let active = keel_vm::modules::clients::active_plan(&s, &address, now).is_some();
    let day = now / 86_400;
    Ok(Json(json!({
        "address": address.to_hex(),
        "attester": s.attest.attesters.contains(&address),
        "profile": c.profiles.get(&address).map(to_json),
        "fee": c.fees.get(&address).map(to_json),
        "caps": {
            "p2p_bps": c.params.fee_cap_p2p_bps,
            "taker_bps": c.params.fee_cap_taker_bps,
            "withdraw_bps": c.params.fee_cap_withdraw_bps,
        },
        "earned": sum(&c.earned),
        "usage_paid": sum(&c.usage_paid),
        "usage_owed": c.usage_owed.get(&address).copied().unwrap_or(0).to_string(),
        "attested_accounts": c.attested_by.values().filter(|a| **a == address).count(),
        "protocol_fee_waived": c.params.protocol_fee_waived == 1,
        "usage_prices": {
            "address_usd_micro": c.params.usage_address_usd_micro.to_string(),
            "outbound_usd_micro": c.params.usage_outbound_usd_micro.to_string(),
            "swap_usd_micro": c.params.usage_swap_usd_micro.to_string(),
            "fill_usd_micro": c.params.usage_fill_usd_micro.to_string(),
            "release_usd_micro": c.params.usage_release_usd_micro.to_string(),
            "ruling_usd_micro": c.params.usage_ruling_usd_micro.to_string(),
        },
        "billing_asset": s.tokens.stable.to_string(),
        "locked_keel": locked.to_string(),
        "tier": keel_vm::modules::clients::tier_for_lock(&c.params, locked),
        "plan": plan.map(|p| json!({
            "tier": p.tier,
            "started_at": p.started_secs,
            "ends_at": p.ends_secs,
            // Running, and the lock it was bought with is in place.
            "active": active,
            "suspended": now < p.ends_secs && !active,
            "fee_usd_micro": p.fee_usd_micro.to_string(),
            "allowance_usd_micro": p.allowance_usd_micro.to_string(),
            "allowance_left_usd_micro": p.allowance_left_usd_micro.to_string(),
            "lock_keel": p.lock_keel.to_string(),
            "renew_tier": p.renew_tier,
            "user_actions_per_day": p.user_actions_per_day,
            "user_actions_used_today": if p.user_actions_day == day { p.user_actions_used } else { 0 },
        })),
        "user_actions_per_user_per_day": c.params.user_actions_per_user_per_day,
        "plan_period_secs": c.params.plan_period_secs,
        "tiers": c.params.tiers.iter().enumerate().map(|(i, t)| json!({
            "tier": i + 1,
            "lock_keel": t.lock_keel.to_string(),
            "fee_usd_micro": t.fee_usd_micro.to_string(),
            "allowance_usd_micro": t.allowance_usd_micro.to_string(),
            "user_actions_per_day": t.user_actions_per_day,
        })).collect::<Vec<_>>(),
    })))
}

/// The pooled house-maker inventory: balances, shares, the mark and the
/// governance knobs (docs/how-it-works.md §11).
async fn liquidity(AxumState(node): AxumState<Node>) -> Json<Value> {
    use keel_vm::modules::liquidity as liq;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let holdings: Vec<Value> = liq::holdings(&s)
        .into_iter()
        .map(|(asset, balance)| {
            json!({
                "asset": asset.to_string(),
                "balance": balance.to_string(),
                "usd_value": liq::price_usd(&s, &asset, balance).map(|v| v.to_string()),
            })
        })
        .collect();
    let pool = s.liquidity.pools.get(liq::SWAP_POOL);
    let total_shares = pool.map(|p| p.total_shares).unwrap_or(0);
    let value_usd = liq::pool_value_usd(&s);
    let value_per_share = value_usd
        .filter(|_| total_shares > 0)
        .map(|v| keel_types::mul_div_floor(v, liq::VPS_SCALE, total_shares).unwrap_or(0));
    let mut pending = std::collections::BTreeMap::<String, u128>::new();
    if let Some(p) = pool {
        for legs in p.unlocking.values() {
            for u in legs {
                *pending.entry(u.asset.to_string()).or_insert(0) += u.amount;
            }
        }
    }
    Json(json!({
        "height": s.height,
        "pool": {
            "balances": holdings,
            "total_shares": total_shares.to_string(),
            "value_usd": value_usd.map(|v| v.to_string()),
            "value_per_share": value_per_share.map(|v| v.to_string()),
            "vps_scale": liq::VPS_SCALE.to_string(),
            "hwm": pool.map(|p| p.hwm.to_string()),
            "holders": pool.map(|p| p.shares.len()).unwrap_or(0),
            "protocol_shares": pool.and_then(|p| p.shares.get(&Address::SYSTEM)).copied().unwrap_or(0).to_string(),
        },
        "params": to_json(&s.liquidity.params),
        "last_epoch": pool.and_then(|p| p.last_epoch.as_ref()).map(to_json),
        "pending_unlocks": pending.iter().map(|(a, v)| json!({ "asset": a, "amount": v.to_string() })).collect::<Vec<_>>(),
    }))
}

/// One depositor's position in the pool.
async fn liquidity_position(
    AxumState(node): AxumState<Node>,
    Path(addr): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    use keel_vm::modules::liquidity as liq;
    let address = parse_address(&addr)?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let (shares, legs) = liq::position(&s, &address);
    let total = s
        .liquidity
        .pools
        .get(liq::SWAP_POOL)
        .map(|p| p.total_shares)
        .unwrap_or(0);
    let share_bps = if total > 0 {
        keel_types::mul_div_floor(shares, 10_000, total).unwrap_or(0)
    } else {
        0
    };
    let value_usd = legs.iter().try_fold(0u128, |acc, (a, amt)| {
        liq::price_usd(&s, a, *amt).map(|v| acc + v)
    });
    Ok(Json(json!({
        "address": address.to_hex(),
        "shares": shares.to_string(),
        "share_bps": share_bps,
        "value_usd": value_usd.map(|v| v.to_string()),
        "legs": legs.iter().map(|(a, amt)| json!({ "asset": a.to_string(), "amount": amt.to_string() })).collect::<Vec<_>>(),
        "pending": liq::pending_unlocks(&s, &address).iter().map(|(h, a, amt)| json!({ "release_height": h, "asset": a.to_string(), "amount": amt.to_string() })).collect::<Vec<_>>(),
    })))
}

/// The treasury: system balances per asset, the buyback record and the
/// governance knobs that price Keel's services.
async fn treasury(AxumState(node): AxumState<Node>) -> Json<Value> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let mut balances = serde_json::Map::new();
    for kind in ["treasury", "validator_rewards", "burn"] {
        let per_asset: Vec<Value> = s
            .tokens
            .assets
            .keys()
            .filter_map(|asset| {
                let b = s
                    .ledger
                    .balance(&keel_vm::modules::tokens::system_key(asset, kind));
                (b != 0).then(|| json!({ "asset": asset.to_string(), "balance": b.to_string() }))
            })
            .collect();
        balances.insert(kind.to_string(), Value::Array(per_asset));
    }
    let buybacks: Vec<Value> = s
        .clients
        .last_buyback
        .iter()
        .map(|(asset, (h, spent, bought))| json!({ "asset": asset.to_string(), "height": h, "spent": spent.to_string(), "keel_bought": bought.to_string() }))
        .collect();
    Json(json!({
        "height": s.height,
        "balances": balances,
        "last_buyback": buybacks,
        "params": to_json(&s.clients.params),
        "fee_split_bps": { "treasury": s.params.fee_split_treasury_bps, "validators": s.params.fee_split_validators_bps, "burn": s.params.fee_split_burn_bps },
    }))
}

#[derive(Deserialize)]
struct ReadyQuery {
    /// Oldest acceptable Bitcoin checkpoint tip, in seconds (default 36 h).
    max_checkpoint_age: Option<u64>,
}

/// Whether a client may turn a network on: the vault of `chain`, its
/// checkpoint, the last credited deposit, pending outbounds and halts, with
/// the reasons when `ready` is false. This is what a client's per-network
/// switch polls.
async fn ready(
    AxumState(node): AxumState<Node>,
    Path(chain): Path<String>,
    Query(q): Query<ReadyQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let chain = parse_chain(&chain)?;
    let max_age = q.max_checkpoint_age.unwrap_or(36 * 3600);
    let state = node.state();
    let s = state.lock().expect("state lock");
    let v = &s.vaults;
    let mut reasons: Vec<String> = Vec::new();
    let vault = v.active_vault(chain);
    if vault.is_none() {
        reasons.push("no vault registered".into());
    }
    let now_secs = s.timestamp / 1000;
    let checkpoint = match chain {
        keel_actions::Chain::Bitcoin => match &v.btc_chain {
            Some(c) => {
                let age = now_secs.saturating_sub(c.tip_time as u64);
                if age > max_age {
                    reasons.push(format!("bitcoin checkpoint tip is {age} s old"));
                }
                Some(json!({
                    "checkpoint_height": c.checkpoint_height,
                    "tip_height": c.tip_height,
                    "tip_hash": keel_lc_btc::block_hash_hex(&c.tip_hash),
                    "tip_time": c.tip_time,
                    "age_secs": age,
                }))
            }
            None => {
                reasons.push("no bitcoin checkpoint".into());
                None
            }
        },
        keel_actions::Chain::Ethereum => match &v.eth_sync {
            Some(_) => Some(json!({ "sync_committee": true })),
            None => {
                reasons.push("no ethereum checkpoint".into());
                None
            }
        },
        _ => None,
    };
    let halted: Vec<String> = v
        .halted
        .iter()
        .filter(|a| a.chain() == Some(chain.as_str()))
        .map(|a| a.to_string())
        .collect();
    if !halted.is_empty() {
        reasons.push(format!("halted: {}", halted.join(", ")));
    }
    let pending = v
        .outbounds
        .values()
        .filter(|o| {
            o.chain == chain
                && matches!(
                    o.status,
                    keel_vm::modules::vaults::OutboundStatus::Queued
                        | keel_vm::modules::vaults::OutboundStatus::Batched
                )
        })
        .count();
    let last_credit = node
        .last_credit(chain.as_str())
        .map(|(h, t)| json!({ "height": h, "timestamp": t }));
    Ok(Json(json!({
        "chain": chain.as_str(),
        "ready": reasons.is_empty(),
        "reasons": reasons,
        "height": s.height,
        "vault": vault.map(vault_json),
        "checkpoint": checkpoint,
        "last_deposit_credited": last_credit,
        "outbound_pending": pending,
        "halted": halted,
        "fee_rate": v.fee_rate(chain),
    })))
}

/// Newest snapshot metadata for a node that wants to join from state.
async fn sync_meta(
    AxumState(node): AxumState<Node>,
) -> Result<Json<SyncMeta>, (StatusCode, Json<ErrorBody>)> {
    node.sync_meta()
        .map(Json)
        .ok_or_else(|| not_found("snapshot"))
}

/// The newest snapshot itself, as bytes.
async fn sync_snapshot(
    AxumState(node): AxumState<Node>,
) -> Result<axum::response::Response, (StatusCode, Json<ErrorBody>)> {
    use axum::response::IntoResponse;
    let bytes = node.sync_snapshot().ok_or_else(|| not_found("snapshot"))?;
    Ok((
        [(axum::http::header::CONTENT_TYPE, "application/octet-stream")],
        bytes,
    )
        .into_response())
}

async fn blocks(AxumState(node): AxumState<Node>, Query(q): Query<BlocksQuery>) -> Json<Value> {
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let list = node.block_metas(q.before, limit);
    let next = list.last().map(|b| b.height);
    Json(json!({ "blocks": list, "next_before": next }))
}

async fn block(
    AxumState(node): AxumState<Node>,
    Path(height): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let meta = node.block_meta(height).ok_or_else(|| not_found("block"))?;
    Ok(Json(serde_json::to_value(meta).unwrap_or(Value::Null)))
}

/// The block's signed actions, decoded, with their tx ids.
async fn block_actions(
    AxumState(node): AxumState<Node>,
    Path(height): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let actions = node
        .block_actions(height)
        .ok_or_else(|| not_found("block"))?;
    let list: Vec<Value> = actions
        .iter()
        .enumerate()
        .map(|(i, sa)| {
            json!({
                "index": i,
                "tx_id": hex::encode(sa.id()),
                "signer": sa.envelope.signer.to_hex(),
                "nonce": sa.envelope.nonce,
                "action": to_json(&sa.envelope.action),
            })
        })
        .collect();
    Ok(Json(json!({ "height": height, "actions": list })))
}

async fn block_receipts(
    AxumState(node): AxumState<Node>,
    Path(height): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let list = node
        .receipts_at(height)
        .or_else(|| node.receipts_archived(height))
        .ok_or_else(|| not_found("block"))?;
    let events = node.events_at(height).unwrap_or_default();
    Ok(Json(
        json!({ "height": height, "receipts": list.iter().map(receipt_json).collect::<Vec<_>>(), "events": to_json(&events) }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keel_actions::{Action, Transfer, CHAIN_ID_DEVNET};
    use keel_crypto::Keypair;
    use keel_types::Asset;
    use keel_vm::Genesis;

    struct Fake {
        state: Arc<Mutex<State>>,
        tx: broadcast::Sender<BlockUpdate>,
        submitted: Mutex<Vec<SignedAction>>,
    }

    impl NodeApi for Fake {
        fn state(&self) -> Arc<Mutex<State>> {
            self.state.clone()
        }
        fn submit(&self, action: SignedAction) -> Result<[u8; 32], VmError> {
            keel_vm::check_admission(&self.state.lock().unwrap(), &action)?;
            let id = action.id();
            self.submitted.lock().unwrap().push(action);
            Ok(id)
        }
        fn mempool_len(&self) -> usize {
            self.submitted.lock().unwrap().len()
        }
        fn receipt(&self, _: &[u8; 32]) -> Option<Receipt> {
            None
        }
        fn receipts_at(&self, _: u64) -> Option<Vec<Receipt>> {
            None
        }
        fn subscribe(&self) -> broadcast::Receiver<BlockUpdate> {
            self.tx.subscribe()
        }
        fn validators(&self) -> Vec<String> {
            vec!["v0".into()]
        }
    }

    async fn get_json(app: &Router, path: &str) -> (StatusCode, Value) {
        use axum::body::Body;
        use tower::ServiceExt as _;
        let resp = app
            .clone()
            .oneshot(axum::http::Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn status_account_and_submit() {
        let alice = Keypair::from_seed(1);
        let g = Genesis::devnet(CHAIN_ID_DEVNET, &[alice.address()], vec![]);
        let state = Arc::new(Mutex::new(g.build()));
        let (tx, _rx) = broadcast::channel(8);
        let node: Node = Arc::new(Fake {
            state,
            tx,
            submitted: Mutex::new(vec![]),
        });
        let app = router(node.clone());

        let (st, v) = get_json(&app, "/v1/status").await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["chain_id"], CHAIN_ID_DEVNET);

        let (st, v) = get_json(&app, &format!("/v1/accounts/{}", alice.address().to_hex())).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["nonce"], 0);
        assert!(v["balances"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["asset"] == "KEEL"));

        let (st, v) = get_json(&app, "/v1/markets/BTC-USDT/book?depth=5").await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v["symbol"], "BTC-USDT");
        let (st, _) = get_json(&app, "/v1/markets/NOPE/book").await;
        assert_eq!(st, StatusCode::NOT_FOUND);

        // Submit a transfer.
        use axum::body::Body;
        use tower::ServiceExt as _;
        let sa = SignedAction::sign(
            &alice,
            0,
            CHAIN_ID_DEVNET,
            Action::Transfer(Transfer {
                to: Address::tagged(2),
                asset: Asset::new("KEEL"),
                amount: 1,
                memo: None,
            }),
        );
        let resp = app
            .clone()
            .oneshot(
                axum::http::Request::post("/v1/actions")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_vec(&sa).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::ACCEPTED);
        assert_eq!(node.mempool_len(), 1);
        // Wrong nonce is refused with a code.
        let bad = SignedAction::sign(&alice, 5, CHAIN_ID_DEVNET, Action::BuyBudget { actions: 1 });
        let resp = app
            .oneshot(
                axum::http::Request::post("/v1/actions")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_vec(&bad).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}

// ---------------------------------------------------------------- recovery

#[derive(Deserialize, Default)]
struct RecoveryQuery {
    status: Option<String>,
    owner: Option<String>,
}

fn recovery_json(r: &keel_vm::modules::recovery::Recovery) -> Value {
    json!({
        "id": r.id,
        "chain": r.chain.as_str(),
        "evm_chain_id": r.evm_chain_id,
        "token": r.token,
        "to": r.to,
        "owner": r.owner.to_hex(),
        "custodian": r.custodian.map(|c| c.to_hex()),
        "deposit_index": r.deposit_index,
        "created_height": r.created_height,
        "status": r.status.as_str(),
        "votes": r.quorum.count(),
        "tx_hash": r.tx_hash.map(hex::encode),
        "external_tx": r.external_tx,
        "amount": r.amount.to_string(),
        "closed_height": r.closed_height,
    })
}

/// Recovery rows (`?status=Open|Done|Failed|Expired`, `?owner=`), newest
/// first. The observers serve the open ones; the wallet shows an
/// account's.
async fn recoveries(
    AxumState(node): AxumState<Node>,
    Query(q): Query<RecoveryQuery>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let owner = q.owner.as_deref().map(parse_address).transpose()?;
    let state = node.state();
    let s = state.lock().expect("state lock");
    let rows: Vec<Value> = s
        .recovery
        .rows
        .values()
        .rev()
        .filter(|r| {
            q.status
                .as_deref()
                .is_none_or(|st| r.status.as_str().eq_ignore_ascii_case(st))
                && owner.is_none_or(|o| r.owner == o)
        })
        .map(recovery_json)
        .collect();
    Ok(Json(json!({
        "height": s.height,
        "params": to_json(&s.recovery.params),
        "recoveries": rows,
    })))
}

async fn recovery_one(
    AxumState(node): AxumState<Node>,
    Path(id): Path<u64>,
) -> Result<Json<Value>, (StatusCode, Json<ErrorBody>)> {
    let state = node.state();
    let s = state.lock().expect("state lock");
    let r = s
        .recovery
        .rows
        .get(&id)
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "NOT_FOUND", format!("recovery {id}")))?;
    Ok(Json(recovery_json(r)))
}
