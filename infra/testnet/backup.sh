#!/usr/bin/env bash
# Daily backup of one host: the newest chain snapshot (with its sidecar and
# the epoch boundaries), the root-only config, and on host 0 the indexer
# database. Copied with rclone to the remote named in
# /etc/keelchain/rclone.conf (`keel-backups:`), keeping 14 days; without
# rclone.conf the archives stay under /var/backups/keel.
#
# The config holds this host's keys (the consensus key, the observer key,
# its share of the vault key and the passphrase that opens it), so an
# archive that contains it is as sensitive as the host. The rule:
#
#   - With AGE_RECIPIENT set, the whole archive is encrypted to it before
#     it is written anywhere. The matching identity is kept off the boxes.
#   - Without it, the config is left out: the archive holds only the chain
#     state, which is public. A host is then restored by a deploy, which
#     renders the config again.
#   - On a mainnet host AGE_RECIPIENT is required: the run fails without
#     it, because there a lost host must be restorable with its keys.
#   - A failed encryption fails the run. Nothing unencrypted that holds a
#     key is ever left on disk or copied out.
#
# Installed by deploy-remote.sh; run by keel-backup.timer as root.
set -euo pipefail
umask 077
ETC=${KEEL_ETC:-/etc/keelchain}; LIB=${KEEL_LIB:-/var/lib/keelchain}; OUT=${KEEL_BACKUP_DIR:-/var/backups/keel}
GENESIS=${KEEL_GENESIS:-/opt/keelchain/genesis.json}
set -a; . "$ETC/checkpoint.env"; set +a
N=${HOST_INDEX:-0}
# The external network this host's vault is on (validator-N.env).
EXT=$(sed -n 's/^EXTERNAL_NETWORK=//p' "$ETC/validator-$N.env" 2>/dev/null | head -1)
STAMP=$(date -u +%Y%m%dT%H%M%SZ)
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT" "$WORK/state"

ENCRYPT=0
if [ -n "${AGE_RECIPIENT:-}" ] && command -v age >/dev/null; then ENCRYPT=1; fi
if [ "$ENCRYPT" = 0 ] && [ "$EXT" = mainnet ]; then
  echo "backup refused: a mainnet host needs AGE_RECIPIENT (and age installed) so its keys are backed up encrypted" >&2
  exit 1
fi

VM="$LIB/validator-$N/vm"
NEWEST=$(ls "$VM"/snapshot-*.bin 2>/dev/null | sed -E 's/.*snapshot-([0-9]+)\.bin/\1/' | sort -n | tail -1 || true)
if [ -n "$NEWEST" ]; then
  cp "$VM/snapshot-$NEWEST.bin" "$WORK/state/"
  [ -f "$VM/snapshot-$NEWEST.json" ] && cp "$VM/snapshot-$NEWEST.json" "$WORK/state/"
  [ -f "$VM/boundaries.bin" ] && cp "$VM/boundaries.bin" "$WORK/state/"
fi
[ -f "$GENESIS" ] && cp "$GENESIS" "$WORK/state/"
if [ "$ENCRYPT" = 1 ]; then
  tar -C "$ETC" -czf "$WORK/etc-keelchain.tgz" .
else
  echo "AGE_RECIPIENT is not set: the config (and the keys in it) is left out of this backup"
fi
if [ "$N" = 0 ] && [ -f "$ETC/indexer.env" ]; then
  # shellcheck disable=SC1090
  DBURL=$(sed -n 's/^DATABASE_URL=//p' "$ETC/indexer.env")
  PGC=$(sed -n 's/^INDEXER_PG_CONTAINER=//p' "$ETC/checkpoint.env" 2>/dev/null || true)
  if [ -n "${PGC:-}" ]; then
    docker exec "$PGC" pg_dump --format=custom "$DBURL" > "$WORK/indexer.pgdump" 2>/dev/null || echo "pg_dump failed; continuing without the indexer database"
  fi
fi
# The archive is put together in the private work directory and only its
# final form is written to $OUT.
PLAIN="$WORK/keel-host$N-$STAMP.tar"
tar -C "$WORK" --exclude="$(basename "$PLAIN")" -cf "$PLAIN" .
if [ "$ENCRYPT" = 1 ]; then
  ARCHIVE="$OUT/keel-host$N-$STAMP.tar.age"
  if ! age -r "$AGE_RECIPIENT" -o "$ARCHIVE" "$PLAIN"; then
    rm -f "$ARCHIVE"
    echo "backup failed: could not encrypt to AGE_RECIPIENT; nothing was written" >&2
    exit 1
  fi
else
  ARCHIVE="$OUT/keel-host$N-$STAMP.tar"
  cp "$PLAIN" "$ARCHIVE"
fi
chmod 600 "$ARCHIVE"
echo "backup $ARCHIVE ($(du -h "$ARCHIVE" | cut -f1))"
# Local retention: 14 files.
ls -1t "$OUT"/keel-host"$N"-* 2>/dev/null | tail -n +15 | xargs -r rm -f
if [ -f "$ETC/rclone.conf" ] && command -v rclone >/dev/null; then
  rclone --config "$ETC/rclone.conf" copy "$ARCHIVE" "keel-backups:keel/host$N/"
  rclone --config "$ETC/rclone.conf" delete --min-age 14d "keel-backups:keel/host$N/" || true
  echo "copied to keel-backups:keel/host$N/"
fi
