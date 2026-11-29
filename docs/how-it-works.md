# How the Keelchain works

*Technical paper. Describes the system as implemented in this repository.
Where something is designed but not yet built, it says so.*

## Contents

1. What KEEL is, in one page
2. Consensus and validators
3. KEEL, issuance and the USD stablecoin
4. Governance: who holds which power
5. Fees
6. Transactions: how an action becomes state
7. Quota per address: budgets instead of gas
8. Wallets and keys
9. Funds and custody: vaults, observers, Lightning
10. Adding support for a new network
11. Markets: order book, house maker, and why there is no swap
12. Peer-to-peer offers, trades and disputes
13. The marketplace and its clients: what is the chain, what is a front end
14. Scenarios: a front end taken down; addresses labelled as tainted
15. Is it fully peer-to-peer and non-custodial?
16. Sensitive material and third parties
17. Known gaps

---

## 1. What KEEL is, in one page

KEEL is a Layer-1 blockchain that *is* an exchange. The state machine has
native modules for balances (a double-entry ledger), a central limit order
book, peer-to-peer fiat offers with escrow and disputes, custody vaults for
Bitcoin, Ethereum and Tron assets, a USD stablecoin, staking, governance,
attestations (KYC tiers) and, since this week, Bitcoin Lightning. There is
no virtual machine and no smart contracts: every operation is a typed
*action* with a fixed meaning, executed by every validator in the same
order.

Three properties shape everything else:

- **No gas.** An action costs nothing. Spam is bounded by a per-address
  *capacity* that comes from KEEL the account has locked (1 KEEL is a
  hundred actions a day, and the KEEL comes back when it is unlocked) and
  grows with the volume the address actually trades.
- **One ledger for everything.** Order fills, escrow, fees, withdrawals and
  rewards are balanced ledger postings. Nothing can go negative, nothing is
  created outside genesis except the stablecoin against its reserve.
- **The company is a client, not the system.** A marketplace client
  talks to the chain through the same RPC as any wallet. Clients that keep
  their own wallets are covered in `models.md`; this paper describes the
  network-vault model. It keeps operator
  keys for the roles the chain gave it (attester, parameter admin, treasury)
  and otherwise signs on behalf of users only while they still choose to
  leave a key with it.

**Users and clients.** The chain knows two kinds of participant, and it
treats them differently in exactly one respect, how they pay:

