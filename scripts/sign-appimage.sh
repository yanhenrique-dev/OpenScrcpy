#!/bin/bash
# Signs an AppImage for the OpenScrcpy in-app updater.
#
# The updater embeds the Minisign public key from packaging/updater.pub,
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

# Some signing keys are base64-encoded twice (key file content is itself base64).
if ! head -1 "$KEYFILE" | grep -q "untrusted comment:"; then
  if base64 -d "$KEYFILE" > "$TMP/key.decoded" 2>/dev/null && head -1 "$TMP/key.decoded" | grep -q "untrusted comment:"; then
    mv "$TMP/key.decoded" "$KEYFILE"
  fi
fi
if ! head -1 "$KEYFILE" | grep -q "untrusted comment:"; then
  echo "error: could not decode TAURI_SIGNING_PRIVATE_KEY as a Minisign secret key" >&2
  exit 1
fi
if head -1 "$KEYFILE" | grep -qi "minisign2"; then
  echo "error: TAURI_SIGNING_PRIVATE_KEY is a minisign2 key, which the pinned minisign 2.0.1 signer and the updater's legacy Ed25519 verification cannot use; regenerate it with: minisign -G -E -p openscrcpy.pub -s openscrcpy.key" >&2
  exit 1
fi
chmod 600 "$KEYFILE"

# Public key embedded in the app (crates/openscrcpy-platform/src/updater.rs).
# `PUBKEY_FILE` can override it for local signing-key verification tests.
if [ -n "${PUBKEY_FILE:-}" ]; then
  PUB="${PUBKEY_FILE}"
else
  PUB="$ROOT/packaging/updater.pub"
fi
if [ ! -f "$PUB" ]; then
  echo "error: updater public key not found: $PUB" >&2
  exit 1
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
if ! grep -Fq -- "trusted comment: version:${VERSION}" "$SIGFILE"; then
  echo "error: signature trusted comment is missing version:${VERSION}" >&2
  exit 1
fi
if ! minisign -Vm "$APPIMAGE" -p "$PUB" -x "$SIGFILE" >/dev/null; then
  echo "error: signature does not verify with the embedded updater key" >&2
  exit 1
fi

# Sidecar expected by the updater: base64 of the complete Minisign signature file.
base64 -w0 "$SIGFILE" > "${APPIMAGE}.sig"
rm -f "$SIGFILE"
echo "Signed: ${APPIMAGE}.sig"
