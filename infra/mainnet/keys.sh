#!/usr/bin/env bash
# Generates every key a Keel network needs before its genesis, on the
# operator's own machine, and puts each one where it belongs without it
# ever appearing on a screen, on a command line, in a log or on GitHub.
#
#   infra/mainnet/keys.sh generate --hosts 3 --out ~/keel-mainnet-keys ...
#   infra/mainnet/keys.sh verify   --out ~/keel-mainnet-keys
#   infra/mainnet/keys.sh install  --out ~/keel-mainnet-keys --index 0 --host user@host
#   infra/mainnet/keys.sh publish  --out ~/keel-mainnet-keys --repo <owner/repo> --env mainnet
#
# generate  makes the keys as files only their owner can read, and writes
#           the two files that hold no secret: public.env (addresses and
#           public keys) and MANIFEST.txt (what each file is and where it
#           has to end up).
# verify    re-derives every public value from the key files and compares
#           it with public.env: run it after copying the folder anywhere,
#           and before the genesis is built.
# install   copies one host's keys to that host, over your own SSH session,
#           into /etc/keelchain/keys (root only). Run it once per host.
# publish   sets the public values (addresses, public keys) as variables of
#           the GitHub environment, which is all the deploy needs to build
#           the genesis. No secret goes to GitHub.
#
# Why no key is on GitHub: a key that can sign blocks, attest deposits or
# open a share of the vault would otherwise be readable by whoever controls
# the repository or its workflows. Each host holds only its own keys, and
# no single host's keys can do anything alone: the vault needs `t` shares,
# a deposit needs a quorum of observers, a block needs two thirds of the
# validators. That only holds with several hosts, so a real network has at
# least three, at different providers.
#
# What this does not make, on purpose:
#   - the vault key. It never exists in one place: the TSS ceremony makes
#     one share on each signer host (the `TSS ceremony` workflow);
#   - the validator, attester and arbitrator account keys, unless you ask
#     (--with-accounts). Those own the bond and the roles. Make them in
#     Keel Wallet or on an offline machine and give this script only their
#     addresses.
#
# Run it on a machine you trust, with an encrypted disk, not on a server
# and not in CI. Needs: keel (docs/install.md), age-keygen, openssl; ssh
# for `install`, gh for `publish`; wg for the private network between
# hosts (optional).
set -euo pipefail
umask 077

die() { echo "keys.sh: $*" >&2; exit 1; }
say() { printf '\n== %s\n' "$*"; }
need() { command -v "$1" >/dev/null || die "$1 is not installed ($2)"; }

CMD=${1:-}; shift || true
HOSTS=""; OUT=""; REPO=""; ENVIRONMENT=mainnet; WITH_ACCOUNTS=0; ASSUME_YES=0; INDEX=""; HOST=""
VALIDATOR_ACCOUNTS=""; ATTESTER=""; ARBITRATOR=""
while [ $# -gt 0 ]; do
  case "$1" in
    --hosts) HOSTS=$2; shift 2;;
    --out) OUT=$2; shift 2;;
    --repo) REPO=$2; shift 2;;
    --env) ENVIRONMENT=$2; shift 2;;
    --index) INDEX=$2; shift 2;;
    --host) HOST=$2; shift 2;;
    --validator-accounts) VALIDATOR_ACCOUNTS=$2; shift 2;;
    --attester) ATTESTER=$2; shift 2;;
    --arbitrator) ARBITRATOR=$2; shift 2;;
    --with-accounts) WITH_ACCOUNTS=1; shift;;
    --yes) ASSUME_YES=1; shift;;
    *) die "unknown option $1";;
  esac
done
[ -n "$OUT" ] || die "pass --out <folder>"
KEEL=${KEEL_BIN:-keel}
hex64() { case "$1" in *[!0-9a-fA-F]*) return 1;; esac; [ "${#1}" = 64 ]; }
# The address of a key file, without the key leaving the file.
address_of() { "$KEEL" address --secret-file "$1"; }
confirm() {
  [ "$ASSUME_YES" = 1 ] && return 0
  printf '%s [type yes] ' "$1"; read -r answer; [ "$answer" = yes ]
}

