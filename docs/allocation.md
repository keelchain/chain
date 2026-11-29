# KEEL allocation

How many KEEL will ever exist, who they go to, and when. Every number on
this page is in the chain's code (`keel_vm::genesis::Allocation` and
`modules::rewards`) and can be checked against a running network with the
calls at the end. `tokenomics.md` covers the fees and why the token has
demand; this page is only about supply.

## The whole supply

- **Hard cap: 21,000,000,000 KEEL.** The chain cannot mint past it.
- The smallest unit is the **orca**: 1 KEEL = 1,000,000 orcas.
- **Half exists from the first block. The other half is minted over
  time**, to the validators who secure the chain and the people who pay
  fees on it.

| Bucket | Share | KEEL | When it exists | Who can move it |
|---|---|---|---|---|
| Treasury | 25% | 5,250,000,000 | At genesis | A governance vote only |
| Team and early contributors | 15% | 3,150,000,000 | At genesis, locked and vesting | Each grantee, as it vests |
| Liquidity | 10% | 2,100,000,000 | At genesis | The chain's own market maker |
| Validator rewards | 25% | 5,250,000,000 | Minted every block | Paid to validators, observers and delegators |
| Community rewards | 25% | 5,250,000,000 | Minted when a fee is paid | Paid to the fee payer |
| **Total** | **100%** | **21,000,000,000** | | |

Issued at genesis: 10,500,000,000 KEEL. Minted over time: 10,500,000,000
KEEL.

Half is minted, not issued, on purpose: that half is earned by the people
who secure and use the chain, instead of sitting in a treasury on day
one.

This is the allocation a network gets when its genesis is built with it,
and the one mainnet will be built with. Once a network has started, the
split is part of its genesis and cannot be changed on it.

## Treasury: 25%

- **Where:** a system account with no key. Nobody can sign for it.
- **How it moves:** only by a `TreasurySpend` governance proposal that
  passes a vote and is executed (`governance.md`). A payment names a
  recipient, an asset and an amount.
- **What else it receives:** half of every fee the chain collects, in the
  asset the fee was paid in (USDT, BTC and so on), and the KEEL the epoch
  buyback buys with part of those.
- **What it is for:** audits, grants, market making, anything the holders
  vote for.

## Team and early contributors: 15%

- **Where:** issued at genesis into a locked vesting account per grantee.
- **Schedule:** nothing for the first year. One year after the start, a
  quarter is vested at once; the rest vests evenly, block by block, and
  the grant is fully vested four years after the start.
- **Ungranted part:** whatever share of the 15% is not assigned to an
  address at genesis waits in a separate reserve (`team_reserve`). No
  action can move it today: there is no proposal that grants from it yet.
  So the grants have to be in the genesis, or a grant proposal has to be
  added to the chain before the reserve can be used.

The grants are given when the genesis is built
(`keel genesis-build --allocation default --team <address>:<share>`, one
per grantee, each share in basis points of the team bucket). A mainnet
genesis is refused unless the shares add up to the whole bucket, so
nothing is left in the reserve.

## Liquidity: 10%

- **Where:** the chain's own market-making account (`swap_pool`), from the
  first block.
- **What it does:** it is the inventory the house market maker quotes
  with, so there is a price for KEEL on the chain's order book from day
  one, and the KEEL side of stablecoin liquidity.
- It is not spendable by anyone; it is bought and sold only through the
  order book at the prices the house quotes.

## Validator rewards: 25%, minted every block

Nothing of this share exists at genesis. Each block mints a little, for
the time since the block before.

- **Rate:** 656,250,000 KEEL a year for the first four years, about 1.8
  million a day. The rate halves every four years, by time, not by block
  count.
- **Cap:** the total can never pass 5,250,000,000 KEEL.

| Years | Minted per year | Minted in the period | Total minted by its end | Of the share |
|---|---|---|---|---|
| 1 to 4 | 656,250,000 | 2,625,000,000 | 2,625,000,000 | 50% |
| 5 to 8 | 328,125,000 | 1,312,500,000 | 3,937,500,000 | 75% |
| 9 to 12 | 164,062,500 | 656,250,000 | 4,593,750,000 | 87.5% |
| 13 to 16 | 82,031,250 | 328,125,000 | 4,921,875,000 | 93.75% |
| 17 to 20 | 41,015,625 | 164,062,500 | 5,085,937,500 | 96.9% |

**Who receives a block's reward:**

1. A tenth goes straight to the validator that proposed the block.
2. The rest joins a pool with the validators' share of fees. At the end
   of each epoch the pool is paid out: observers first take a quarter,
   split equally, and the remainder goes to validators in proportion to
   their bonded KEEL, shared with the people who delegated to them.

