//! The complete action set, grouped by module. Every variant is applied by
//! `keel-vm`; this file is the wire contract for the SDK, RPC and observers.

use borsh::{BorshDeserialize, BorshSerialize};
use keel_crypto::Hash32;
use keel_types::{Address, Amount, Asset, OrderId, OrderType, PairConfig, Side};
use serde::{Deserialize, Serialize};

pub type OfferId = u64;
pub type TradeId = u64;
pub type ProposalId = u64;
pub type OutboundId = u64;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub enum Action {
    // ---- tokens
    Transfer(Transfer),
    // ---- markets
    PlaceOrder(PlaceOrder),
    CancelOrder {
        order_id: OrderId,
    },
    /// Signed two-sided quote from the house maker (or any account holding
    /// a `swap_pool`-style inventory the pair config names as house party).
    HouseQuote(HouseQuote),
    // ---- budgets
    BuyBudget {
        actions: u64,
    },
    // ---- P2P offers and trades
    CreateOffer(OfferSpec),
    UpdateOffer {
        offer_id: OfferId,
        spec: OfferSpec,
    },
    PauseOffer {
        offer_id: OfferId,
        paused: bool,
    },
    CloseOffer {
        offer_id: OfferId,
    },
    StartTrade(StartTrade),
    MarkPaid {
        trade_id: TradeId,
        #[serde(with = "crate::hex32::option")]
        proof_hash: Option<Hash32>,
    },
    ReleaseTrade {
        trade_id: TradeId,
    },
    CancelTrade {
        trade_id: TradeId,
    },
    OpenDispute {
        trade_id: TradeId,
        #[serde(with = "crate::hex32")]
        evidence_hash: Hash32,
    },
    SubmitEvidence {
        trade_id: TradeId,
        #[serde(with = "crate::hex32")]
        evidence_hash: Hash32,
    },
    RuleDispute {
        trade_id: TradeId,
        ruling: Ruling,
    },
    // ---- vaults (cross-chain custody)
    RequestDepositAddress {
        chain: Chain,
    },
    ObserveDeposit(DepositObservation),
    ObserveOutbound(OutboundObservation),
    ReportNetworkFee {
        chain: Chain,
        fee_rate: u64,
    },
    Withdraw(Withdraw),
    RegisterVault(VaultRegistration),
    // ---- stablecoin
    MintStable {
        asset: Asset,
        amount: Amount,
    },
    BurnStable {
        asset: Asset,
        amount: Amount,
    },
    // ---- staking
    Bond(Bond),
    Unbond {
        role: Role,
        amount: Amount,
    },
    Delegate {
        validator: Address,
        amount: Amount,
    },
    Undelegate {
        validator: Address,
        amount: Amount,
    },
    ClaimRewards,
    // ---- governance
    Propose(Proposal),
    Vote {
        proposal_id: ProposalId,
        choice: VoteChoice,
    },
    ExecuteProposal {
        proposal_id: ProposalId,
    },
    // ---- attestations (KYC tiers etc.) by governance-registered attesters
    Attest {
        subject: Address,
        tier: u8,
        expires_at: u64,
    },
    // ---- action capacity by locking KEEL (Tron energy model, 2026-09-08)
    /// Lock KEEL from the deposit account; grants `per_locked_keel_per_day`
    /// actions per whole KEEL per day on top of the free budget.
    LockBudget {
        amount: Amount,
    },
    /// Queue KEEL to return to the deposit account after `unlock_delay_secs`.
    UnlockBudget {
        amount: Amount,
    },
    // ---- session keys (2026-09-09, non-custodial wallets): a
    // scope-limited key a site may hold so trading needs no popup per click.
    /// Signed by the principal. `scope` is a bitset (`session_scope`);
    /// `expires_at` is block time in seconds.
    AuthorizeSessionKey {
        key: Address,
        scope: u32,
        expires_at: u64,
    },
    /// By the principal or the session key itself.
    RevokeSessionKey {
        key: Address,
    },
    // ---- Lightning (2026-09-10): per-observer hot pools next to the
    // cold vault. All limits are chain params (backoffice-editable).
    /// Observer registers (or rotates) its Lightning node id (33-byte
    /// compressed secp256k1 pubkey); invoices it issues must be signed by it.
    RegisterLightningNode {
        node_id: Vec<u8>,
    },
    /// Observer reports a settled deposit invoice it issued: the preimage
    /// proves settlement, the description binds the owner.
    ObserveLightningDeposit(LightningDepositObservation),
    /// Observer assigned to a Lightning payout reports the result.
    ObserveLightningPayout {
        outbound_id: OutboundId,
        preimage: Option<Hash32>,
        fee_paid_msat: u64,
        success: bool,
    },
    /// Observer moves vault BTC into its Lightning pool: a normal outbound
    /// from the vault to the observer's on-chain Lightning wallet.
    FundLightningPool {
        amount: Amount,
        to: String,
    },
    /// Observer announces the on-chain tx that returns pool BTC to the
    /// vault (the tx is then observed as a normal deposit to index 0).
    AnnounceLightningSweep {
        tx_hash: Hash32,
        amount: Amount,
    },
    /// A client's (attester's) retail fees on top of the protocol fee,
    /// paid to the client by the accounts it attested; capped by
    /// governance (`clients.*` parameters).
    SetClientFee(ClientFee),
    // ---- custody (client-owned vaults, docs/models.md Model A)
    /// A client (attester) registers or rotates its own vault on a chain.
    /// Deposits to its addresses are credited as custody balances; its
    /// withdrawals are signed by the client's own signer at `signer_url`.
    RegisterCustodyVault(CustodyVaultRegistration),
    /// Ask for a deposit address inside `custodian`'s vault. The signer is
    /// the custodian itself or an account it attested.
    RequestCustodyAddress {
        chain: Chain,
        custodian: Address,
        /// The account the address is for, when the custodian asks on
        /// behalf of one it attested; `None` means the signer's own. With
        /// this, `Attest` and `on_behalf_of` transfers, a custodial client
        /// needs no key of its users at all.
        #[serde(default)]
        owner: Option<Address>,
    },
    /// Observer attests a deposit that landed on a custody vault address.
    ObserveCustodyDeposit {
        custodian: Address,
        observation: DepositObservation,
    },
    /// Withdraw from a custody balance through the custodian's vault.
    WithdrawCustody(Withdraw),
    /// Move a balance between a client's custody and the network vault
    /// against the custodian's own floats, in one ledger posting and with
    /// no external transaction (docs/models.md, "The float swap").
    SwapCustody(CustodySwap),
    /// The offer owner names the bonded arbitrator(s) a taker accepts by
    /// taking the offer (docs/how-it-works.md §12); empty clears the list.
    SetOfferArbitrators {
        offer_id: OfferId,
        arbitrators: Vec<Address>,
    },
    /// The taker of a trade whose offer named several arbitrators picks
    /// one before marking the trade paid.
    ChooseArbitrator {
        trade_id: TradeId,
        arbitrator: Address,
    },
    /// A custodial client rotates its vault on a chain to a fresh key of
    /// its own (docs/models.md): new addresses for every account; the old
    /// generation keeps crediting and paying out until it is retired.
    RotateCustodyVault(CustodyRotation),
    /// Drop a scheduled rotation before its activation height.
    CancelCustodyRotation {
        chain: Chain,
    },
    /// An observer reports a draining generation empty (the quorum retires
    /// it once its grace is over); the custodian may retire it itself then.
    RetireCustodyGeneration {
        chain: Chain,
        custodian: Address,
        gen: u64,
    },
    // ---- liquidity (the pooled house-maker inventory)
    /// Fund the house maker's pool with `amount` of `asset`; mints pool
    /// shares at the pool's USD value (last fill on `<ASSET>-USDT`).
    DepositLiquidity {
        asset: Asset,
        amount: Amount,
    },
    /// Burn `shares`; the pro-rata slice of every pool asset is released
    /// to the depositor after `liquidity.withdraw_delay_blocks`.
    WithdrawLiquidity {
        shares: u128,
    },
    // ---- recovery (coins at a deposit address the chain cannot credit)
    /// The owner of a deposit index (or its custodian) asks the observers
    /// to move what sits at the address on an unserved network or in an
    /// unlisted token to an address of their own.
    RequestRecovery(RecoveryRequest),
    /// Observer: the recovery transaction and its outcome.
    ObserveRecovery(RecoveryObservation),
    /// Redeem USDT into one chain's dollar stablecoin and withdraw it in
    /// one step (2026-11-15): the user never handles the reserve asset.
    WithdrawStable(WithdrawStable),
    // ---- client plans (2026-11-21)
    /// A client (attester) buys a plan period at `tier` (1-based). Its
    /// locked KEEL must meet the tier; the fee is taken in the stable
    /// asset and the period starts in this block. Buying a higher tier
    /// while a period runs upgrades it.
    BuyPlan {
        tier: u8,
    },
    /// The tier the client's plan renews at when its period ends; 0 stops
    /// renewal.
    SetPlanRenewal {
        tier: u8,
    },
    /// Move a custody balance from one account to another inside the same
    /// client's custody (docs/models.md, "Transfers inside custody"). One
    /// ledger posting; the client's vault backs the same total.
    TransferCustody(CustodyTransfer),
    /// Withdraw unified USDT from a custody balance on the network the
    /// user picks (`via`): it is redeemed into that network's USDT out of
    /// the custodian's own vault and paid out in one step.
    WithdrawCustodyStable(WithdrawStable),
    /// The custodian pays out of an account in its custody, in one
    /// action: what `WithdrawCustody` (or, for `USDT`, with `via` naming
    /// the network, `WithdrawCustodyStable`) does when the account signs
    /// for itself. For accounts nobody holds a key for.
    WithdrawCustodyFor {
        owner: Address,
        asset: Asset,
        /// The network's USDT to pay on, when `asset` is the unified USDT.
        #[serde(default)]
        via: Option<Asset>,
        to: String,
        amount: Amount,
        /// The client's own withdrawal fee, charged to `owner` on top of
        /// `amount` and paid to an account in the client's custody, in
        /// the same posting as the payout is queued.
        #[serde(default)]
        fee: Option<CustodyFee>,
    },
    /// A custodian chooses how deposits to the accounts in its custody
    /// are credited. With `hold_deposits`, a deposit lands on hold, not
    /// spendable, until the custodian releases it (`ReleaseCustodyHold`):
    /// time to screen it first.
    SetCustodyOptions {
        hold_deposits: bool,
    },
    /// The custodian releases `amount` of `asset` held for `owner`: to
    /// the owner's custody balance, or to another account in its custody
    /// (`to`) when the deposit is not to be spent by the owner.
    ReleaseCustodyHold {
        owner: Address,
        asset: Asset,
        amount: Amount,
        #[serde(default)]
        to: Option<Address>,
    },
    /// A client registers its vaults on several chains in one action:
    /// what `RegisterCustodyVault` does, for each entry, all or none.
    RegisterCustodyVaults(Vec<CustodyVaultRegistration>),
    /// A client rotates its vaults on several chains to fresh keys in one
    /// action: what `RotateCustodyVault` does, for each entry, all or none.
    RotateCustodyVaults(Vec<CustodyRotation>),
    /// A client sets the public profile it is listed under: a name no
    /// other client holds, and optionally its website and a logo.
    SetClientProfile(ClientProfile),
    /// An observer relays Bitcoin block headers to the light client. They
    /// extend its tip, or replace its newest blocks with a branch that
    /// carries more work. The chain checks every header itself, so this
    /// needs no quorum: one honest relayer keeps the view current.
    RelayBtcHeaders {
        headers: Vec<Vec<u8>>,
    },
    /// An observer hands in proof that a validator signed two conflicting
    /// consensus votes in one view. The proof is two signatures of the
    /// validator's own consensus key, so the chain checks it alone.
    ReportConsensusFault {
        #[serde(deserialize_with = "crate::hexbytes::deserialize")]
        evidence: Vec<u8>,
    },
    /// A jailed validator returns to the candidate set once its jail term
    /// is over.
    Unjail,
    /// A bonded account answers for an observer with its own bonds
    /// (`back: true`): what the observer is slashed for, the backer is
    /// slashed for. This is how an observer's key can live on a server
    /// while the bond behind it stays with a key that does not. `back:
    /// false` ends it, once the observer no longer holds a seat.
    BackObserver {
        observer: Address,
        back: bool,
    },
}