generate() {
  [ -n "$HOSTS" ] || die "pass --hosts <number of validator hosts>"
  case "$HOSTS" in *[!0-9]*|0) die "--hosts is a number, at least 1";; esac
  need "$KEEL" "docs/install.md"; need age-keygen "the age package"; need openssl "openssl"
  [ -z "${CI:-}" ] || die "this is run on your own machine, never in CI"
  [ ! -e "$OUT" ] || die "$OUT exists: keys are never generated over existing ones; choose a new folder"
  mkdir -p "$OUT"; chmod 700 "$OUT"

  say "1 of 5: the backup key"
  # Every host's daily backup, which contains that host's keys, is
  # encrypted to this. Only the public half ever goes near a host.
  age-keygen -o "$OUT/backup-identity.txt" 2>/dev/null
  AGE_RECIPIENT=$(grep -o 'age1[0-9a-z]*' "$OUT/backup-identity.txt" | head -1)
  echo "made backup-identity.txt; its public half is $AGE_RECIPIENT"

  say "2 of 5: each host's two hot keys"
  CONSENSUS=""; OBSERVERS=""
  for i in $(seq 0 $((HOSTS-1))); do
    mkdir -p "$OUT/host-$i"
    "$KEEL" keygen --out "$OUT/host-$i/consensus.key" >/dev/null
    "$KEEL" keygen --out "$OUT/host-$i/observer.key" >/dev/null
    c=$(address_of "$OUT/host-$i/consensus.key"); o=$(address_of "$OUT/host-$i/observer.key")
    CONSENSUS="$CONSENSUS${CONSENSUS:+,}$c"; OBSERVERS="$OBSERVERS${OBSERVERS:+,}$o"
    echo "host $i: consensus key $c"
    echo "host $i: observer and operating account $o"
    if command -v wg >/dev/null; then
      wg genkey > "$OUT/host-$i/wireguard.key"
      wg pubkey < "$OUT/host-$i/wireguard.key" > "$OUT/host-$i/wireguard.pub"
    fi
  done

  say "3 of 5: the accounts that own the bonds and the roles"
  if [ "$WITH_ACCOUNTS" = 1 ]; then
    echo "generating them here, as files. Move the offline/ folder to cold storage"
    echo "once the addresses are recorded: no host and no workflow ever needs it."
    mkdir -p "$OUT/offline"
    VALIDATOR_ACCOUNTS=""
    for i in $(seq 0 $((HOSTS-1))); do
      "$KEEL" keygen --out "$OUT/offline/validator-account-$i.key" >/dev/null
      VALIDATOR_ACCOUNTS="$VALIDATOR_ACCOUNTS${VALIDATOR_ACCOUNTS:+,}$(address_of "$OUT/offline/validator-account-$i.key")"
    done
    "$KEEL" keygen --out "$OUT/offline/attester.key" >/dev/null
    "$KEEL" keygen --out "$OUT/offline/arbitrator.key" >/dev/null
    ATTESTER=$(address_of "$OUT/offline/attester.key")
    ARBITRATOR=$(address_of "$OUT/offline/arbitrator.key")
  else
    [ -n "$VALIDATOR_ACCOUNTS" ] && [ -n "$ATTESTER" ] && [ -n "$ARBITRATOR" ] || die "pass the addresses you made in Keel Wallet or offline: --validator-accounts <a,b,...> --attester <address> --arbitrator <address> (or --with-accounts to generate them here)"
    IFS=',' read -r -a list <<<"$VALIDATOR_ACCOUNTS"
    [ "${#list[@]}" = "$HOSTS" ] || die "--validator-accounts needs $HOSTS addresses, one per host"
    for a in "${list[@]}" "$ATTESTER" "$ARBITRATOR"; do hex64 "$a" || die "$a is not an address (64 hex)"; done
  fi
  echo "validator accounts: $VALIDATOR_ACCOUNTS"
  echo "attester: $ATTESTER"
  echo "arbitrator: $ARBITRATOR"

  say "4 of 5: each signer's passphrase, and the signers' transport key"
  # The vault key itself is made later, by the TSS ceremony, one share per
  # host, and never exists whole. A passphrase encrypts a host's share at
  # rest; each host has its own, so the passphrase of one host opens
  # nothing on another. The transport key is shared: it is how the signers
  # recognise each other, and it signs nothing by itself.
  for i in $(seq 0 $((HOSTS-1))); do openssl rand -base64 32 > "$OUT/host-$i/tss-passphrase.txt"; done
  openssl rand -hex 32 > "$OUT/tss-transport.key"
  echo "made a tss-passphrase.txt for each host, and tss-transport.key"

  say "5 of 5: the record"
  {
    echo "# Public values only. Safe to keep anywhere."
    echo "HOSTS=$HOSTS"
    echo "AGE_RECIPIENT=$AGE_RECIPIENT"
    echo "CONSENSUS_KEYS=$CONSENSUS"
    echo "OBSERVER_ACCOUNTS=$OBSERVERS"
    echo "KEEL_VALIDATOR_ACCOUNTS=$VALIDATOR_ACCOUNTS"
    echo "KEEL_ATTESTER=$ATTESTER"
    echo "KEEL_ARBITRATOR=$ARBITRATOR"
  } > "$OUT/public.env"
  chmod 644 "$OUT/public.env"
  {
    echo "Keel network keys, generated $(date -u +%Y-%m-%d). This file holds no secret."
    echo
    echo "FILE                              WHAT IT IS                                   GOES TO"
    echo "backup-identity.txt               opens every host backup                      offline only: paper or steel, two places. Never to a host or to GitHub."
    for i in $(seq 0 $((HOSTS-1))); do
      echo "host-$i/consensus.key              host $i signs blocks with it                  host $i only (keys.sh install); a second copy offline"
      echo "host-$i/observer.key               host $i observer and operating account        host $i only (keys.sh install); a second copy offline"
      echo "host-$i/tss-passphrase.txt         decrypts host $i's share of the vault key     host $i only (keys.sh install); a second copy offline"
      [ -f "$OUT/host-$i/wireguard.key" ] && echo "host-$i/wireguard.key              host $i private network key                   host $i only (keys.sh install)"
    done
    echo "tss-transport.key                 authenticates the signers to each other      every signer host (keys.sh install)"
    [ "$WITH_ACCOUNTS" = 1 ] && echo "offline/*.key                     own the bonds and the roles                  cold storage. Never to a host or to GitHub."
    echo "public.env                        addresses and public keys                    anywhere; the upload sets them as variables"
    echo
    echo "Next:"
    echo "  1. keys.sh verify --out <this folder>"
    echo "  2. copy backup-identity.txt, and offline/ if present, to their offline homes; check you can read the copies"
    echo "  3. keys.sh install --out <this folder> --index <i> --host <user@host>, once per host"
    echo "  4. keys.sh publish --out <this folder> --repo <owner/repo> --env <environment>"
    echo "  5. run the TSS ceremony workflow, then the deploy"
    echo "  6. when the network runs and a restore from backup has been tried, destroy this folder (shred -u on each file)"
  } > "$OUT/MANIFEST.txt"
  chmod 644 "$OUT/MANIFEST.txt"
  echo "wrote public.env and MANIFEST.txt in $OUT"
  echo
  cat "$OUT/MANIFEST.txt"
}

