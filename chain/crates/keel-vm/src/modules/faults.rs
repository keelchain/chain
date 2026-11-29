//! Faults the chain can prove by itself, and what they cost.
//!
//! **A validator that signs two conflicting consensus votes in one view.**
//! An observer hands in the two signed votes (`ReportConsensusFault`).
//! The chain checks them against the validator set it recorded for that
//! epoch, burns `slash_double_sign_bps` of the validator's bonds, and jails
//! it for [`JAIL_BLOCKS`]. Each fault is punished once.
//!
//! **An observer that attests one deposit two ways**, or attests it
//! differently from the quorum that credited it. A deposit is one output
//! of one transaction on its own network: its recipient, asset and amount
//! are facts, so two answers cannot both be honest. The observer loses
//! `slash_false_observation_bps` of its bonds and its seat. A seat comes
//! back only by a `SetObservers` vote.
//!
//! An observer's key signs every few seconds, so it lives on a server. The
//! bond that makes its word worth something should not. A bonded account
//! **backs** an observer (`BackObserver`, or the genesis): whatever the
//! observer is slashed for, its backer is slashed for too, and the backer
//! cannot walk away while the observer holds its seat.
//!
//! What the chain cannot see (a quorum that credited something that never
//! happened) is for a `Slash` proposal.
//!
//! The validator set of each consensus epoch is recorded here at the block
//! that decides it, with each key's account. Consensus reads the same
//! record, so a node that restarts in the middle of an epoch runs it with
//! the set the others have, whatever bonded since.

use crate::{
    context::BlockContext,
    receipt::{Event, VmError},
    state::State,
};
use borsh::{BorshDeserialize, BorshSerialize};
use keel_actions::Chain;
use keel_types::{Address, Amount, Asset};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::{staking, tokens};

/// How long a jailed validator stays out unless a vote changed it
/// (`faults.jail_blocks`): a week of five-second blocks.
pub const JAIL_BLOCKS: u64 = 120_960;
/// The shortest and longest jail a vote may set: a day, a year.
pub const MIN_JAIL_BLOCKS: u64 = 17_280;
pub const MAX_JAIL_BLOCKS: u64 = 6_307_200;

pub const PARAM_KEYS: &[&str] = &["faults.jail_blocks"];

/// The jail term in force.
pub fn jail_blocks(state: &State) -> u64 {
    match state.faults.jail_blocks {
        0 => JAIL_BLOCKS,
        n => n,
    }
}

pub fn get_param(state: &State, key: &str) -> Option<u128> {
    (key == "faults.jail_blocks").then(|| jail_blocks(state) as u128)
}

/// `ParamChange` for the `faults.*` keys. A new term applies to faults
/// punished from then on; terms already running keep their end.
pub fn set_param(state: &mut State, key: &str, value: u128) -> Result<Vec<Event>, VmError> {
    if key != "faults.jail_blocks" {
        return Err(VmError::Invalid(format!("cannot set {key}")));
    }
    state.faults.jail_blocks = u64::try_from(value)
        .ok()
        .filter(|b| (MIN_JAIL_BLOCKS..=MAX_JAIL_BLOCKS).contains(b))
        .ok_or_else(|| {
            VmError::Invalid(format!(
                "{key} must be within {MIN_JAIL_BLOCKS}..={MAX_JAIL_BLOCKS}"
            ))
        })?;
    Ok(vec![Event::ParamChanged {
        key: key.to_string(),
        value,
    }])
}
/// Consensus epochs whose validator set stays on record, the current one
/// included. Evidence older than that is refused.
pub const SETS_KEPT: u64 = 4;
/// Blocks the claims about a deposit that was never credited are kept.
pub const CLAIM_BLOCKS: u64 = 100_000;

/// What an observer said one deposit was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct Claim {
    pub deposit_index: u64,
    pub amount: Amount,
    pub asset: Asset,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub struct Claims {
    pub first_height: u64,
    pub by: BTreeMap<Address, Claim>,
}

/// One deposit as its own network knows it: chain, transaction, output.
pub type DepositKey = (Chain, [u8; 32], u32);

