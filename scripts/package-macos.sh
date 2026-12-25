#!/usr/bin/env bash
# Builds the native GPUI shell as a universal macOS .app and packages it as
# a zip and a DMG. Runs on a macOS host/runner.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test -n "$VERSION"

STAGE="$ROOT/dist/macos-stage"
APP="$STAGE/OpenScrcpy.app"
mkdir -p "$ROOT/dist"
rm -rf "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

# The CI runner first builds debug/test artifacts and then two release slices.
# Free everything before packaging and remove each slice's target directory as
# soon as its binary is copied, so DMG creation has room left on disk.
cargo clean

SLICES="$STAGE/slices"
mkdir -p "$SLICES"
for target in x86_64-apple-darwin aarch64-apple-darwin; do
    rustup target add "$target" >/dev/null 2>&1 || true
    cargo build --release --locked --target "$target" -p openscrcpy-gpui
    cp "target/$target/release/openscrcpy" "$SLICES/openscrcpy-$target"
    rm -rf "target/$target"
done

lipo -create \
    "$SLICES/openscrcpy-x86_64-apple-darwin" \
    "$SLICES/openscrcpy-aarch64-apple-darwin" \
    -output "$APP/Contents/MacOS/openscrcpy"
chmod +x "$APP/Contents/MacOS/openscrcpy"
rm -rf "$SLICES"
# Host build scripts/proc macros left in target/release are not needed anymore.
rm -rf "$ROOT/target/release"
cp packaging/macos/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
cp README.md LICENSE THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/"
# Ad-hoc sign so the universal arm64 binary runs on Apple Silicon without a
# developer certificate (Gatekeeper still warns on download).
codesign --force --deep --sign - "$APP"

ZIP="$ROOT/dist/OpenScrcpy_${VERSION}_macos-universal.zip"
rm -f "$ZIP"
(cd "$STAGE" && ditto -c -k --sequesterRsrc --keepParent OpenScrcpy.app "$ZIP")

if [ "${SKIP_DMG:-0}" = "1" ]; then
    echo "macOS packages (DMG skipped):"
    ls -lh "$ZIP"
    exit 0
fi

# Release builds have all binaries ready at this point. On CI runners drop the
# build tree and Cargo caches before creating the DMG.
if [ "${CI:-}" = "true" ]; then
    rm -rf "$ROOT/target" "$HOME/.cargo/registry/cache" "$HOME/.cargo/registry/src" "$HOME/.cargo/git" 2>/dev/null || true
fi

DMG_STAGE="$ROOT/dist/dmg-stage"
rm -rf "$DMG_STAGE"
mkdir -p "$DMG_STAGE"
cp -R "$APP" "$DMG_STAGE/OpenScrcpy.app"
ln -s /Applications "$DMG_STAGE/Applications"
DMG="$ROOT/dist/OpenScrcpy_${VERSION}_macos-universal.dmg"
rm -f "$DMG"
# hdiutil's automatic -srcfolder sizing can underestimate the space needed for
# the temporary mounted image and fail with "No space left on device" on
# GitHub Actions runners. Give the image explicit headroom over the payload.
DMG_SIZE_MB=$(( $(du -sm "$DMG_STAGE" | awk '{print $1}') + 256 ))
hdiutil create -volname "OpenScrcpy ${VERSION}" -srcfolder "$DMG_STAGE" -size "${DMG_SIZE_MB}m" -fs HFS+ -ov -format UDZO "$DMG"
rm -rf "$DMG_STAGE"

echo "macOS packages:"
ls -lh "$ZIP" "$DMG"
