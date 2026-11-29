//! Recorded blocks must replay to the hashes they were recorded with.
//!
//! Each `fixtures/replay-<n>/` holds a stretch of chain as a real node
//! would have it on disk: the snapshot it starts from, the blocks, the
//! block hash the network agreed on after each one, and the snapshot at
//! the end. Every build replays every recording.
//!
//! This is what makes a network that cannot be restarted safe to upgrade:
//!
//! - **A change to what a block does** changes a recorded hash, and the
//!   test fails. The change is then gated on an activation height
//!   (`gov::feature_active`), so blocks from before it still do what they
//!   did, and the recording passes again.
//! - **A change to the layout of the state** makes the recorded snapshots
//!   unreadable until `migrate.rs` has a step for it. With the step, the
//!   snapshot at the end, brought forward, must be the very state the
//!   replay arrives at.
//! - **A change to the encoding of an action, an event or an error code**
//!   stops the blocks decoding or moves a hash.
//!
//! A recording is never edited. A new feature is covered by a new one:
//! extend `scenario` and run with `KEEL_WRITE_REPLAY=<n>` for the next
//! free number. The first time the test runs with no recording at all it
//! writes `replay-1`.
#![allow(clippy::unwrap_used)]

mod common;

use borsh::{BorshDeserialize, BorshSerialize};
use common::*;
use keel_actions::{
    decode_payload, encode_payload, session_scope, Action, ClientFee, ClientProfile, OfferSpec,
    PlaceOrder, Proposal, ProposalKind, SignedAction, StartTrade, Transfer, VoteChoice,
};
use keel_types::{Address, OrderType, Side};
use keel_vm::{apply_block, BlockContext, Event, State};
use std::path::{Path, PathBuf};

const KEEL: u128 = 1_000_000;
const USDT: u128 = 1_000_000;

/// A block as the journal keeps it.
#[derive(BorshSerialize, BorshDeserialize, Clone)]
struct Block {
    height: u64,
    timestamp: u64,
    proposer: [u8; 32],
    payload: Vec<u8>,
}

