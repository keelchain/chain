use crate::{modules::*, params::Params};
use borsh::{BorshDeserialize, BorshSerialize};
use keel_actions::Budget;
use keel_crypto::{sha256, Hash32};
use keel_ledger::Ledger;
use keel_types::Address;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Per-address bookkeeping outside the ledger.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub struct AccountMeta {
    pub nonce: u64,
    pub budget: Budget,
    /// Highest attestation tier held (0 = none).
    pub tier: u8,
    pub tier_expires_at: u64,
}

/// The whole chain state. Serializable so a snapshot is one borsh blob
/// and the state hash is one sha256 over it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct State {
    pub chain_id: u32,
    pub height: u64,
    pub timestamp: u64,
    pub params: Params,
    pub accounts: BTreeMap<Address, AccountMeta>,
    pub ledger: Ledger,
    pub tokens: tokens::TokensState,
    pub markets: markets::MarketsState,
    pub p2p: p2p::P2pState,
    pub disputes: disputes::DisputesState,
    pub vaults: vaults::VaultsState,
    pub stable: stable::StableState,
    pub staking: staking::StakingState,
    pub gov: gov::GovState,
    pub attest: attest::AttestState,
    pub budgets: budgets::BudgetsState,
    pub sessions: sessions::SessionsState,
    pub lightning: lightning::LightningState,
    /// Module name -> height until which it is paused.
    pub paused: BTreeMap<String, u64>,
    /// Account allowed to post house quotes for system-owned pairs.
    pub gov_house_operator: Option<Address>,
    /// Hash after the last applied block.
    pub last_hash: Hash32,
    /// Client (attester) retail fees, who attested whom, usage prices and
    /// the treasury buyback knobs. Appended in schema 2.
    pub clients: clients::ClientsState,
    /// Client-owned custody vaults (schema 3).
    pub custody: custody::CustodyState,
    /// Per-offer arbitration: named arbitrators, bindings, bans (schema 4).
    pub arbitration: arbitration::ArbitrationState,
    /// Custody vault generations and rotations (schema 5).
    pub pools: pools::PoolsState,
    /// The pooled house-maker inventory: depositors' shares, the
    /// high-water mark and pending withdrawals (schema 6).
    pub liquidity: liquidity::LiquidityState,
    /// Self-service recovery of coins sent to a deposit address on a
    /// network or in a token the chain does not credit (schema 8).
    pub recovery: recovery::RecoveryState,
    /// Governance-owned limits that were constants: the budget activation
    /// floor and fee, session, offer, dispute, proposal and memo caps
    /// (schema 9).
    pub limits: limits::LimitsState,
    /// What is minted after genesis: the block reward and the community
    /// reward, both capped (schema 10; reshaped 2026-11-16).
    pub rewards: rewards::RewardsState,
    /// Time-weighted reference prices per pair (schema 11).
    pub prices: prices::PricesState,
    /// USDT conversion on deposit and the rebalancing premium (schema 12).
    pub stable_conversion: stable::ConversionState,
    /// The newest Bitcoin headers the light client holds, kept so a relay
    /// can follow a reorganisation (schema 22).
    pub btc_tail: keel_lc_btc::Tail,
    /// Recorded validator sets, punished faults, jail terms and what each
    /// observer said about pending deposits (schema 22).
    pub faults: faults::FaultsState,
    /// What each network credited today against the daily deposit cap,
    /// and the deposits waiting for room (schema 22).
    pub deposit_caps: caps::DepositCapState,
}

/// A snapshot's payload: the Borsh bytes of each field of `State` under
/// the field's name. Fields are stored apart so that a layout change is a
/// change to one section: a migration step (`migrate.rs`) rewrites the
/// section it concerns and never has to know the rest of the state, and a
/// section a snapshot does not have (a module added since) starts empty.
pub type Sections = BTreeMap<String, Vec<u8>>;

/// `to_sections` / `from_sections` over every field of `State`. The field
/// list is destructured without `..`, so a field added to `State` and not
/// listed here does not compile.
macro_rules! state_sections {
    ($($field:ident),* $(,)?) => {
        impl State {
            pub fn to_sections(&self) -> Sections {
                let State { $($field),* } = self;
                let mut sections = Sections::new();
                $(
                    sections.insert(
                        stringify!($field).to_string(),
                        borsh::to_vec($field).unwrap_or_default(),
                    );
                )*
                sections
            }

            /// The state these sections hold, or `None` when one does not
            /// decode in this binary's layout or one is not a field of
            /// `State` at all. A missing section is the field's default.
            pub fn from_sections(mut sections: Sections) -> Option<State> {
                let state = State {
                    $(
                        $field: match sections.remove(stringify!($field)) {
                            Some(bytes) => BorshDeserialize::try_from_slice(&bytes).ok()?,
                            None => Default::default(),
                        },
                    )*
                };
                sections.is_empty().then_some(state)
            }
        }
    };
}

state_sections!(
    chain_id,
    height,
    timestamp,
    params,
    accounts,
    ledger,
    tokens,
    markets,
    p2p,
    disputes,
    vaults,
    stable,
    staking,
    gov,
    attest,
    budgets,
    sessions,
    lightning,
    paused,
    gov_house_operator,
    last_hash,
    clients,
    custody,
    arbitration,
    pools,
    liquidity,
    recovery,
    limits,
    rewards,
    prices,
    stable_conversion,
    btc_tail,
    faults,
    deposit_caps,
);

impl State {
    pub fn account(&mut self, address: Address) -> &mut AccountMeta {
        self.accounts.entry(address).or_default()
    }

    pub fn account_ref(&self, address: &Address) -> Option<&AccountMeta> {
        self.accounts.get(address)
    }

    pub fn is_paused(&self, module: &str) -> bool {
        self.paused
            .get(module)
            .is_some_and(|until| *until > self.height)
    }

    /// Full-state hash, O(state). Used for genesis, snapshots and audits;
    /// per-block agreement uses the incremental commitment in `apply.rs`.
    pub fn compute_hash(&self) -> Hash32 {
        let mut copy = self.clone();
        copy.last_hash = [0u8; 32];
        let bytes = borsh::to_vec(&copy).unwrap_or_default();
        sha256(&[b"keel-state-v1", &bytes])
    }

    /// Versioned snapshot: `b"KEEL" | u32 schema | borsh(sections)`, one
    /// section per field of `State`; see `migrate.rs` for the schema rules.
    pub fn snapshot(&self) -> Vec<u8> {
        crate::migrate::frame(&borsh::to_vec(&self.to_sections()).unwrap_or_default())
    }

    /// Loads a snapshot of any known schema (headerless bytes are schema 0)
    /// and upgrades it to the current layout.
    pub fn restore(bytes: &[u8]) -> Option<Self> {
        let (schema, payload) = crate::migrate::split(bytes);
        crate::migrate::upgrade(schema, payload)
    }
}
