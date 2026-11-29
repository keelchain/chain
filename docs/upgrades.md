# How Keel is upgraded

A network that holds real balances cannot be wiped and started again. So
Keel is built to take new software while it runs: balances, orders,
offers, vaults and history all carry over. This page says how, what an
operator does, and the one kind of change that cannot be made to a
running network.

## What happens in an upgrade

1. **A release is published** with a version number, for example `0.4.0`.
   It contains the new rules, switched off.
2. **Governance votes** on a `SoftwareUpgrade` proposal that names that
   version and a block height. The vote and the timelock give everyone
   time to see it coming (`governance.md`).
3. **Operators install the release** before that height. Until the height
   the new software behaves exactly like the old one, so nodes on either
   version agree on every block.
4. **At the height the new rules switch on**, for every node in the same
   block. A node still on the old version stops there and says which
   version it needs; it does not go on under the old rules.

Nothing is reset, and no balance moves because of the upgrade itself.

## What can change this way

| Kind of change | How a running network takes it |
|---|---|
| A new rule, fee, limit or refusal | It applies from the activation height. Every earlier block still means what it meant. |
| A new action or a new kind of proposal | It is refused until the activation height and accepted from it. |
| A new field or a new module in the chain's stored state | The first time the new software starts, it converts the stored state to the new layout, the same way on every node. |
| A parameter | No upgrade at all: a `ParamChange` proposal (`governance.md`). |
| The explorer, Harbor, the wallet, the read API, the SDK, the docs | No vote and no height: they are not part of what nodes agree on. |

## What cannot change on a running network

The genesis: the allocation of KEEL (`allocation.md`), the chain id, and
the parameters and validators the network started with. The validators
and the parameters move afterwards by bonding and by votes, but the
starting point is the network's identity. A different genesis is a
different network.

Two things are also fixed for good, by rule rather than by genesis:

- **An action keeps its encoding.** Anything already signed must still
  mean the same. A change to an action is a new action.
- **History is not rewritten.** An upgrade changes what future blocks do,
  never what past blocks did.

## For an operator

- Watch the Governance page of the explorer for a `SoftwareUpgrade`
  proposal. It names the version and the height.
- Install that version before the height (`install.md`). Installing it
  early is safe: it changes nothing until the height.
- If your node stops with "governance activated version X at height N;
  this node runs Y", install X and start it again. It continues from
  where it stopped.
- If your node stops with "snapshot schema … was written by a newer
  build", you started an older version on data a newer one had already
  converted. Install the newer one. A node never falls back to older
  data by itself, because that would mean deciding blocks again under
  older rules.
- Keep the backups of the node's storage as before; an upgrade does not
  replace them.

## How this is kept true

Every build of the chain is tested against recordings of blocks: it must
reproduce, block by block, the hash that was agreed on when they were
recorded, and it must read the stored state of every earlier version.
A change that alters what a recorded block did, or that an earlier
node's data cannot be carried into, fails those tests. The recordings
grow with each feature, so the test covers what the network has actually
done.

## The testnet

The public testnet can still be restarted from genesis, and is when its
genesis has to change. `testnet.md` says when. Mainnet cannot.