fn context(b: &Block) -> BlockContext {
    BlockContext {
        height: b.height,
        timestamp: b.timestamp,
        proposer: Some(Address(b.proposer)),
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Builds a stretch of chain that touches every module it can: transfers,
/// capacity, the order book, an escrow trade from offer to release, a
/// client with its fee, profile and attested user, a session key, a bond,
/// a proposal from deposit to execution, and actions the chain refuses.
struct Recorder {
    state: State,
    blocks: Vec<Block>,
    hashes: Vec<[u8; 32]>,
    proposer: [u8; 32],
    accepted: usize,
    refused: usize,
}

impl Recorder {
    fn block(&mut self, actions: Vec<SignedAction>) -> Vec<keel_vm::Receipt> {
        let height = self.state.height + 1;
        let block = Block {
            height,
            // Five seconds a block, as on a network.
            timestamp: (T0 + height * 5) * 1000,
            proposer: self.proposer,
            payload: encode_payload(&actions),
        };
        let (receipts, _) = apply_block(&mut self.state, &context(&block), &actions);
        self.accepted += receipts.iter().filter(|r| r.ok).count();
        self.refused += receipts.iter().filter(|r| !r.ok).count();
        self.blocks.push(block);
        self.hashes.push(self.state.last_hash);
        receipts
    }
    fn idle(&mut self, blocks: u64) {
        for _ in 0..blocks {
            self.block(vec![]);
        }
    }
}

fn limit(pair: &str, side: Side, price: u128, quantity: u128) -> Action {
    Action::PlaceOrder(PlaceOrder {
        pair: pair.into(),
        side,
        order_type: OrderType::Limit,
        price: Some(price),
        quantity: Some(quantity),
        quote_budget: None,
        client_id: Some(7),
    })
}

fn scenario() -> (State, Recorder) {
    let (mut start, mut alice, mut bob, mut v) = setup(100_000 * KEEL);
    // `setup` switches the rewards off for the other suites; a network has
    // them, and they put an event in every block.
    start.rewards.validator_cap = keel_vm::modules::rewards::KEEL_CAP / 4;
    start.rewards.community_cap = keel_vm::modules::rewards::KEEL_CAP / 4;
    // A vote short enough to finish inside the recording.
    start.params.voting_period_blocks = 6;
    start.params.timelock_blocks = 2;
    let mut carol = Actor::new(55); // holds nothing
    let mut session = Actor::new(77);
    let mut r = Recorder {
        state: start.clone(),
        blocks: Vec::new(),
        hashes: Vec::new(),
        proposer: v.addr().0,
        accepted: 0,
        refused: 0,
    };

    // Transfers, one of them refused.
    r.block(vec![
        alice.act(Action::Transfer(Transfer {
            to: bob.addr(),
            asset: keel(),
            amount: 25 * KEEL,
            memo: Some("first".into()),
        })),
        bob.act(Action::Transfer(Transfer {
            to: alice.addr(),
            asset: usds(),
            amount: 40 * USDT,
            memo: None,
        })),
        carol.act(Action::Transfer(Transfer {
            to: alice.addr(),
            asset: keel(),
            amount: KEEL,
            memo: None,
        })),
    ]);
    // Capacity: a lock, a purchase, the start of an unlock.
    r.block(vec![
        alice.act(Action::LockBudget { amount: 5 * KEEL }),
        bob.act(Action::BuyBudget { actions: 10 }),
    ]);
    r.block(vec![alice.act(Action::UnlockBudget { amount: KEEL })]);

    // The order book: a resting sell, a market buy into it, a resting buy
    // that is then cancelled.
    r.block(vec![bob.act(limit(
        "KEEL-USDT",
        Side::Sell,
        USDT,
        10 * KEEL,
    ))]);
    r.block(vec![alice.act(Action::PlaceOrder(PlaceOrder {
        pair: "KEEL-USDT".into(),
        side: Side::Buy,
        order_type: OrderType::Market,
        price: None,
        quantity: Some(4 * KEEL),
        quote_budget: None,
        client_id: None,
    }))]);
    let receipts = r.block(vec![alice.act(limit(
        "KEEL-USDT",
        Side::Buy,
        USDT / 2,
        2 * KEEL,
    ))]);
    let resting = receipts[0].events.iter().find_map(|e| match e {
        Event::OrderAccepted { order_id, .. } => Some(*order_id),
        _ => None,
    });
    r.block(vec![alice.act(Action::CancelOrder {
        order_id: keel_types::OrderId(resting.unwrap_or(0)),
    })]);

    // A client: it vouches for alice, sets its fee and its public profile.
    r.block(vec![
        v.act(Action::Attest {
            subject: alice.addr(),
            tier: 1,
            expires_at: T0 + 1_000_000,
        }),
        v.act(Action::SetClientFee(ClientFee {
            p2p_bps: 50,
            taker_bps: 20,
            withdraw_bps: 10,
        })),
        v.act(Action::SetClientProfile(ClientProfile {
            name: "Acme Exchange".into(),
            website: "acme.example".into(),
            logo: String::new(),
        })),
        // Not a client: refused.
        bob.act(Action::SetClientProfile(ClientProfile {
            name: "Bob".into(),
            website: String::new(),
            logo: String::new(),
        })),
    ]);

    // An escrow trade from offer to release, under the client's name.
    r.block(vec![alice.act(Action::CreateOffer(OfferSpec {
        side: Side::Sell,
        asset: keel(),
        fiat_currency: "EUR".into(),
        payment_method: "SEPA".into(),
        margin_bps: 100,
        fixed_price: None,
        min_amount: KEEL,
        max_amount: 100 * KEEL,
        payment_window_secs: 1_800,
        country: None,
        min_tier: 0,
        terms: "Bank transfer in your own name.".into(),
        instructions_hash: [7u8; 32],
    }))]);
    r.block(vec![bob.act(Action::StartTrade(StartTrade {
        offer_id: 0,
        amount: 10 * KEEL,
        fiat_amount: 500_000,
        instructions_hash: [9u8; 32],
    }))]);
    r.block(vec![
        // The seller cannot mark its own trade paid: refused.
        alice.act(Action::MarkPaid {
            trade_id: 0,
            proof_hash: None,
        }),
        bob.act(Action::MarkPaid {
            trade_id: 0,
            proof_hash: Some([1u8; 32]),
        }),
    ]);
    r.block(vec![alice.act(Action::ReleaseTrade { trade_id: 0 })]);
    r.block(vec![alice.act(Action::PauseOffer {
        offer_id: 0,
        paused: true,
    })]);

    // A session key that trades for alice, then is revoked.
    r.block(vec![alice.act(Action::AuthorizeSessionKey {
        key: session.addr(),
        scope: session_scope::MARKETS,
        expires_at: T0 + 100_000,
    })]);
    r.block(vec![
        session.act(limit("KEEL-USDT", Side::Sell, 2 * USDT, KEEL)),
        // Outside the key's scope: refused.
        session.act(Action::Transfer(Transfer {
            to: bob.addr(),
            asset: keel(),
            amount: KEEL,
            memo: None,
        })),
    ]);
    r.block(vec![alice.act(Action::RevokeSessionKey {
        key: session.addr(),
    })]);

    // Staking: a delegation and a claim.
    r.block(vec![
        bob.act(Action::Delegate {
            validator: v.addr(),
            amount: 10 * KEEL,
        }),
        v.act(Action::ClaimRewards),
    ]);

    // Governance: a proposal from deposit to execution, and one refused
    // when it is proposed.
    let receipts = r.block(vec![
        v.act(Action::Propose(Proposal {
            title: "Raise the taker fee".into(),
            description: String::new(),
            kind: ProposalKind::ParamChange {
                key: "taker_fee_bps".into(),
                value: 25,
            },
        })),
        v.act(Action::Propose(Proposal {
            title: "Pause governance".into(),
            description: String::new(),
            kind: ProposalKind::PauseModule {
                module: "gov".into(),
                until_height: 1_000_000,
            },
        })),
    ]);
    let proposal = receipts[0].events.iter().find_map(|e| match e {
        Event::ProposalCreated { proposal_id, .. } => Some(*proposal_id),
        _ => None,
    });
    let proposal = proposal.unwrap_or(0);
    r.block(vec![v.act(Action::Vote {
        proposal_id: proposal,
        choice: VoteChoice::Yes,
    })]);
    // Too early: refused.
    r.block(vec![v.act(Action::ExecuteProposal {
        proposal_id: proposal,
    })]);
    r.idle(10);
    r.block(vec![v.act(Action::ExecuteProposal {
        proposal_id: proposal,
    })]);
    // A fill at the new fee.
    r.block(vec![alice.act(Action::PlaceOrder(PlaceOrder {
        pair: "KEEL-USDT".into(),
        side: Side::Buy,
        order_type: OrderType::Market,
        price: None,
        quantity: Some(2 * KEEL),
        quote_budget: None,
        client_id: None,
    }))]);
    r.idle(3);
    (start, r)
}

fn write(dir: &Path) {
    let (start, r) = scenario();
    assert!(
        r.accepted >= 20 && r.refused >= 5,
        "the scenario should exercise both verdicts: {} accepted, {} refused",
        r.accepted,
        r.refused
    );
    assert_eq!(r.state.params.taker_fee_bps, 25, "the proposal executed");
    assert!(r.state.ledger.audit().mismatches.is_empty());
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("start.snap"), start.snapshot()).unwrap();
    std::fs::write(dir.join("blocks.bin"), borsh::to_vec(&r.blocks).unwrap()).unwrap();
    let hashes: String = r.hashes.iter().map(|h| hex::encode(h) + "\n").collect();
    std::fs::write(dir.join("hashes.txt"), hashes).unwrap();
    std::fs::write(dir.join("end.snap"), r.state.snapshot()).unwrap();
}

fn recordings() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(fixtures())
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("replay-"))
                })
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

