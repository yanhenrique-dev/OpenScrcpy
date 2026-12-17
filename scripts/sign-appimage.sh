#!/bin/bash
# Signs an AppImage for the OpenScrcpy in-app updater.
#
# The updater embeds the Minisign public key from src-tauri/tauri.conf.json,
# expects a `<artifact>.sig` asset containing base64 of the Minisign signature
# file, and requires the signature's trusted comment to contain
# `version:<version>`.
#
# Environment:
#   TAURI_SIGNING_PRIVATE_KEY           base64/raw Minisign secret key or a file path
#   TAURI_SIGNING_PRIVATE_KEY_PASSWORD  password for the encrypted secret key
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APPIMAGE="${1:?usage: sign-appimage.sh <AppImage>}"
VERSION="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
KEY_ENV="${TAURI_SIGNING_PRIVATE_KEY:-}"
PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"

if [ -z "$KEY_ENV" ]; then
  echo "error: TAURI_SIGNING_PRIVATE_KEY is not set" >&2
  exit 1
fi
if [ ! -f "$APPIMAGE" ]; then
  echo "error: artifact not found: $APPIMAGE" >&2
  exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
KEYFILE="$TMP/signing.key"

if [ -f "$KEY_ENV" ]; then
  cp "$KEY_ENV" "$KEYFILE"
else
  printf '%s' "$KEY_ENV" > "$TMP/key.raw"
  if grep -q "untrusted comment:" "$TMP/key.raw"; then
    cp "$TMP/key.raw" "$KEYFILE"
  elif base64 -d "$TMP/key.raw" > "$KEYFILE" 2>/dev/null && grep -q "untrusted comment:" "$KEYFILE"; then
    :
  else
    cp "$TMP/key.raw" "$KEYFILE"
  fi
fi

# Some Tauri keys are base64-encoded twice (key file content is itself base64).
if ! head -1 "$KEYFILE" | grep -q "untrusted comment:"; then
  if base64 -d "$KEYFILE" > "$TMP/key.decoded" 2>/dev/null && head -1 "$TMP/key.decoded" | grep -q "untrusted comment:"; then
    mv "$TMP/key.decoded" "$KEYFILE"
  fi
fi
if ! head -1 "$KEYFILE" | grep -q "untrusted comment:"; then
  echo "error: could not decode TAURI_SIGNING_PRIVATE_KEY as a Minisign secret key" >&2
  exit 1
fi
chmod 600 "$KEYFILE"

# Public key embedded in the app (same key as src-tauri/tauri.conf.json).
# `PUBKEY_FILE` can override it for local signing-key verification tests.
if [ -n "${PUBKEY_FILE:-}" ]; then
  PUB="${PUBKEY_FILE}"
else
  PUB="$TMP/openscrcpy.pub"
  python3 - "$ROOT/src-tauri/tauri.conf.json" "$PUB" <<'PY'
import base64, json, sys
config = json.load(open(sys.argv[1], encoding="utf-8"))
pubkey = config["plugins"]["updater"]["pubkey"]
open(sys.argv[2], "wb").write(base64.b64decode(pubkey))
PY
fi

SIGFILE="${APPIMAGE}.minisig"
rm -f "$SIGFILE" "${APPIMAGE}.sig"
printf '%s\n' "$PASSWORD" | minisign -Sm "$APPIMAGE" \
  -s "$KEYFILE" \
  -c "OpenScrcpy v${VERSION}" \
  -t "version:${VERSION}" >/dev/null
if [ ! -f "$SIGFILE" ]; then
  echo "error: minisign did not create $SIGFILE" >&2
  exit 1
fi
if ! grep -q "trusted comment: version:${VERSION}" "$SIGFILE"; then
  echo "error: signature trusted comment is missing version:${VERSION}" >&2
  exit 1
fi
if ! minisign -Vm "$APPIMAGE" -p "$PUB" -x "$SIGFILE" >/dev/null; then
  echo "error: signature does not verify with the embedded updater key" >&2
  exit 1
fi

# Tauri-compatible sidecar: base64 of the complete Minisign signature file.
base64 -w0 "$SIGFILE" > "${APPIMAGE}.sig"
rm -f "$SIGFILE"
echo "Signed: ${APPIMAGE}.sig"
