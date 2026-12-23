# Relay

A fast, native **Quick Share / Nearby Share** client for Linux desktops (GNOME / GTK4 / libadwaita), written in pure Rust.  
Relay uses **BLE** (L2CAP CoC / GATT / RFCOMM), **mDNS**, and **5 GHz Wi-Fi Direct / Hotspot** bandwidth upgrades to transfer files seamlessly between Linux and Android/Windows devices.

![Relay UI](data/screenshot.png)

## Features

- **Bidirectional Transfers:** Send and receive files, text, URLs, and Wi-Fi credentials between PC and phones.
- **Fast Discovery & Pairing:**
  - Live BLE target cache, per-device transport memory (L2CAP / RFCOMM), and SDP channel caching
  - Parallel IPv4 mDNS probing
  - Direct Bluetooth transfer for small payloads and automatic Wi-Fi LAN / 5 GHz Wi-Fi Direct / Hotspot upgrade for larger files
- **Native GNOME Experience:** Built with GTK4 + libadwaita, featuring GNOME HIG-compliant 2.5D and symbolic icons.
- **Multilingual UI:** Supports **English** and **Turkish** (automatic system locale detection or manual selection in Preferences).
- **Nautilus Integration:** Right-click *"Relay ile Gönder"* menu item in GNOME Files.

## Project Structure

```text
relay/
├── Cargo.toml
├── Cargo.lock
├── Makefile
├── crates/
│   ├── relay-core/        # Core Quick Share protocol, BLE/L2CAP/RFCOMM/GATT, mDNS & BWU engine (rqs_lib)
│   │   ├── proto/         # Protobuf schemas (.proto)
│   │   ├── examples/
│   │   └── src/
│   └── relay-app/         # GTK4 / libadwaita desktop client (relay)
├── data/
│   ├── io.github.yunus.Relay.desktop
│   ├── icons/hicolor/     # GNOME HIG app & symbolic SVG icons
│   ├── nautilus/          # Nautilus right-click extension
│   └── screenshot.png
└── scripts/
    └── install.sh         # System/local installation script
```

## Installation

### Prebuilt Packages (GitHub Releases)

Download the latest release from [GitHub Releases](https://github.com/yunusemreyl/Relay/releases/latest):

- **Ubuntu / Debian (`.deb`):**
  ```bash
  sudo apt install ./relay_*.deb
  ```
- **Fedora / RHEL (`.rpm`):**
  ```bash
  sudo dnf install ./relay-*.rpm
  ```
- **Portable Tarball (Any Linux):**
  ```bash
  tar -xzf relay-linux-x86_64.tar.gz
  cd relay-linux-x86_64 && SKIP_BUILD=1 ./install.sh
  ```

### Build from Source

#### System Dependencies

- **Ubuntu / Debian:**
  ```bash
  sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev libdbus-1-dev protobuf-compiler bluez network-manager
  ```
- **Fedora:**
  ```bash
  sudo dnf install gcc pkg-config gtk4-devel libadwaita-devel dbus-devel protobuf-compiler bluez NetworkManager
  ```
- **Arch Linux / CachyOS:**
  ```bash
  sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita dbus protobuf bluez networkmanager
  ```
- **NixOS:**
  ```bash
  nix-shell -p rustc cargo pkg-config gtk4 libadwaita dbus protobuf bluez networkmanager
  ```

#### Build & Install

```bash
git clone https://github.com/yunusemreyl/Relay.git
cd Relay
./install.sh
```

Other `Makefile` targets:
```bash
make test       # Run unit tests
make build      # Debug build
make release    # Optimized release build
make run        # Run Relay from source
make uninstall  # Remove installed binary, icons, .desktop & Nautilus extension
```

## Configuration

User preferences are stored in `~/.config/relay/config.json`.  
If both devices are on the same local Wi-Fi network without client isolation, you can disable **Prefer Wi-Fi Direct / Hotspot** (`prefer_direct_wifi`) in Preferences to skip hotspot switching and transfer directly over LAN.

## Documentation

For a detailed overview of the architecture, protocol flow, and how Relay integrates upstream components (`rquickshare`, Google Nearby Connections, BlueZ, `mdns-sd`, GTK4), see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Attributions & Credits

Relay builds upon the work of the following open-source projects and libraries:

- **[rquickshare / rqs_lib](https://github.com/Martichou/rquickshare)** (Martichou) — Core Nearby Share / Quick Share protocol, UKey2 handshake, and mDNS/BLE foundation
- **[Google Nearby Connections](https://github.com/google/nearby)** — Protocol and BLE/L2CAP/BWU frame specifications
- **[mdns-sd](https://github.com/Martichou/mdns-sd)** — mDNS service discovery and advertisement
- **[bluer](https://github.com/bluez/bluer)** & **[btleplug](https://github.com/deviceplug/btleplug)** — Linux BlueZ D-Bus, L2CAP CoC, RFCOMM, and GATT integration
- **[gtk4-rs](https://github.com/gtk-rs/gtk4-rs)** & **[libadwaita-rs](https://gitlab.gnome.org/World/Rust/libadwaita-rs)** — Native GNOME / GTK4 UI bindings
- **[prost](https://github.com/tokio-rs/prost)** & **[tokio](https://github.com/tokio-rs/tokio)** — Protobuf serialization and async runtime