The schedule is a constant in the code. No vote can change it; only a
software upgrade that validators choose to run can.

## Community rewards: 25%, minted when fees are paid

Nothing of this share exists at genesis either. It is minted to whoever
pays a fee, at the moment the fee is paid.

- **Rate:** 10 KEEL for every $1 of fee.
- **Which fees count:** any fee the chain collects in USDT or in a
  deposited coin: P2P release, order-book fill, withdrawal, dispute, and
  an exchange's plan and usage fees. A fee paid in KEEL mints nothing.
- **Who receives it:** the account that paid the fee. A person trading on
  their own earns it on their own fees. An exchange's users pay no
  protocol fee while the exchange's plan runs, so for their activity it is
  the exchange, which pays the plan and usage fees, that earns it.
- **Cap:** 5,250,000,000 KEEL, which is $525,000,000 of fees at this rate.
  After that no more is minted.
- **KEEL handed out at genesis comes out of this share.** See the next
  section: it lowers this cap by the same amount.

A quiet chain mints none of this. A busy one pays the people making it
busy.

## KEEL handed out at genesis, and where the number is published

Three things put KEEL into accounts at the first block, outside the
buckets above. All three are charged to the community share, so they lower
what the community reward can ever mint by exactly their sum, and the cap
holds to the orca:

| What | Why it exists | In circulation at once? |
|---|---|---|
| **Promised awards** | KEEL the platform had promised to users before the chain started, paid line by line | Yes |
| **Operating floats** | A small balance for each host's operating account, so it can pay for its own actions | Yes |
| **Validator bonds** | The bond each first validator starts with | No: bonded, and returned only after unbonding |

These are not estimates and not a policy: they are entries in the genesis
file. Every network publishes, beside its genesis and under the same hash:

- **the genesis file**, which lists each credit by address and amount;
- **a supply statement** (`genesis-supply.json`, written by `keel
  genesis-build --supply-out`): the total at the first block, each bucket,
  each credit by address, the bonds, and the two caps left to mint. The
  statement adds up to the cap exactly, and a test in the code holds it to
  that.

For mainnet the figures do not exist until its genesis is built, and they
are published with it, before the network starts. Until then this page
cannot state them, and anything else would be a guess. What is fixed in
advance is the rule: the deploy refuses to build a mainnet genesis without
the allocation, without every team grant, and without the operating float
being stated explicitly.

### What is liquid at launch

| | Share | Can it be sold on day one? |
|---|---|---|
| Treasury | 25% | Only by a passed vote |
| Team | 15% | No: nothing for a year, then vesting |
| Liquidity | 10% | It is the house market maker's inventory: it is offered on the order book at the house's quotes, not held by anyone |
| Genesis credits (awards and floats) | published with the genesis | Yes |
| Validator and community rewards | 50% | Not yet minted |

So the float a holder can actually sell at launch is the genesis credits,
plus whatever the house maker sells into bids. That is why the credits are
published as a number.

## What reduces the supply

- **The burn:** 10% of every fee is sent to a burn account for good.
- **Vetoed proposals:** a proposal that is vetoed loses its deposit to the
  burn.

So the supply in circulation is what was issued and minted, less what was
burned, and it can only approach the cap from below.

## What can and cannot change

| | Can a vote change it? |
|---|---|
| The 21 billion cap | No |
| The block reward rate and its halving | No: a software upgrade only |
| The community reward rate (10 KEEL per $1) | No: a software upgrade only |
| The split between buckets | No, once a network has started: it is part of that network's genesis |
| How the treasury is spent | Yes: that is what proposals are for |
| Granting the ungranted team reserve | Not yet: the proposal for it does not exist |
| How fees are split (treasury, validators, burn) | Yes |

## Building a network with this allocation

`keel genesis-build --allocation default` issues the split above.
`--allocation alloc.json` takes a custom one: the five shares in basis
points (they must sum to 10,000), the team addresses with each one's share
of the team bucket, and the cliff and duration. Without the flag nothing
is issued at genesis and the treasury starts empty; the two rewards are
still minted up to the default caps (`cli.md`).

A test network may be built without it or with other numbers; what a
given network was built with is in its genesis file, and the calls below
show the result. `testnet.md` says how the public testnet stands.

## Checking it on a running network

| To see | Ask |
|---|---|
| The cap, what is issued and burned, and both rewards: cap, minted so far, what is left, the current yearly rate, the next halving | `GET /rpc/v1/supply` |
| What the treasury, the validators' pool and the burn hold, per asset | `GET /rpc/v1/treasury` |
| Every reward minted, as it happens | `GET /api/v1/events?type=BlockRewardMinted` and `?type=CommunityRewardMinted` |
| One account's balances, including team KEEL already released to it | `GET /rpc/v1/accounts/{address}` |
