#!/usr/bin/env bash
# Builds the native GPUI shell as a universal macOS .app and packages it as
# a zip and a DMG. Runs on a macOS host/runner.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test -n "$VERSION"

for target in x86_64-apple-darwin aarch64-apple-darwin; do
    rustup target add "$target" >/dev/null 2>&1 || true
    cargo build --release --locked --target "$target" -p openscrcpy-gpui
done

STAGE="$ROOT/dist/macos-stage"
APP="$STAGE/OpenScrcpy.app"
rm -rf "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
mkdir -p "$ROOT/dist"

lipo -create \
    "target/x86_64-apple-darwin/release/openscrcpy" \
    "target/aarch64-apple-darwin/release/openscrcpy" \
    -output "$APP/Contents/MacOS/openscrcpy"
chmod +x "$APP/Contents/MacOS/openscrcpy"
cp src-tauri/icons/icon.icns "$APP/Contents/Resources/AppIcon.icns"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
cp README.md LICENSE "$APP/Contents/Resources/"
# Ad-hoc sign so the universal arm64 binary runs on Apple Silicon without a
# developer certificate (Gatekeeper still warns on download).
codesign --force --deep --sign - "$APP"

ZIP="$ROOT/dist/OpenScrcpy_${VERSION}_macos-universal.zip"
rm -f "$ZIP"
(cd "$STAGE" && ditto -c -k --sequesterRsrc --keepParent OpenScrcpy.app "$ZIP")

DMG_STAGE="$ROOT/dist/dmg-stage"
rm -rf "$DMG_STAGE"
mkdir -p "$DMG_STAGE"
cp -R "$APP" "$DMG_STAGE/OpenScrcpy.app"
ln -s /Applications "$DMG_STAGE/Applications"
DMG="$ROOT/dist/OpenScrcpy_${VERSION}_macos-universal.dmg"
rm -f "$DMG"
hdiutil create -volname "OpenScrcpy ${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG"
rm -rf "$DMG_STAGE"

echo "macOS packages:"
ls -lh "$ZIP" "$DMG"
