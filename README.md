<p align="center"><img src="brand/keel-logo.svg" alt="Keelchain" height="48"></p>

# Keelchain

A settlement chain for peer-to-peer trading: on-chain escrow with arbitrated
disputes, threshold-signed vaults for Bitcoin, Ethereum and Tron, the `USDT`
stablecoin backed one to one by vaulted USDT, and no gas: an account acts on
the capacity of KEEL it locks and gets back. Public testnet at https://testnet.keelchain.com, site and wallet at
https://keelchain.com. Front ends are clients of the chain; anyone can build one
on the same API.

```
chain/                  Rust workspace: keel-node, keel-indexer, keel-observer, keel (CLI), keel-tss, libraries
sdk/ts/                 @keelchain/sdk: action encoding, Ed25519 signing, RPC client (TypeScript)
apps/explorer/          block explorer (Vite + React) over the indexer API
apps/wallet-extension/  Keel Wallet, MV3 browser extension exposing window.keel
site/                   keelchain.com (static)
brand/                  logo, mark, colours
infra/testnet/          deploy script, systemd units, nginx, genesis overrides, onboarding
infra/dev/              local devnet, e2e scripts (regtest bitcoind, LND, Tron mocks)
docs/                   how-it-works, whitepaper, tokenomics, wallet, explorer API, testnet
```

## Install the command-line tools

`keel` (the CLI), `keel-node`, `keel-indexer`, `keel-observer` and
`keel-tss`, built for Linux, macOS and Windows:

| System | Install | Or download |
|---|---|---|
| Linux, macOS | `curl -fsSL https://keelchain.com/install.sh \| sh` | [linux-x86_64](https://keelchain.com/downloads/keel-linux-x86_64.tar.gz), [linux-arm64](https://keelchain.com/downloads/keel-linux-arm64.tar.gz), [macos-arm64](https://keelchain.com/downloads/keel-macos-arm64.tar.gz), [macos-x86_64](https://keelchain.com/downloads/keel-macos-x86_64.tar.gz) |
| Windows (PowerShell) | `irm https://keelchain.com/install.ps1 \| iex` | [windows-x86_64](https://keelchain.com/downloads/keel-windows-x86_64.zip) (no `keel-tss`; use WSL for it) |

Checksums are in [SHA256SUMS](https://keelchain.com/downloads/SHA256SUMS)
and both scripts verify them. Then:

```
keel --version
keel --rpc https://testnet.keelchain.com/rpc status
```

That address is the public testnet's. `docs/endpoints.md` lists every
network's addresses and chain id.

`docs/install.md` ([keelchain.com/docs/install](https://keelchain.com/docs/install/))
has the steps per system, first commands, and building from source. The
`Release command-line tools` workflow publishes a release `keel-v<version>`;
the site deploy serves the newest one under `/downloads/`.

## Build and test

```
cd chain && cargo build --release && cargo test --workspace
cd sdk/ts && npm ci && npm run build && npm test
cd apps/explorer && npm ci && npm test && npm run build
cd apps/wallet-extension && npm ci && npm test && npm run package
```

Rust 1.98 and `m4` (GMP for the threshold-signing crate). A local devnet:
`infra/dev/devnet.sh`. End-to-end checks, each a script under `infra/dev/`
that starts real processes on loopback: `e2e.sh` (order fill, restart
catch-up), `custody-e2e.sh` (Bitcoin deposit and withdrawal on regtest),
`client-vault-e2e.sh` (the same through a client-owned vault and signer),
`sync-e2e.sh` (a fifth node joins from a snapshot), `failover-e2e.sh` (two
of three validators keep finalizing, one does not), `tss-e2e.sh` (2-of-3
threshold signers with the signing policy). CI runs the first four on every
push; the nightly workflow runs the threshold one, the throughput floor and
the consensus chaos cases.

## Testnet

The testnet is deployed only through GitHub Actions
(`.github/workflows/deploy-testnet.yml`): every push to `bleeding-edge` builds the
binaries, the explorer, the site and the wallet packages and installs them on
the box. Secrets and settings live in the `testnet` GitHub environment;
`infra/testnet/README.md` lists them and `docs/testnet.md` describes what runs.

`main` is the branch mainnet runs: it deploys only by hand, into its own
environment, and never resets a chain (`docs/dev-rules.md`, "Branches";
`infra/mainnet/README.md` for a launch).
`onboard-client.yml` gives a client account its roles and starting balances.

## Read next

- `docs/exchange.md`: getting started as an exchange: Keel Harbor, registration, the lock and the plan, step by step.
- `docs/models.md`: the two ways to run an exchange on Keel, and where funds sit in each.
- `docs/clients.md`: the integration contract for a client: roles, the per-network switch, reconciliation.
- `docs/how-it-works.md`: the chain end to end, module by module.
- `docs/governance.md`: every parameter governance can change, with defaults and bounds, and what it cannot.
- `docs/whitepaper.md` and `docs/tokenomics.md`: why, and the KEEL model.
- `docs/deposits.md`: funding an account with Bitcoin or Tron, and withdrawing.
- `docs/explorer-api.md`: the read API third parties build on.
- `docs/wallet.md`: the wallet's provider API and key model.
- `docs/launch.md`: the brand, hosting and the plan for third-party clients.

Contact: support@keelchain.com (questions, partnerships, API access,
roles), wallet@keelchain.com.
