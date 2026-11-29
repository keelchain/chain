#!/usr/bin/env python3
"""Generate docs/cli.md: every command of every Keel binary.

The reference is built by walking each binary's own `--help`, so a command
the binaries offer cannot be missing from it, and one that is not in it does
not exist. Run it after any change to a command, an option or a help text:

    infra/dev/cli-reference.py            # rewrite docs/cli.md
    infra/dev/cli-reference.py --check    # exit 1 if docs/cli.md is stale

Binaries are taken from $CARGO_TARGET_DIR/release (default chain/target),
so build them first: cargo build --release -p keel-cli -p keel-node
-p keel-observer -p keel-indexer -p keel-tss
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TARGET = os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "chain", "target")), "release")
OUT = os.path.join(ROOT, "docs", "cli.md")

BINARIES = [
    ("keel", "The client: keys, reads, and every action an account can sign."),
    ("keel-node", "A validator or follower node."),
    ("keel-observer", "An observer: watches the external networks, attests deposits, builds payouts."),
    ("keel-indexer", "The indexer and read API behind the explorer."),
    ("keel-tss", "The vault signer: key ceremony and the signing service."),
]

# One value per argument name, so the examples read like real commands.
SAMPLE = {
    "ADDRESS": "<address>", "TO": "<address>", "OWNER": "<address>", "CUSTODIAN": "<client address>",
    "SUBJECT": "<address>", "KEY": "<session key address>", "VALIDATOR": "<validator address>",
    "AMOUNT": "1000000", "ASSET": "USDT", "VIA": "TRON.USDT", "CHAIN": "TRON", "PAIR": "BTC-USDT",
    "PROPOSAL_ID": "7", "CHOICE": "Yes", "TITLE": '"Pay the audit"',
    "KIND": '\'{"TreasurySpend":{"to":"<address>","asset":"USDT","amount":1000000}}\'',
    "JSON": '\'{"Transfer":{"to":"<address>","asset":"USDT","amount":1000000}}\'',
    "ACTION": '\'{"Transfer":{"to":"<address>","asset":"USDT","amount":1000000}}\'',
    "TX": "<tx id>", "TX_ID": "<tx id>", "TIER": "1", "OFFER_ID": "12", "TRADE_ID": "34", "ORDER_ID": "56",
    "SIDE": "sell", "PRICE": "65000000000", "QUANTITY": "100000", "ROLE": "validator",
    "MESSAGE": '"hello"', "NAME": '"Acme Exchange"', "SCOPE": "client-ops", "SECRET": "$KEEL_SECRET",
}

OFFER = (
    '\'{"side":"sell","asset":"KEEL","fiat_currency":"EUR","payment_method":"SEPA","margin_bps":100,'
    '"fixed_price":null,"min_amount":1000000,"max_amount":100000000,"payment_window_secs":1800,"country":null,'
    '"min_tier":0,"terms":"Bank transfer in your own name.","instructions_hash":"<64 hex>"}\''
)

# Arguments written by hand where the usage line alone gives a poor example:
# the options that matter, and values in the format the command takes. Keyed
# by the command, without `keel send` / `keel sign` for an action. A command
# that is not here gets its example from its usage line and SAMPLE.
EXAMPLES = {
    "keel genesis-from-export": "--export balances.csv --addresses addresses.json --validators validators.json --reserves reserves.json --out genesis.json",
    "keel genesis-build": "--validator <consensus key>:<address>:1000000000000 --observer <address> --attester <address> --fund <address>:KEEL:5000000000 --out genesis.json",
    "keel load": "--accounts 100 --per-account 200 --threads 16",
    "keel book": "BTC-USDT --depth 10",
    "keel ensure-capacity": "--keel 100",
    "keel keygen": "--out validator.key",
    "keel address": "--secret-file validator.key",
    "order place": "BTC-USDT sell --price 65000000000 --quantity 100000",
    "offer create": OFFER,
    "offer update": "12 " + OFFER,
    "trade start": "12 1000000 95000 --instructions-hash <64 hex>",
    "trade paid": "34 --proof-hash <64 hex>",
    "trade dispute": "34 <64 hex>",
    "withdraw": "TRON.USDT <tron address> 1000000",
    "stake bond": "validator 1000000000000 --consensus-key <consensus key>",
    "gov propose": SAMPLE["TITLE"] + " " + SAMPLE["KIND"] + ' --description "Invoice 14, paid on delivery."',
    "custody register": "TRON --public-key <33-byte key hex> --chain-code <64 hex> --signer-url https://signer.example.com",
    "custody address": "TRON <client address> --owner <user address>",
    "custody withdraw": "TRON.TRX <tron address> 1000000",
    "custody swap": "USDT 1000000 --to deposit --on-behalf-of <user address>",
    "custody withdraw-usdt": "TRON.USDT <tron address> 1000000",
    "custody pay-out": "<user address> USDT <tron address> 1000000 --via TRON.USDT --fee <fee account address>=50000",
    "custody hold-deposits": "on",
    "custody release": "<user address> USDT 1000000",
    "custody transfer": "USDT --to <buyer address>=1000000 --on-behalf-of <seller address> --memo trade-34",
    "custody rotate": "TRON --public-key <33-byte key hex> --chain-code <64 hex> --signer-url https://signer-2.example.com",
    "custody retire": "TRON <client address> 1",
    "session authorize": "<session key address> --scope client-ops --expires-in-secs 2505600",
    "house-quote": "BTC-USDT --bid 100000@64900000000 --ask 100000@65100000000 --valid-until 120000",
    "buy-budget": "500",
    "lock-budget": "100000000",
    "unlock-budget": "100000000",
    "client-profile": '--name "Acme Exchange" --website acme.example --logo https://acme.example/logo.png',
    "lightning register": "<lightning node id>",
    "lightning fund": "1000000 <observer address>",
    "lightning sweep": "<bitcoin tx id> 1000000",
    "liquidity deposit": "USDT 1000000000",
    "liquidity withdraw": "1000000",
    "keel-node": "--key-file /etc/keelchain/consensus.key --port 3000 --advertise <public ip>:3000 --genesis genesis.json --storage-dir /var/lib/keel",
    "keel-observer run": "--config observer.toml",
    "keel-observer dev-signer": "--seed 1 --listen 127.0.0.1:7300",
    "keel-observer addresses": "--config observer.toml --chain TRON",
    "keel-observer register-vault": "--config observer.toml --chain TRON --public-key <33-byte key hex> --chain-code <64 hex> --signers <address>,<address>,<address> --threshold 2",
    "keel-indexer": "--network testnet --node-rpc http://127.0.0.1:5000 --database-url postgres://keel:<password>@localhost/keel_indexer --listen 127.0.0.1:6100",
    "keel-tss gen-primes": "--out primes.json",
    "keel-tss keygen": "--index 0 --n 3 --t 2 --peers 10.0.0.1:7200,10.0.0.2:7200,10.0.0.3:7200 --eid vault-2026-11 --out share-0.json --primes primes.json",
    "keel-tss pubkey": "--share share-0.json",
    "keel-tss serve": "--share share-0.json --peers 10.0.0.1:7200,10.0.0.2:7200,10.0.0.3:7200 --http 127.0.0.1:7100 --policy-rpc http://127.0.0.1:5000",
}


def run_help(binary, path):
    args = [os.path.join(TARGET, binary)] + path + ["--help"]
    # `keel send` refuses even --help of a subcommand without its required --secret.
    if binary == "keel" and path[:1] == ["send"] and len(path) > 1:
        args = [os.path.join(TARGET, binary), "send", "--secret", "00"] + path[1:] + ["--help"]
    return subprocess.run(args, capture_output=True, text=True).stdout.strip()


def subcommands(text):
    m = re.search(r"^Commands:\n(.*?)(?:\n\n|\Z)", text, re.S | re.M)
    if not m:
        return []
    names = [re.match(r"^  ([a-z0-9-]+)\b", line) for line in m.group(1).split("\n")]
    return [n.group(1) for n in names if n and n.group(1) != "help"]


def walk(binary, path, out):
    text = run_help(binary, path)
    subs = subcommands(text)
    if not subs:
        out.append((path, text))
    for s in subs:
        walk(binary, path + [s], out)


def example(binary, path, text):
    action = binary == "keel" and path[:1] in (["send"], ["sign"])
    # The signing key comes from KEEL_SECRET or --secret-file (see the top of
    # the page), so an example is the command alone.
    prefix = f"keel {path[0]}" if action else binary
    key = " ".join(path[1:]) if action else " ".join([binary] + path)
    if key in EXAMPLES:
        rest = path[1:] if action else path
        return " ".join(x for x in [prefix] + rest + [EXAMPLES[key]] if x)
    usage = next((line for line in text.split("\n") if line.startswith("Usage:")), "")
    u = usage.replace("Usage:", "").strip()
    u = re.sub(r"\s*\[OPTIONS\]", "", u)
    u = re.sub(r"\[[A-Z_]+\](\.\.\.)?", "", u)
    u = re.sub(r"<([A-Z_]+)>(\.\.\.)?", lambda m: SAMPLE.get(m.group(1), "<" + m.group(1).lower().replace("_", " ") + ">"), u)
    return re.sub(r"\s+", " ", u).strip()


def render():
    lines = [
        "# Command line reference",
        "",
        "Every command of every Keel program, generated from the programs' own",
        "`--help` by `infra/dev/cli-reference.py`. A command that is not on this",
        "page does not exist. `install.md` is how to get the programs.",
        "",
        "Three things hold everywhere:",
        "",
        "- **Amounts are whole numbers in smallest units.** 1 KEEL is 1,000,000",
        "  orcas and 1 USDT is 1,000,000, so `1000000` is one of either.",
        "- **`keel send` signs an action and submits it.** It takes the node as",
        "  `--rpc` and the chain as `--chain-id`; with `--wait <seconds>` it prints",
        "  the receipt instead of the transaction id. `endpoints.md` has each",
        "  network's values: `--rpc $KEEL_RPC --chain-id $KEEL_CHAIN_ID`. The",
        "  examples below leave both out.",
        "- **The signing key is not typed on the command line.** `keel send`,",
        "  `keel sign` and `keel ensure-capacity` take it, in this order, from",
        "  `--secret-file <file>` (a file only its owner can read, as `keel keygen",
        "  --out <file>` writes it), from the `KEEL_SECRET` environment variable, or",
        "  from `--secret <hex>`. Anything on a command line is visible to every",
        "  user of the machine while the command runs, so `--secret` is for a",
        "  devnet; `--secret -` reads the key from standard input. The examples",
        "  below assume `KEEL_SECRET` is set or `--secret-file` is added.",
        "",
        "Each entry is the command's own description, an example with sample",
        "values, and the program's usage and options word for word.",
        "",
    ]
    total = 0
    for binary, about in BINARIES:
        if not os.path.exists(os.path.join(TARGET, binary)):
            sys.exit(f"{binary} is not built in {TARGET}; see the top of this script")
        leaves = []
        walk(binary, [], leaves)
        lines += [f"## `{binary}`", "", about, ""]
        lines += [f"- [`{' '.join([binary] + p)}`](#{'-'.join([binary] + p)})" for p, _ in leaves]
        lines.append("")
        for path, text in leaves:
            total += 1
            name = " ".join([binary] + path)
            description = "" if text.startswith("Usage:") else text.split("\n\n")[0].strip()
            body = text[text.index("Usage:"):] if "Usage:" in text else text
            lines += [f"### `{name}`", ""]
            if description:
                lines += [description, ""]
            lines += ["```", example(binary, path, text), "```", "", "```", body, "```", ""]
    lines.insert(6, f"{total} commands.")
    lines.insert(7, "")
    return "\n".join(lines).rstrip() + "\n"


if __name__ == "__main__":
    doc = render()
    if "--check" in sys.argv:
        current = open(OUT).read() if os.path.exists(OUT) else ""
        if current != doc:
            sys.exit("docs/cli.md is out of date: run infra/dev/cli-reference.py")
        print("docs/cli.md is up to date")
    else:
        open(OUT, "w").write(doc)
        print(f"wrote {OUT}: {doc.count(chr(10) + '### ')} commands")
