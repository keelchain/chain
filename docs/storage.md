# How much disk a node needs, and how it is kept small

A chain's history grows with every action for ever. Its state, what is
true now, grows only with the number of accounts. Keel keeps the two
apart, so the disk a machine needs depends on what that machine is for.

## What is on disk

| Data | Grows with | Who needs it |
|---|---|---|
| **State**: balances, open orders, offers, vaults | Accounts | Every node. A snapshot is written regularly and the two newest are kept |
| **Block history**: every action and its result | Every action, for ever | Archive nodes. Nobody else |
| **The read API's database** | Recent history, plus the state tables | The read API |
| **Archive files**: older history from the read API | Every action, compressed | Whoever serves them |

A node runs on the state. It needs no history to follow the chain or to
validate, and a new node joins from another node's snapshot, not by
replaying from the first block.

## Three kinds of machine

| Machine | Keeps | Setting |
|---|---|---|
| **Validator** | The state and a few weeks of blocks | `keel-node --retain-blocks <n>` |
| **Archive node** | Every block, old ones compressed | `keel-node --compress-after-blocks <n>` and no `--retain-blocks` |
| **Read API** | Recent history in its database; the rest as files | `keel-indexer --retain-days <n> --archive-dir <dir>` |

At least one archive node has to keep everything: it is what the read API
is rebuilt from, and what lets anyone check the chain from its first
block. A network should have more than one, run by different people.

## Pruning a node

`--retain-blocks 400000` keeps about three weeks at five-second blocks.
Older blocks are deleted in whole segments as snapshots are written. The
node then answers history questions only for what it kept; `GET
/rpc/v1/blocks/{height}` for an older block says it is not there.

## Compressing an archive node

`--compress-after-blocks 100000` compresses, in place, the history older
than that many blocks. Nothing changes for whoever reads it: the same
calls return the same blocks and receipts, a little slower the first time
a compressed stretch is touched. Receipts are repetitive text and shrink
several times over. Compression happens a little at a time, so switching
it on for a node with years of history spreads the work out.

## The read API

With `--retain-days 90`, history older than ninety days leaves the
database. This covers blocks, transactions, events, transfers and fills.
Balances, orders, offers, trades and markets are state, and are never
removed.

History is moved, not deleted:

- It is written as compressed JSON lines, one file per table per 100,000
  blocks, and removed from the database only once every file of that
  range is on disk.
- `GET /api/v1/archive` lists the files with their heights, row counts,
  sizes and SHA-256. The files are served under `/archive/`.
- `GET /api/v1/health` reports `history_from_height`: the first height
  still in the database.
- Asking for an archived block or transaction answers `410 ARCHIVED` and
  says where it is, where an unknown one answers `404`.

A service that reconciles against the event log reads recent events from
the API as before and, when it needs older ones, downloads the files.

## Rough sizes

Per action, a node with full history stores well under a kilobyte, and
the read API's database somewhat more. Empty blocks cost about two
gigabytes a year. For a network with a million accounts making two
actions a day each, that is in the order of hundreds of gigabytes a year
of history before compression and pruning, and around a gigabyte of
state. These are estimates from a small network, not measurements at that
size.
