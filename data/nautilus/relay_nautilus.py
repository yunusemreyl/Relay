import os
import shutil
import subprocess
from typing import List

import gi

gi.require_version("GObject", "2.0")
from gi.repository import GObject, Nautilus  # type: ignore  # noqa: E402

_LABELS = {
    "en": "Send with Relay",
    "tr": "Relay ile Gönder",
    "de": "Mit Relay senden",
    "fr": "Envoyer avec Relay",
    "es": "Enviar con Relay",
    "it": "Invia con Relay",
    "pt": "Enviar com Relay",
    "ru": "Отправить через Relay",
}


def _detect_label() -> str:
    for var in ("LC_ALL", "LC_MESSAGES", "LANG"):
        val = os.environ.get(var, "").strip().lower()
        if not val or val in ("c", "posix"):
            continue
        code = val.split("_")[0].split(".")[0]
        if code in _LABELS:
            return _LABELS[code]
        break
    return _LABELS["en"]


class RelayMenuProvider(GObject.GObject, Nautilus.MenuProvider):
    def __init__(self):
        super().__init__()

    def on_menu_item_activate(
        self, _menu: Nautilus.MenuItem, files: List[Nautilus.FileInfo]
    ):
        paths = [f.get_location().get_path() for f in files if f.get_location() is not None]
        paths = [p for p in paths if p]
        if not paths:
            return
        relay_bin = shutil.which("relay") or "/usr/local/bin/relay"
        try:
            subprocess.Popen([relay_bin, *paths])
        except Exception as e:
            print("Relay Nautilus error:", e)

    def get_file_items(self, files: List[Nautilus.FileInfo]) -> List[Nautilus.MenuItem]:
        if len(files) == 0 or any(f.is_directory() for f in files):
            return []

        label = _detect_label()
        item = Nautilus.MenuItem(
            name="RelayMenuProvider::SendFiles",
            label=label,
            tip=label,
            icon="io.github.yunus.Relay",
        )
        item.connect("activate", self.on_menu_item_activate, files)
        return [item]
