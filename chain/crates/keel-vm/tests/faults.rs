#![allow(clippy::unwrap_used)]
//! Faults the chain proves by itself: a validator's conflicting consensus
//! votes, an observer's conflicting deposit attestations, and the slash
//! governance can vote for the rest.

mod common;

use common::*;
use keel_actions::{
    Action, Bond, Chain as Ext, DepositObservation, Proof, Proposal, ProposalKind, Role, VoteChoice,
};
use keel_consensus::fault::testing::double_vote;
use keel_types::Asset;
use keel_vm::{
    modules::{faults, staking},
    Event, VmError,
};

const MIN_V: u128 = 100_000_000_000;

fn evidence(validator: &Actor, set: &[[u8; 32]], epoch: u64, view: u64) -> Vec<u8> {
    double_vote(&validator.key.secret_bytes(), set, epoch, view).unwrap()
}

fn report(evidence: Vec<u8>) -> Action {
    Action::ReportConsensusFault { evidence }
}

/// One genesis validator with a bond; alice is an observer, so she may
/// hand in evidence.
fn one_validator() -> (Chain, Actor, Actor, Actor) {
    let (mut state, alice, bob, validator) = setup(MIN_V);
    state.staking.observers.insert(alice.addr());
    (Chain::new(state), alice, bob, validator)
}

#[test]
fn a_double_vote_is_slashed_once_and_jails_the_validator() {
    let (mut c, mut alice, mut bob, validator) = one_validator();
    let set = faults::recorded_set(&c.state, 0).unwrap();
    assert_eq!(set, vec![validator.addr().0]);
    let proof = evidence(&validator, &set, 0, 7);

    // Only an observer may hand it in; broken evidence proves nothing.
    let mut broken = proof.clone();
    let last = broken.len() - 1;
    broken[last] ^= 1;
    let (r, _) = c.block(&[
        bob.act(report(proof.clone())),
        alice.act(report(broken)),
        alice.act(report(vec![1, 2, 3])),
    ]);
    assert_eq!(r[0].error, Some(VmError::Unauthorized));
    assert!(matches!(err(&r[1]), VmError::Invalid(m) if m.contains("does not prove")));
    assert!(matches!(err(&r[2]), VmError::Invalid(m) if m.contains("does not decode")));
    assert_eq!(sys(&c.state, &keel(), "burn"), 0);

    let (r, _) = c.block(&[alice.act(report(proof.clone()))]);
    ok(&r[0]);
    let cut = MIN_V * c.state.params.slash_double_sign_bps as u128 / 10_000;
    assert!(cut > 0);
    assert!(r[0].events.iter().any(
        |e| matches!(e, Event::Slashed { owner, amount, .. } if *owner == validator.addr() && *amount == cut)
    ));
    let until = c.height + faults::JAIL_BLOCKS;
    assert!(r[0].events.iter().any(|e| matches!(
        e,
        Event::ConsensusFault { validator: v, epoch: 0, view: 7, jailed_until, .. }
            if *v == validator.addr() && *jailed_until == until
    )));
    assert_eq!(sys(&c.state, &keel(), "burn"), cut as i128);
    assert_eq!(
        acct(&c.state, validator.addr(), &keel(), "stake_bond"),
        (MIN_V - cut) as i128
    );
    assert!(c.state.staking.validators[&validator.addr()].jailed);
    assert!(staking::validator_set(&c.state).is_empty());

    // The same fault again, or the same view proven with other votes, is
    // not punished twice. Another view is another fault.
    let (r, _) = c.block(&[
        alice.act(report(proof)),
        alice.act(report(evidence(&validator, &set, 0, 8))),
    ]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("already punished")));
    ok(&r[1]);

    // Evidence for an epoch nobody has on record is refused.
    let (r, _) = c.block(&[alice.act(report(evidence(&validator, &set, 9, 1)))]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("not on record")));
    audit_clean(&c.state);
}

