//! Emits borsh + signature vectors the TypeScript SDK re-encodes byte for
//! byte (sdk/ts/test/vectors.json). Run with `cargo test -p keel-actions`.
#![allow(clippy::unwrap_used)]

use keel_actions::{
    Action, Chain, CustodyRotation, CustodySwap, DepositObservation, HouseQuote, OfferSpec,
    PlaceOrder, Proof, Proposal, ProposalKind, SignedAction, StartTrade, SwapSide, Transfer,
    Withdraw, CHAIN_ID_DEVNET,
};
use keel_crypto::Keypair;
use keel_types::{Address, Asset, OrderId, OrderType, Side};
use serde_json::json;

fn vectors() -> Vec<(&'static str, Action)> {
    vec![
        (
            "transfer",
            Action::Transfer(Transfer {
                to: Address::tagged(2),
                asset: Asset::new("USDT"),
                amount: 5_000_000,
                memo: Some("hi".into()),
            }),
        ),
        (
            "place_limit",
            Action::PlaceOrder(PlaceOrder {
                pair: "BTC-USDT".into(),
                side: Side::Sell,
                order_type: OrderType::Limit,
                price: Some(60_000_000_000),
                quantity: Some(100_000_000),
                quote_budget: None,
                client_id: Some(7),
            }),
        ),
        (
            "place_market_budget",
            Action::PlaceOrder(PlaceOrder {
                pair: "BTC-USDT".into(),
                side: Side::Buy,
                order_type: OrderType::Market,
                price: None,
                quantity: None,
                quote_budget: Some(1_000_000_000),
                client_id: None,
            }),
        ),
        (
            "cancel",
            Action::CancelOrder {
                order_id: OrderId(42),
            },
        ),
        (
            "house_quote",
            Action::HouseQuote(HouseQuote {
                pair: "BTC-USDT".into(),
                bid: Some((59_000_000_000, 1_000_000)),
                ask: None,
                valid_until: 99,
            }),
        ),
        ("buy_budget", Action::BuyBudget { actions: 1000 }),
        (
            "create_offer",
            Action::CreateOffer(OfferSpec {
                side: Side::Sell,
                asset: Asset::new("BTC.BTC"),
                fiat_currency: "EGP".into(),
                payment_method: "bank".into(),
                margin_bps: -150,
                fixed_price: None,
                min_amount: 100_000,
                max_amount: 10_000_000,
                payment_window_secs: 1800,
                country: Some("EG".into()),
                min_tier: 2,
                terms: "fast".into(),
                instructions_hash: [9u8; 32],
            }),
        ),
        (
            "start_trade",
            Action::StartTrade(StartTrade {
                offer_id: 3,
                amount: 200_000,
                fiat_amount: 1_234_567,
                instructions_hash: [1u8; 32],
            }),
        ),
        (
            "mark_paid",
            Action::MarkPaid {
                trade_id: 3,
                proof_hash: Some([2u8; 32]),
            },
        ),
        (
            "withdraw",
            Action::Withdraw(Withdraw {
                asset: Asset::new("ETH.USDT"),
                to: "0xabc".into(),
                amount: 10,
            }),
        ),
        (
            "observe_deposit",
            Action::ObserveDeposit(DepositObservation {
                external_tx: None,
                chain: Chain::Tron,
                asset: Asset::new("TRON.USDT"),
                tx_hash: [3u8; 32],
                index: 1,
                deposit_index: 12,
                amount: 5_000_000,
                external_height: 100,
                tip_height: 130,
                proof: Proof::None,
            }),
        ),
        (
            "request_address",
            Action::RequestDepositAddress {
                chain: Chain::Bitcoin,
            },
        ),
        (
            "request_address_bsc",
            Action::RequestDepositAddress { chain: Chain::Bsc },
        ),
        (
            "request_address_sol",
            Action::RequestDepositAddress {
                chain: Chain::Solana,
            },
        ),
        (
            "propose_param",
            Action::Propose(Proposal {
                title: "fee".into(),
                description: "".into(),
                kind: ProposalKind::ParamChange {
                    key: "taker_fee_bps".into(),
                    value: 25,
                },
            }),
        ),
        (
            "propose_btc_checkpoint",
            Action::Propose(Proposal {
                title: "btc".into(),
                description: "".into(),
                kind: ProposalKind::SetBtcCheckpoint(keel_actions::BtcCheckpoint {
                    network: 3,
                    height: 10,
                    header: vec![0xab; 80],
                    period_start_time: 1_700_000_000,
                }),
            }),
        ),
        (
            "propose_eth_checkpoint",
            Action::Propose(Proposal {
                title: "eth".into(),
                description: "".into(),
                kind: ProposalKind::SetEthCheckpoint(keel_actions::EthCheckpoint {
                    period: 900,
                    committee_root: [1; 32],
                    next_committee_root: Some([2; 32]),
                    genesis_validators_root: [3; 32],
                    fork_version: [4, 0, 0, 0],
                    committee_size: 512,
                }),
            }),
        ),
        (
            "propose_token_contract",
            Action::Propose(Proposal {
                title: "usdt".into(),
                description: "".into(),
                kind: ProposalKind::SetTokenContract {
                    asset: Asset::new("ETH.USDT"),
                    contract: vec![0xda; 20],
                },
            }),
        ),
        (
            "vote",
            Action::Vote {
                proposal_id: 1,
                choice: keel_actions::VoteChoice::Veto,
            },
        ),
        (
            "attest",
            Action::Attest {
                subject: Address::tagged(5),
                tier: 3,
                expires_at: 1_800_000_000,
            },
        ),
        ("lock_budget", Action::LockBudget { amount: 5_000_000 }),
        ("unlock_budget", Action::UnlockBudget { amount: 2_500_000 }),
        (
            "authorize_session_key",
            Action::AuthorizeSessionKey {
                key: Address::tagged(7),
                scope: 3,
                expires_at: 1_800_000_000,
            },
        ),
        (
            "revoke_session_key",
            Action::RevokeSessionKey {
                key: Address::tagged(7),
            },
        ),
        (
            "register_lightning_node",
            Action::RegisterLightningNode {
                node_id: vec![2u8; 33],
            },
        ),
        (
            "observe_lightning_deposit",
            Action::ObserveLightningDeposit(keel_actions::LightningDepositObservation {
                invoice: "lnbcrt1test".into(),
                preimage: [7; 32],
                amount_msat: 2_500_000,
            }),
        ),
        (
            "observe_lightning_payout",
            Action::ObserveLightningPayout {
                outbound_id: 9,
                preimage: Some([5; 32]),
                fee_paid_msat: 3_000,
                success: true,
            },
        ),
        (
            "fund_lightning_pool",
            Action::FundLightningPool {
                amount: 5_000_000,
                to: "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080".into(),
            },
        ),
        (
            "announce_lightning_sweep",
            Action::AnnounceLightningSweep {
                tx_hash: [0xaa; 32],
                amount: 400_000,
            },
        ),
        (
            "set_client_fee",
            Action::SetClientFee(keel_actions::ClientFee {
                p2p_bps: 85,
                taker_bps: 20,
                withdraw_bps: 10,
            }),
        ),
        (
            "register_custody_vault",
            Action::RegisterCustodyVault(keel_actions::CustodyVaultRegistration {
                chain: Chain::Bitcoin,
                epoch: 1,
                public_key: vec![2u8; 33],
                chain_code: Some([7u8; 32]),
                signer_url: "https://signer.example.com".into(),
            }),
        ),
        (
            "request_custody_address",
            Action::RequestCustodyAddress {
                chain: Chain::Tron,
                custodian: Keypair::from_seed(9).address(),
                owner: Some(Address::tagged(4)),
            },
        ),
        (
            "observe_custody_deposit",
            Action::ObserveCustodyDeposit {
                custodian: Keypair::from_seed(9).address(),
                observation: DepositObservation {
                    external_tx: None,
                    chain: Chain::Tron,
                    asset: Asset::vault("TRON", "USDT"),
                    tx_hash: [0x33; 32],
                    index: 0,
                    deposit_index: 2,
                    amount: 5_000_000,
                    external_height: 100,
                    tip_height: 130,
                    proof: Proof::None,
                },
            },
        ),
        (
            "withdraw_custody",
            Action::WithdrawCustody(Withdraw {
                asset: Asset::vault("TRON", "USDT"),
                to: "TQn9Y2khEsLJW1ChVWFMSMeRDow5KcbLSE".into(),
                amount: 1_000_000,
            }),
        ),
        (
            "swap_custody",
            Action::SwapCustody(CustodySwap {
                asset: Asset::new("BTC.BTC"),
                amount: 25_000_000,
                to: SwapSide::Deposit,
                on_behalf_of: Some(Address::tagged(7)),
            }),
        ),
        (
            "set_offer_arbitrators",
            Action::SetOfferArbitrators {
                offer_id: 4,
                arbitrators: vec![Address::tagged(5), Address::tagged(6)],
            },
        ),
        (
            "choose_arbitrator",
            Action::ChooseArbitrator {
                trade_id: 3,
                arbitrator: Address::tagged(6),
            },
        ),
        (
            "propose_ban_arbitrator",
            Action::Propose(Proposal {
                title: "ban".into(),
                description: "".into(),
                kind: ProposalKind::BanArbitrator {
                    member: Address::tagged(6),
                },
            }),
        ),
        (
            "rotate_custody_vault",
            Action::RotateCustodyVault(CustodyRotation {
                chain: Chain::Bitcoin,
                public_key: vec![3u8; 33],
                chain_code: [8u8; 32],
                signer_url: "https://signer-b.example.com".into(),
                activate_at: Some(1_000),
            }),
        ),
        (
            "cancel_custody_rotation",
            Action::CancelCustodyRotation {
                chain: Chain::Bitcoin,
            },
        ),
        (
            "retire_custody_generation",
            Action::RetireCustodyGeneration {
                chain: Chain::Bitcoin,
                custodian: Address::tagged(7),
                gen: 0,
            },
        ),
        (
            "deposit_liquidity",
            Action::DepositLiquidity {
                asset: Asset::new("USDT"),
                amount: 250_000_000,
            },
        ),
        (
            "withdraw_liquidity",
            Action::WithdrawLiquidity {
                shares: 123_456_789,
            },
        ),
        (
            "request_recovery",
            Action::RequestRecovery(keel_actions::RecoveryRequest {
                chain: Chain::Bsc,
                evm_chain_id: Some(137),
                token: Some("0xc2132D05D31c914a87C6611C10748AEb04B58e8F".into()),
                to: "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed".into(),
                custodian: None,
                owner: None,
            }),
        ),
        (
            "observe_recovery",
            Action::ObserveRecovery(keel_actions::RecoveryObservation {
                id: 3,
                tx_hash: [0x4a; 32],
                external_tx: None,
                amount: 25_000_000,
                external_height: 70_000_000,
                tip_height: 70_000_020,
                success: true,
            }),
        ),
        (
            "withdraw_stable",
            Action::WithdrawStable(keel_actions::WithdrawStable {
                via: Asset::new("TRON.USDT"),
                to: "TQn9Y2khEsLJW1ChVWFMSMeRDow5KcbLSE".into(),
                amount: 25_000_000,
            }),
        ),
        ("buy_plan", Action::BuyPlan { tier: 2 }),
        ("set_plan_renewal", Action::SetPlanRenewal { tier: 0 }),
        (
            "withdraw_custody_stable",
            Action::WithdrawCustodyStable(keel_actions::WithdrawStable {
                via: Asset::new("BSC.USDT"),
                to: "0x52908400098527886E0F7030069857D2E4169EE7".into(),
                amount: 12_500_000,
            }),
        ),
        (
            "withdraw_custody_for",
            Action::WithdrawCustodyFor {
                owner: Address::tagged(7),
                asset: Asset::new("USDT"),
                via: Some(Asset::new("TRON.USDT")),
                to: "TQn9Y2khEsLJW1ChVWFMSMeRDow5KcbLSE".into(),
                amount: 4_000_000,
                fee: Some(keel_actions::CustodyFee {
                    to: Address::tagged(3),
                    amount: 50_000,
                }),
            },
        ),
        (
            "register_custody_vaults",
            Action::RegisterCustodyVaults(vec![
                keel_actions::CustodyVaultRegistration {
                    chain: Chain::Bitcoin,
                    epoch: 1,
                    public_key: vec![2u8; 33],
                    chain_code: Some([7u8; 32]),
                    signer_url: "https://signer.example.com".into(),
                },
                keel_actions::CustodyVaultRegistration {
                    chain: Chain::Solana,
                    epoch: 1,
                    public_key: vec![9u8; 32],
                    chain_code: Some([7u8; 32]),
                    signer_url: "https://signer.example.com".into(),
                },
            ]),
        ),
        (
            "rotate_custody_vaults",
            Action::RotateCustodyVaults(vec![keel_actions::CustodyRotation {
                chain: Chain::Tron,
                public_key: vec![3u8; 33],
                chain_code: [8u8; 32],
                signer_url: "https://signer-b.example.com".into(),
                activate_at: Some(9_000),
            }]),
        ),
        (
            "set_custody_options",
            Action::SetCustodyOptions {
                hold_deposits: true,
            },
        ),
        (
            "release_custody_hold",
            Action::ReleaseCustodyHold {
                owner: Address::tagged(7),
                asset: Asset::new("TRON.USDT"),
                amount: 9_000_000,
                to: None,
            },
        ),
        (
            "transfer_custody",
            Action::TransferCustody(keel_actions::CustodyTransfer {
                legs: vec![
                    keel_actions::CustodyLeg {
                        from: None,
                        to: Address::tagged(9),
                        asset: Asset::new("BTC.BTC"),
                        amount: 1_500_000,
                    },
                    keel_actions::CustodyLeg {
                        from: Some(Address::tagged(8)),
                        to: Address::tagged(5),
                        asset: Asset::new("BTC.BTC"),
                        amount: 15_000,
                    },
                ],
                on_behalf_of: Some(Address::tagged(7)),
                memo: Some("trade:4821:escrow".into()),
            }),
        ),
        (
            "set_client_profile",
            Action::SetClientProfile(keel_actions::ClientProfile {
                name: "Acme Exchange".into(),
                website: "acme.example".into(),
                logo: "https://acme.example/logo.png".into(),
            }),
        ),
        (
            "relay_btc_headers",
            Action::RelayBtcHeaders {
                headers: vec![vec![1u8; 80], vec![2u8; 80]],
            },
        ),
        (
            "report_consensus_fault",
            Action::ReportConsensusFault {
                evidence: vec![1, 2, 3, 4, 5],
            },
        ),
        ("unjail", Action::Unjail),
        (
            "propose_slash",
            Action::Propose(Proposal {
                title: "Slash an observer".into(),
                description: "It attested a deposit that never happened".into(),
                kind: ProposalKind::Slash {
                    who: Keypair::from_seed(9).address(),
                    bps: 2_500,
                    reason: "false observation".into(),
                },
            }),
        ),
        (
            "back_observer",
            Action::BackObserver {
                observer: Keypair::from_seed(8).address(),
                back: true,
            },
        ),
    ]
}

