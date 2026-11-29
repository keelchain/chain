#!/usr/bin/env bash
# Builds release/identities.json and release/genesis.json from the keys of
# every host. Run by the deploy workflow; prints public values only.
#
# A host's keys come in one of three forms.
#
#   Keys on the hosts only (required when KEEL_EXTERNAL_NETWORK is mainnet):
#     KEEL_CONSENSUS_PUBKEYS     comma separated, one per host: public keys
#     KEEL_OBSERVER_ACCOUNTS     comma separated, one per host: addresses
#     KEEL_VALIDATOR_ACCOUNTS    comma separated, one per host: addresses
#   Nothing secret is given to this script or to GitHub: the operator put
#   each host's keys on that host (infra/mainnet/keys.sh install), and the
#   genesis is built from the public halves.
#
#   Separate keys held as GitHub secrets (a staging rehearsal):
#     KEEL_CONSENSUS_KEY_<i>     64 hex: signs blocks, and nothing else
#     KEEL_OBSERVER_SECRET_<i>   64 hex: the observer and operating account
#     KEEL_VALIDATOR_ACCOUNTS    comma separated addresses, one per host: the
#                                account that owns the bond, earns the
#                                rewards and votes. Its key is never given
#                                to the deploy or to a host.
#
#   One seed (a test network):
#     KEEL_VALIDATOR_SEED_<i>    a decimal u64 that derives all three
#
# Needs: HOSTS_JSON, KEEL_CHAIN_ID, KEEL_VALIDATOR_BOND, bin/keel and
# bin/keel-node. Optional: KEEL_OBSERVER_THRESHOLD, KEEL_ATTESTER,
# KEEL_ARBITRATOR, KEEL_GENESIS_FUNDS, KEEL_ALLOCATION, KEEL_TEAM_GRANTS,
# KEEL_OPERATING_FLOAT (required on mainnet),
# KEEL_BTC_CHECKPOINT (required on mainnet: the Bitcoin header the light
# client starts from, as infra/mainnet/btc-checkpoint.sh prints it),
# KEEL_GENESIS_PARAMS (default infra/mainnet/genesis-params.json on
# mainnet, infra/testnet/genesis-params.json otherwise).
set -euo pipefail
umask 077
BIN=${KEEL_BIN:-bin}
OUT=${KEEL_RELEASE:-release}
EXT=${KEEL_EXTERNAL_NETWORK:-signet}
if [ "$EXT" = mainnet ]; then PARAMS=${KEEL_GENESIS_PARAMS:-infra/mainnet/genesis-params.json}
else PARAMS=${KEEL_GENESIS_PARAMS:-infra/testnet/genesis-params.json}; fi
fail() { echo "::error::$*"; exit 1; }
hex64() { case "$1" in *[!0-9a-fA-F]*) return 1;; esac; [ "${#1}" = 64 ]; }
mkdir -p "$OUT"
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
NHOSTS=$(python3 -c 'import json,os; print(len(json.loads(os.environ["HOSTS_JSON"])))')
IFS=',' read -r -a ACCOUNTS <<<"${KEEL_VALIDATOR_ACCOUNTS:-}"
IFS=',' read -r -a PUBKEYS <<<"${KEEL_CONSENSUS_PUBKEYS:-}"
IFS=',' read -r -a OBSERVERS <<<"${KEEL_OBSERVER_ACCOUNTS:-}"
if [ "$EXT" = mainnet ]; then
  # One host's keys must be worth nothing alone: the vault needs several
  # shares, a deposit several observers, a block two thirds of the
  # validators. With fewer than three hosts every one of those is one.
  [ "$NHOSTS" -ge 3 ] || fail "mainnet needs at least 3 hosts, so that no single host can sign for the vault, credit a deposit or decide a block; DEPLOY_HOSTS has $NHOSTS"
  [ -z "${KEEL_OBSERVER_THRESHOLD:-}" ] || [ "$KEEL_OBSERVER_THRESHOLD" -ge 2 ] || fail "mainnet: KEEL_OBSERVER_THRESHOLD must be at least 2"
  # The same number is how many signers must take part in a vault payout
  # (the deploy gives it to the ceremony). Two of three by default: one
  # host can be lost or compromised, and no single host can pay out.
  T=${KEEL_OBSERVER_THRESHOLD:-$(( (NHOSTS * 2 + 2) / 3 ))}
  [ "$T" -lt "$NHOSTS" ] || fail "mainnet: a threshold of $T of $NHOSTS means every host must be online to pay out and none can be lost; use fewer than all (2 of 3, 3 of 4)"
  echo "vault and observer threshold: $T of $NHOSTS"
