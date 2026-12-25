#!/bin/bash
# Builds the Linux x86_64 AppImage for the native GPUI shell.
#
# Output: dist/OpenScrcpy_<version>_amd64.AppImage
# Requires: target/release/openscrcpy (cargo build --release -p openscrcpy-gpui)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${BIN:-$ROOT/target/release/openscrcpy}"
VERSION="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)}"
WORK="${APPIMAGE_WORK_DIR:-$ROOT/target/appimage}"
APPDIR="$WORK/AppDir"
OUT_DIR="${OUT_DIR:-$ROOT/dist}"
OUT="$OUT_DIR/OpenScrcpy_${VERSION}_amd64.AppImage"

TOOL_VERSION="1.9.1"
TOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
TOOL="${APPIMAGETOOL:-${XDG_CACHE_HOME:-$HOME/.cache}/openscrcpy-build/appimagetool-${TOOL_VERSION}-x86_64.AppImage}"
TOOL_URL="https://github.com/AppImage/appimagetool/releases/download/${TOOL_VERSION}/appimagetool-x86_64.AppImage"
# Pinned type2-runtime build; update the URL and checksum together.
RUNTIME_TAG="20251108"
RUNTIME_SHA256="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/${RUNTIME_TAG}/runtime-x86_64"
RUNTIME="${APPIMAGE_RUNTIME:-${XDG_CACHE_HOME:-$HOME/.cache}/openscrcpy-build/type2-runtime-x86_64-${RUNTIME_TAG}-${RUNTIME_SHA256}}"

if [ ! -x "$BIN" ]; then
  echo "error: release binary not found at $BIN; run: cargo build --release --locked -p openscrcpy-gpui" >&2
  exit 1
fi

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" "$OUT_DIR"

install -m 0755 "$ROOT/packaging/appimage/AppRun" "$APPDIR/AppRun"
install -m 0644 "$ROOT/packaging/appimage/openscrcpy.desktop" "$APPDIR/openscrcpy.desktop"
install -m 0644 "$ROOT/packaging/appimage/openscrcpy.png" "$APPDIR/openscrcpy.png"
cp "$APPDIR/openscrcpy.png" "$APPDIR/.DirIcon"
install -m 0755 "$BIN" "$APPDIR/usr/bin/openscrcpy"
install -m 0644 "$ROOT/LICENSE" "$APPDIR/LICENSE"
install -m 0644 "$ROOT/THIRD_PARTY_NOTICES.md" "$APPDIR/THIRD_PARTY_NOTICES.md"

is_system_lib() {
  case "$1" in
    libc.so.*|libm.so.*|libgcc_s.so.*|libpthread.so.*|libdl.so.*|librt.so.*|libresolv.so.*|libutil.so.*|libnsl.so.*|libanl.so.*|ld-linux*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

is_host_lib() {
  case "$1" in
    libGL.so.*|libEGL.so.*|libGLESv2.so.*|libGLX.so.*|libGLdispatch.so.*|libOpenGL.so.*|\
    libdrm.so.*|libgbm.so.*|libvulkan.so.*|\
    libX11.so.*|libxcb*.so.*|libXau.so.*|libXdmcp.so.*|libXext.so.*|libXrandr.so.*|\
    libXcursor.so.*|libXi.so.*|libXinerama.so.*|libXfixes.so.*|libXrender.so.*|\
    libwayland-client.so.*|libwayland-egl.so.*|libwayland-server.so.*|libwayland-cursor.so.*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

ensure_no_missing_libs() {
  local target="$1" output missing
  if ! output=$(ldd "$target" 2>/dev/null); then
    echo "error: cannot inspect shared libraries for $target" >&2
    exit 1
  fi
  missing=$(printf '%s\n' "$output" | awk '/not found/ {print "  " $0}')
  if [ -n "$missing" ]; then
    echo "error: unresolved shared libraries for $target:" >&2
    printf '%s\n' "$missing" >&2
    exit 1
  fi
}

copy_deps() {
  local target="$1" lib name
  ensure_no_missing_libs "$target"
  ldd "$target" 2>/dev/null | awk '/=> \// {print $3}' | sort -u | while read -r lib; do
    name="$(basename "$lib")"
    if is_system_lib "$name" || is_host_lib "$name"; then
      continue
    fi
    if [ ! -e "$APPDIR/usr/lib/$name" ]; then
      cp -L "$lib" "$APPDIR/usr/lib/$name"
    fi
  done
}

# Bundle non-system shared libraries next to the binary, including transitive
# dependencies of the bundled libraries.
copy_deps "$BIN"
for lib in "$APPDIR"/usr/lib/*.so*; do
  [ -e "$lib" ] || continue
  copy_deps "$lib"
done

if [ ! -x "$TOOL" ]; then
  mkdir -p "$(dirname "$TOOL")"
  curl -fsSL --retry 3 -o "$TOOL" "$TOOL_URL"
  chmod +x "$TOOL"
fi
if ! echo "${TOOL_SHA256}  ${TOOL}" | sha256sum -c - >/dev/null 2>&1; then
  echo "error: appimagetool checksum mismatch for $TOOL" >&2
  exit 1
fi

if [ ! -f "$RUNTIME" ]; then
  mkdir -p "$(dirname "$RUNTIME")"
  RUNTIME_TMP="${RUNTIME}.tmp.$$"
  trap 'rm -f "$RUNTIME_TMP"' EXIT
  curl -fsSL --retry 3 -o "$RUNTIME_TMP" "$RUNTIME_URL"
  mv "$RUNTIME_TMP" "$RUNTIME"
  trap - EXIT
fi
if ! echo "${RUNTIME_SHA256}  ${RUNTIME}" | sha256sum -c - >/dev/null 2>&1; then
  echo "error: AppImage runtime checksum mismatch for $RUNTIME" >&2
  exit 1
fi

rm -f "$OUT"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$TOOL" --runtime-file "$RUNTIME" "$APPDIR" "$OUT"
chmod +x "$OUT"
echo "Built: $OUT"
ls -lh "$OUT"