# The public values the key files give now.
derive() {
  # shellcheck disable=SC1091
  . "$OUT/public.env"
  local c="" o=""
  for i in $(seq 0 $((HOSTS-1))); do
    c="$c${c:+,}$(address_of "$OUT/host-$i/consensus.key")"
    o="$o${o:+,}$(address_of "$OUT/host-$i/observer.key")"
  done
  DERIVED_CONSENSUS=$c; DERIVED_OBSERVERS=$o
  DERIVED_RECIPIENT=$(grep -o 'age1[0-9a-z]*' "$OUT/backup-identity.txt" 2>/dev/null | head -1 || true)
}

verify() {
  need "$KEEL" "docs/install.md"
  [ -f "$OUT/public.env" ] || die "$OUT/public.env is missing: not a folder made by generate"
  derive
  local bad=0
  check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "WRONG $1"; bad=1; fi; }
  check "consensus keys match their files" "$CONSENSUS_KEYS" "$DERIVED_CONSENSUS"
  check "observer accounts match their files" "$OBSERVER_ACCOUNTS" "$DERIVED_OBSERVERS"
  if [ -f "$OUT/backup-identity.txt" ]; then
    check "backup public key matches its identity" "$AGE_RECIPIENT" "$DERIVED_RECIPIENT"
  else
    echo "note  backup-identity.txt is not here (moved offline, as it should be once copied)"
  fi
  # No key used twice, and none of the hot keys is also an owner account.
  local all dup
  all=$(echo "$CONSENSUS_KEYS,$OBSERVER_ACCOUNTS,$KEEL_VALIDATOR_ACCOUNTS,$KEEL_ATTESTER,$KEEL_ARBITRATOR" | tr ',' '\n')
  dup=$(echo "$all" | sort | uniq -d | grep -v -e "^$KEEL_ATTESTER\$" -e "^$KEEL_ARBITRATOR\$" || true)
  if [ -z "$dup" ]; then echo "ok    every host key is a different key"; else echo "WRONG the same key is used twice: $dup"; bad=1; fi
  # Every signer has a passphrase of its own.
  local passes; passes=$(cat "$OUT"/host-*/tss-passphrase.txt 2>/dev/null | sort | uniq -d || true)
  if [ -z "$passes" ]; then echo "ok    every signer has its own passphrase"; else echo "WRONG two signers share a passphrase"; bad=1; fi
  for f in "$OUT"/host-*/*.key "$OUT"/host-*/tss-passphrase.txt "$OUT"/tss-* "$OUT"/backup-identity.txt "$OUT"/offline/*.key; do
    [ -e "$f" ] || continue
    mode=$(stat -c %a "$f" 2>/dev/null || stat -f %Lp "$f")
    if [ "$mode" != 600 ]; then echo "WRONG $f is mode $mode, not 600"; bad=1; fi
  done
  [ "$bad" = 0 ] && echo "ok    key files are readable by their owner only"
  [ "$bad" = 0 ] || die "verification failed"
  echo "verified"
}

# Copies host <index>'s keys to that host. Each file travels on the SSH
# session's standard input and is written by root on the other side: it is
# never an argument, on either machine.
install() {
  need "$KEEL" "docs/install.md"
  [ -n "$INDEX" ] && [ -n "$HOST" ] || die "pass --index <host number> --host <user@host>"
  [ -d "$OUT/host-$INDEX" ] || die "$OUT/host-$INDEX does not exist"
  verify
  local ssh=${KEYS_SSH:-ssh} dir=${KEEL_REMOTE_KEYS:-/etc/keelchain/keys} sudo=${KEYS_REMOTE_SUDO-sudo}
  echo
  echo "This copies to $HOST, into $dir (root only):"
  echo "  consensus.key, observer.key and tss-passphrase of host $INDEX, and tss-transport.key$([ -f "$OUT/host-$INDEX/wireguard.key" ] && echo ", wireguard.key")"
  confirm "Proceed?" || die "nothing was copied"
  put() { # put <local file> <remote name>
    tr -d '\r\n' < "$1" | $ssh "$HOST" "$sudo install -d -m 700 $dir && $sudo sh -c 'umask 077; cat > $dir/$2.new && mv $dir/$2.new $dir/$2'" \
      && echo "installed $2"
  }
  put "$OUT/host-$INDEX/consensus.key" consensus.key
  put "$OUT/host-$INDEX/observer.key" observer.key
  put "$OUT/host-$INDEX/tss-passphrase.txt" tss-passphrase
  put "$OUT/tss-transport.key" tss-transport.key
  [ -f "$OUT/host-$INDEX/wireguard.key" ] && put "$OUT/host-$INDEX/wireguard.key" wireguard.key
  # The host must hold the keys this folder says it holds.
  local want got
  want=$(address_of "$OUT/host-$INDEX/observer.key")
  got=$($ssh "$HOST" "$sudo ${KEEL_REMOTE_BIN:-/opt/keelchain/bin/keel} address --secret-file $dir/observer.key" 2>/dev/null || true)
  if [ "$got" = "$want" ]; then echo "host $INDEX reads its observer key back as $want"
  else echo "note: could not read the key back on the host (keel is installed there by the first deploy); expected $want"; fi
}

publish() {
  need gh "the GitHub CLI"; need "$KEEL" "docs/install.md"
  [ -n "$REPO" ] || die "pass --repo <owner/repo>"
  verify
  # shellcheck disable=SC1091
  . "$OUT/public.env"
  echo
  echo "This sets variables (public values only) in the '$ENVIRONMENT' environment of $REPO:"
  echo "  KEEL_CONSENSUS_PUBKEYS, KEEL_OBSERVER_ACCOUNTS, KEEL_VALIDATOR_ACCOUNTS, KEEL_ATTESTER, KEEL_ARBITRATOR, AGE_RECIPIENT, KEEL_SIGNER_MODE=tss"
  echo "No secret is sent to GitHub."
  confirm "Proceed?" || die "nothing was published"
  variable() { gh variable set "$1" --repo "$REPO" --env "$ENVIRONMENT" --body "$2" && echo "set variable $1"; }
  variable KEEL_CONSENSUS_PUBKEYS "$CONSENSUS_KEYS"
  variable KEEL_OBSERVER_ACCOUNTS "$OBSERVER_ACCOUNTS"
  variable KEEL_VALIDATOR_ACCOUNTS "$KEEL_VALIDATOR_ACCOUNTS"
  variable KEEL_ATTESTER "$KEEL_ATTESTER"
  variable KEEL_ARBITRATOR "$KEEL_ARBITRATOR"
  variable AGE_RECIPIENT "$AGE_RECIPIENT"
  variable KEEL_SIGNER_MODE tss
  if ls "$OUT"/host-*/wireguard.pub >/dev/null 2>&1; then
    pubs=$(for i in $(seq 0 $((HOSTS-1))); do printf '"%s",' "$(cat "$OUT/host-$i/wireguard.pub")"; done)
    variable WG_PUBKEYS "[${pubs%,}]"
  fi
  echo
  echo "published. Still to set by hand: DEPLOY_HOSTS, KEEL_CHAIN_ID, KEEL_EXTERNAL_NETWORK, KEEL_ALLOCATION,"
  echo "the SSH deploy key and the service credentials (infra/testnet/README.md)."
}

case "$CMD" in
  generate) generate;;
  verify) verify;;
  install) install;;
  publish) publish;;
  *) sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 2;;
esac
