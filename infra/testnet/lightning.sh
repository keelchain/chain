#!/usr/bin/env bash
# The Lightning node of a host: installs LND, writes its configuration and
# its unit, creates the wallet on a test network, and says when the node is
# ready for the observer. Run by deploy-remote.sh on host 0 when
# KEEL_LIGHTNING=1; safe to run again.
#
#   lightning.sh install             download LND and check its signature (once)
#   lightning.sh verify-release      only check the release's signature and print the verdict
#   lightning.sh configure           write lnd.conf and the unit, start it
#   lightning.sh bring-up            wait for it, create the wallet if there is none
#   lightning.sh ready               exit 0 once the REST API and the macaroon exist
#   lightning.sh status              one line about the node
#   lightning.sh observer-section    the [lightning] section for observer.toml
#
# Reads: EXTERNAL_NETWORK (signet | testnet | regtest | mainnet),
# BITCOIN_RPC_URL, BITCOIN_RPC_USER, BITCOIN_RPC_PASSWORD, LND_ALIAS.
#
# The node's wallet holds the Lightning pool's coins: it is hot by nature,
# and what it can lose is bounded by the pool cap on the chain. On a test
# network the wallet is created here with a generated password and no seed
# is shown. On mainnet it is not: create it yourself with `lncli create`,
# write the 24 words down, and put the password in the password file; this
# script then only unlocks it.
set -euo pipefail
umask 077
LND_VERSION=${LND_VERSION:-v0.18.5-beta}
LND_DIR=${LND_DIR:-/var/lib/keelchain/lnd}
ETC=${KEEL_ETC:-/etc/keelchain}
BIN_DIR=${LND_BIN_DIR:-/usr/local/bin}
EXT=${EXTERNAL_NETWORK:-signet}
REST=${LND_REST:-127.0.0.1:8080}
RPC=${LND_RPC:-127.0.0.1:10009}
P2P=${LND_P2P:-0.0.0.0:9735}
API=${LND_INVOICE_API:-127.0.0.1:7201}
PASSWORD_FILE="$ETC/lnd-wallet-password"
# LND keeps its files under data/chain/bitcoin/<network>.
MACAROON="$LND_DIR/data/chain/bitcoin/$EXT/admin.macaroon"
TLS="$LND_DIR/tls.cert"
SUDO=${LND_SUDO-sudo}

# The maintainer whose signature on the release manifest is required, and
# the fingerprint of that maintainer's primary key. Both are the ones the
# LND repository's own scripts/verify-install.sh lists. The key file is
# fetched, and trusted only if its fingerprint is this one.
LND_SIGNER=${LND_SIGNER:-roasbeef}
LND_SIGNER_FPR=${LND_SIGNER_FPR:-A5B61896952D9FDA83BC054CDC42612E89237182}
LND_KEY_URL=${LND_KEY_URL:-https://raw.githubusercontent.com/lightningnetwork/lnd/master/scripts/keys/$LND_SIGNER.asc}

# verify_manifest <dir>: <dir>/manifest.txt carries a valid signature
# (<dir>/manifest.sig) made by a key that belongs to LND_SIGNER_FPR.
verify_manifest() {
  local work=$1 home status
  command -v gpg >/dev/null || { echo "gpg is needed to check who signed the LND release (apt-get install gnupg)"; return 1; }
  home=$(mktemp -d); chmod 700 "$home"
  gpg --homedir "$home" --batch --quiet --import "$work/signer.asc" 2>/dev/null || { rm -rf "$home"; echo "the LND signer's key does not import"; return 1; }
  # The verdict is read from gpg's machine output: a VALIDSIG line whose
  # last field is the primary key, and a signature gpg calls good. A good
  # signature by a key that has since expired still proves who signed.
  status=$(gpg --homedir "$home" --batch --status-fd 1 --verify "$work/manifest.sig" "$work/manifest.txt" 2>/dev/null || true)
  rm -rf "$home"
  echo "$status" | grep -Eq '^\[GNUPG:\] (GOODSIG|EXPKEYSIG) ' \
    && echo "$status" | awk '$2 == "VALIDSIG" { print $NF }' | grep -qix "$LND_SIGNER_FPR"
}

install_lnd() {
  if [ -x "$BIN_DIR/lnd" ] && "$BIN_DIR/lnd" --version 2>/dev/null | grep -q "${LND_VERSION#v}"; then
    echo "lnd ${LND_VERSION} is installed"; return 0
  fi
  local arch; case "$(uname -m)" in x86_64) arch=amd64;; aarch64|arm64) arch=arm64;; *) echo "unsupported machine $(uname -m)"; return 1;; esac
  local name="lnd-linux-$arch-$LND_VERSION" base="https://github.com/lightningnetwork/lnd/releases/download/$LND_VERSION"
  local work; work=$(mktemp -d)
  curl -fsSL -o "$work/$name.tar.gz" "$base/$name.tar.gz"
  curl -fsSL -o "$work/manifest.txt" "$base/manifest-$LND_VERSION.txt"
  curl -fsSL -o "$work/manifest.sig" "$base/manifest-$LND_SIGNER-$LND_VERSION.sig"
  curl -fsSL -o "$work/signer.asc" "$LND_KEY_URL"
  # Two checks, in this order. The manifest is signed by the maintainer
  # whose key fingerprint is pinned above: that says who made the release.
  # The archive is the one that manifest lists: that says this download is
  # that release. Either failing installs nothing.
  verify_manifest "$work" || { echo "the LND release manifest is not signed by $LND_SIGNER ($LND_SIGNER_FPR); nothing was installed"; rm -rf "$work"; return 1; }
  (cd "$work" && grep " $name.tar.gz\$" manifest.txt | sha256sum -c -) || { echo "the LND archive does not match its manifest"; rm -rf "$work"; return 1; }
  tar -xzf "$work/$name.tar.gz" -C "$work"
  $SUDO install -m 755 "$work/$name/lnd" "$work/$name/lncli" "$BIN_DIR/"
  rm -rf "$work"
  echo "installed lnd $LND_VERSION, signed by $LND_SIGNER"
}

