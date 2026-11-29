//! The daily deposit cap per network (`deposit_daily_cap_usd_micro`).
//!
//! A deposit is real coins that already arrived, so the cap never refuses
//! one. Each network may credit up to the cap in USD per UTC day; a
//! deposit that would go past it is credited into the owner's
//! `screening_hold` account and waits in a queue. The queue is released in
//! arrival order as room appears, which is at the latest when the day
//! turns. A single deposit larger than the whole cap is released alone, on
//! a day nothing else was credited before it, so it is slowed and never
//! stuck.
//!
//! It is a brake on a fault in the bridge: whatever went wrong, at most
//! one day's cap per network becomes spendable before someone can pause
//! the module. A cap of 0 is no cap.

use crate::{context::BlockContext, receipt::Event, state::State};
use borsh::{BorshDeserialize, BorshSerialize};
use keel_actions::Chain;
use keel_ledger::{AccountKey, Record, TxType};
use keel_types::{Address, Amount, Asset};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::tokens;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct Queued {
    pub chain: Chain,
    pub owner: Address,
    pub asset: Asset,
    pub amount: Amount,
    pub usd: Amount,
    pub external_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct DepositCapState {
    /// Network -> (UTC day, USD micro credited that day).
    pub used: BTreeMap<Chain, (u64, Amount)>,
    /// Deposits waiting for room, oldest first.
    pub queue: Vec<Queued>,
}

fn day(state: &State) -> u64 {
    state.timestamp / 1000 / 86_400
}

/// Counts `usd` against today's room on `chain` when it fits.
fn take(state: &mut State, chain: Chain, usd: Amount) -> bool {
    let cap = state.params.deposit_daily_cap_usd_micro as Amount;
    if cap == 0 {
        return true;
    }
    let today = day(state);
    let entry = state.deposit_caps.used.entry(chain).or_insert((today, 0));
    if entry.0 != today {
        *entry = (today, 0);
    }
    if entry.1.saturating_add(usd) <= cap || entry.1 == 0 {
        entry.1 = entry.1.saturating_add(usd);
        true
    } else {
        false
    }
}

/// Whether a deposit of `usd` on `chain` may be credited now. It may not
/// when today's room is used up, or when earlier deposits on that network
/// are still waiting: they go first.
pub fn admit(state: &mut State, chain: Chain, usd: Amount) -> bool {
    if state.params.deposit_daily_cap_usd_micro > 0
        && state.deposit_caps.queue.iter().any(|q| q.chain == chain)
    {
        return false;
    }
    take(state, chain, usd)
}

/// A deposit already credited into `screening_hold` joins the queue.
pub fn enqueue(state: &mut State, q: Queued) {
    state.deposit_caps.queue.push(q);
}

/// Releases queued deposits, oldest first per network, while there is room.
pub fn end_block(state: &mut State, ctx: &BlockContext) -> Vec<Event> {
    if state.deposit_caps.queue.is_empty() {
        return Vec::new();
    }
    let mut events = Vec::new();
    let mut blocked: BTreeSet<Chain> = BTreeSet::new();
    let queue = std::mem::take(&mut state.deposit_caps.queue);
    let mut waiting = Vec::new();
    for q in queue {
        if blocked.contains(&q.chain) || !take(state, q.chain, q.usd) {
            blocked.insert(q.chain);
            waiting.push(q);
            continue;
        }
        // A large deposit still serves its screening delay from here.
        let large = state.params.large_deposit_usd_micro > 0
            && q.usd >= state.params.large_deposit_usd_micro as Amount;
        if large {
            let release_height = ctx.height + state.params.large_deposit_delay_blocks;
            state.vaults.held.push(super::vaults::HeldDeposit {
                owner: q.owner,
                asset: q.asset.clone(),
                amount: q.amount,
                release_height,
                external_id: q.external_id.clone(),
            });
            events.push(Event::DepositHeld {
                owner: q.owner,
                asset: q.asset,
                amount: q.amount,
                release_height,
            });
            continue;
        }
        let hold =
            AccountKey::new(q.owner, q.asset.clone(), "screening_hold").expect("catalog type");
        let release = format!("{}:release", q.external_id);
        let posted = state.ledger.post(
            &release,
            TxType::ScreeningRelease,
            Some(&q.external_id),
            None,
            vec![
                Record::debit(hold, q.amount),
                Record::credit(tokens::deposit_key(q.owner, &q.asset), q.amount),
            ],
        );
        if posted.is_err() {
            waiting.push(q);
            continue;
        }
        events.push(Event::DepositReleased {
            owner: q.owner,
            asset: q.asset.clone(),
            amount: q.amount,
        });
        events.extend(
            super::stable::auto_convert(state, q.owner, &q.asset, q.amount, &release)
                .unwrap_or_default(),
        );
    }
    state.deposit_caps.queue = waiting;
    events
}