fi

if [ "$EXT" = mainnet ]; then
  FLOAT=${KEEL_OPERATING_FLOAT:-}
  case "$FLOAT" in ''|*[!0-9]*) fail "mainnet: set KEEL_OPERATING_FLOAT, the KEEL (in orcas) each host's operating account starts with. It is charged to the community share and is in circulation from the first block, so it is stated, not defaulted (100000000 is 100 KEEL)";; esac
else
  FLOAT=${KEEL_OPERATING_FLOAT:-1000000000000}
fi
IDS="["
ARGS=""
for i in $(seq 0 $((NHOSTS-1))); do
  # A secret pasted with a line ending is still the same key.
  CKEY_VAR="KEEL_CONSENSUS_KEY_$i"; CKEY=$(printf '%s' "${!CKEY_VAR:-}" | tr -d '[:space:]')
  SEED_VAR="KEEL_VALIDATOR_SEED_$i"; SEED=$(printf '%s' "${!SEED_VAR:-}" | tr -d '[:space:]')
  if [ -n "${PUBKEYS[$i]:-}" ]; then
    CK=$(printf '%s' "${PUBKEYS[$i]}" | tr 'A-F' 'a-f'); OPS=$(printf '%s' "${OBSERVERS[$i]:-}" | tr 'A-F' 'a-f'); VAL=$(printf '%s' "${ACCOUNTS[$i]:-}" | tr 'A-F' 'a-f')
    hex64 "$CK"  || fail "variable KEEL_CONSENSUS_PUBKEYS: host $i's consensus public key must be 64 hex characters"
    hex64 "$OPS" || fail "variable KEEL_OBSERVER_ACCOUNTS needs the observer address of host $i (64 hex), comma separated in host order"
    hex64 "$VAL" || fail "variable KEEL_VALIDATOR_ACCOUNTS needs the validator account address of host $i (64 hex), comma separated in host order"
    [ "$CK" != "$OPS" ] && [ "$VAL" != "$OPS" ] && [ "$VAL" != "$CK" ] || fail "host $i: the consensus key, the observer key and the validator account must be three different keys"
    [ -z "$CKEY$SEED" ] || fail "host $i has its public keys in variables and also a key in a GitHub secret ($CKEY_VAR or $SEED_VAR): delete the secret, the keys live on the host only"
    MODE=host
  elif [ -n "$CKEY" ]; then
    [ "$EXT" != mainnet ] || fail "host $i: on mainnet no key is held by GitHub; put the keys on the host (infra/mainnet/keys.sh install), set the public values as variables (keys.sh publish) and delete the secret $CKEY_VAR"
    OSEC_VAR="KEEL_OBSERVER_SECRET_$i"; OSEC=$(printf '%s' "${!OSEC_VAR:-}" | tr -d '[:space:]')
    VAL="${ACCOUNTS[$i]:-}"
    hex64 "$CKEY" || fail "secret $CKEY_VAR must be 64 hex characters"
    hex64 "$OSEC" || fail "secret $OSEC_VAR is missing or not 64 hex characters (host $i has $CKEY_VAR, so it runs with separate keys)"
    hex64 "$VAL"  || fail "variable KEEL_VALIDATOR_ACCOUNTS needs the validator account address of host $i (64 hex), comma separated in host order"
    printf '%s\n' "$CKEY" > "$WORK/ck-$i"
    ID=$("$BIN/keel-node" --print-identity --key-file "$WORK/ck-$i" --port 1 --storage-dir "$WORK/id-$i" 2>"$WORK/err-$i") \
      || { cat "$WORK/err-$i"; fail "keel-node --print-identity failed for host $i"; }
    CK=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["consensus_key"])' "$ID")
    OPS=$(KEEL_SECRET="$OSEC" "$BIN/keel" address)
    [ "$CK" != "$OPS" ] || fail "host $i: the consensus key and the observer key are the same key; generate two"
    [ "$VAL" != "$OPS" ] && [ "$VAL" != "$CK" ] || fail "host $i: the validator account must be a third key, kept off the hosts"
    MODE=keys
  elif [ -n "$SEED" ]; then
    [ "$EXT" != mainnet ] || fail "host $i has only $SEED_VAR: a seed is a guessable key and is refused on mainnet; set $CKEY_VAR, KEEL_OBSERVER_SECRET_$i and KEEL_VALIDATOR_ACCOUNTS"
    case "$SEED" in *[!0-9]*) fail "secret $SEED_VAR must be a decimal u64";; esac
    ID=$("$BIN/keel-node" --print-identity --me "$SEED@0" --storage-dir "$WORK/id-$i" 2>"$WORK/err-$i") \
      || { cat "$WORK/err-$i"; fail "keel-node --print-identity failed for host $i"; }
    CK=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["consensus_key"])' "$ID")
    OPS=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["address"])' "$ID")
    VAL=$OPS
    MODE=seed
  else
    fail "host $i has no key: set $CKEY_VAR (with KEEL_OBSERVER_SECRET_$i and KEEL_VALIDATOR_ACCOUNTS), or on a test network $SEED_VAR (infra/testnet/README.md)"
  fi
  [ "$i" = 0 ] || IDS="$IDS,"
  # `address` is the host's observer and operating account: what the host
  # checks its own key against. `validator` owns the bond.
  IDS="$IDS{\"index\":$i,\"consensus_key\":\"$CK\",\"address\":\"$OPS\",\"validator\":\"$VAL\",\"keys\":\"$MODE\"}"
  ARGS="$ARGS --validator $CK:$VAL:$KEEL_VALIDATOR_BOND --observer $OPS"
  # The observer's key lives on the host; the bond that answers for what
  # it attests is the validator account's, whose key does not.
  [ "$VAL" = "$OPS" ] || ARGS="$ARGS --back $OPS:$VAL"
  # The operating account holds a KEEL float for its own actions. It comes
  # out of the community share and is spendable from the first block, so
  # on mainnet it is a number someone chose, not a default.
  ARGS="$ARGS --fund $OPS:KEEL:$FLOAT"
  # A test network also gives host 0 USDT to onboard clients with. On
  # mainnet every USDT is backed by a deposit: none is created at genesis.
  [ "$i" = 0 ] && [ "$EXT" != mainnet ] && ARGS="$ARGS --fund $OPS:USDT:1000000000000"
