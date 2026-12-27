#!/usr/bin/env bash
set -euo pipefail

DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
PREFIX="${PREFIX:-/usr/local}"
BIN_PATH="$PREFIX/bin/relay"

echo "==> Removing desktop entry, icons, and file manager extensions..."
rm -f "$DATA_HOME/applications/io.github.yunus.Relay.desktop"
rm -f "$DATA_HOME/icons/hicolor/scalable/apps/io.github.yunus.Relay.svg"
rm -f "$DATA_HOME/icons/hicolor/symbolic/apps/io.github.yunus.Relay-symbolic.svg"
rm -f "$DATA_HOME/nautilus-python/extensions/relay_nautilus.py"
rm -f "$DATA_HOME/kio/servicemenus/relay-send.desktop"
rm -f "$DATA_HOME/kservices5/ServiceMenus/relay-send.desktop"
rm -f "$DATA_HOME/nemo/actions/relay-send.nemo_action"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATA_HOME/icons/hicolor" || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DATA_HOME/applications" || true
fi

if [[ -e "$BIN_PATH" ]]; then
    echo "==> Removing binary $BIN_PATH..."
    if [[ -w "$(dirname "$BIN_PATH")" ]]; then
        rm -f "$BIN_PATH"
    else
        sudo rm -f "$BIN_PATH"
    fi
fi

echo "==> Relay uninstalled."