/// How a client presents itself. The name is unique among clients; the
/// website is a bare host name (`exchange.example`), which the client
/// proves by serving its address at `/.well-known/keel.txt` there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct ClientProfile {
    pub name: String,
    #[serde(default)]
    pub website: String,
    /// An `https://` link to an image; empty for none.
    #[serde(default)]
    pub logo: String,
}

/// Retail fee schedule of a client, in basis points of the amount.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct ClientFee {
    pub p2p_bps: u32,
    pub taker_bps: u32,
    pub withdraw_bps: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct LightningDepositObservation {
    /// The BOLT11 invoice string the observer issued.
    pub invoice: String,
    #[serde(with = "crate::hex32")]
    pub preimage: Hash32,
    /// Amount actually received, in millisatoshis.
    pub amount_msat: u64,
}

/// Session scope bits. Anything not listed can never be signed by a
/// session key: transfers, withdrawals, escrow release/cancel/start,
/// budget locks, staking, governance, session management.
pub mod session_scope {
    /// PlaceOrder, CancelOrder, HouseQuote.
    pub const MARKETS: u32 = 1;
    /// CreateOffer, UpdateOffer, PauseOffer, CloseOffer, MarkPaid.
    pub const P2P_MANAGE: u32 = 2;
    /// A client's day-to-day operations, for the service that runs them:
    /// Attest, RequestCustodyAddress, TransferCustody, SwapCustody,
    /// ReleaseCustodyHold. The key
    /// has its own nonce, so the service never competes with the operator
    /// key used in Harbor or the CLI. Unlike the two scopes above this one
    /// moves balances, inside the client's own custody; a wallet never
    /// grants it to a site.
    pub const CLIENT_OPS: u32 = 4;
    /// A client's payouts, for the service that sends them:
    /// WithdrawCustodyFor. Separate from `CLIENT_OPS` because this is the
    /// one that sends coins out of the client's vault; the operator
    /// decides which key, if any, may do it.
    pub const CLIENT_PAYOUTS: u32 = 8;
    pub const ALL: u32 = MARKETS | P2P_MANAGE | CLIENT_OPS | CLIENT_PAYOUTS;
}