done
IDS="$IDS]"
echo "$IDS" > "$OUT/identities.json"
chmod 644 "$OUT/identities.json"
HOST0=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["address"])' "$OUT/identities.json")
if [ "$EXT" = mainnet ]; then
  [ -n "${KEEL_ATTESTER:-}" ] && [ -n "${KEEL_ARBITRATOR:-}" ] \
    || fail "on mainnet KEEL_ATTESTER and KEEL_ARBITRATOR must name keys held off the hosts; they are not defaulted to host 0"
fi
[ -n "${KEEL_OBSERVER_THRESHOLD:-}" ] && ARGS="$ARGS --observer-threshold $KEEL_OBSERVER_THRESHOLD"
ARGS="$ARGS --attester ${KEEL_ATTESTER:-$HOST0} --arbitrator ${KEEL_ARBITRATOR:-$HOST0}"
for f in $(echo "${KEEL_GENESIS_FUNDS:-}" | tr ',' ' '); do ARGS="$ARGS --fund $f"; done
# The tokenomics allocation is issued only when asked for: it is part of
# the genesis, so it takes effect with a reset.
[ "${KEEL_ALLOCATION:-}" = default ] && ARGS="$ARGS --allocation default"
# Team grants: KEEL_TEAM_GRANTS is `<address>:<basis points of the team
# bucket>`, comma separated. Whatever is not granted at genesis sits in a
# reserve that no action can move, so on mainnet the whole bucket has to be
# granted: the shares must add up to exactly 10000.
TEAM_TOTAL=0
for t in $(echo "${KEEL_TEAM_GRANTS:-}" | tr ',' ' '); do
  [ "${KEEL_ALLOCATION:-}" = default ] || fail "KEEL_TEAM_GRANTS needs KEEL_ALLOCATION=default: the grants are shares of the allocation's team bucket"
  share=${t##*:}
  case "$share" in ''|*[!0-9]*) fail "KEEL_TEAM_GRANTS: '$t' is not <address>:<basis points>";; esac
  TEAM_TOTAL=$((TEAM_TOTAL + share))
  ARGS="$ARGS --team $t"