| | User | Client (an exchange) |
|---|---|---|
| What it is | Any address: a person with Keel Wallet who trades, posts an offer or moves coins for themselves | An address that governance registered as an **attester**: a business that puts its own users on the chain and vouches for their KYC tier |
| How it becomes one | Generates a key. Nothing to register | A `SetAttesters` governance proposal names its operator address |
| What it locks | 1 KEEL or so, for its own action capacity. Returned on unlock. Nothing at all if a client with a plan attested it: the plan includes actions for the client's users | The KEEL its plan tier requires, on its operator account (100,000 / 500,000 / 2,000,000 KEEL): one half of the membership, and capacity for that account. Returned on unlock |
| What it pays to act | Nothing. No gas, no fee per action | Nothing per action either |
| What it pays on value moved | The protocol fees: 10 bps on a fill it takes, 1% on an escrow release, $1 on a withdrawal | A membership: the plan fee of its tier every 30 days on top of the lock, and a dollar price per flow of its users, in USDT. Its users then pay no protocol fees, and it charges them its own |
| Who its counterparty is | The chain | The chain; its users are accounts it attested |
| Where it manages its account | Keel Wallet | Keel Harbor ([harbor.keelchain.com](https://harbor.keelchain.com/)): plans, payment, usage, lock, fees and vaults, each change an action signed in the wallet |

A user never buys a plan and a plan is never something a user sees. An
address is a client only because governance put it in the attester set;
until then, and for every address outside it, the user column applies.
Sections 5 and 7 have the mechanics, `tokenomics.md` the reasoning.

The rest of this paper walks through each part and ends with the two
questions about resilience: what happens if a front end is
forced offline, and what happens if someone labels addresses as tainted.

## 2. Consensus and validators

### 2.1 How blocks are made

Blocks are ordered by **Simplex** consensus, using the Commonware
implementation (crates pinned at `2026.9.0`), adapted in the
`keel-consensus` crate. Certificates are plain Ed25519 signatures (no
distributed key generation). The leader for each view rotates round-robin
over the epoch's validator set. A block is final after two rounds of votes,
so finality is a quorum certificate, not a probability; the design
tolerates fewer than one third of validators being faulty or malicious.

Every validator executes every finalized block and the resulting state
commitment is chained: `last_hash ‖ height ‖ (tx_id, ok, error_code)* ‖
end-of-block events`. A node that diverges cannot follow the chain.

Blocks are paced by two chain parameters, both governance parameters:
`min_block_interval_ms` (500 ms while there are pending
actions) and `idle_block_interval_ms` (5 s when the mempool is empty). The
network floor is two validator round trips; on the local testnet a block
takes about 22 ms when unpaced.

Nodes append each finalized block to a journal before touching state, take
a snapshot every 200 blocks (two newest kept) and restart from snapshot
plus journal replay. Full history is served from the journals; the block
explorer (`keel-indexer`) reads it into Postgres.

### 2.2 Epochs and the validator set

The staking module advances an epoch every `epoch_length_blocks`
(10,000). At the boundary the consensus engine for the next epoch is
started with the **top 100 addresses by power**, where power is a
validator's own bond plus the KEEL delegated to it; a jailed validator has
zero power. Ties break by address.

Fault tolerance follows the BFT rule `n = 3f + 1`: four validators tolerate
one faulty or offline validator, seven tolerate two; three tolerate none, so
a three-validator network halts when any one of them is down.

### 2.3 How someone becomes a validator

1. Hold KEEL in a chain account (the address is your Ed25519 public key).
2. Sign `Bond { role: Validator, amount, consensus_key }` with at least
   the minimum bond, `min_validator_bond` = 100,000 KEEL. The KEEL moves
   from your spendable balance into a restricted `stake_bond` account; it
   is still yours, just not spendable.
3. Run `keel-node` with the consensus key, the genesis file, the storage
   directory and a bootstrapper address, plus `--sync-from <rpc>` so the
   node starts from a peer's newest snapshot instead of replaying from
   genesis (`--sync-verify <rpc2>` makes a second peer confirm the tip
   hash). Commonware's authenticated discovery connects you to the set:
   a bonded key is tracked by every validator before it votes, and a node
   whose key is in no set runs as a follower (verifies and serves RPC,
   never votes) until governance's epoch includes it.
4. At the next epoch boundary, if you are in the top 100 by power, you
   propose and vote.

Anyone may `Delegate { validator, amount }` to a validator (the KEEL stays in
the delegator's own bond account and only adds to the validator's power).
`Unbond` and `Undelegate` queue a release after `unbonding_blocks`
(100,000 blocks); a partial unbond must leave at least the minimum. A
validator cannot self-delegate.

Two other bonded roles use the same action with a different `role`:
**observers** (`min_observer_bond` = 500,000 KEEL) and **arbitrators**
(50,000 KEEL). Bonding alone does not make you an observer or arbitrator:
membership of those sets is a governance decision (`SetObservers`,
`SetArbitrators`), because they hold custody shares and rule disputes.

### 2.4 How validators are paid

Two things pay operators. Every fee the chain collects is split at
collection time (section 5); the validators' share lands in a system
account `validator_rewards` **in the asset the fee was paid in** (USDT,
BTC.BTC, KEEL from client usage). And every block mints a **block reward**
in KEEL for the time since the previous block, on a schedule that is a
constant in the code (`modules::rewards`): 656.25 million KEEL in the first
year, halving every four years, capped at 25% of the supply so the cap
holds. A tenth of each block's mint goes straight to the validator that
proposed it, so producing blocks earns more than holding stake; the rest
joins `validator_rewards`. At each epoch boundary the pool is distributed: observers first take
`observer_reward_bps` (25%) split equally, then the remainder goes to
validators pro rata to power, with each validator's delegators receiving
their pro-rata slice automatically. There is no claim step.

**Slashing.** A bond is something to lose, and three things take it.

- *A validator signs two conflicting consensus votes in one view.* The
  two signed votes are the proof. Every node keeps the proofs it sees
  (`GET /v1/consensus/faults`) and any observer hands them in
  (`ReportConsensusFault`). The chain checks both signatures against the
  validator set it recorded for that epoch, burns
  `slash_double_sign_bps` (5%) of the validator's own bonds, and jails
  it for a week of blocks. Each fault is punished once. After the term
  the validator sends `Unjail`; leaving and bonding again does not
  shorten it.
- *An observer attests one deposit two ways*, or differently from the
  quorum that credited it. A deposit is one output of one transaction:
  its recipient, asset and amount are facts. The observer loses
  `slash_false_observation_bps` (100%) of its bonds and its seat, which
  only a `SetObservers` vote gives back.
- *A `Slash` proposal passes*, for what the chain cannot see by itself:
  a quorum that credited something that never happened, an arbitrator
  that ruled against the evidence.

What is slashed is burned. It covers what the address is in the middle
of unbonding, so nobody leaves ahead of a proof. Delegations to a
slashed validator are not touched.

An observer's key signs every few seconds, so it lives on a server; the
bond behind it should not. A bonded account **backs** an observer
(`BackObserver`, or the genesis): whatever the observer is slashed for,
its backer is slashed for too, and the backer cannot withdraw while the
observer holds its seat.

## 3. KEEL, issuance and the USD stablecoin

### 3.1 KEEL

- Hard cap **21,000,000,000 KEEL**, six decimals: the smallest unit is the
  **orca**, 1 KEEL = 1,000,000 orcas, and every KEEL amount the chain
  handles is a count of orcas. Half is issued at
  genesis; the other half is minted by the chain itself, capped, and only
  on two schedules that are constants in the code: the block reward to
  validators (25% of supply, halving every four years) and the community
  reward to fee payers (25% of supply, 10 KEEL per dollar of protocol
  fee). No vote can change either; a software upgrade can.
- Genesis buckets (basis points of supply, must sum to 100%): DAO treasury
  25%, team 15% (vesting with a one-year cliff then linear over four years,
  released every block; the ungranted part waits in `team_reserve`),
  liquidity 10% (the house maker's inventory account `swap_pool`); and the
  two minted shares, community 25% (the KEEL awards the platform already
  promised are paid from it at genesis, line by line) and validators 25%.
- Nothing leaves a bucket without a governance proposal, except vesting,
  which the chain releases on schedule.
- Demand for KEEL comes from bonds (validator, observer, arbitrator),
  governance weight, the refundable 10 KEEL deposit per live P2P offer, the
  1,000,000 KEEL proposal deposit, buying action budget, locking KEEL for
  action capacity (nothing is paid, the KEEL comes back after three days;
  every account that acts on its own holds a lock, and a client keeps
  locked what its plan tier requires), and the epoch buyback of what clients pay in USDT.
- Supply shrinks through the burn share of every fee (10% by default),
  vetoed proposal deposits and, once wired, slashed bonds.

The team grant list is the one genesis input still open
(`docs/tokenomics.md`).

### 3.2 USDT: one balance on every network

The unit of account is `USDT`: one balance, the way an exchange shows one
USDT balance whatever network it arrived on. It is backed one to one by
the USDT the vaults hold on each supported network (Ethereum, Tron, BNB
Smart Chain), kept in the chain's own `stable_reserve` accounts and
visible at every block (`GET /v1/stable`). Each network's entry in that
basket has a cap and an enable flag (`SetStableBasket`), so no single
network can be more than its share of the reserve. USDC is not USDT and is
not in the basket: it stays `SOL.USDC`, with its own book quoted in USDT.
The chain's dollar is called USDT, not a ticker of its own, because
traders know USDT and should not have to learn a new dollar.

**Conversion is automatic.** A USDT deposit on any network is
converted into the unified `USDT` as it is credited (`stable.auto_convert`,
on by default); the user never holds `TRON.USDT` or `BSC.USDT`. A
withdrawal is one action, `WithdrawStable { via, to, amount }`: it redeems
the balance into the chosen network's USDT and queues the payout. The
explicit `MintStable` and `BurnStable` remain for anyone holding a
per-chain asset. A custodial client's vault works the same way, on its own
reserves: a USDT deposit there is credited as the one `USDT`, backed by the
USDT that client's vault holds on each network, and leaves with
`WithdrawCustodyStable { via, to, amount }` (`models.md`, "One USDT in
custody"). Conversions
floor, so rounding can only leave reserve behind, never issue unbacked
coin; mint and burn charge no fee. A basket entry that is disabled or at
its cap leaves the deposit as credited.

**Rebalancing without a moderator.** A network's reserve can only pay out
what it holds, and nobody at Keel moves coins between networks. Each
enabled network has a target share of the reserve (its cap's share of the
caps). Withdrawing through a network below its target pays a premium of up
to `stable.rebalance_max_premium_bps` (1% by default), scaled by how far
below target it is, into a pool; a deposit of USDT on that network earns
the same rate back out of the pool as a rebate. The gap is an arbitrage
that refills the short network, with nothing moving through Keel. Both
knobs are governance parameters (`docs/governance.md`); a chain that
predates the module migrates with conversion and premium off.

The marketplace's "USDT" balance is now literally the chain's `USDT`. A
crypto-collateralized mint path is planned but not built.

## 4. Governance: who holds which power

### 4.1 Proposals

Anyone with 1,000,000 KEEL can `Propose`. The deposit is locked; voting runs
for `voting_period_blocks` (20,000), then a timelock of 5,000 blocks, then
anyone may `ExecuteProposal`. A vote's weight is the voter's bonded KEEL (all
three roles) plus delegations received; unbonding KEEL does not vote; a
re-vote replaces the earlier one.

A proposal passes when turnout is at least 33.4% of all bonded KEEL, fewer
than 33.4% of the votes cast are *veto*, and *yes* is at least 50% of
yes-plus-no. A vetoed proposal burns its deposit; passed and rejected ones
refund it. If execution fails the ledger is rolled back and the proposal is
recorded as failed, never retried.

Proposal kinds: change a parameter; list or delist a trading pair; register
an asset; spend from the treasury; schedule a software upgrade (version and
height at which unupgraded nodes halt); set the arbitrator, attester or
observer sets (with the observer threshold); set a stablecoin basket
entry; pause a module until a height; bind a token contract; set the
Bitcoin or Ethereum light-client checkpoint; slash a bond; or a text
proposal.

### 4.2 No parameter admin

There is no administrative key: no account can sign an action that moves
a parameter by itself, and the protocol has no such action. Every
parameter, the scalar `Params`, the `budget.*` keys, the module-owned keys
and the limits, changes only by a `ParamChange`
proposal: deposit, vote, timelock, execute (`docs/governance.md` lists them
all with defaults and bounds). The devnet makes the round trip quick (a
1,000 KEEL deposit, a 20-block
vote, a 2-block timelock) so scripts and tests can pass proposals in
seconds; the testnet and mainnet use the real periods. The explorer's
Governance page is where anyone with bonded KEEL proposes, votes and
executes; a client's backoffice does the same by submitting proposals.

### 4.3 What nobody can do

- Freeze, seize or edit a balance. There is no such action.
- Mint KEEL.
- Move funds out of a vault without an observer quorum signing.
- Change a parameter silently: every proposal is a
  transaction with a tx id, shown in the explorer under Governance.

The strongest emergency levers are non-discretionary and asset-scoped: the
per-block reserve invariant halts outbounds of an asset whose observed
reserves fall below user liabilities, and governance can `PauseModule`.

## 5. Fees

Every number is a chain parameter with a default in `keel-vm::Params`:

| Fee | Default | Paid by | Collected at |
|---|---|---|---|
| Book taker | 10 bps | taker, out of what it receives | each fill |
| Book maker | 0 | — | — |
| P2P release | 1%, plus 1% when the trade is under $50 | seller (escrowed at trade start) | `ReleaseTrade` |
| Dispute | 1% of the trade | losing side, capped at its share | `RuleDispute` |
| Withdrawal flat fee | $1 in the withdrawn asset | withdrawer | `Withdraw` |
| Withdrawal network cost | median observer-reported rate × size | withdrawer, pass-through, overpayment refunded | on confirmation |
| Lightning routing allowance | max(0.5%, 10 sats), unspent part refunded | withdrawer | on settlement |
| Stablecoin mint / burn | none | — | — |
| Extra action budget | 0.001 KEEL per action | buyer | `BuyBudget` |
| Client plan | $300 / $1,000 / $3,000 per 30 days by tier, in USDT | client | `BuyPlan`, and each renewal |
| Client usage | dollar price per address, withdrawal, fill, release, ruling, in USDT | client, after its plan allowance | each flow |

Every fee is one balanced posting split into the system accounts
`treasury` (50%), `validator_rewards` (40%) and `burn` (10%); rounding
dust goes to the treasury.

**Clients keep their fees, and pay a plan.** An account attested by a
client with a running plan pays none of the taker fee, the P2P release
fee, the dispute fee or the withdrawal flat fee; the chain bills the client
a dollar price per flow instead (`clients.usage_fill_usd_micro` per order
that filled, `usage_release_usd_micro` per release, `usage_ruling_usd_micro`
per ruling, and `usage_outbound_usd_micro` per withdrawal), settled in USDT
through the fee split. Those charges never block the user: what the client
cannot pay is recorded as owed (`UsageOwed`), collected from its next USDT
at the epoch boundary or its next charge, and while it is owed no new
deposit address or withdrawal is issued to its accounts and its users pay
the protocol fees again. With the fee waived the client's retail schedule
(`SetClientFee`) is uncapped.

The plan is what makes that bill recurring: a membership fee plus a
lock. There are three tiers; each requires KEEL locked on the client's
operator account (`clients.tier<N>_lock_keel`) and has a fee per period.
The client buys one with `BuyPlan { tier }`, from Keel Harbor
([harbor.keelchain.com](https://harbor.keelchain.com/)) or any other signer: the chain checks the lock,
takes the fee in USDT and starts the period in that block
(`ClientPlanStarted`). For `clients.plan_period_secs` (30 days) the client
holds the tier's usage allowance, which the usage prices draw on first
(`UsageCovered`) before the client's USDT, and a daily pool of actions for
the accounts it attested, so its users need no KEEL of their own
(section 7). A higher tier can be bought mid-period, with what the running
period has left taken off the fee. When the period ends the plan renews in
the same block at the tier the client set (`SetPlanRenewal`, 0 to stop). A
client that cannot pay then has no plan until it can, and meanwhile is an
attester whose users pay the protocol fees; a plan fee is never owed.
Unlocking below the tier suspends the plan until the KEEL is locked again.
`clients.protocol_fee_waived = 0` restores the previous pricing. Unattested
accounts pay the table above. The split must always sum to 100%. USD values
for the P2P surcharge and withdrawal fee come from the chain's own
`<ASSET>-USDT` order book, not an external oracle.

The marketplace charges its own withdrawal fee schedule on top (the
tiered flat fee on the backoffice Fees page). Note: that fee is USD
pegged and dominates small Lightning withdrawals; Lightning deserves its own
tier if the goal is "cheap".

## 6. Transactions: how an action becomes state

An action travels in an **envelope**: `signer (32 bytes) ‖ nonce (u64) ‖
chain_id (u32) ‖ borsh(action)`. The signer is an Ed25519 public key and
*is* the address (64 hex characters, no prefix). The digest is
`sha256("keel-action-v1" ‖ envelope)`, the signature is Ed25519 over it,
and the transaction id is `sha256("keel-txid" ‖ digest ‖ signature)`. The
TypeScript SDK and the Rust crates produce byte-identical results (30
shared test vectors).

Admission, in order: chain id, signature, signer is not the system address,
nonce is exactly the next one for that key, session-key resolution, module
not paused, then either observer authorization (bonded, budget-free
actions) or one unit of budget (none for a first `LockBudget`, section 7). Everything after that runs inside a ledger
savepoint: if the module refuses (insufficient funds, bad price), the
savepoint rolls back, the nonce and one budget unit are still consumed, and
a failure receipt is recorded. Blocks therefore never become invalid
because of a user's mistake, and replay is impossible.

A receipt carries height, timestamp, tx id, signer, ok/error and the list
of typed events (`Transferred`, `OrderFilled`, `TradeReleased`,
`DepositCredited`, `LightningPayoutSettled`, …). The explorer materialises
these into balances, transfers, offers, trades, orders and parameter
history; the marketplace records the tx id of every action it signs
against the entity it belongs to, so every offer, trade, withdrawal, lock
and migration step in the site and the backoffice links to the scanner.

The mempool is per-signer and nonce-ordered, keeps 64 nonces of lookahead,
drops actions after ten minutes, and never gossips an action from an
address whose budget is exhausted. A proposal holds at most 5,000
actions. Signature checks run in parallel; verdicts are consumed in order.

### Session keys

A user can `AuthorizeSessionKey { key, scope, expires_at }` for another
Ed25519 key with a scope bitset: `MARKETS` (place/cancel orders, house
quotes) and `P2P_MANAGE` (create/update/pause/close offers, mark paid). A
session key has its own nonce but spends the principal's budget and acts
as the principal. It can **never** transfer, withdraw, start, release or
cancel a trade, lock budget, bond, vote, attest or manage sessions: those
actions have no scope. At most 16 live keys per principal, 30 days
maximum, revocable by either side. This is what lets the marketplace trade
for a non-custodial user without a wallet popup per click.

## 7. Quota per address: budgets instead of gas

An address acts on **capacity**, and capacity comes from **locking KEEL**
(the Tron energy model): each whole KEEL locked with
`LockBudget` grants `budget.per_locked_keel_per_day` (100) actions per day.
The first day's worth is in the pool when the lock lands, and the pool
refills linearly over 24 hours. `UnlockBudget` returns the KEEL in full
after `budget.unlock_delay_secs` (3 days). Nothing is paid: there is no
gas and no fee per action. Each action, successful or not, spends one
unit; observers' attestations spend none.

**There is no free budget.** `budget.base`, the free actions
an address starts with, is 0 on every network. A free grant cannot be
protected by the activation floor below: the floor makes
a key *hold* 0.1 KEEL, not spend it, so one coin walked from key to key
would collect the grant at every stop, each key using its last free action to
pass the coin on. A hundred KEEL moved that way would buy tens of thousands
of actions a block; the same hundred KEEL locked buys ten thousand a day.
A lock cannot be walked: the KEEL behind the capacity stays put for the
unlock delay.

**The first lock is free.** An address with no capacity could not send the
`LockBudget` that gives it some, so a lock of at least
`budget.free_lock_min_keel` (1 KEEL) that the signer holds in full spends
no budget. A lock the ledger would refuse is not free, and a free lock
still counts against the per-block cap. So a new user needs one KEEL (from
the faucet on the testnet, a deposit, a purchase, or the client that
onboards them), locks it, and has a hundred actions a day for as long as
the lock stands. The wallet shows the capacity card with the lock and
unlock controls.

**A client's plan pays for its users.** An account attested by a client
with a running plan needs none of this. Its own capacity is used first if
it has any; after that each action comes out of the plan's daily pool for
the client's users (`clients.tier<N>_user_actions_per_day`: 10,000, 50,000
or 250,000), up to `clients.user_actions_per_user_per_day` (100) per
account, and the activation floor does not apply to it. This is not the
free budget back: the pool is finite and paid for, and only accounts a
registered client vouched for draw on it, so a keypair alone still gets
nothing. When the pool or the account's share is used up for the day
(UTC), or the client owes usage, or its plan lapses, the account is an
address like any other again.

Capacity from a lock is linear in KEEL and additive across addresses: ten
addresses with one KEEL each get exactly what one address with ten KEEL
gets. A retail user locks one or two KEEL; an exchange locks in proportion
to its volume however it splits its keys, and its operator account's lock
is also what its plan tier requires (section 5).

Two smaller sources add to the lock. `earned` grows by one action per
whole USD the address fills on a USDT-quoted pair (taker or maker) and by
purchase (`BuyBudget`, 0.001 KEEL per action, through the fee split), and
is spent before the lock pool. Cancels (cancel order, close offer, cancel
trade) draw on a separate ceiling so a capped address can always unwind.
A per-block cap (`budget.max_per_block` = 200) bounds burst.

Other per-address caps: at most 500 open orders (currently counted across
pairs, see section 17) and a P2P offer allowance that starts at 2 live
offers and grows by 2 for every 10 completed trades.

**A key must hold KEEL before it can act.** The chain refuses
every budget-spending action from an address holding less than
`budget.activation_keel` (0.1 KEEL by default; spendable, locked,
unlocking and bonded KEEL and the offer and proposal deposits all count)
with `NotActivated`. Observer actions, cancels and a session key revoking
itself are exempt. An address that has locked its first KEEL is always
above the floor.

**No fee by default, a fee by vote.** With `budget.base` at 0, governance
can set `budget.action_fee_keel` above 0 and put the chain in *fee mode*:
an address with no earned or locked capacity left pays that fee for each
action, through the fee split, taken before the module runs and kept if
the action is refused. At the default of 0 such an address is refused.
Every number in this section is a governance parameter
(`docs/governance.md`); none is a constant in the code. A devnet
(`keel-node --devnet`) sets `budget.base` to 500 so local scripts and
tests act without locking; a network genesis does not.

When a budget is exhausted the chain answers `BudgetExhausted`; when the
per-block cap is hit, `BlockCap`; when the activation floor is not met,
`NotActivated`. The marketplace shows the first two as "action capacity"
errors with the lock card as the remedy, and the third with the amount to
top up.

## 8. Wallets and keys

### 8.1 Two modes

Who holds a user's key depends on who the user is to the chain: a person
with Keel Wallet, a user of a client that lets them keep their key, or a
user of a client that keeps it for them.

<div class="tabs" data-group="client">
<div class="tab" data-mode="custodial">

**Custodial client (models.md, Model A).** The client holds its users'
keys, or one aggregate account, in its own KMS and signs their actions as
custodian; their coins sit in the client's own vault, whose key the client
alone holds (section 9 intro). The chain sees signed actions and balances
like any other and publishes the client's reserve against its liabilities.
A user of such a client may still install Keel Wallet: it reads the
custodian from the account and shows the client's custody address, the
custody withdrawal and the float swap (`wallet.md` §5c), signed by the
user where the client allows it.

</div>
<div class="tab" data-mode="noncustodial">

**Non-custodial.** The user's
key lives in the KEEL browser extension (`apps/wallet-extension`): a BIP39
24-word seed, keys derived as `secret_0 = seed[0..32]` and
`secret_i = sha256(seed ‖ u32_le(i))`, encrypted at rest with PBKDF2
(310k) + AES-GCM under the wallet password. The extension injects
`window.keel` (connect, signMessage, signAction, authorizeSession); every
signature is shown decoded and approved by the user. It talks to the node
RPC the user configured and never to the marketplace. The marketplace, when
it needs a user signature, creates a *signing request* (in memory, 180 s),
the site relays it to the extension, the signature comes back and is
verified against the stored envelope before use. Login and sign-up can use
the wallet as the credential (a signed challenge with the `keel-message-v1`
domain, which can never be confused with an action).

**Custodial (legacy, until each user migrates).** For accounts created
before the wallet existed, the marketplace generated an Ed25519 key per
user and stores it AES-256-GCM-encrypted under `CHAIN_KEY_ENC_SECRET` in
Postgres. The migration flow moves every balance to the user's own address
(one `Transfer` per asset, signed by the custodial key), re-attests the KYC
tier for the new address, retires the cached deposit addresses and deletes
the encrypted secret. Preconditions: no open offers, trades, orders or
unlock queue on the custodial address; the site lists what to close.

</div>
<div class="tab" data-mode="user">

**A wallet user with no client.** The same extension and the same key
model as the non-custodial tab: a BIP39 seed, `window.keel`, every
signature shown decoded and approved. No marketplace stands between the
user and the node, so there are no signing requests and no session keys;
the wallet talks to the RPC the user configured and the user locks 1 KEEL
for action capacity before the first action.

</div>
</div>

### 8.2 Who can see what

| Party | Holds |
|---|---|
| User with the extension | the only copy of the private key |
| Marketplace (wallet-mode user) | nothing for that user except scope-limited session keys it generated, which the chain refuses for anything that moves funds |
| Marketplace (custodial user) | the encrypted key; whoever holds `CHAIN_KEY_ENC_SECRET` and the database can sign as that user, which is why I chose to eliminate this mode |
| Validators | public keys, signatures and balances only; they never see a private key |
| Observers | their own chain key and a *share* of the vault key (section 9) |

Address format: 64 hex characters, the raw Ed25519 public key; there is no
prefix or checksum, so `bc0c…` is not a Bitcoin address, just an address
that happens to start with those characters.

## 9. Funds and custody: vaults, observers, Lightning

This section describes the network vaults: the model for clients whose users
hold Keel Wallet. A client that keeps its own wallets registers its own vault
and signs its own withdrawals; where the funds sit in each model, who signs,
and what the explorer shows is in `models.md`. A balance crosses between the
two models with the float swap (`SwapCustody`, also in `models.md`): one
ledger posting against the client's floats on both sides, no coins moving,
after which it trades on the book and in escrow like any `deposit` balance.

### 9.0 Two places a user's coins can be: in Keel, or in your wallet

For the bridged chains (Bitcoin and Tron) a Keel Wallet user holds coins in
one of two places, and the wallet shows both side by side. Nothing already
deposited changes when the user switches which address the Receive card
shows. Derivation paths, the settings that choose the default, and the
self-custody code are in `wallet.md` section 5b.

<div class="tabs" data-group="wallet">
<div class="tab" data-mode="keel">

**In Keel** (the default): the deposit address is a child of the network
vault's threshold key (9.1), the observer set signs for it, and the balance
is a Keel balance that trades, escrows and swaps. Everything below in this
section, deposits (9.2), withdrawals (9.3) and the reserve invariant (9.4),
is about coins in Keel.

Coins leave for the user's own key with an ordinary withdrawal (*Send →
Move to your wallet*: escrow, observer batch, threshold signature, as in
9.3).

</div>
<div class="tab" data-mode="wallet">

**In your wallet** (self-custody): the wallet derives a Bitcoin and a Tron
key from the same BIP39 seed as the Keel accounts, on the standard paths,
so the phrase alone recovers them in any other wallet. The chain never
learns these addresses, no observer set stands behind them, and they do
not trade until moved into Keel.

Coins enter Keel with an ordinary deposit (*Wallet → Move to Keel*: the
wallet signs a transaction to the account's vault deposit address and the
Deposits tab follows it through the stages of 9.2).

Inside the wallet extension the only actions on coins in your wallet are to
see them and to move them into Keel (`selfAddresses`, `selfBalances`,
`moveToKeel` in `background/wallet.ts`). Everything else about them happens
in whatever other wallet the user imports the phrase into.

</div>
</div>

What each kind of balance can do:

| | In Keel | In your wallet |
|---|---|---|
| Who signs | the observer set, threshold key (9.1) | you, a key from your seed |
| Trade on the book, swap | yes | no |
| Escrow in a P2P fiat trade | yes | no |
| Transfer to another Keel address | yes | no |
| Withdraw to any external address | yes, through the observer batch (9.3) | from the wallet: no; from any other wallet that imports the same phrase: yes |
| Lightning | yes, through the pools (9.5) | no |
| Counted in the reserve invariant (9.4) | yes | no |
| Shown in the explorer | yes | no, the chain never learns the address |
| Lost phrase | the account is recoverable through Keel's recovery rules | the coins are gone |
| Move to the other side | *Send → Move to your wallet* (a withdrawal) | *Wallet → Move to Keel* (a deposit) |

### 9.1 Vaults and threshold keys

Assets from other chains live in **vaults**: one active vault per external
chain, registered with an epoch number, a 33-byte secp256k1 public key, a
chain code, the list of signers and a threshold. The private key never
exists: it is generated as a **CGGMP21 threshold ECDSA key** whose shares
sit with the bonded observers' signer daemons (passphrase-encrypted share
stores). Signing a withdrawal needs the threshold; no observer can do it
alone and no server holds the key.

Per-user deposit addresses are **non-hardened BIP32 children** of the
vault key at path `m/<slip44>/<index>` (index 0 reserved for the vault's
own hot address, users from 1). Any node can compute a child *public* key
from the registered public key and chain code, so deposit addresses are
derived on the fly by the RPC; the signers fold the derivation into the
threshold signature without any party learning a child secret.

### 9.2 Deposits

An observer that sees a payment to a derived address submits
`ObserveDeposit` with the chain, tx hash, output index, deposit index,
amount, external height and a **proof**:

- Bitcoin: block headers and a Merkle inclusion proof, checked by every
  validator against the chain's own SPV header chain (proof of work and
  retargets verified), 2 confirmations.
- Ethereum: a receipt proof against the sync-committee light client and
  the registered token contract, 12 confirmations.
- Tron: no practical light client exists, so the observation is accepted on
  quorum alone, 19 confirmations.
- BNB Smart Chain: attestation only as well (no beacon chain to follow);
  BEP-20 transfers from the logs and native BNB from the blocks' own
  transactions, `confirmations_eth` (12) deep. It shares Ethereum's key
  path, so an account's BSC address is its Ethereum address and the two
  vaults must be registered with one key.
- Solana: attestation only. The vault key is Ed25519, held as FROST
  threshold shares (the secp256k1 chains use CGGMP21; the two protocols
  run side by side in the same signer with separate ceremonies and share
  files). Deposit addresses come from Keel's own additive derivation
  (`child = vault + H(chain_code, vault, index)·B`), since Ed25519 has no
  non-hardened BIP32 children; a signer adds the same scalar to its
  shares. Deposits are the balance deltas of finalized transactions (SOL
  and SPL tokens such as USDC); the chain records `SHA-256(signature)` as
  the 32-byte transaction hash and the signature itself as `external_tx`
  beside it, bound into the attestation. Depth shares
  `confirmations_tron`.

Where a light client exists a proof is mandatory. The credit happens when a
quorum of distinct *current* observers (`observer_threshold`, a count set
by governance with the set) has voted. Deposits above $50,000 sit in a
`screening_hold` account for 600 blocks and are then released
automatically; there is no discretionary hold. One credit per
`(chain, tx_hash, index)`.

### 9.2b Recovery, without a moderator

A deposit index belongs to an account, so coins that land at its address
on a network the chain does not serve, or in a token it does not list,
have an owner the chain already knows. `RequestRecovery` (by the owner,
or by the custodian for an account in its custody) opens a row naming the
network, the token and a destination; the observers move the balance out
of the index's own key to that destination under `SignContext::*Recover`,
which the signing policy accepts only against an open row (the transfer
must leave that index, go to that destination, in that token; the amount
is free since it is the owner's coins to the owner's address), and the
quorum closes the row (`ObserveRecovery`). Unserved EVM networks come
from the observers' `[recovery] evm` list; the address pays its own gas
there. No vote, no operator: `recovery.fee_keel` and
`recovery.expiry_blocks` are the only knobs, set by governance once.

### 9.3 Withdrawals

`Withdraw { asset, to, amount }` moves the amount plus a network-fee lock
into the user's `sendout_escrow` and collects the flat fee. Every 20
blocks the chain batches queued outbounds per chain; an observer leads the
signing of each batch (`batch_id mod signers`, with the next signer taking
over after a timeout), Bitcoin batches become one transaction with a
one-in-flight guard, Ethereum, BSC, Tron and Solana pay each outbound from
the hot address (on Solana a token payout also creates the recipient's
associated token account when it is missing, paid by the hot address). Observers report the result (`ObserveOutbound`) and the quorum
settles on the majority verdict and the median reported fee; the escrow
is reconciled, overpaid fee refunded. Failure refunds in full.

### 9.4 The reserve invariant

At every block boundary, for every vault asset, the chain checks that the
system's observed reserves are at least the sum of user liabilities. A
breach emits `InvariantBreached` and halts outbounds of that asset; a
parameter change cannot clear it, only an explicit resume. Depositors'
share of the liquidity pool's vault assets (section 11) counts as a user
liability, and so does anything in `liquidity_unlocking`; the protocol's
own share of the pool does not. Lightning pools
(next section) are counted inside the same invariant.

### 9.5 Bitcoin Lightning

Lightning needs a hot node with channels, which a chain cannot run, so each
observer may run an LND node and register it. The chain keeps a **pool**
per observer: BTC lent to that node from the vault (`FundLightningPool`, a
normal quorum-confirmed outbound), pending outgoing payments and today's
credits. Deposits: the marketplace asks the observer's invoice API for an
invoice whose description binds the owner's address; on settlement the
observer reports the preimage and every validator re-parses the invoice,
checks the payee is that observer's node, the preimage matches the payment
hash, and credits the owner. Withdrawals: a `Withdraw` whose destination is
a BOLT11 invoice locks the amount plus a routing allowance
(`max(0.5%, 10 sats)`), is assigned to the observer with the most free
pool, and is refunded if the observer misses a 600-block deadline. Pools
are capped (0.5 BTC each by default), single deposits and payouts at 0.1
BTC, all editable on the Chain page. Excess is swept back to the vault via
an announced transaction. The hot exposure per observer is therefore
bounded by the cap and backed by the observer's 500,000 KEEL bond.

Verified on the local testnet through the site: a deposit credited in
about 8 seconds, a payout settled in 4 seconds.

## 10. Adding support for a new network

Today the set of external chains is a closed enum in the code: Bitcoin,
Ethereum, Tron, BNB Smart Chain, Solana (which has its own
signing family). Adding one is a
**software change** (chain adapter in `keel-chains`, a light client if the
chain has one, observer support for watching and broadcasting), shipped
through a `SoftwareUpgrade` proposal that names a version and a height at
which unupgraded nodes halt. Once the code knows the chain, everything else
is governance and observer actions:

1. `RegisterAsset { asset, decimals }` (and `SetTokenContract` for tokens).
2. `SetBtcCheckpoint` / `SetEthCheckpoint`-style checkpoint for the light
   client, if any.
3. Observers run a key generation and submit `RegisterVault { chain, epoch,
   public_key, chain_code, signers, threshold }`; the highest epoch is the
   active vault.
4. `ListPair` to open an `ASSET-USDT` book, and, if it is a USD token,
   `SetStableBasket` to admit it as reserve.
5. The marketplace maps its currency/network names to the chain asset
   (`mapping.ts`) and, for Lightning-like rails, points at observer APIs.

Rotating a vault (new observer set) is the same `RegisterVault` with a
higher epoch followed by moving balances as ordinary withdrawals; there is
no automatic per-epoch rekey yet.

## 11. Markets: order book, house maker, and why there is no swap

The order book is a native module with a pure matcher (`keel-book`): limit
and market orders, price-time priority, the taker pays the maker's price,
self-trade prevention, tick and lot alignment, minimum and maximum
notional, at most 500 open orders per owner. One `PlaceOrder` action locks
funds, matches against the book, settles every fill through the ledger
(base, quote, fee, release legs) and rests the remainder. A fill on an
USDT-quoted pair also earns both sides budget. Pairs are listed and
delisted by governance. Genesis lists one USDT book for KEEL and for every
non-dollar asset the chain holds: `BTC-USDT`, `KEEL-USDT`, `ETH-USDT`,
`TRX-USDT`, `BNB-USDT`, `SOL-USDT` and `USDC-USDT`, each with a tick suited
to the asset's price scale. USDT has no book: it enters and leaves through
the USDT basket at par. The VM settles
roughly 156,000 orders per second on one core.

**House maker.** A pair may have a house party (by default the system
`swap_pool`, the 10% liquidity bucket). The address governance designates
as house operator, or the party's owner, signs `HouseQuote { pair, bid,
ask, valid_until }`; the quote appears as synthetic levels clamped to the
house inventory and expires after at most 60 blocks. This is how the
platform provides a price from block one without a market-making bot
having to post real orders.

**Reference price.** Traders see and trade at the last fill,
but nothing on the chain settles against it. Wherever a module needs a
dollar value (the small-trade surcharge, the withdrawal flat fee, the budget
earned per dollar filled, the liquidity pool's mark, the epoch buyback) it
reads a time-weighted average of the pair's fills over
`prices.twap_window_secs` (10 minutes by default; `docs/governance.md`):
the price between two fills counts as the earlier fill's for the time it
stood. One order at an absurd price therefore moves the reference by the
share of the window it held, and moving it for real means holding that
price against everyone who arbitrages it back. This is the standard design
(an on-chain TWAP; the mark price of a perpetual exchange; a settlement
window on a futures exchange). There is still no oracle: the chain's own
book is the only price source, the house maker seeds it, and the reference
only decides how a print becomes a price. `GET /v1/markets/{pair}` reports
both `last_price` and `reference_price`.

**Pooled liquidity (0.2.0).** The house maker's inventory is a pool anyone
can fund. `DepositLiquidity { asset, amount }` moves the asset into
`swap_pool` and mints shares on its USD value (USDT at par, anything else
at the last fill on its `<ASSET>-USDT` book; deposits are refused while
the pool holds an asset without a price). The protocol itself holds shares
for whatever the pool held when the first depositor arrived, the genesis
KEEL bucket. House fills grow the pool by the spread they capture. At
every epoch the pool is marked at the same prices and
`liquidity.protocol_share_bps` (50%) of the gain above the high-water
mark is taken in kind, pro rata across the pool's assets, through the fee
split, which the buyback then turns into KEEL in the same block; loss
epochs take nothing and leave the mark. A deposit settles the share owed
so far before it is priced in, and a withdrawal settles the leaver's share
on the way out, so joining or leaving between epochs cannot dodge it.
`WithdrawLiquidity { shares }` burns shares and moves the pro-rata slice of
every pool asset to the owner's `liquidity_unlocking` account, released
after `liquidity.withdraw_delay_blocks` (one epoch); pro rata in kind needs
no price, so exits never depend on the mark. The coins leave `swap_pool`
at once, so the next match sees the smaller clamp. Two limits protect
depositors' money: a quote side may offer at most
`liquidity.max_quote_inventory_bps` of the inventory, and a two-sided
quote must keep `liquidity.min_spread_bps`; `liquidity.max_epoch_fee_bps`
bounds what one mark may take, so a wash-traded last price cannot drain
the pool. `GET /v1/liquidity` shows the pool, `GET /v1/liquidity/{addr}`
a position. Every parameter is votable.

**Swap.** There is no automated market maker or swap module on chain. The
`swap_pool` name is the house maker's inventory account (pooled since
0.2.0: depositors fund it and share the spread, prices still come from the
operator's quotes, never from a curve), not a constant-product pool. The
marketplace's "swap" feature is an off-chain
desk that fills from the book (through the house maker) and settles as
ordinary fills; from the chain's point of view it is a taker order with a
tx id like any other. An on-chain AMM would be a new module and a
governance-listed pool; it is not on the roadmap. The float swap of
section 9 is not a market either: it moves one balance between a client's
vault and the network vault at par, against the client's own floats.

## 12. Peer-to-peer offers, trades and disputes

An **offer** publishes side, asset, fiat currency, payment-method label,
margin (±50% max) or fixed price, min/max amount, payment window (≥ 5
minutes), country, minimum KYC tier, terms and a hash of the payment
instructions. Sell offers must be fundable when posted (balance ≥ max
amount; recorded, not locked). Each live offer holds a refundable 10 KEEL
deposit; the allowance ladder in section 7 limits how many an address may
run. Update, pause and close are actions with tx ids; the marketplace
mirrors its offers on chain so trades can escrow there.

A **trade** (`StartTrade`) moves amount plus the seller fee from the
*seller's* spendable balance into the seller's restricted
`marketplace_escrow` account: escrow is a transfer, not a lock, so it
shows in the ledger as such. States: Funded → Paid (buyer's `MarkPaid`
with a proof hash) → Released (seller's `ReleaseTrade`: escrow to buyer,
fee split) or Cancelled. The buyer may cancel before paying; after the
payment window expires, **anyone** may cancel an unpaid trade, so a stuck
trade never needs a user's or the operator's key. Chat and payment details
stay off chain, end-to-end encrypted, with only hashes committed.

A **dispute** can be opened from Paid by either party (the buyer after a
one-hour grace). Up to 32 evidence hashes can be attached. Who rules is
decided at the offer: the maker names the bonded arbitrator(s) it trusts
(`SetOfferArbitrators`, typically its exchange's dispute team), and a taker
accepts them by taking the offer, the way it accepts the price, the payment
window and the terms. One name is bound to the trade when it starts; with
several, the taker picks one (`ChooseArbitrator`) before marking the trade
paid, and the first named applies if it never does. The list is copied onto
the trade at start, so changing the offer only affects later trades. Naming
needs only an arbitrator bond (`min_arbitrator_bond`), not an election, so
an exchange's dispute team can rule its own users' trades the day it bonds.
An offer that names nobody falls back to the governance-elected arbitrator
set, which is also what rules when a bound arbitrator has since unbonded.
The bound arbitrator (or any fallback member) rules with `RuleDispute`:
WinsSeller, WinsBuyer or a split; the dispute fee comes from the loser's
share. Governance can bar an address from ruling anywhere
(`BanArbitrator`). There is no marketplace override key. The ruling window
is not yet enforced and there is no appeal stage (section 17). On the
current testnet the fallback set is the platform's key.

**KYC tiers** enter the chain only as attestations: an attester address
set by governance signs `Attest { subject, tier, expires_at }`. The only
thing a tier gates on chain is starting a trade against an offer that
requires `min_tier`. Withdrawal and trade limits by tier are marketplace
policy, not chain rules.

## 13. The marketplace and its clients: what is the chain, what is a front end

**Inherent to the chain** (works with any client, survives any single
operator): balances, the order book and matching, offers, trades, escrow,
disputes and rulings, vault deposits and withdrawals, the stablecoin,
Lightning pools, staking, governance, attestations, budgets, session keys,
the explorer data model (anyone can run `keel-indexer` against a node).

**A marketplace client** is one kind of client. It runs the KYC'd
storefront, fiat payment instructions, chat, notifications, email, support,
moderation (including an off-chain address blacklist that refuses
*withdrawals* to listed addresses and freezes the account for review; it
cannot block a deposit or a chain transfer), the swap desk, referral and
award programs, and the backoffice. On the chain it holds four operator
roles, each a plain chain key: attester (tiers), parameter admin (fees and
limits, revocable by governance), treasury (revenue accounts, referral
payouts), and house operator (quotes). It also holds, temporarily,
custodial keys for unmigrated users and scope-limited session keys for
migrated ones.

**Other clients** that exist today: the browser wallet extension (signs
anything, reads balances from the node), the `keel` CLI (every action,
including staking, governance and Lightning operations), the block
explorer (read-only), and the TypeScript SDK on which the site and the
extension are built. A different company could ship a competing front end
against the same chain tomorrow; it would need its own attester
registration from governance if it wants its KYC tiers recognised.

## 14. Scenarios

### 14.1 A jurisdiction forces one front end offline

Suppose an order shuts down a client's web app and its API in one
country, or entirely.

*Who is affected.* Users of that front end lose the storefront, chat,
notifications, fiat payment instructions display, and the moderation and
support they were used to. Users still in **custodial** mode also lose the
ability to sign, because their key is stored by the operator: their funds
are intact on chain and visible on any explorer, but nobody can move them
until the operator, or someone with the encrypted keys and
`CHAIN_KEY_ENC_SECRET`, signs. This is the exposure the non-custodial
migration removes; every custodial user is a liability in this scenario,
and the site nags them to migrate for that reason.

*Who is not.* Users in **wallet** mode keep every balance and can act
through the extension, the CLI, or any other client: cancel orders, close
offers, release or cancel trades, withdraw to Bitcoin, Ethereum, Tron or a
Lightning invoice. Open trades unwind by the rules in section 12; an
unpaid trade past its window is cancellable by anyone, a paid one can be
released by the seller or disputed to the arbitrators. Validators keep
producing blocks; observers keep crediting deposits and paying withdrawals
because they are bonded participants, not employees of the front end.

*What degrades.* Attestations: no new tiers are issued while the attester
is down, so offers requiring a tier stop admitting new counterparties;
existing attestations run until expiry. Parameters: nobody adjusts fees
until governance passes proposals or revokes the admin. House quotes stop,
so the book relies on organic makers. Disputes: on a testnet where the
platform is the only arbitrator, rulings stop; on mainnet governance should
elect independent arbitrators before launch for exactly this reason.

*Mitigations already in the design.* Multiple front ends are first-class
(the extension and CLI are complete clients); the explorer and indexer are
runnable by anyone; observer and arbitrator sets are governance-elected and
bonded; the parameter admin is revocable; the marketplace's keys are ordinary
chain keys that governance can replace by re-electing sets. Two mitigations
remain to do: finish migrating every custodial user, and elect an
arbitrator and attester set that is not a single company.

### 14.2 Certain addresses get labelled as tainted

Suppose an analytics vendor, an exchange or a regulator labels some chain
addresses, or some Bitcoin addresses that deposited into the vault, as
tainted.

*On the chain itself, nothing happens.* There is no freeze, blacklist or
seizure action; the reserve invariant and module pause are the only halts,
and both are asset- or module-wide, never per address. A validator cannot
refuse to include a valid action without forking off the chain (it would
disagree with the state hash). Balances, offers and trades of a labelled
address keep working.

*Where a label bites.* At the edges: an external exchange may refuse a
withdrawal from the vault's hot address if it considers the vault
tainted; a fiat counterparty may refuse a P2P trade; the KYC'd marketplace
may, by its own policy, add the address to its withdrawal blacklist (which
only stops *that front end* from sending to it) or decline to attest a
tier. Because the vault is one pooled key per chain, a taint claim against
the vault's Bitcoin address is a claim against every user's deposit
address at once, which is the main systemic risk.

*Mitigations.*

- Keep taint decisions off chain and per client, which is how it is built:
  the marketplace's blacklist and screening are its own, and other clients
  need not share them. Users of a labelled address keep self-custody and
  can leave through any client.
- Per-vault epochs: governance can register a fresh vault (new key, new
  observer set) and migrate clean balances, isolating a contested key.
- Large deposits already pause for 600 blocks; the same hook could route
  flagged deposits to a governance-visible hold, but that would be a
  discretionary freeze and I have so far chosen not to have one.
  Adding it would be a proposal and a code change, not a config flag.
- Attestations are the correct place for compliance signals: a tier is a
  positive claim by a named attester with an expiry, which lets offers
  require it without the chain judging anyone.

*Who is affected.* Only the labelled addresses' counterparties who choose to
honour the label, and, in the vault-level case, everyone until governance
rotates the vault. Validators and honest users elsewhere are untouched.

## 15. Is it fully peer-to-peer and non-custodial?

Precisely. What holds for everyone:

- **On-chain assets (KEEL, USDT, trades, orders, escrow): non-custodial
  once the user is in wallet mode.** The key is in the user's extension; the
  chain enforces that nothing else can move the balance. Escrow is held by
  the chain's rules, not by an operator. Trades are peer to peer with
  arbitrators only on dispute.
- **Peer discovery and matching: on chain.** Offers and the order book are
  chain state; no server is needed to find a counterparty, though the
  marketplace is the friendliest place to do it.
- **Fiat: inherently off chain.** The fiat leg of a P2P trade is between the
  two people; the chain sees a proof hash and an escrow.

What depends on who holds the funds:

<div class="tabs" data-group="client">
<div class="tab" data-mode="custodial">

- **Users of a custodial client (model A): custodied by that client.**
  Their balances are backed by the client's own vault, and the client may
  sign swaps and payouts for them. The chain only guarantees the reserve
  check and, after a float swap, that the balance on the `deposit` side is
  held like any other.
- **The client's own coins: custodied by the client, with the chain as
  witness.** No share of the vault key lives on a Keel machine; the
  observers attest deposits and build transactions, and the client's own
  signer signs them after the policy check. What the client trusts Keel
  for is detection, construction and liveness, not the coins.

</div>
<div class="tab" data-mode="noncustodial">

- **Bridged assets (BTC, ETH, BNB, SOL and USDC on Solana, USDT on Ethereum, Tron and BSC): custodied by a
  federation, not by the user.** The vault key is a threshold key held by
  the bonded observer set; deposits need a quorum and a light-client proof,
  withdrawals need a quorum signature. This is the ZetaChain/THORChain
  model: no single custodian, no company key, but a set of bonded operators
  whose collusion above the threshold could move funds. The reserve
  invariant makes any shortfall visible and halts payouts. Lightning adds
  bounded hot exposure per observer.
- **Bridged assets in your wallet: self-custodied.** Keel Wallet also
  derives a Bitcoin and a Tron key from the user's seed on the standard
  paths; coins there are outside the chain, recoverable with the phrase
  alone, and move into Keel (a deposit) or back out (a withdrawal) on the
  user's say. The default is the vault, because only a vaulted balance
  trades; a user flips it in Settings (`wallet.md` §5b).
- **Custodial-mode users: not yet.** Until they migrate, the marketplace
  can sign for them. The design's answer is to make that mode disappear.

</div>
<div class="tab" data-mode="user">

- **Bridged assets (BTC, ETH, BNB, SOL and USDC on Solana, USDT on Ethereum, Tron and BSC): custodied by a
  federation, not by the user.** The vault key is a threshold key held by
  the bonded observer set; deposits need a quorum and a light-client proof,
  withdrawals need a quorum signature. This is the ZetaChain/THORChain
  model: no single custodian, no company key, but a set of bonded operators
  whose collusion above the threshold could move funds. The reserve
  invariant makes any shortfall visible and halts payouts. Lightning adds
  bounded hot exposure per observer.
- **Bridged assets in your wallet: self-custodied.** Keel Wallet also
  derives a Bitcoin and a Tron key from the user's seed on the standard
  paths; coins there are outside the chain, recoverable with the phrase
  alone, and move into Keel (a deposit) or back out (a withdrawal) on the
  user's say. The default is the vault, because only a vaulted balance
  trades; a user flips it in Settings (`wallet.md` §5b).
- **Nobody signs for you.** No client attested the account and no
  marketplace holds a key or a session key for it; every action is yours,
  and so is the 1 KEEL you lock to act.

</div>
</div>

So: fully non-custodial for chain-native value and for anyone who has moved
to their own wallet; federated custody with on-chain proof for bridged
value; and a marketplace that is a client, not a gatekeeper.

## 16. Sensitive material and third parties

### 16.1 Secrets that exist, and where

| Secret | Held by | Consequence of loss or theft |
|---|---|---|
| User seed phrase / extension vault | the user | loss = funds unrecoverable; theft = full control of that address |
| Validator consensus key | each validator | theft allows double-signing, which costs the validator 5% of its bond each time and a week in jail |
| Observer chain key (`KEEL_OBSERVER_SECRET`) | each observer | theft allows false observations until the quorum and proofs stop them; bond at stake |
| Vault key share (CGGMP21) | each observer's signer daemon, passphrase-encrypted | one share is useless alone; threshold shares move the vault |
| LND wallet and macaroon | observers running Lightning | exposure bounded by the pool cap |
| `CHAIN_ADMIN_SECRET` (parameter admin) | a marketplace client | can change fees and limits within validation; revocable by governance |
| `CHAIN_ATTESTER_SECRET` | a marketplace client | can issue tiers; governance can replace the attester |
| `CHAIN_TREASURY_SECRET` | a marketplace client | controls platform revenue accounts |
| `CHAIN_KEY_ENC_SECRET` + database | a marketplace client | decrypts remaining custodial user keys; the reason for the wallet migration |
| Session keys (server-generated) | a marketplace client | scope-limited; cannot move funds; expire in ≤ 30 days |
| Genesis file | public | none; it is the chain's public starting state |

Chat content and payment instructions are end-to-end encrypted between
counterparties; the chain and the marketplace database hold hashes. KYC
documents never touch the chain.

### 16.2 Third parties the system relies on

| Dependency | Used for | If it fails |
|---|---|---|
| Commonware (consensus, p2p, storage, Rust crates) | block ordering and networking | isolated behind `keel-consensus`; Malachite is the planned fallback |
| CGGMP21 (`cggmp21` crate) | threshold ECDSA for vault keys | key ceremony is offline; a bug is a code fix and a vault rotation |
| Bitcoin Core (pruned, watch-only) | observers watching and broadcasting BTC | observers stall; deposits/withdrawals pause, funds safe |
| reth + Lighthouse | Ethereum watching, sync-committee proofs | same |
| Tron Lite FullNode | Tron watching | same; Tron has no light client so it depends on the observer quorum entirely |
| LND | Lightning pools | pool operations pause; on-chain BTC unaffected |
| Postgres | indexer/explorer read model; marketplace data | explorer stale; chain unaffected |
| Google Fonts, CDNs, hosting, email | front ends only | front-end degradation, section 14.1 |
| Tatum | the legacy custody gateway that the chain replaces | retired at cut-over |

There is no price oracle: USD values come from the chain's own book. There
is no KMS dependency on chain; the marketplace's own KMS discipline applies
to its operator keys.

## 17. Known gaps (specified but not built)

- Slashing covers conflicting consensus votes and conflicting deposit
  attestations. A validator that is simply offline is not slashed or
  jailed, and a payout an observer attested wrongly is for a `Slash` vote.
- Referral share (`referral_share_bps`) is a TODO in the P2P release path.
- Observer quorum uses the governance-set count; `observer_quorum_bps` is
  not applied.
- `deposit_daily_cap_usd_micro` is not enforced.
- Disputes: `ruling_window_secs` unused; no appeal from a named arbitrator
  to the elected set.
- `max_open_orders_per_pair` is applied per owner across pairs.
- The mempool has no global size cap and no per-peer cap; the lock and the
  activation floor bound the flood on chain, the node-side bound is still
  to do.
- No crypto-collateralized stablecoin path; no on-chain swap/AMM.
- Network vault rotation and observer-set changes are manual governance
  steps, not an automatic per-epoch rekey (custody vaults rotate on their
  own with `RotateCustodyVault`, `docs/models.md`).
- Validator disk: mainnet needs pruning and BLS certificates before a public
  validator set; a node keeps full journals today.
- Mainnet items not started: external audits, key ceremony, public
  testnets, hosted explorer, the team grant list and super-admin address.

Everything above is in `docs/` alongside the plan, the tokenomics,
the wallet contract, the Lightning design and the testnet manual, and the
numbers quoted are the defaults in `chain/crates/keel-vm/src/params.rs`;
`governance.md` lists them, and a running network's own values are at
`GET /rpc/v1/params`.