impl Action {
    /// The scope bit a session key needs to sign this action; `None` when
    /// no session key may ever sign it.
    pub fn session_scope(&self) -> Option<u32> {
        match self {
            Action::PlaceOrder(_) | Action::CancelOrder { .. } | Action::HouseQuote(_) => {
                Some(session_scope::MARKETS)
            }
            Action::CreateOffer(_)
            | Action::UpdateOffer { .. }
            | Action::PauseOffer { .. }
            | Action::CloseOffer { .. }
            | Action::MarkPaid { .. } => Some(session_scope::P2P_MANAGE),
            Action::Attest { .. }
            | Action::RequestCustodyAddress { .. }
            | Action::TransferCustody(_)
            | Action::SwapCustody(_)
            | Action::ReleaseCustodyHold { .. } => Some(session_scope::CLIENT_OPS),
            Action::WithdrawCustodyFor { .. } => Some(session_scope::CLIENT_PAYOUTS),
            _ => None,
        }
    }

    /// Cancels get the wider budget so a capped address can always unwind.
    pub fn is_cancel(&self) -> bool {
        matches!(
            self,
            Action::CancelOrder { .. } | Action::CloseOffer { .. } | Action::CancelTrade { .. }
        )
    }

    /// Actions only bonded observers may submit; they are budget-free.
    pub fn is_observer_action(&self) -> bool {
        matches!(
            self,
            Action::ObserveDeposit(_)
                | Action::ObserveOutbound(_)
                | Action::ReportNetworkFee { .. }
                | Action::RegisterVault(_)
                | Action::RegisterLightningNode { .. }
                | Action::ObserveLightningDeposit(_)
                | Action::ObserveLightningPayout { .. }
                | Action::FundLightningPool { .. }
                | Action::AnnounceLightningSweep { .. }
                | Action::ObserveCustodyDeposit { .. }
                | Action::ObserveRecovery(_)
                | Action::RelayBtcHeaders { .. }
                | Action::ReportConsensusFault { .. }
        )
    }

