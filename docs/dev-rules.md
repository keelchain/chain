# Working rules for the Keelchain workspace

Read `plan.md` first. These rules keep parallel work from colliding.

## Branches

- **`bleeding-edge`** is where work lands. Every push to it deploys the
  testnet.
- **`main`** is what mainnet runs. Nothing deploys when it is pushed: a
  mainnet deploy is started by hand from `main` into the `mainnet`
  environment, which has required reviewers, and it can never reset the
  chain. `main` moves only by merging a commit of `bleeding-edge` that has
  run on the testnet, and what it carries reaches the network as an
  upgrade (below): a release, a vote naming its version and a height.
- A fix needed on mainnet first goes to `main` and is merged back into
  `bleeding-edge` the same day, so the two never drift apart.

## Ownership
- One crate or one `keel-vm/src/modules/<name>.rs` per workstream. Do not edit
  another workstream's files.
- Shared files (`keel-vm/src/{state,apply,receipt,params,genesis}.rs`,
  `keel-actions/src/*`, root `Cargo.toml`): use the **Edit** tool with a small,
  unique anchor; never rewrite them wholesale. `Action`, `ProposalKind`,
  `Event` and `VmError` variants are appended at the END of their lists
  and never moved, renamed or removed; an action that is no longer wanted
  stays in the list and is refused. `keel-vm/tests/encoding.rs` holds the
  frozen order and fails on anything but an append.
- New external crates: add to your own crate's `[dependencies]` with an
  explicit version. Do not touch `[workspace.dependencies]`.

## Determinism (everything at `keel-vm` and below)
- No floats, no `HashMap`/`HashSet`, no wall clock, no randomness. Block time
  is `BlockContext::timestamp` (ms) / `seconds()`.
- Amounts are `u128` smallest units (for KEEL: orcas, `keel_types::ORCAS_PER_KEEL`
  to the KEEL); all rounding floors; use
  `keel_types::mul_div_floor`.
- Ids are counters in state, never hashes of wall-clock data.
- Money moves only through `state.ledger.post(...)`; escrow is a transfer
  into a restricted account. Fees go through `modules::fees::collect`.
- Atomicity: validate, then post to the ledger, then mutate module state.
  On any error return early; `apply.rs` rolls the ledger back.

## Upgrading a network without restarting it

A network that holds real balances cannot be restarted from genesis, so
every change has to be one a running network can take. There are three
kinds of change that used to mean a restart, and each has a rule and a
test that enforces it. `cargo test` fails until the rule is followed.

**1. The layout of the state** (a field added, removed or retyped
anywhere inside `State`).

- A snapshot is `b"KEEL" | u32 schema | borsh(sections)`, one section per
  field of `State` (`keel-vm/src/migrate.rs`, `state.rs`).
- Bump `SCHEMA` and append one step to `STEPS` that rewrites the section
  it concerns from the old layout to the new one. Keep a copy of the old
  type beside the step (`mod v21 { ... }`) to decode with.
- A new field of `State` itself needs only the bump: a snapshot without
  that section gives the field its default.
- A step is a pure function of the old sections.
- Enforced by `tests/migrate.rs` (the snapshot of every schema since
  `BASELINE` still loads) and `tests/replay.rs` (a recorded snapshot,
  brought forward, equals the state the replay arrives at).
- A node that finds a snapshot from a layout it cannot read stops with an
  error. It never falls back to an older snapshot or to genesis.

**2. What a block does** (any change to the result of applying an action
or ending a block: a new refusal, a different fee, a new event, a changed
error code).

- Keep the old behaviour below an activation height and the new one from
  it: `if gov::feature_active(state, ctx.height, "0.4.0") { new } else {
  old }`. The version is the release that carries the change; governance
  activates it with a `SoftwareUpgrade { version, height }` proposal, and
  every node must run that version from that height (`upgrade_gate` in
  the node stops one that does not).
- A new action needs no gate to be added, but it must be refused before
  its activation height, so that a node on the previous version and a
  node on this one agree on every block until then.
- Enforced by `tests/replay.rs`: recorded blocks must reproduce the block
  hashes they were recorded with. An ungated change fails it.
- When a gated feature ships, record a stretch of chain that uses it:
  extend `scenario` in `tests/replay.rs` and run it with
  `KEEL_WRITE_REPLAY=<next number>`. A recording is never edited.

**3. The encoding of what is written into blocks.**

- Variants are appended, never moved (`tests/encoding.rs`).
- An action's fields never change. A new field is a new action.
  `keel-actions/tests/ts_vectors.rs` fails if a checked-in vector's bytes
  change, and new vectors go at the end.

**What still needs a new network:** anything in the genesis (the
allocation, the first validator set, the chain id, the starting
parameters). `BASELINE` in `migrate.rs` moves only when a network is
restarted; on a network that is never restarted it never moves.

**On the testnet** a restart (`reset_chain`) is still possible and is the
quick way out while iterating. The rules above are how a change is made
when a restart is not wanted, and the only way once it is not possible.
Before mainnet, each of the three has to have been done at least once on
the running testnet: a layout change with a step, a gated behaviour
change activated by a vote, and a new action.

## End to end
- `infra/dev/*-e2e.sh` are the integration checks; `NO_BUILD=1` reuses the
  release binaries, `DEVNET_IDLE_MS=1000` makes idle blocks fast. They share
  `devnet.sh stop` (which kills every local `keel-node`), so run one at a
  time. A change to the node, the observer or the signer is not done until
  `e2e.sh`, `custody-e2e.sh`, `sync-e2e.sh` and `failover-e2e.sh` pass
  locally; a change to signing or custody also needs `tss-e2e.sh` and
  `client-vault-e2e.sh` (a client-owned vault with its own HTTP signer).

## Parameters and module state
- `Params` keeps its layout: a new knob for a module goes into that module's
  own state (`state.clients.params` is the pattern) and is reached through
  `ParamChange` with a dotted key (`clients.usage_address_usd_micro`),
  routed in `gov::set_param`. New module states are appended at the end of
  `State`, which is a schema bump (see above).
- No numeric limit is a constant in a module. A cap, a floor, a window or a
  price that an action is checked against lives in `state.limits` (or the
  module's own params) with a key in `limits::PARAM_KEYS`, bounds in
  `limits::set_param`, and a row in `docs/governance.md`. The only literals
  left are protocol constants (block capacity, unit scales) and node-local
  tuning in `keel-node`.

## Build and test
- Use your own target dir: `CARGO_TARGET_DIR=$PWD/target-<name> cargo test -p <crate>`.
- Run `cargo clippy -p <crate> --all-targets` before finishing; the
  deny-lists in `clippy.toml` are mandatory.
- Every module ships tests under `crates/keel-vm/tests/<name>.rs` (or the
  crate's own tests) that drive `apply_block` end to end and assert
  `state.ledger.audit().mismatches.is_empty()`.