#[test]
fn jail_ends_only_after_its_term_and_survives_leaving() {
    let (mut c, mut alice, _bob, mut validator) = one_validator();
    let set = faults::recorded_set(&c.state, 0).unwrap();
    let (r, _) = c.block(&[alice.act(report(evidence(&validator, &set, 0, 3)))]);
    ok(&r[0]);
    let until = c.state.faults.jailed_until[&validator.addr()];

    // Too early; and someone who is not jailed has nothing to end.
    let (r, _) = c.block(&[validator.act(Action::Unjail), alice.act(Action::Unjail)]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("jailed until")));
    assert!(matches!(err(&r[1]), VmError::NotFound(_)));

    // Leaving and bonding again does not end the term.
    let left = c.state.staking.validators[&validator.addr()].self_bond;
    let (r, _) = c.block(&[validator.act(Action::Unbond {
        role: Role::Validator,
        amount: left,
    })]);
    ok(&r[0]);
    assert!(!c.state.staking.validators.contains_key(&validator.addr()));
    let (r, _) = c.block(&[validator.act(Action::Bond(Bond {
        role: Role::Validator,
        amount: MIN_V,
        consensus_key: Some(validator.addr().0),
    }))]);
    ok(&r[0]);
    assert!(c.state.staking.validators[&validator.addr()].jailed);
    assert!(staking::validator_set(&c.state).is_empty());

    // After the term the validator asks back in, once.
    c.height = until;
    let (r, _) = c.block(&[validator.act(Action::Unjail)]);
    ok(&r[0]);
    assert!(r[0]
        .events
        .iter()
        .any(|e| matches!(e, Event::Unjailed { validator: v } if *v == validator.addr())));
    assert_eq!(staking::validator_set(&c.state).len(), 1);
    assert!(!c.state.faults.jailed_until.contains_key(&validator.addr()));
    let (r, _) = c.block(&[validator.act(Action::Unjail)]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("not jailed")));
    audit_clean(&c.state);
}

#[test]
fn unbonding_does_not_escape_a_slash() {
    let (mut c, mut alice, _bob, mut validator) = one_validator();
    let set = faults::recorded_set(&c.state, 0).unwrap();
    // The validator double-votes, then leaves before the proof arrives.
    let (r, _) = c.block(&[validator.act(Action::Unbond {
        role: Role::Validator,
        amount: MIN_V,
    })]);
    ok(&r[0]);
    let before = acct(&c.state, validator.addr(), &keel(), "deposit");
    let (r, _) = c.block(&[alice.act(report(evidence(&validator, &set, 0, 4)))]);
    ok(&r[0]);
    let cut = MIN_V * c.state.params.slash_double_sign_bps as u128 / 10_000;
    assert_eq!(sys(&c.state, &keel(), "burn"), cut as i128);
    // What comes back when the unbonding ends is what was left.
    c.advance_to(c.height + c.state.params.unbonding_blocks + 1);
    assert_eq!(
        acct(&c.state, validator.addr(), &keel(), "deposit") - before,
        (MIN_V - cut) as i128
    );
    assert_eq!(acct(&c.state, validator.addr(), &keel(), "stake_bond"), 0);
    // Bonding again before the jail term is over comes back jailed.
    assert!(faults::in_jail(&c.state, &validator.addr()));
    audit_clean(&c.state);
}

