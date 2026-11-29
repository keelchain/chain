use borsh::{BorshDeserialize, BorshSerialize};
use keel_ledger::LedgerError;
use keel_types::{Address, Amount, Asset};
use serde::{Deserialize, Serialize};

/// Why an action was refused. Stable codes; messages are for humans.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    thiserror::Error,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
pub enum VmError {
    #[error("bad signature")]
    BadSignature,
    #[error("wrong chain id")]
    WrongChain,
    #[error("bad nonce: expected {expected}, got {got}")]
    BadNonce { expected: u64, got: u64 },
    #[error("action budget exhausted")]
    BudgetExhausted,
    #[error("per-block action cap reached")]
    BlockCap,
    #[error("module {0} is paused")]
    Paused(String),
    #[error("not authorized")]
    Unauthorized,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("not enough funds")]
    NotEnoughFunds,
    #[error("ledger: {0}")]
    Ledger(String),
    #[error("unimplemented: {0}")]
    Unimplemented(String),
    /// The address holds less KEEL than `budget.activation_keel`, so its
    /// free budget is not usable yet (appended 2026-11-15).
    #[error("address holds less than the activation floor of {need} orcas")]
    NotActivated { need: u128 },
}

impl From<LedgerError> for VmError {
    fn from(e: LedgerError) -> Self {
        match e {
            LedgerError::NotEnoughFunds { .. } => VmError::NotEnoughFunds,
            other => VmError::Ledger(other.to_string()),
        }
    }
}

impl VmError {
    pub fn code(&self) -> &'static str {
        match self {
            VmError::BadSignature => "BAD_SIGNATURE",
            VmError::WrongChain => "WRONG_CHAIN",
            VmError::BadNonce { .. } => "BAD_NONCE",
            VmError::BudgetExhausted => "BUDGET_EXHAUSTED",
            VmError::BlockCap => "BLOCK_CAP",
            VmError::Paused(_) => "PAUSED",
            VmError::Unauthorized => "UNAUTHORIZED",
            VmError::NotFound(_) => "NOT_FOUND",
            VmError::Invalid(_) => "INVALID",
            VmError::NotEnoughFunds => "NOT_ENOUGH_FUNDS",
            VmError::Ledger(_) => "LEDGER",
            VmError::Unimplemented(_) => "UNIMPLEMENTED",
            VmError::NotActivated { .. } => "NOT_ACTIVATED",
        }
    }
}