    /// Every name `module` returns: what a `PauseModule` proposal may name.
    pub const MODULES: &'static [&'static str] = &[
        "arbitration",
        "attest",
        "budgets",
        "clients",
        "custody",
        "disputes",
        "gov",
        "lightning",
        "liquidity",
        "market_p2p",
        "markets",
        "pools",
        "recovery",
        "sessions",
        "stable",
        "staking",
        "tokens",
        "vaults",
    ];

    pub fn module(&self) -> &'static str {
        match self {
            Action::Transfer(_) => "tokens",
            Action::PlaceOrder(_) | Action::CancelOrder { .. } | Action::HouseQuote(_) => "markets",
            Action::BuyBudget { .. } | Action::LockBudget { .. } | Action::UnlockBudget { .. } => {
                "budgets"
            }
            Action::AuthorizeSessionKey { .. } | Action::RevokeSessionKey { .. } => "sessions",
            Action::RegisterLightningNode { .. }
            | Action::ObserveLightningDeposit(_)
            | Action::ObserveLightningPayout { .. }
            | Action::FundLightningPool { .. }
            | Action::AnnounceLightningSweep { .. } => "lightning",
            Action::CreateOffer(_)
            | Action::UpdateOffer { .. }
            | Action::PauseOffer { .. }
            | Action::CloseOffer { .. }
            | Action::StartTrade(_)
            | Action::MarkPaid { .. }
            | Action::ReleaseTrade { .. }
            | Action::CancelTrade { .. } => "market_p2p",
            Action::OpenDispute { .. }
            | Action::SubmitEvidence { .. }
            | Action::RuleDispute { .. } => "disputes",
            Action::RequestDepositAddress { .. }
            | Action::ObserveDeposit(_)
            | Action::ObserveOutbound(_)
            | Action::ReportNetworkFee { .. }
            | Action::Withdraw(_)
            | Action::RegisterVault(_)
            | Action::RelayBtcHeaders { .. } => "vaults",
            Action::MintStable { .. } | Action::BurnStable { .. } => "stable",
            Action::Bond(_)
            | Action::Unbond { .. }
            | Action::Delegate { .. }
            | Action::Undelegate { .. }
            | Action::ClaimRewards
            | Action::ReportConsensusFault { .. }
            | Action::Unjail
            | Action::BackObserver { .. } => "staking",
            Action::Propose(_) | Action::Vote { .. } | Action::ExecuteProposal { .. } => "gov",
            Action::Attest { .. } => "attest",
            Action::SetClientFee(_)
            | Action::BuyPlan { .. }
            | Action::SetPlanRenewal { .. }
            | Action::SetClientProfile(_) => "clients",
            Action::RegisterCustodyVault(_)
            | Action::RequestCustodyAddress { .. }
            | Action::ObserveCustodyDeposit { .. }
            | Action::WithdrawCustody(_)
            | Action::SwapCustody(_)
            | Action::TransferCustody(_)
            | Action::WithdrawCustodyStable(_)
            | Action::WithdrawCustodyFor { .. }
            | Action::RegisterCustodyVaults(_)
            | Action::SetCustodyOptions { .. }
            | Action::ReleaseCustodyHold { .. } => "custody",
            Action::SetOfferArbitrators { .. } | Action::ChooseArbitrator { .. } => "arbitration",
            Action::RotateCustodyVault(_)
            | Action::RotateCustodyVaults(_)
            | Action::CancelCustodyRotation { .. }
            | Action::RetireCustodyGeneration { .. } => "pools",
            Action::DepositLiquidity { .. } | Action::WithdrawLiquidity { .. } => "liquidity",
            Action::RequestRecovery(_) | Action::ObserveRecovery(_) => "recovery",
            Action::WithdrawStable(_) => "stable",
        }
    }
}