#[test]
fn each_epoch_set_is_recorded_at_the_block_that_decides_it() {
    let (mut c, mut alice, _bob, validator) = one_validator();
    c.state.params.epoch_length_blocks = 10;
    // Alice bonds in epoch 0: she is a validator from epoch 1 on, and
    // epoch 0 keeps the set it started with.
    let (r, _) = c.block(&[alice.act(Action::Bond(Bond {
        role: Role::Validator,
        amount: MIN_V * 2,
        consensus_key: Some(alice.addr().0),
    }))]);
    ok(&r[0]);
    c.advance_to(8);
    assert_eq!(faults::recorded_set(&c.state, 1), None);
    c.advance_to(9); // the last block of epoch 0
    assert_eq!(
        faults::recorded_set(&c.state, 0).unwrap(),
        vec![validator.addr().0]
    );
    assert_eq!(
        faults::recorded_set(&c.state, 1).unwrap(),
        vec![alice.addr().0, validator.addr().0]
    );
    // A fault in epoch 1 is checked against epoch 1's set, in which the
    // signer sits at another position than in epoch 0's.
    let set1 = faults::recorded_set(&c.state, 1).unwrap();
    let (r, _) = c.block(&[alice.act(report(evidence(&validator, &set1, 1, 2)))]);
    ok(&r[0]);
    // Old sets age out; the newest stay.
    c.advance_to(10 * (faults::SETS_KEPT + 3));
    let kept: Vec<u64> = c.state.faults.sets.keys().copied().collect();
    assert_eq!(kept.len() as u64, faults::SETS_KEPT);
    assert_eq!(*kept.last().unwrap(), faults::SETS_KEPT + 3);
    assert!(c.state.faults.punished.is_empty());
}

// ---- observers

fn usdt() -> Asset {
    Asset::new("TRON.USDT")
}

fn seen(deposit_index: u64, amount: u128) -> Action {
    Action::ObserveDeposit(DepositObservation {
        external_tx: None,
        chain: Ext::Tron,
        asset: usdt(),
        tx_hash: [7; 32],
        index: 0,
        deposit_index,
        amount,
        external_height: 100,
        tip_height: 200,
        proof: Proof::None,
    })
}

/// Three bonded observers, two of three to credit; alice and bob each
/// hold a Tron deposit address (indexes 1 and 2).
fn three_observers() -> (Chain, Actor, Actor, Vec<Actor>) {
    let (mut state, mut alice, mut bob, validator) = setup(MIN_V);
    state.stable_conversion.params.auto_convert = 0;
    let bond = state.params.min_observer_bond;
    let mut obs = vec![validator, Actor::new(31), Actor::new(32)];
    for (i, o) in obs.iter().enumerate() {
        fund_vault_asset(&mut state, o.addr(), &keel(), bond, &format!("obs{i}"));
    }
    staking::set_observers(
        &mut state,
        &obs.iter().map(Actor::addr).collect::<Vec<_>>(),
        2,
    );
    let mut c = Chain::new(state);
    let bonds: Vec<_> = obs
        .iter_mut()
        .map(|o| {
            o.act(Action::Bond(Bond {
                role: Role::Observer,
                amount: bond,
                consensus_key: None,
            }))
        })
        .collect();
    for r in c.block(&bonds).0 {
        ok(&r);
    }
    let (r, _) = c.block(&[
        alice.act(Action::RequestDepositAddress { chain: Ext::Tron }),
        bob.act(Action::RequestDepositAddress { chain: Ext::Tron }),
    ]);
    ok(&r[0]);
    ok(&r[1]);
    (c, alice, bob, obs)
}

#[test]
fn an_observer_that_changes_its_answer_loses_bond_and_seat() {
    let (mut c, alice, _bob, mut obs) = three_observers();
    let bond = c.state.params.min_observer_bond;
    let liar = obs[0].addr();
    let (r, _) = c.block(&[obs[0].act(seen(1, 5_000_000))]);
    ok(&r[0]);
    // The same answer again is only a repeat; another amount, or another
    // recipient, is a second answer.
    let (r, _) = c.block(&[obs[0].act(seen(1, 5_000_000))]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("already voted")));
    assert!(staking::is_observer(&c.state, &liar));
    let (r, _) = c.block(&[obs[0].act(seen(2, 5_000_000))]);
    ok(&r[0]);
    assert!(r[0].events.iter().any(
        |e| matches!(e, Event::ObserverFault { observer, kind, .. } if *observer == liar && kind.contains("two ways"))
    ));
    assert!(r[0]
        .events
        .iter()
        .any(|e| matches!(e, Event::Slashed { owner, amount, .. } if *owner == liar && *amount == bond + MIN_V)));
    assert!(!staking::is_observer(&c.state, &liar));
    assert_eq!(acct(&c.state, liar, &keel(), "observer_bond"), 0);
    // Every bond it holds is cut: observer 0 is also the validator.
    assert_eq!(acct(&c.state, liar, &keel(), "stake_bond"), 0);
    assert_eq!(sys(&c.state, &keel(), "burn"), (bond + MIN_V) as i128);
    // Its second answer counted for nothing, and it may not attest again.
    let (r, _) = c.block(&[obs[0].act(seen(1, 5_000_000))]);
    assert_eq!(r[0].error, Some(VmError::Unauthorized));
    // The two honest observers still credit the deposit as it was.
    let (r, _) = c.block(&[
        obs[1].act(seen(1, 5_000_000)),
        obs[2].act(seen(1, 5_000_000)),
    ]);
    ok(&r[0]);
    ok(&r[1]);
    assert_eq!(acct(&c.state, alice.addr(), &usdt(), "deposit"), 5_000_000);
    assert!(c.state.faults.claims.is_empty());
    audit_clean(&c.state);
}

