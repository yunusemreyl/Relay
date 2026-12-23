#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
PREFIX="${PREFIX:-/usr/local}"
BIN_DIR="$PREFIX/bin"

if [[ "${SKIP_BUILD:-0}" != "1" ]]; then
    echo "==> Release derlemesi çalıştırılıyor..."
    cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml" -p relay
fi

echo "==> Masaüstü dosyası, simgeler ve Nautilus eklentisi kuruluyor..."
install -Dm644 \
    "$ROOT_DIR/data/io.github.yunus.Relay.desktop" \
    "$DATA_HOME/applications/io.github.yunus.Relay.desktop"

install -Dm644 \
    "$ROOT_DIR/data/icons/hicolor/scalable/apps/io.github.yunus.Relay.svg" \
    "$DATA_HOME/icons/hicolor/scalable/apps/io.github.yunus.Relay.svg"

install -Dm644 \
    "$ROOT_DIR/data/icons/hicolor/symbolic/apps/io.github.yunus.Relay-symbolic.svg" \
    "$DATA_HOME/icons/hicolor/symbolic/apps/io.github.yunus.Relay-symbolic.svg"

install -Dm644 \
    "$ROOT_DIR/data/nautilus/relay_nautilus.py" \
    "$DATA_HOME/nautilus-python/extensions/relay_nautilus.py"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATA_HOME/icons/hicolor" || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DATA_HOME/applications" || true
fi

echo "==> İkili dosya $BIN_DIR/relay konumuna kuruluyor..."
if [[ -w "$BIN_DIR" ]]; then
    install -Dm755 "$ROOT_DIR/target/release/relay" "$BIN_DIR/relay"
else
    sudo install -Dm755 "$ROOT_DIR/target/release/relay" "$BIN_DIR/relay"
fi

echo "==> Kurulum tamamlandı."