// ---------------- tokens ----------------

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct Transfer {
    pub to: Address,
    pub asset: Asset,
    pub amount: Amount,
    pub memo: Option<String>,
}

// ---------------- markets ----------------

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct PlaceOrder {
    pub pair: String,
    pub side: Side,
    pub order_type: OrderType,
    pub price: Option<Amount>,
    pub quantity: Option<Amount>,
    /// Market buy by quote budget ("spend this much quote").
    pub quote_budget: Option<Amount>,
    /// Client reference echoed in events; not unique on chain.
    pub client_id: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct HouseQuote {
    pub pair: String,
    /// (price, size) the house is willing to BUY base at.
    pub bid: Option<(Amount, Amount)>,
    /// (price, size) the house is willing to SELL base at.
    pub ask: Option<(Amount, Amount)>,
    /// Block height after which the quote is void.
    pub valid_until: u64,
}

// ---------------- P2P offers and trades ----------------

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct OfferSpec {
    pub side: Side,
    /// The crypto asset offered (sell) or wanted (buy).
    pub asset: Asset,
    pub fiat_currency: String,
    pub payment_method: String,
    /// Margin over the oracle spot in basis points (may be negative).
    pub margin_bps: i32,
    /// Fixed fiat price per whole asset unit, in fiat minor units, if the
    /// maker does not want to float on the oracle.
    pub fixed_price: Option<Amount>,
    pub min_amount: Amount,
    pub max_amount: Amount,
    /// Seconds the buyer has to pay after the trade starts.
    pub payment_window_secs: u32,
    pub country: Option<String>,
    /// Minimum attestation tier the counterparty must hold.
    pub min_tier: u8,
    pub terms: String,
    /// Hash of the encrypted payment instructions kept off chain.
    #[serde(with = "crate::hex32")]
    pub instructions_hash: Hash32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct StartTrade {
    pub offer_id: OfferId,
    /// Crypto amount in smallest units.
    pub amount: Amount,
    /// Fiat amount in minor units the taker will pay/receive; the VM checks
    /// it against the offer's price at start.
    pub fiat_amount: Amount,
    /// Hash of the taker's encrypted contact/instructions blob.
    #[serde(with = "crate::hex32")]
    pub instructions_hash: Hash32,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
pub enum Ruling {
    WinsSeller,
    WinsBuyer,
    /// Buyer receives `buyer_bps` of the escrow, seller the rest.
    Split {
        buyer_bps: u16,
    },
}

// ---------------- vaults ----------------

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
)]
pub enum Chain {
    Bitcoin,
    Ethereum,
    Tron,
    /// BNB Smart Chain (2026-11-11): an EVM chain watched by attestation
    /// only (no light client). It shares Ethereum's key path, so an
    /// account's deposit address is the same string on both.
    Bsc,
    /// Solana (2026-11-11): Ed25519 keys (a 32-byte vault key signed by
    /// FROST, not CGGMP21), attestation only, SOL and SPL tokens (USDC).
    Solana,
}

impl Chain {
    /// Every supported chain, in enum order.
    pub const ALL: [Chain; 5] = [
        Chain::Bitcoin,
        Chain::Ethereum,
        Chain::Tron,
        Chain::Bsc,
        Chain::Solana,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Chain::Bitcoin => "BTC",
            Chain::Ethereum => "ETH",
            Chain::Tron => "TRON",
            Chain::Bsc => "BSC",
            Chain::Solana => "SOL",
        }
    }

    pub fn parse(s: &str) -> Option<Chain> {
        match s {
            "BTC" => Some(Chain::Bitcoin),
            "ETH" => Some(Chain::Ethereum),
            "TRON" => Some(Chain::Tron),
            "BSC" => Some(Chain::Bsc),
            "SOL" => Some(Chain::Solana),
            _ => None,
        }
    }

    /// Confirmation depth before a deposit may be credited (inherited from
    /// the custody gateway; governance can raise it). BSC shares the
    /// Ethereum depth (`confirmations_eth`): its 3-second blocks make 12
    /// of them about forty seconds, past fast finality.
    pub fn default_confirmations(self) -> u32 {
        match self {
            Chain::Bitcoin => 2,
            Chain::Ethereum | Chain::Bsc => 12,
            // Slots. Observers report Solana transactions at `finalized`
            // commitment, which already lies ~32 slots behind the tip;
            // the chain's own depth check shares `confirmations_tron`.
            Chain::Tron | Chain::Solana => 19,
        }
    }

    /// Whether non-observer validators can verify a light-client proof.
    pub fn has_light_client(self) -> bool {
        matches!(self, Chain::Bitcoin | Chain::Ethereum)
    }

    /// Ethereum-compatible chains: 20-byte keccak addresses, EIP-1559
    /// transactions, ERC-20 tokens.
    pub fn is_evm(self) -> bool {
        matches!(self, Chain::Ethereum | Chain::Bsc)
    }

    /// Chains whose vault key is Ed25519 (32 bytes, signed by FROST)
    /// rather than secp256k1 (33 bytes compressed, signed by CGGMP21).
    pub fn is_ed25519(self) -> bool {
        matches!(self, Chain::Solana)
    }

    /// Length of a vault public key on this chain.
    pub fn key_length(self) -> usize {
        if self.is_ed25519() {
            32
        } else {
            33
        }
    }

    /// The chain whose key path and deposit indexes this chain shares, so
    /// one account has one address across the family. Every EVM chain
    /// maps to Ethereum; the others stand alone.
    pub fn address_family(self) -> Chain {
        match self {
            Chain::Bsc => Chain::Ethereum,
            other => other,
        }
    }
}

