#!/usr/bin/env bash
set -euo pipefail

# Builds a clean, reproducible Debian/Ubuntu .deb package for QuickView using dpkg-deb.
# Usage: ./scripts/build-deb.sh [VERSION]

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${1:-$(awk -F'"' '/^version =/{print $2; exit}' "$REPO_ROOT/Cargo.toml")}"
VERSION="${VERSION#v}"
ARCH="$(dpkg --print-architecture)"
BIN_SRC="$REPO_ROOT/target/release/quickview"

if [[ ! -x "$BIN_SRC" ]]; then
    echo "Building QuickView release binary..."
    (cd "$REPO_ROOT" && cargo build --release -p quickview)
fi

OUT_DIR="$REPO_ROOT/dist"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$OUT_DIR" \
    "$STAGE/DEBIAN" \
    "$STAGE/usr/bin" \
    "$STAGE/usr/share/applications" \
    "$STAGE/usr/share/icons/hicolor/scalable/apps" \
    "$STAGE/usr/share/metainfo" \
    "$STAGE/usr/share/man/man1" \
    "$STAGE/usr/share/doc/quickview"

install -m 755 "$BIN_SRC" "$STAGE/usr/bin/quickview"
install -m 644 "$REPO_ROOT/packaging/org.morebrackets.QuickView.desktop" \
    "$STAGE/usr/share/applications/org.morebrackets.QuickView.desktop"
install -m 644 "$REPO_ROOT/packaging/org.morebrackets.QuickView.svg" \
    "$STAGE/usr/share/icons/hicolor/scalable/apps/org.morebrackets.QuickView.svg"
install -m 644 "$REPO_ROOT/packaging/org.morebrackets.QuickView.metainfo.xml" \
    "$STAGE/usr/share/metainfo/org.morebrackets.QuickView.metainfo.xml"
gzip -9cn "$REPO_ROOT/packaging/quickview.1" > "$STAGE/usr/share/man/man1/quickview.1.gz"
chmod 644 "$STAGE/usr/share/man/man1/quickview.1.gz"
install -m 644 "$REPO_ROOT/LICENSE" "$STAGE/usr/share/doc/quickview/copyright"

install -m 755 "$REPO_ROOT/packaging/deb/postinst" "$STAGE/DEBIAN/postinst"
install -m 755 "$REPO_ROOT/packaging/deb/postrm" "$STAGE/DEBIAN/postrm"

# Compute exact minimum glibc symbol version referenced by the binary
MIN_GLIBC="$(objdump -T "$BIN_SRC" 2>/dev/null \
    | grep -oE 'GLIBC_[0-9]+\.[0-9]+' \
    | sed 's/GLIBC_//' \
    | sort -V \
    | tail -n 1 || true)"
if [[ -n "$MIN_GLIBC" ]]; then
    DEPENDS="libc6 (>= $MIN_GLIBC), libgcc-s1"
else
    DEPENDS="libc6, libgcc-s1"
fi

INSTALLED_SIZE="$(du -sk "$STAGE/usr" | awk '{print $1}')"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: quickview
Version: $VERSION
Section: graphics
Priority: optional
Architecture: $ARCH
Installed-Size: $INSTALLED_SIZE
Depends: $DEPENDS
Recommends: xdg-desktop-portal, libvulkan1 | libegl1, libxkbcommon0
Maintainer: MoreBrackets <apt@morebrackets.org>
Homepage: https://github.com/morebrackets/quickview
Description: Lightning-fast, pure-Rust, GPU-accelerated Linux image viewer
 Built with Iced 0.14 (GPU-accelerated wgpu + tiny-skia fallback, Wayland/X11)
 featuring adjacent image preloading, PNG/JPEG/WebP/GIF/SVG/SVGZ decoding,
 animated playback, EXIF and live RGB histogram inspector, and interactive
 non-destructive rotate, flip, and crop editing.
EOF

DEB_PATH="$OUT_DIR/quickview_${VERSION}_${ARCH}.deb"
find "$STAGE" -type d -exec chmod 0755 {} +
dpkg-deb --root-owner-group --build "$STAGE" "$DEB_PATH"
(cd "$OUT_DIR" && sha256sum "$(basename "$DEB_PATH")" > "quickview_${VERSION}_${ARCH}.deb.sha256")
echo "Built $DEB_PATH (Depends: $DEPENDS)"