/// Something a client may want to index. Kept small and flat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub enum Event {
    Transferred {
        from: Address,
        to: Address,
        asset: Asset,
        amount: Amount,
    },
    OrderAccepted {
        order_id: u64,
        owner: Address,
        pair: String,
        resting: Amount,
    },
    OrderFilled {
        order_id: u64,
        maker_order_id: Option<u64>,
        pair: String,
        price: Amount,
        quantity: Amount,
        quote: Amount,
        fee: Amount,
    },
    OrderCancelled {
        order_id: u64,
        released: Amount,
    },
    OrderRejected {
        pair: String,
        reason: String,
    },
    BudgetPurchased {
        owner: Address,
        actions: u64,
        paid: Amount,
    },
    BudgetLocked {
        owner: Address,
        amount: Amount,
        locked_total: Amount,
    },
    BudgetUnlockQueued {
        owner: Address,
        amount: Amount,
        ready_at: u64,
    },
    BudgetUnlocked {
        owner: Address,
        amount: Amount,
    },
    OfferCreated {
        offer_id: u64,
        owner: Address,
        /// The client the offer is listed under, if any.
        client: Option<Address>,
    },
    OfferUpdated {
        offer_id: u64,
    },
    OfferClosed {
        offer_id: u64,
    },
    TradeStarted {
        trade_id: u64,
        offer_id: u64,
        buyer: Address,
        seller: Address,
        amount: Amount,
    },
    TradePaid {
        trade_id: u64,
    },
    TradeReleased {
        trade_id: u64,
        to_buyer: Amount,
        fee: Amount,
    },
    TradeCancelled {
        trade_id: u64,
        by: Address,
    },
    DisputeOpened {
        trade_id: u64,
        by: Address,
    },
    DisputeRuled {
        trade_id: u64,
        buyer_amount: Amount,
        seller_amount: Amount,
    },
    DepositAddressAssigned {
        owner: Address,
        chain: String,
        index: u64,
    },
    DepositObserved {
        chain: String,
        tx_hash: String,
        votes: u32,
        /// The native transaction id when `tx_hash` is only its hash
        /// (Solana: the base58 signature).
        external_tx: Option<String>,
    },
    DepositCredited {
        owner: Address,
        asset: Asset,
        amount: Amount,
    },
    WithdrawalQueued {
        outbound_id: u64,
        owner: Address,
        asset: Asset,
        amount: Amount,
        to: String,
    },
    OutboundBatched {
        outbound_id: u64,
        chain: String,
    },
    OutboundConfirmed {
        outbound_id: u64,
        tx_hash: String,
        external_tx: Option<String>,
        /// Whose withdrawal it was, and the client whose vault paid it
        /// (`None`: the network vault), so the account's and the client's
        /// event feeds carry the end of a payout as well as its start.
        owner: Address,
        custodian: Option<Address>,
    },
    VaultRegistered {
        chain: String,
        epoch: u64,
    },
    StableMinted {
        owner: Address,
        from: Asset,
        amount: Amount,
    },
    StableBurned {
        owner: Address,
        into: Asset,
        amount: Amount,
    },
    Bonded {
        owner: Address,
        role: String,
        amount: Amount,
    },
    Unbonded {
        owner: Address,
        role: String,
        amount: Amount,
        at_height: u64,
    },
    Delegated {
        owner: Address,
        validator: Address,
        amount: Amount,
    },
    RewardsClaimed {
        owner: Address,
        asset: Asset,
        amount: Amount,
    },
    Slashed {
        owner: Address,
        amount: Amount,
        reason: String,
    },
    ProposalCreated {
        proposal_id: u64,
        proposer: Address,
    },
    Voted {
        proposal_id: u64,
        voter: Address,
        weight: Amount,
    },
    ProposalExecuted {
        proposal_id: u64,
        ok: bool,
    },
    ParamChanged {
        key: String,
        value: u128,
    },
    Attested {
        subject: Address,
        tier: u8,
    },
    EpochAdvanced {
        epoch: u64,
        validators: u32,
    },
    InvariantBreached {
        asset: Asset,
        reserves: Amount,
        liabilities: Amount,
    },
    Undelegated {
        owner: Address,
        validator: Address,
        amount: Amount,
        at_height: u64,
    },
    BondReleased {
        owner: Address,
        role: String,
        amount: Amount,
    },
    DepositHeld {
        owner: Address,
        asset: Asset,
        amount: Amount,
        release_height: u64,
    },
    DepositReleased {
        owner: Address,
        asset: Asset,
        amount: Amount,
    },
    OutboundFailed {
        outbound_id: u64,
        refunded: Amount,
        owner: Address,
        custodian: Option<Address>,
    },
    /// A client's retail fee, paid by one of its attested accounts into
    /// the client's deposit account (`flow`: p2p | taker | withdraw).
    ClientFeePaid {
        client: Address,
        payer: Address,
        asset: Asset,
        amount: Amount,
        flow: String,
    },
    /// A usage charge paid by a client for a service its account used
    /// (`kind`: address | outbound).
    UsageCharged {
        client: Address,
        asset: Asset,
        amount: Amount,
        kind: String,
    },
    /// The epoch buyback: `spent` of `asset` from the `kind` system
    /// account (treasury | validator_rewards | burn) became `keel_bought`.
    TreasurySwept {
        kind: String,
        asset: Asset,
        spent: Amount,
        keel_bought: Amount,
    },
    /// A client set its retail schedule.
    ClientFeeSet {
        client: Address,
        p2p_bps: u32,
        taker_bps: u32,
        withdraw_bps: u32,
    },
    NetworkFeeReported {
        chain: String,
        observer: Address,
        fee_rate: u64,
    },
    OutboundsHalted {
        asset: Asset,
    },
    OutboundsResumed {
        asset: Asset,
    },
    ProposalTallied {
        proposal_id: u64,
        status: String,
    },
    RewardsDistributed {
        epoch: u64,
        asset: Asset,
        amount: Amount,
    },
    SessionAuthorized {
        principal: Address,
        key: Address,
        scope: u32,
        expires_at: u64,
    },
    SessionRevoked {
        principal: Address,
        key: Address,
    },
    LightningNodeRegistered {
        observer: Address,
        node_id: String,
    },
    LightningDepositCredited {
        owner: Address,
        observer: Address,
        amount: Amount,
        payment_hash: String,
    },
    LightningPayoutAssigned {
        outbound_id: u64,
        observer: Address,
    },
    LightningPayoutSettled {
        outbound_id: u64,
        observer: Address,
        fee_paid: Amount,
    },
    LightningPayoutFailed {
        outbound_id: u64,
        refunded: Amount,
    },
    LightningPoolFunded {
        observer: Address,
        amount: Amount,
        outbound_id: u64,
    },
    LightningSweepAnnounced {
        observer: Address,
        tx_hash: String,
        amount: Amount,
    },
    LightningPoolSwept {
        observer: Address,
        amount: Amount,
    },
    VestingReleased {
        owner: Address,
        amount: Amount,
    },
    // ---- custody (client-owned vaults)
    CustodyVaultRegistered {
        custodian: Address,
        chain: String,
        epoch: u64,
    },
    CustodyAddressAssigned {
        custodian: Address,
        owner: Address,
        chain: String,
        index: u64,
    },
    CustodyDepositCredited {
        custodian: Address,
        owner: Address,
        asset: Asset,
        amount: Amount,
        /// The external transaction and the output or log index in it:
        /// together with the asset's chain, what identifies the deposit.
        tx_hash: String,
        index: u32,
    },
    /// A deposit to `owner` in `custodian`'s vault was credited on hold:
    /// counted in the vault's reserve, not spendable until released.
    CustodyDepositHeld {
        custodian: Address,
        owner: Address,
        asset: Asset,
        amount: Amount,
        /// The external transaction, as in `DepositObserved`, and the
        /// output or log index in it.
        tx_hash: String,
        index: u32,
    },
    /// The custodian released a held deposit of `owner` to `to`.
    CustodyHoldReleased {
        custodian: Address,
        owner: Address,
        to: Address,
        asset: Asset,
        amount: Amount,
    },
    /// A custodian set how deposits to its accounts are credited.
    CustodyOptionsSet {
        custodian: Address,
        hold_deposits: bool,
    },
    /// The network fee of a payout from `custodian`'s vault, taken from
    /// its gas balance (or booked against it when it holds none).
    CustodyNetworkFeePaid {
        custodian: Address,
        outbound_id: u64,
        asset: Asset,
        amount: Amount,
    },
    /// A dollar stablecoin in `custodian`'s vault became unified USDT on
    /// `owner`'s custody balance (`amount_in` of `asset`, `minted` USDT).
    CustodyStableMinted {
        custodian: Address,
        owner: Address,
        asset: Asset,
        amount_in: Amount,
        minted: Amount,
    },
    /// Unified USDT on `owner`'s custody balance was redeemed into
    /// `asset` out of `custodian`'s vault, on its way out.
    CustodyStableRedeemed {
        custodian: Address,
        owner: Address,
        asset: Asset,
        burned: Amount,
        amount_out: Amount,
    },
    CustodyWithdrawalQueued {
        custodian: Address,
        outbound_id: u64,
        owner: Address,
        asset: Asset,
        amount: Amount,
        to: String,
    },
    /// A custody vault's reserve fell below the balances it backs; its
    /// outbounds in `asset` are halted until the reserve covers them.
    CustodyReserveBreached {
        custodian: Address,
        asset: Asset,
        reserve: Amount,
        liabilities: Amount,
    },
    /// A balance moved between `owner`'s custody and the network vault
    /// against `custodian`'s floats; `to` is `deposit` or `custody`.
    CustodySwapped {
        custodian: Address,
        owner: Address,
        asset: Asset,
        amount: Amount,
        to: String,
    },
    /// A custody balance moved from `from` to `to`, both in `custodian`'s
    /// custody; `memo` is the client's own reference.
    CustodyTransferred {
        custodian: Address,
        from: Address,
        to: Address,
        asset: Asset,
        amount: Amount,
        memo: Option<String>,
    },
    /// The offer owner named (or with `count` 0 cleared) the arbitrators a
    /// taker accepts by taking the offer.
    OfferArbitratorsSet {
        offer_id: u64,
        count: u32,
    },
    /// The arbitrator who will rule a dispute on this trade: fixed at start
    /// when the offer named one, when the taker chose, or at `MarkPaid`.
    TradeArbitratorBound {
        trade_id: u64,
        arbitrator: Address,
    },
    /// Governance barred an address from ruling anywhere.
    ArbitratorBanned {
        member: Address,
    },
    /// A custody vault's rotation to a fresh key is scheduled.
    PoolRotationScheduled {
        chain: String,
        custodian: Address,
        gen: u64,
        activate_at: u64,
    },
    /// A fresh generation is active; `previous` drains until `drain_until`.
    PoolRotated {
        chain: String,
        custodian: Address,
        gen: u64,
        previous: u64,
        drain_until: u64,
    },
    PoolRotationCancelled {
        chain: String,
        custodian: Address,
        gen: u64,
    },
    /// A draining generation is no longer watched or paid from.
    PoolGenerationRetired {
        chain: String,
        custodian: Address,
        gen: u64,
    },
    // ---- liquidity (the pooled house-maker inventory)
    LiquidityDeposited {
        owner: Address,
        asset: Asset,
        amount: Amount,
        usd_value: Amount,
        shares: u128,
    },
    /// Shares burned; the in-kind legs sit in `liquidity_unlocking` until
    /// `release_height`. `fee_usd` is the protocol share crystallised on
    /// the withdrawer's unrealised gain.
    LiquidityWithdrawQueued {
        owner: Address,
        shares: u128,
        release_height: u64,
        fee_usd: Amount,
    },
    LiquidityUnlocked {
        owner: Address,
        asset: Asset,
        amount: Amount,
    },
    /// The protocol's share of the pool's gain above its high-water mark,
    /// taken in kind through the fee split.
    LiquidityFeeTaken {
        height: u64,
        gain_usd: Amount,
        fee_usd: Amount,
    },
    /// The pool marked at the epoch boundary.
    LiquidityValued {
        height: u64,
        value_usd: Amount,
        shares: u128,
        value_per_share: u128,
    },
    /// A client could not pay a usage price when it fell due; it is owed
    /// (in the stable asset) and collected from the client's next balance.
    UsageOwed {
        client: Address,
        amount: Amount,
        kind: String,
    },
    /// A usage price (or part of one) paid out of the client's plan
    /// allowance: `amount` USD micro for `kind`.
    UsageCovered {
        client: Address,
        amount: Amount,
        kind: String,
    },
    /// A client's plan period started: it paid `fee` of `asset` for tier
    /// `tier` and holds `allowance` USD micro of usage until `ends_at`
    /// (block time, seconds).
    ClientPlanStarted {
        client: Address,
        tier: u8,
        asset: Asset,
        fee: Amount,
        allowance: Amount,
        ends_at: u64,
    },
    /// A client chose the tier its plan renews at; 0 = it will not renew.
    ClientPlanRenewalSet {
        client: Address,
        tier: u8,
    },
    /// A client set its public profile.
    ClientProfileSet {
        client: Address,
        name: String,
        website: String,
        logo: String,
    },
    // ---- recovery
    RecoveryRequested {
        id: u64,
        owner: Address,
        custodian: Option<Address>,
        chain: String,
        evm_chain_id: Option<u64>,
        token: Option<String>,
        to: String,
        deposit_index: u64,
        fee: Amount,
    },
    RecoveryObserved {
        id: u64,
        votes: u32,
    },
    RecoveryDone {
        id: u64,
        amount: Amount,
        tx_hash: String,
        external_tx: Option<String>,
    },
    RecoveryFailed {
        id: u64,
        tx_hash: String,
    },
    RecoveryExpired {
        id: u64,
    },
    /// Fee mode (`budget.base` = 0): the action was paid for in KEEL
    /// (`budget.action_fee_keel`) because the address had no earned or
    /// locked capacity left. Routed through the fee split.
    ActionFeePaid {
        owner: Address,
        amount: Amount,
    },
    /// The block reward: KEEL minted for the time since the previous block,
    /// `to_proposer` of it straight to the block's proposer (when it is a
    /// validator), the rest into `validator_rewards` for the epoch payout.
    BlockRewardMinted {
        height: u64,
        amount: Amount,
        proposer: Option<Address>,
        to_proposer: Amount,
    },
    /// The community reward: KEEL minted to a user for the protocol fee it
    /// paid (`fee_usd` in USD micro-units).
    CommunityRewardMinted {
        owner: Address,
        fee_usd: Amount,
        amount: Amount,
    },
    /// A withdrawal of USDT through a chain whose reserve is below its
    /// target paid this premium (USDT) into the rebalancing pool.
    StablePremiumPaid {
        owner: Address,
        via: Asset,
        amount: Amount,
    },
    /// A deposit that refilled a short reserve received this rebate (USDT)
    /// from the rebalancing pool.
    StableRebatePaid {
        owner: Address,
        from: Asset,
        amount: Amount,
    },
    /// Bitcoin headers were folded into the light client. `replaced` is the
    /// number of blocks of the previous branch a heavier one took over.
    BtcHeadersRelayed {
        tip_height: u64,
        tip_hash: String,
        added: u64,
        replaced: u64,
    },
    /// A validator was proven to have signed conflicting consensus votes.
    ConsensusFault {
        validator: Address,
        epoch: u64,
        view: u64,
        kind: String,
        jailed_until: u64,
    },
    /// A validator's jail term ended and it asked back in.
    Unjailed {
        validator: Address,
    },
    /// An observer attested a deposit differently from itself or from the
    /// quorum that credited it, and lost its seat.
    ObserverFault {
        observer: Address,
        chain: String,
        tx_hash: String,
        kind: String,
    },
    /// An account started (`back: true`) or stopped answering for an
    /// observer with its bonds.
    ObserverBacked {
        observer: Address,
        backer: Address,
        back: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct Receipt {
    pub index: u32,
    /// Block that applied the action and its BFT timestamp (ms).
    pub height: u64,
    pub timestamp: u64,
    pub tx_id: [u8; 32],
    pub signer: Address,
    pub ok: bool,
    pub error: Option<VmError>,
    pub events: Vec<Event>,
}