/// Light-client evidence carried with an observation. Verified by
/// `keel-lc-btc` / `keel-lc-eth`; `None` for attestation-only chains.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub enum Proof {
    None,
    /// Raw 80-byte headers from the confirmed block onward plus a partial
    /// merkle tree proving the txid is in the first header.
    Bitcoin {
        headers: Vec<Vec<u8>>,
        merkle_proof: Vec<u8>,
        tx_index: u32,
    },
    /// Finalized beacon header + execution receipt proof (opaque bytes for
    /// the eth light-client crate).
    Ethereum {
        proof: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct DepositObservation {
    pub chain: Chain,
    pub asset: Asset,
    #[serde(with = "crate::hex32")]
    pub tx_hash: Hash32,
    /// Output index (BTC) or log index (EVM/Tron).
    pub index: u32,
    /// Deposit-address index the funds landed on (maps to an owner on chain).
    pub deposit_index: u64,
    pub amount: Amount,
    /// Height of the external block containing the tx.
    pub external_height: u64,
    /// Current tip height on the observer's node (for depth).
    pub tip_height: u64,
    pub proof: Proof,
    /// The transaction id as the external chain writes it, when it is not
    /// the hex of `tx_hash`: a Solana signature (base58, 64 bytes) whose
    /// SHA-256 is `tx_hash`. `None` on the chains whose id is a 32-byte
    /// hash. Bound into the attestation, so the observers must agree.
    pub external_tx: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct OutboundObservation {
    pub outbound_id: OutboundId,
    #[serde(with = "crate::hex32")]
    pub tx_hash: Hash32,
    pub external_height: u64,
    pub tip_height: u64,
    /// Network fee actually paid, in the chain's native smallest units.
    pub fee_paid: Amount,
    pub success: bool,
    /// The native transaction id when it is not the hex of `tx_hash`
    /// (Solana: the base58 signature).
    pub external_tx: Option<String>,
}

/// Redeem USDT and withdraw the proceeds (`WithdrawStable`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct WithdrawStable {
    /// The reserve asset to pay out in: which chain's USDT or USDC
    /// (`ETH.USDT`, `TRON.USDT`, `BSC.USDT`, `SOL.USDC`).
    pub via: Asset,
    /// Destination address on that asset's chain.
    pub to: String,
    /// USDT units to redeem. The rebalancing premium of `via`, if any, is
    /// charged on top.
    pub amount: Amount,
}

/// A recovery request (`RequestRecovery`, docs/deposits.md "Sent on the
/// wrong network").
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct RecoveryRequest {
    /// The address family: the vault whose deposit index the address is.
    pub chain: Chain,
    /// The EIP-155 id of an EVM network other than `chain` itself (the
    /// family shares one address); `None` = the coins are on `chain`.
    pub evm_chain_id: Option<u64>,
    /// Token contract or mint; `None` = the chain's native coin.
    pub token: Option<String>,
    /// Where to send them, on that network.
    pub to: String,
    /// Custody vault: whose index (`owner`) in which custodian's vault; the
    /// signer must be that custodian or one of its client members.
    pub custodian: Option<Address>,
    pub owner: Option<Address>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct RecoveryObservation {
    pub id: u64,
    #[serde(with = "crate::hex32")]
    pub tx_hash: Hash32,
    pub external_tx: Option<String>,
    /// What was moved, in the token's smallest units.
    pub amount: Amount,
    pub external_height: u64,
    pub tip_height: u64,
    pub success: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct Withdraw {
    pub asset: Asset,
    /// Destination address on the home chain, as a string in that chain's
    /// canonical form.
    pub to: String,
    pub amount: Amount,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct VaultRegistration {
    pub chain: Chain,
    pub epoch: u64,
    /// Compressed secp256k1 (33 bytes) or ed25519 (32 bytes) vault key.
    #[serde(deserialize_with = "crate::hexbytes::deserialize")]
    pub public_key: Vec<u8>,
    /// Chain code for non-hardened child derivation (secp256k1 vaults).
    #[serde(with = "crate::hex32::option")]
    pub chain_code: Option<[u8; 32]>,
    /// Observer-signers holding shares of this key.
    pub signers: Vec<Address>,
    pub threshold: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct CustodyVaultRegistration {
    pub chain: Chain,
    /// Bumped on every rotation; the highest epoch is the active vault.
    pub epoch: u64,
    /// Compressed secp256k1 vault key (33 bytes).
    #[serde(deserialize_with = "crate::hexbytes::deserialize")]
    pub public_key: Vec<u8>,
    #[serde(with = "crate::hex32::option")]
    pub chain_code: Option<[u8; 32]>,
    /// The client's signing service (`keel-tss serve` or a compatible
    /// `POST /sign`), reachable by the observers that build its batches.
    pub signer_url: String,
}

/// A fresh key for a custody vault (`RotateCustodyVault`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct CustodyRotation {
    pub chain: Chain,
    /// Compressed secp256k1 key of the new generation (33 bytes).
    #[serde(deserialize_with = "crate::hexbytes::deserialize")]
    pub public_key: Vec<u8>,
    #[serde(with = "crate::hex32")]
    pub chain_code: [u8; 32],
    /// The new key's signer; the old generation's signer keeps serving it.
    /// Generations are separate pools: nothing is ever moved from the old
    /// key to the new one.
    pub signer_url: String,
    /// Activate at this height instead of at once.
    pub activate_at: Option<u64>,
}

/// Which side of the custodian's floats a swap moves the balance to.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum SwapSide {
    /// `custody` -> `deposit`: the account enters the chain's market, its
    /// coins now backed by the network vault.
    Deposit,
    /// `deposit` -> `custody`: back into the client's own vault.
    Custody,
}

/// Swap an account's balance between its custodian's vault and the network
/// vault. The custodian's own balance on the other side covers it:
///
/// ```text
/// to Deposit   owner custody -X, custodian custody +X,
///              custodian deposit -X, owner deposit +X
/// to Custody   the four legs reversed
/// ```
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct CustodySwap {
    pub asset: Asset,
    pub amount: Amount,
    pub to: SwapSide,
    /// The custodian may sign for a member account (transparent mode);
    /// `None` means the signer's own balance moves.
    pub on_behalf_of: Option<Address>,
}

/// Custody balances moving from one account to others of the same
/// custodian. This is how a custodial client posts its own users' trades
/// on chain: the seller's balance to an escrow account of the client's,
/// and from there to the buyer on release or back to the seller on cancel.
/// The legs are one ledger posting: a release that pays the buyer, the
/// fee account and a referrer either happens whole or not at all. Legs
/// may be paid from different accounts (`CustodyLeg::from`), so an
/// exchange between two users is one posting as well.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct CustodyTransfer {
    /// 1 to `MAX_CUSTODY_LEGS` payments out of the sender's balance.
    pub legs: Vec<CustodyLeg>,
    /// The custodian may sign for a member account; `None` means the
    /// signer's own balance moves.
    pub on_behalf_of: Option<Address>,
    /// The client's own reference (a trade id, a leg), echoed in the event.
    pub memo: Option<String>,
}

/// A fee a custodian charges an account in its custody.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct CustodyFee {
    pub to: Address,
    pub amount: Amount,
}

/// One payment of a `CustodyTransfer`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct CustodyLeg {
    /// The account this leg is paid from. `None`: the transfer's sender
    /// (`on_behalf_of`, else the signer). Naming another account makes
    /// the transfer debit several accounts at once, which only their
    /// custodian can sign.
    #[serde(default)]
    pub from: Option<Address>,
    pub to: Address,
    pub asset: Asset,
    pub amount: Amount,
}