#[derive(Clone, Debug, Default, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct FaultsState {
    /// Consensus epoch -> its validators as (consensus key, account).
    pub sets: BTreeMap<u64, Vec<([u8; 32], Address)>>,
    /// Consensus faults already punished: (epoch, view, consensus key).
    pub punished: BTreeSet<(u64, u64, [u8; 32])>,
    /// Validator account -> the height its jail term ends at.
    pub jailed_until: BTreeMap<Address, u64>,
    /// What each observer said about deposits not yet credited.
    pub claims: BTreeMap<DepositKey, Claims>,
    /// Observer -> the bonded account that answers for it.
    pub backers: BTreeMap<Address, Address>,
    /// Jail term in blocks set by a vote; 0 = [`JAIL_BLOCKS`].
    pub jail_blocks: u64,
}

fn current_set(state: &State) -> Vec<([u8; 32], Address)> {
    staking::validator_set_addresses(state)
        .into_iter()
        .map(|(a, _)| (state.staking.validators[&a].consensus_key, a))
        .collect()
}

/// The validators of consensus epoch 0, and who answers for each observer.
pub fn genesis(state: &mut State, backers: &[(Address, Address)]) {
    state.faults.backers = backers.iter().copied().collect();
    let set = current_set(state);
    if !set.is_empty() {
        state.faults.sets.insert(0, set);
    }
}

/// The consensus keys recorded for `epoch`, in power order.
pub fn recorded_set(state: &State, epoch: u64) -> Option<Vec<[u8; 32]>> {
    state
        .faults
        .sets
        .get(&epoch)
        .map(|set| set.iter().map(|(k, _)| *k).collect())
}

/// Runs last in every block. The last block of a consensus epoch decides
/// the validators of the next one: record them, and drop what has aged
/// out.
pub fn end_block(state: &mut State, ctx: &BlockContext) {
    let len = state.params.epoch_length_blocks.max(1);
    if (ctx.height + 1).is_multiple_of(len) {
        let next = (ctx.height + 1) / len;
        let set = current_set(state);
        if !set.is_empty() {
            state.faults.sets.insert(next, set);
        }
        let oldest = (next + 1).saturating_sub(SETS_KEPT);
        state.faults.sets.retain(|e, _| *e >= oldest);
        state.faults.punished.retain(|(e, _, _)| *e >= oldest);
    }
    let h = ctx.height;
    state.faults.jailed_until.retain(|who, until| {
        *until > h || state.staking.validators.get(who).is_some_and(|v| v.jailed)
    });
    if h.is_multiple_of(1_000) {
        state
            .faults
            .claims
            .retain(|_, c| c.first_height + CLAIM_BLOCKS > h);
    }
}

/// Burn `bps` of `who`'s bonds and say so.
pub fn punish(state: &mut State, who: &Address, bps: u32, reason: &str) -> Vec<Event> {
    let was_validator = state.staking.validators.contains_key(who);
    let amount = staking::slash(state, who, bps, reason);
    if was_validator {
        let until = state.height.saturating_add(jail_blocks(state));
        let entry = state.faults.jailed_until.entry(*who).or_insert(0);
        *entry = (*entry).max(until);
    }
    vec![Event::Slashed {
        owner: *who,
        amount,
        reason: reason.into(),
    }]
}

/// `ReportConsensusFault`.
pub fn report(state: &mut State, evidence: &[u8]) -> Result<Vec<Event>, VmError> {
    let invalid = |m: &str| VmError::Invalid(m.into());
    let epoch = keel_consensus::fault::epoch_of(evidence)
        .ok_or_else(|| invalid("evidence does not decode"))?;
    let set = state
        .faults
        .sets
        .get(&epoch)
        .ok_or_else(|| invalid("the validators of that epoch are not on record"))?;
    let keys: Vec<[u8; 32]> = set.iter().map(|(k, _)| *k).collect();
    let fault = keel_consensus::fault::check(evidence, &keys)
        .ok_or_else(|| invalid("evidence does not prove a fault"))?;
    let validator = set
        .iter()
        .find(|(k, _)| *k == fault.signer)
        .map(|(_, a)| *a)
        .ok_or_else(|| invalid("signer is not a validator of that epoch"))?;
    if !state
        .faults
        .punished
        .insert((fault.epoch, fault.view, fault.signer))
    {
        return Err(invalid("that fault was already punished"));
    }
    let bps = state.params.slash_double_sign_bps;
    let mut events = punish(state, &validator, bps, fault.kind);
    // A validator that left before the proof arrived is jailed on return.
    let until = state.height.saturating_add(jail_blocks(state));
    let entry = state.faults.jailed_until.entry(validator).or_insert(0);
    *entry = (*entry).max(until);
    events.push(Event::ConsensusFault {
        validator,
        epoch: fault.epoch,
        view: fault.view,
        kind: fault.kind.into(),
        jailed_until: *entry,
    });
    Ok(events)
}