conf() {
  local host=${BITCOIN_RPC_URL:-http://127.0.0.1:38332}; host=${host#http://}; host=${host%/}
  cat <<CONF
[Application Options]
lnddir=$LND_DIR
alias=${LND_ALIAS:-keel}
listen=$P2P
rpclisten=$RPC
restlisten=$REST
wallet-unlock-password-file=$PASSWORD_FILE
wallet-unlock-allow-create=true
maxpendingchannels=4

[Bitcoin]
bitcoin.$EXT=true
bitcoin.node=bitcoind

[Bitcoind]
bitcoind.rpchost=$host
bitcoind.rpcuser=${BITCOIN_RPC_USER:-keel}
bitcoind.rpcpass=${BITCOIN_RPC_PASSWORD:?}
bitcoind.rpcpolling=true
CONF
}

configure() {
  command -v "$BIN_DIR/lnd" >/dev/null || { echo "lnd is not installed: run lightning.sh install"; return 1; }
  $SUDO install -d -m 700 "$LND_DIR"
  if ! $SUDO test -s "$PASSWORD_FILE"; then
    if [ "$EXT" = mainnet ]; then
      echo "mainnet: create the Lightning wallet yourself (lncli create), keep its 24 words offline, and write its password to $PASSWORD_FILE (mode 600)"
      return 1
    fi
    openssl rand -hex 24 | $SUDO tee "$PASSWORD_FILE" >/dev/null
    $SUDO chmod 600 "$PASSWORD_FILE"
  fi
  conf | $SUDO tee "$LND_DIR/lnd.conf" >/dev/null
  $SUDO chmod 600 "$LND_DIR/lnd.conf"
  [ -n "${LND_NO_SYSTEMD:-}" ] && return 0
  $SUDO tee /etc/systemd/system/keel-lnd.service >/dev/null <<UNIT
[Unit]
Description=Keelchain: Lightning node (LND)
After=network-online.target bitcoind.service
Wants=network-online.target

[Service]
ExecStart=$BIN_DIR/lnd --configfile=$LND_DIR/lnd.conf
Restart=always
RestartSec=10
LimitNOFILE=65536
MemoryMax=600M

[Install]
WantedBy=multi-user.target
UNIT
  $SUDO systemctl daemon-reload
  $SUDO systemctl enable keel-lnd >/dev/null 2>&1 || true
  $SUDO systemctl restart keel-lnd
}

# The node's state without a macaroon: NON_EXISTING (no wallet yet), LOCKED,
# UNLOCKED, RPC_ACTIVE or SERVER_ACTIVE; empty while it is not answering.
state() {
  curl -sk --max-time 5 "https://$REST/v1/state" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("state",""))' 2>/dev/null || true
}

