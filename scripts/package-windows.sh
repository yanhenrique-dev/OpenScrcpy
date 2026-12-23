#!/usr/bin/env bash
# Packages target/release/openscrcpy.exe as a portable zip and an NSIS
# installer. Runs in Git Bash on the Windows runner.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test -n "$VERSION"
BIN="$ROOT/target/release/openscrcpy.exe"
if [ ! -f "$BIN" ]; then
    echo "error: $BIN not found; build the release GPUI shell first" >&2
    exit 1
fi

STAGE="$ROOT/dist/windows-stage/OpenScrcpy"
rm -rf "$ROOT/dist/windows-stage"
mkdir -p "$STAGE" "$ROOT/dist"
cp "$BIN" "$STAGE/openscrcpy.exe"
cp README.md LICENSE THIRD_PARTY_NOTICES.md "$STAGE/"
cp packaging/windows/OpenScrcpy.ico "$STAGE/OpenScrcpy.ico"

ZIP="$ROOT/dist/OpenScrcpy_${VERSION}_windows-x64.zip"
rm -f "$ZIP"

win_path() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -w "$1"
    else
        printf '%s' "$1"
    fi
}

if command -v 7z >/dev/null 2>&1; then
    (cd "$ROOT/dist/windows-stage" && 7z a -tzip "$ZIP" OpenScrcpy >/dev/null)
elif command -v powershell >/dev/null 2>&1; then
    STAGE_WIN=$(win_path "$STAGE")
    ZIP_WIN=$(win_path "$ZIP")
    powershell -NoProfile -Command "Compress-Archive -Path '$STAGE_WIN' -DestinationPath '$ZIP_WIN' -Force"
else
    (cd "$ROOT/dist/windows-stage" && zip -r "$ZIP" OpenScrcpy >/dev/null)
fi

SETUP="$ROOT/dist/OpenScrcpy_${VERSION}_windows-x64-setup.exe"
rm -f "$SETUP"
MAKENSIS=$(command -v makensis 2>/dev/null || true)
if [ -z "$MAKENSIS" ] && [ -x "/c/Program Files (x86)/NSIS/makensis.exe" ]; then
    MAKENSIS="/c/Program Files (x86)/NSIS/makensis.exe"
fi
if [ -z "$MAKENSIS" ]; then
    echo "error: makensis not found; install NSIS (https://nsis.sourceforge.io/ or 'choco install nsis') to build the Windows installer" >&2
    exit 1
fi
SOURCE_WIN=$(win_path "$STAGE")
OUTFILE_WIN=$(win_path "$SETUP")
"$MAKENSIS" -V2 \
    -DVERSION="$VERSION" \
    -DSOURCE_DIR="$SOURCE_WIN" \
    -DOUTFILE="$OUTFILE_WIN" \
    "$ROOT/packaging/windows/openscrcpy.nsi"

echo "Windows packages:"
ls -lh "$ZIP" "$SETUP"