/// `Unjail`.
pub fn unjail(state: &mut State, signer: Address) -> Result<Vec<Event>, VmError> {
    let until = state.faults.jailed_until.get(&signer).copied().unwrap_or(0);
    let min = state.params.min_validator_bond;
    let height = state.height;
    let v = state
        .staking
        .validators
        .get_mut(&signer)
        .ok_or_else(|| VmError::NotFound("validator".into()))?;
    if !v.jailed {
        return Err(VmError::Invalid("validator is not jailed".into()));
    }
    if height < until {
        return Err(VmError::Invalid(format!("jailed until height {until}")));
    }
    if v.self_bond < min {
        return Err(VmError::Invalid(
            "bond is below the validator minimum; bond more first".into(),
        ));
    }
    v.jailed = false;
    state.faults.jailed_until.remove(&signer);
    Ok(vec![Event::Unjailed { validator: signer }])
}

/// `BackObserver`.
pub fn back_observer(
    state: &mut State,
    signer: Address,
    observer: Address,
    back: bool,
) -> Result<Vec<Event>, VmError> {
    let current = state.faults.backers.get(&observer).copied();
    if back {
        if staking::voting_weight(state, &signer) == 0 {
            return Err(VmError::Invalid(
                "only an account with a bond can back an observer".into(),
            ));
        }
        match current {
            Some(b) if b == signer => {
                return Err(VmError::Invalid("already backing that observer".into()))
            }
            // A backer that no longer holds any bond can be replaced.
            Some(b) if staking::voting_weight(state, &b) > 0 => {
                return Err(VmError::Invalid(
                    "that observer is backed by another bonded account".into(),
                ))
            }
            _ => {}
        }
        state.faults.backers.insert(observer, signer);
    } else {
        if current != Some(signer) {
            return Err(VmError::Invalid("not backing that observer".into()));
        }
        if staking::is_observer(state, &observer) {
            return Err(VmError::Invalid(
                "the observer still holds its seat; it leaves the set by a SetObservers vote first"
                    .into(),
            ));
        }
        state.faults.backers.remove(&observer);
    }
    Ok(vec![Event::ObserverBacked {
        observer,
        backer: signer,
        back,
    }])
}

/// Is `who` serving a jail term? A validator that leaves and bonds again
/// comes back jailed.
pub fn in_jail(state: &State, who: &Address) -> bool {
    state
        .faults
        .jailed_until
        .get(who)
        .is_some_and(|until| *until > state.height)
}

fn observer_fault(
    state: &mut State,
    observer: Address,
    key: &DepositKey,
    kind: &str,
) -> Vec<Event> {
    let bps = state.params.slash_false_observation_bps;
    let mut events = punish(state, &observer, bps, kind);
    if let Some(backer) = state.faults.backers.get(&observer).copied() {
        if backer != observer {
            events.extend(punish(state, &backer, bps, kind));
        }
    }
    state.staking.observers.remove(&observer);
    events.push(Event::ObserverFault {
        observer,
        chain: key.0.as_str().into(),
        tx_hash: tokens::hex(&key.1),
        kind: kind.into(),
    });
    events
}

/// Records what `observer` says the deposit is. `Err` carries the events
/// of the punishment when it said something else before: the vote must
/// then not be counted.
pub fn claim(
    state: &mut State,
    observer: Address,
    key: DepositKey,
    claim: Claim,
) -> Result<(), Vec<Event>> {
    let height = state.height;
    let entry = state.faults.claims.entry(key).or_insert_with(|| Claims {
        first_height: height,
        by: BTreeMap::new(),
    });
    match entry.by.get(&observer) {
        Some(earlier) if *earlier != claim => Err(observer_fault(
            state,
            observer,
            &key,
            "attested one deposit two ways",
        )),
        Some(_) => Ok(()),
        None => {
            entry.by.insert(observer, claim);
            Ok(())
        }
    }
}

/// The quorum credited the deposit as `credited`: every observer on record
/// with a different answer is punished, and the record is closed.
pub fn settle(state: &mut State, key: DepositKey, credited: &Claim) -> Vec<Event> {
    let Some(claims) = state.faults.claims.remove(&key) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    for (observer, said) in claims.by {
        if said != *credited {
            events.extend(observer_fault(
                state,
                observer,
                &key,
                "attested a deposit differently from the quorum",
            ));
        }
    }
    events
}
