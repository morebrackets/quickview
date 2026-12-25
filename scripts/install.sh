#!/usr/bin/env bash
set -euo pipefail

# Installs QuickView for the current user (binary, desktop entry, icon, metainfo)
# and registers it as the default handler for all supported image MIME types.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$REPO_ROOT/target/release/quickview"

if [[ ! -x "$BIN_SRC" ]]; then
    echo "Building QuickView release binary..."
    (cd "$REPO_ROOT" && cargo build --release -p quickview)
fi

BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
META_DIR="$HOME/.local/share/metainfo"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$META_DIR"

install -Dm755 "$BIN_SRC" "$BIN_DIR/quickview"
install -Dm644 "$REPO_ROOT/packaging/org.morebrackets.QuickView.svg" \
    "$ICON_DIR/org.morebrackets.QuickView.svg"
install -Dm644 "$REPO_ROOT/packaging/org.morebrackets.QuickView.metainfo.xml" \
    "$META_DIR/org.morebrackets.QuickView.metainfo.xml"

sed "s|^Exec=quickview|Exec=$BIN_DIR/quickview|g" \
    "$REPO_ROOT/packaging/org.morebrackets.QuickView.desktop" \
    > "$APP_DIR/org.morebrackets.QuickView.desktop"

IMAGE_MIMES=(
    image/png
    image/jpeg
    image/webp
    image/gif
    image/svg+xml
    image/svg+xml-compressed
    image/bmp
    image/x-ms-bmp
    image/x-icon
    image/vnd.microsoft.icon
    image/tiff
    image/qoi
    image/x-tga
    image/x-portable-anymap
    image/x-portable-pixmap
    image/x-portable-graymap
    image/x-portable-bitmap
    image/vnd.radiance
)

xdg-mime default org.morebrackets.QuickView.desktop "${IMAGE_MIMES[@]}"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$HOME/.local/share/icons/hicolor" || true
fi

echo "Installed QuickView to $BIN_DIR/quickview"
echo "Default image/png handler:  $(xdg-mime query default image/png)"
echo "Default image/jpeg handler: $(xdg-mime query default image/jpeg)"
echo "Default image/webp handler: $(xdg-mime query default image/webp)"
echo "Default image/svg+xml handler: $(xdg-mime query default image/svg+xml)"