#[test]
fn an_observer_the_quorum_contradicts_is_punished_when_the_deposit_is_credited() {
    let (mut c, alice, bob, mut obs) = three_observers();
    let odd = obs[0].addr();
    // One observer says the deposit is bob's and larger; the other two
    // agree on what it is.
    let (r, _) = c.block(&[
        obs[0].act(seen(2, 9_000_000)),
        obs[1].act(seen(1, 5_000_000)),
    ]);
    ok(&r[0]);
    ok(&r[1]);
    assert!(staking::is_observer(&c.state, &odd));
    let (r, _) = c.block(&[obs[2].act(seen(1, 5_000_000))]);
    ok(&r[0]);
    assert!(r[0].events.iter().any(
        |e| matches!(e, Event::ObserverFault { observer, kind, .. } if *observer == odd && kind.contains("quorum"))
    ));
    assert!(!staking::is_observer(&c.state, &odd));
    assert!(staking::is_observer(&c.state, &obs[1].addr()));
    assert!(staking::is_observer(&c.state, &obs[2].addr()));
    assert_eq!(acct(&c.state, alice.addr(), &usdt(), "deposit"), 5_000_000);
    assert_eq!(acct(&c.state, bob.addr(), &usdt(), "deposit"), 0);
    assert_eq!(acct(&c.state, odd, &keel(), "observer_bond"), 0);
    audit_clean(&c.state);
}

#[test]
fn governance_can_slash_what_the_chain_cannot_see() {
    let (mut c, mut alice, mut bob, obs) = three_observers();
    c.state.params.proposal_deposit = 1_000_000;
    c.state.params.voting_period_blocks = 5;
    c.state.params.timelock_blocks = 2;
    let target = obs[1].addr();
    let bond = c.state.params.min_observer_bond;
    let propose = |who: keel_types::Address, bps: u32, reason: &str| {
        Action::Propose(Proposal {
            title: "slash".into(),
            description: "d".into(),
            kind: ProposalKind::Slash {
                who,
                bps,
                reason: reason.into(),
            },
        })
    };
    // Nothing to slash, no reason, or more than everything: refused.
    let (r, _) = c.block(&[
        alice.act(propose(bob.addr(), 1_000, "why")),
        alice.act(propose(target, 1_000, " ")),
        alice.act(propose(target, 10_001, "why")),
    ]);
    for x in &r {
        assert!(matches!(err(x), VmError::Invalid(_)), "{:?}", x.error);
    }
    let id = c.state.gov.next_id;
    let (r, _) = c.block(&[alice.act(propose(
        target,
        2_500,
        "credited a deposit that never happened",
    ))]);
    ok(&r[0]);
    let p = c.state.gov.proposals[&id].clone();
    // The genesis validator (also observer 0) carries the vote.
    let mut voter = Actor::new(VALIDATOR_SEED);
    voter.nonce = c.state.account_ref(&voter.addr()).unwrap().nonce;
    let (r, _) = c.block(&[voter.act(Action::Vote {
        proposal_id: id,
        choice: VoteChoice::Yes,
    })]);
    ok(&r[0]);
    c.advance_to(p.voting_end);
    c.advance_to(p.timelock_end);
    let (r, _) = c.block(&[bob.act(Action::ExecuteProposal { proposal_id: id })]);
    ok(&r[0]);
    assert!(r[0].events.iter().any(
        |e| matches!(e, Event::Slashed { owner, amount, reason } if *owner == target && *amount == bond / 4 && reason.contains("never happened"))
    ));
    assert_eq!(
        acct(&c.state, target, &keel(), "observer_bond"),
        (bond - bond / 4) as i128
    );
    assert!(!staking::is_observer(&c.state, &target));
    audit_clean(&c.state);
}