# Creates the wallet on a test network: a fresh seed from the node itself,
# kept in a root-only file beside the password so the host's encrypted
# backup holds what is needed to recover the channels' funds.
create_wallet() {
  [ "$EXT" != mainnet ] || { echo "mainnet: the wallet is created by hand (lncli create)"; return 1; }
  local seed_file="$ETC/lnd-seed.json"
  $SUDO test -s "$seed_file" || curl -sk --max-time 20 "https://$REST/v1/genseed" | $SUDO tee "$seed_file" >/dev/null
  $SUDO chmod 600 "$seed_file"
  $SUDO python3 - "$seed_file" "$PASSWORD_FILE" <<'PY' | curl -sk --max-time 60 -o /dev/null -w '%{http_code}' -X POST -H 'content-type: application/json' --data-binary @- "https://$REST/v1/initwallet" | grep -q '^200$'
import base64, json, sys
seed = json.load(open(sys.argv[1]))
password = open(sys.argv[2]).read().strip().encode()
print(json.dumps({"wallet_password": base64.b64encode(password).decode(), "cipher_seed_mnemonic": seed["cipher_seed_mnemonic"]}))
PY
}

# Waits for the node to answer, creates its wallet if it has none (test
# networks), and returns once it is unlocked. The password file unlocks an
# existing wallet by itself.
bring_up() {
  local i
  for i in $(seq 1 "${LND_WAIT:-60}"); do
    case "$(state)" in
      NON_EXISTING) create_wallet && echo "created the Lightning wallet" || { echo "could not create the Lightning wallet"; return 1; };;
      RPC_ACTIVE|SERVER_ACTIVE) return 0;;
    esac
    sleep 2
  done
  echo "the Lightning node did not come up (state: $(state))"; return 1
}

ready() {
  $SUDO test -s "$MACAROON" && $SUDO test -s "$TLS" \
    && curl -sk --max-time 5 -o /dev/null "https://$REST/v1/state"
}

status() {
  if ! ready; then echo "lightning: not ready (the node is starting, locked, or not installed)"; return 0; fi
  local mac; mac=$($SUDO xxd -ps -c 4096 "$MACAROON")
  curl -sk --max-time 8 -H "Grpc-Metadata-macaroon: $mac" "https://$REST/v1/getinfo" | python3 -c '
import json,sys
d=json.load(sys.stdin)
print("lightning: node %s, %s channels active, %s pending, synced to chain: %s" % (d.get("identity_pubkey","?")[:16]+"…", d.get("num_active_channels",0), d.get("num_pending_channels",0), d.get("synced_to_chain")))'
}

observer_section() {
  cat <<SECTION

# The Lightning node on this host (lightning.sh). The invoice API is what
# the wallet asks for a deposit invoice, behind nginx at /ln/.
[lightning]
rest_url = "https://$REST"
macaroon_path = "$MACAROON"
tls_cert_path = "$TLS"
api_listen = "$API"
SECTION
}

case "${1:-}" in
  install) install_lnd;;
  verify-release)
    work=$(mktemp -d); base="https://github.com/lightningnetwork/lnd/releases/download/$LND_VERSION"
    curl -fsSL -o "$work/manifest.txt" "$base/manifest-$LND_VERSION.txt"
    curl -fsSL -o "$work/manifest.sig" "$base/manifest-$LND_SIGNER-$LND_VERSION.sig"
    curl -fsSL -o "$work/signer.asc" "$LND_KEY_URL"
    if verify_manifest "$work"; then rm -rf "$work"; echo "lnd $LND_VERSION: manifest signed by $LND_SIGNER ($LND_SIGNER_FPR)"
    else rm -rf "$work"; echo "lnd $LND_VERSION: the manifest is NOT signed by $LND_SIGNER ($LND_SIGNER_FPR)"; exit 1; fi;;
  configure) configure;;
  conf) conf;;
  bring-up) bring_up;;
  ready) ready;;
  status) status;;
  observer-section) observer_section;;
  *) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 2;;
esac
