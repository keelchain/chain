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
    usage = next((line for line in text.split("\n") if line.startswith("Usage:")), "")
    u = usage.replace("Usage:", "").strip()
    u = re.sub(r"\s*\[OPTIONS\]", "", u)
    u = re.sub(r"\[[A-Z_]+\](\.\.\.)?", "", u)
    u = re.sub(r"<([A-Z_]+)>(\.\.\.)?", lambda m: SAMPLE.get(m.group(1), "<" + m.group(1).lower().replace("_", " ") + ">"), u)
    # The usage line of a `keel send` subcommand leaves out what `send` itself needs.
    if binary == "keel" and path[:1] == ["send"] and "--secret" not in u:
        u = u.replace("keel send", "keel send --secret $KEEL_SECRET", 1)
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
        "- **`keel send` signs an action and submits it.** It takes the signer's",
        "  key as `--secret` (64 hex), the node as `--rpc` and the chain as",
        "  `--chain-id`; with `--wait <seconds>` it prints the receipt instead of",
        "  the transaction id. On the testnet: `--rpc https://testnet.keelchain.com/rpc",
        "  --chain-id 3`. The examples below leave `--rpc` and `--chain-id` out.",
        "- **The secret is an argument**, so it is visible in the machine's process",
        "  list while the command runs. Keep it in a variable (`$KEEL_SECRET`), not",
        "  in a script, and run it only on a machine you trust.",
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