/// Most legs one `CustodyTransfer` carries.
pub const MAX_CUSTODY_LEGS: usize = 16;

// ---------------- staking ----------------

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
)]
pub enum Role {
    Validator,
    Observer,
    Arbitrator,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct Bond {
    pub role: Role,
    pub amount: Amount,
    /// ed25519 consensus key for validators (may equal the account key).
    #[serde(with = "crate::hex32::option")]
    pub consensus_key: Option<[u8; 32]>,
}

// ---------------- governance ----------------

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct Proposal {
    pub title: String,
    pub description: String,
    pub kind: ProposalKind,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub enum ProposalKind {
    /// Numeric parameter change; keys are listed in `keel_vm::params`.
    ParamChange {
        key: String,
        value: u128,
    },
    ListPair(PairConfig),
    DelistPair {
        symbol: String,
    },
    RegisterAsset {
        asset: Asset,
        decimals: u32,
    },
    TreasurySpend {
        to: Address,
        asset: Asset,
        amount: Amount,
    },
    SoftwareUpgrade {
        version: String,
        height: u64,
    },
    SetArbitrators {
        members: Vec<Address>,
    },
    SetAttesters {
        members: Vec<Address>,
    },
    SetObservers {
        members: Vec<Address>,
        threshold: u32,
    },
    /// Stablecoin basket membership and cap per reserve asset.
    SetStableBasket {
        asset: Asset,
        cap: Amount,
        enabled: bool,
    },
    PauseModule {
        module: String,
        until_height: u64,
    },
    Text,
    /// Trusted Bitcoin header checkpoint the SPV verifier extends from.
    SetBtcCheckpoint(BtcCheckpoint),
    /// Ethereum sync-committee bootstrap for the light client.
    SetEthCheckpoint(EthCheckpoint),
    /// ERC-20 / TRC-20 contract behind a vault asset (20 bytes).
    SetTokenContract {
        asset: Asset,
        #[serde(deserialize_with = "crate::hexbytes::deserialize")]
        contract: Vec<u8>,
    },
    /// Bar an address from ruling any dispute, named or fallback.
    BanArbitrator {
        member: Address,
    },
    /// Burn `bps` of every bond `who` holds, for a fault the chain cannot
    /// see by itself (an observer that attested what never happened, an
    /// arbitrator that ruled against the evidence). A validator is jailed
    /// and an observer or arbitrator loses its seat.
    Slash {
        who: Address,
        bps: u32,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct BtcCheckpoint {
    /// 0 mainnet, 1 testnet, 2 signet, 3 regtest.
    pub network: u8,
    pub height: u64,
    /// 80-byte header at `height`.
    #[serde(deserialize_with = "crate::hexbytes::deserialize")]
    pub header: Vec<u8>,
    /// Timestamp of the first block of the retarget period containing
    /// `height` (needed to check the next retarget).
    pub period_start_time: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct EthCheckpoint {
    pub period: u64,
    #[serde(with = "crate::hex32")]
    pub committee_root: [u8; 32],
    #[serde(with = "crate::hex32::option")]
    pub next_committee_root: Option<[u8; 32]>,
    #[serde(with = "crate::hex32")]
    pub genesis_validators_root: [u8; 32],
    pub fork_version: [u8; 4],
    pub committee_size: u32,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
pub enum VoteChoice {
    Yes,
    No,
    Abstain,
    /// No with veto: enough of these burns the deposit.
    Veto,
}