done
if [ "$EXT" = mainnet ]; then
  [ "${KEEL_ALLOCATION:-}" = default ] || fail "mainnet: set KEEL_ALLOCATION=default so the KEEL allocation is issued at genesis"
  [ "$TEAM_TOTAL" = 10000 ] || fail "mainnet: KEEL_TEAM_GRANTS must name the team addresses and their shares, adding up to exactly 10000 basis points (they add up to $TEAM_TOTAL). Anything left ungranted would sit in a reserve that nothing can ever move"
fi
# The Bitcoin header the light client starts from. With it in the genesis,
# deposits are credited from the first block and nobody has to vote for a
# checkpoint; the observers relay every later header, which the chain
# checks by its proof of work. It is public: anyone can compare it with
# their own Bitcoin node.
if [ -n "${KEEL_BTC_CHECKPOINT:-}" ]; then
  printf '%s' "$KEEL_BTC_CHECKPOINT" > "$WORK/btc-checkpoint.json"
  CPNET=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["network"])' "$WORK/btc-checkpoint.json") \
    || fail "KEEL_BTC_CHECKPOINT is not the JSON infra/mainnet/btc-checkpoint.sh prints"
  [ "$EXT" != mainnet ] || [ "$CPNET" = 0 ] || fail "mainnet: KEEL_BTC_CHECKPOINT is a header of another Bitcoin network (network $CPNET, expected 0)"
  ARGS="$ARGS --btc-checkpoint $WORK/btc-checkpoint.json"
elif [ "$EXT" = mainnet ]; then
  fail "mainnet: set KEEL_BTC_CHECKPOINT to the output of infra/mainnet/btc-checkpoint.sh. Without it no Bitcoin deposit is credited until a checkpoint vote passes, which takes nine days"
fi
echo "starting parameters: $PARAMS"
# shellcheck disable=SC2086
"$BIN/keel" --chain-id "$KEEL_CHAIN_ID" genesis-build $ARGS --params-json "$PARAMS" --out "$OUT/genesis.json" --supply-out "$OUT/genesis-supply.json"
chmod 644 "$OUT/genesis.json" "$OUT/genesis-supply.json"
# The supply statement is published beside the genesis: what exists at the
# first block, every KEEL credit by address, and what is left to mint.
echo "supply statement:"; cat "$OUT/genesis-supply.json"; echo
cat "$OUT/identities.json"