#[test]
fn emit_ts_vectors() {
    let key = Keypair::from_seed(1);
    let mut out = Vec::new();
    for (i, (name, action)) in vectors().into_iter().enumerate() {
        let sa = SignedAction::sign(&key, i as u64, CHAIN_ID_DEVNET, action.clone());
        assert!(sa.verify());
        out.push(json!({
            "name": name,
            "action_json": serde_json::to_value(&action).unwrap(),
            "action_borsh": hex::encode(borsh::to_vec(&action).unwrap()),
            "nonce": i,
            "chain_id": CHAIN_ID_DEVNET,
            "envelope_borsh": hex::encode(borsh::to_vec(&sa.envelope).unwrap()),
            "digest": hex::encode(sa.envelope.digest()),
            "signature": hex::encode(sa.signature),
            "tx_id": hex::encode(sa.id()),
        }));
    }
    let doc = json!({
        "secret": hex::encode(key.secret_bytes()),
        "address": key.address().to_hex(),
        "vectors": out,
    });
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../sdk/ts/test/vectors.json"
    );
    if let Some(dir) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // The vectors already checked in are bytes that exist in blocks: an
    // action keeps its encoding for ever. New vectors are appended (the
    // nonce is the position, so one inserted earlier would move the rest).
    if let Ok(old) = std::fs::read_to_string(path) {
        let old: serde_json::Value = serde_json::from_str(&old).unwrap();
        let old = old["vectors"].as_array().cloned().unwrap_or_default();
        let new = doc["vectors"].as_array().unwrap();
        assert!(
            new.len() >= old.len(),
            "a vector was removed: an action's encoding is never dropped"
        );
        for (was, is) in old.iter().zip(new) {
            assert_eq!(
                (&was["name"], &was["action_borsh"], &was["envelope_borsh"]),
                (&is["name"], &is["action_borsh"], &is["envelope_borsh"]),
                "the encoding of {} changed, or a vector was inserted before it: \
                 actions already signed would no longer decode. Add fields as a new action, \
                 and new vectors at the end",
                was["name"]
            );
        }
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}

/// `Action::MODULES` is what a `PauseModule` proposal may name, so it has
/// to hold the module of every action; and a hex string is accepted where
/// a proposal carries bytes, as a web form sends them.
#[test]
fn every_action_module_is_listed_and_bytes_read_from_hex() {
    for (name, action) in vectors() {
        assert!(Action::MODULES.contains(&action.module()), "{name}");
    }
    let kind: keel_actions::ProposalKind = serde_json::from_str(
        r#"{"SetTokenContract":{"asset":"ETH.USDT","contract":"dac17f958d2ee523a2206206994597c13d831ec7"}}"#,
    )
    .unwrap();
    assert!(matches!(
        kind,
        keel_actions::ProposalKind::SetTokenContract { contract, .. } if contract.len() == 20 && contract[0] == 0xda
    ));
}
