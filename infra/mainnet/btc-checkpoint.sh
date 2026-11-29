#!/usr/bin/env bash
# Prints the Bitcoin header a network's light client starts from, as one
# line of JSON for the KEEL_BTC_CHECKPOINT variable:
#
#   infra/mainnet/btc-checkpoint.sh                 # 6 blocks below the tip
#   infra/mainnet/btc-checkpoint.sh --depth 100
#   BITCOIN_CLI="bitcoin-cli -signet" infra/mainnet/btc-checkpoint.sh
#
# Run it against a Bitcoin node you trust, shortly before the launch. The
# header is public and proves nothing by being secret: anyone can run this
# against their own node and compare the block hash it prints with the
# genesis the network publishes.
#
# The genesis trusts this one header. Every later header reaches the chain
# through the observers' relay and is checked there (proof of work, target,
# linkage), so the checkpoint is never refreshed. A header buried six
# blocks deep has not been reorganised in Bitcoin's history since 2013; use
# a larger depth if you want more.
set -euo pipefail
DEPTH=6
while [ $# -gt 0 ]; do
  case "$1" in
    --depth) DEPTH=${2:?--depth needs a number}; shift 2;;
    *) echo "usage: btc-checkpoint.sh [--depth <blocks below the tip>]" >&2; exit 2;;
  esac
done
case "$DEPTH" in ''|*[!0-9]*) echo "--depth must be a number" >&2; exit 2;; esac
CLI=${BITCOIN_CLI:-bitcoin-cli}
# shellcheck disable=SC2086
btc() { $CLI "$@"; }
field() { python3 -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"; }
INFO=$(btc getblockchaininfo)
[ "$(echo "$INFO" | field initialblockdownload)" = False ] || { echo "the Bitcoin node is still syncing; wait until it has caught up" >&2; exit 1; }
case "$(echo "$INFO" | field chain)" in
  main) NET=0;; test|testnet4) NET=1;; signet) NET=2;; regtest) NET=3;;
  *) echo "unknown Bitcoin network" >&2; exit 1;;
esac
TIP=$(btc getblockcount)
H=$((TIP - DEPTH))
[ "$H" -ge 0 ] || { echo "the chain is shorter than --depth" >&2; exit 1; }
HASH=$(btc getblockhash "$H")
HEADER=$(btc getblockheader "$HASH" false)
# The retarget rule needs the time of the first block of this 2016-block period.
T0=$(btc getblockheader "$(btc getblockhash $((H - H % 2016)))" | field time)
echo "Bitcoin network $NET, height $H, block $HASH" >&2
printf '{"network":%s,"height":%s,"header":"%s","period_start_time":%s}\n' "$NET" "$H" "$HEADER" "$T0"