#[test]
fn recorded_blocks_replay_to_the_recorded_hashes() {
    if let Ok(n) = std::env::var("KEEL_WRITE_REPLAY") {
        let dir = fixtures().join(format!("replay-{n}"));
        assert!(
            !dir.exists(),
            "{} exists: a recording is never rewritten; pick the next number",
            dir.display()
        );
        write(&dir);
    }
    if recordings().is_empty() {
        assert!(
            std::env::var_os("CI").is_none(),
            "{}: the recorded fixture is not in the repository; it is written on a developer's machine and committed",
            fixtures().join("replay-1").display()
        );
        write(&fixtures().join("replay-1"));
    }
    for dir in recordings() {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let mut state = State::restore(&std::fs::read(dir.join("start.snap")).unwrap())
            .unwrap_or_else(|| {
                panic!(
                    "{name}/start.snap is unreadable: the layout of the state changed without a step in migrate.rs"
                )
            });
        let blocks =
            Vec::<Block>::try_from_slice(&std::fs::read(dir.join("blocks.bin")).unwrap()).unwrap();
        let hashes = std::fs::read_to_string(dir.join("hashes.txt")).unwrap();
        let hashes: Vec<&str> = hashes.lines().collect();
        assert_eq!(blocks.len(), hashes.len(), "{name}");
        for (block, expected) in blocks.iter().zip(&hashes) {
            let actions = decode_payload(&block.payload).unwrap_or_else(|| {
                panic!(
                    "{name}: block {} no longer decodes: the encoding of an action changed",
                    block.height
                )
            });
            apply_block(&mut state, &context(block), &actions);
            assert_eq!(
                hex::encode(state.last_hash),
                *expected,
                "{name}: block {} now does something else than when it was recorded. \
                 A change to what a block does has to be gated on an activation height \
                 (gov::feature_active) so that earlier blocks are unchanged",
                block.height
            );
        }
        assert!(state.ledger.audit().mismatches.is_empty(), "{name}");
        // The snapshot a node wrote at the end, brought forward by this
        // build, is the state this build arrives at by replaying.
        let end = State::restore(&std::fs::read(dir.join("end.snap")).unwrap()).unwrap_or_else(
            || panic!("{name}/end.snap is unreadable: the layout changed without a step in migrate.rs"),
        );
        assert_eq!(end.last_hash, state.last_hash, "{name}");
        assert_eq!(
            hex::encode(end.compute_hash()),
            hex::encode(state.compute_hash()),
            "{name}: the migrated snapshot and the replayed state differ: a step in migrate.rs \
             does not build what the new code builds"
        );
    }
}