#[test]
fn a_backer_pays_for_its_observer_and_cannot_walk_away() {
    let (mut c, mut alice, mut bob, mut obs) = three_observers();
    let bond = c.state.params.min_arbitrator_bond;
    // Observer 1 holds its own observer bond; alice, who bonds as an
    // arbitrator, answers for it as well.
    let hot = obs[1].addr();
    let (r, _) = c.block(&[
        bob.act(Action::BackObserver {
            observer: hot,
            back: true,
        }),
        alice.act(Action::Bond(Bond {
            role: Role::Arbitrator,
            amount: bond,
            consensus_key: None,
        })),
        alice.act(Action::BackObserver {
            observer: hot,
            back: true,
        }),
        alice.act(Action::BackObserver {
            observer: hot,
            back: true,
        }),
    ]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("with a bond")));
    ok(&r[1]);
    ok(&r[2]);
    assert!(matches!(err(&r[3]), VmError::Invalid(m) if m.contains("already backing")));
    // Another bonded account cannot take the observer over, and the
    // backer cannot leave while the observer holds its seat.
    let (r, _) = c.block(&[
        obs[0].act(Action::BackObserver {
            observer: hot,
            back: true,
        }),
        alice.act(Action::BackObserver {
            observer: hot,
            back: false,
        }),
    ]);
    assert!(matches!(err(&r[0]), VmError::Invalid(m) if m.contains("another bonded account")));
    assert!(matches!(err(&r[1]), VmError::Invalid(m) if m.contains("still holds its seat")));

    // The observer changes its answer: both lose their bonds.
    let (r, _) = c.block(&[obs[1].act(seen(1, 5_000_000))]);
    ok(&r[0]);
    let (r, _) = c.block(&[obs[1].act(seen(1, 6_000_000))]);
    ok(&r[0]);
    let slashed: Vec<_> = r[0]
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Slashed { owner, amount, .. } => Some((*owner, *amount)),
            _ => None,
        })
        .collect();
    assert_eq!(
        slashed,
        vec![
            (hot, c.state.params.min_observer_bond),
            (alice.addr(), bond)
        ]
    );
    assert_eq!(acct(&c.state, alice.addr(), &keel(), "arbitrator_bond"), 0);
    // With the observer out of the set the backer may let go.
    let (r, _) = c.block(&[alice.act(Action::BackObserver {
        observer: hot,
        back: false,
    })]);
    ok(&r[0]);
    assert!(c.state.faults.backers.is_empty());
    audit_clean(&c.state);
}

#[test]
fn the_jail_term_is_set_by_vote_within_bounds() {
    let (mut c, mut alice, _bob, validator) = one_validator();
    use keel_vm::modules::gov::change_param;
    assert_eq!(faults::jail_blocks(&c.state), faults::JAIL_BLOCKS);
    assert!(change_param(&mut c.state, "faults.jail_blocks", 100).is_err());
    assert!(change_param(
        &mut c.state,
        "faults.jail_blocks",
        u128::from(faults::MAX_JAIL_BLOCKS) + 1
    )
    .is_err());
    change_param(&mut c.state, "faults.jail_blocks", 30_000).unwrap();
    let set = faults::recorded_set(&c.state, 0).unwrap();
    let (r, _) = c.block(&[alice.act(report(evidence(&validator, &set, 0, 3)))]);
    ok(&r[0]);
    assert_eq!(
        c.state.faults.jailed_until[&validator.addr()],
        c.height + 30_000
    );
}
