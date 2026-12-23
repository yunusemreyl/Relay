# Relay Architecture & Technical Documentation

This document explains how **Relay** works internally, which open-source components and protocol specifications it builds upon, and how discovery, pairing, encryption, and high-speed Wi-Fi transfers are implemented.

---

## 1. Upstream & Open-Source Foundations

Relay is built on top of the following projects and specifications:

- **[rquickshare / rqs_lib](https://github.com/Martichou/rquickshare)** (Martichou):
  - Provided the foundational Rust implementation of the Nearby Share / Quick Share protocol (`InboundRequest`, `OutboundRequest`, `TcpServer`, `MDnsServer`, `MDnsDiscovery`, `BleListener`).
  - Handles the UKey2 ECDH key exchange (`p256`), HKDF key derivation, AES-256-CBC + HMAC-SHA256 frame encryption, and Protobuf wire framing.
- **[Google Nearby Connections](https://github.com/google/nearby)**:
  - Defines the `.proto` schemas in `crates/relay-core/proto/` (`offline_wire_formats.proto`, `wire_format.proto`, `device_to_device_messages.proto`, `ukey.proto`, `securemessage.proto`, `securegcm.proto`).
  - Defines the BLE `0xFEF3` / `0xFE2C` advertisement layouts, GATT Weave framing, L2CAP CoC socket commands, and Bandwidth Upgrade (BWU) state machine.
- **[mdns-sd](https://github.com/Martichou/mdns-sd)**:
  - Used for local-network mDNS browsing and service announcement (`_FC9F5ED42C8A._tcp.local.`).
- **[bluer](https://github.com/bluez/bluer)** & **[btleplug](https://github.com/deviceplug/btleplug)**:
  - Linux BlueZ D-Bus bindings for BLE scanning, connectable `0xFEF3` advertising (`ReceiverAdvertiser`), GATT slot-0 server (`ReceiverGattServer`), LE L2CAP CoC (`L2capServer` / `ble_client.rs`), and Classic BR/EDR RFCOMM + SDP lookup.
- **[gtk4-rs](https://github.com/gtk-rs/gtk4-rs)** & **[libadwaita-rs](https://gitlab.gnome.org/World/Rust/libadwaita-rs)**:
  - Native GNOME desktop UI (`crates/relay-app`), Cairo-drawn progress rings, Adwaita preferences/about dialogs, and desktop notifications.

---

## 2. How Relay Works

### A. Device Discovery (mDNS + BLE)
- **Wi-Fi LAN (`mdns_discovery.rs`):** Browses `_FC9F5ED42C8A._tcp.local.`. When a peer resolves, Relay probes all non-self IPv4 addresses **in parallel** (`JoinSet`, 1200 ms timeout) so unreachable interfaces never block discovery.
- **BLE (`ble_client.rs`):** `ble_discovery` duty-cycles short LE scans (`2s` window / `3s` pause) and streams `0xFEF3` receiver advertisements immediately to the UI as `ble://<device_name>`, while caching live `BleTarget` entries (`RECENT_TARGETS`, 25 s TTL).
- **Visibility & Receiver Mode (`blea.rs`, `mdns.rs`):** Relay simultaneously advertises on mDNS and BLE `0xFEF3` (with both a legacy 15-byte header and extended full payload) using the same `endpoint_id` so phones merge them into one target.

### B. Outbound Connection (PC → Phone)
1. **Non-blocking Dispatch (`manager.rs`):** `TcpServer::run` spawns outbound connections asynchronously so incoming shares are never blocked.
2. **Fast-Path BLE Dial (`ble_client.rs`):**
   - Pauses `ble_discovery` (`BleDiscoverySuppressor`) and waits for BlueZ discovery teardown (`wait_discovery_scan_stopped`) to avoid `InProgress` errors.
   - Dials the cached `BleTarget` directly without a redundant 20-second rescan (falling back to `scan_once` only if the cached address/PSM rotated).
   - Remembers each device's working transport (`PreferredTransport::L2cap` vs `Rfcomm`) and caches BR/EDR SDP RFCOMM channels (`SDP_CHANNEL_CACHE`).

### C. Inbound Connection (Phone → PC)
- Phones connect over **TCP** (same Wi-Fi LAN), **BLE L2CAP CoC** (`l2cap.rs`), or **BLE GATT Weave** (`gatt.rs`).
- Active GATT/L2CAP sessions hold `BleScanSuppressor` and `BleDiscoverySuppressor` to prevent BlueZ radio contention.

### D. Encryption & Consent
1. **UKey2 Handshake:** Both sides exchange `Ukey2ClientInit`, `Ukey2ServerInit`, and `Ukey2ClientFinish` to derive symmetric AES-256 + HMAC-SHA256 keys and a 4-digit verification PIN.
2. **Sharing Setup:** `PairedKeyEncryption` → `PairedKeyResult` → `Introduction` (file metadata / text / URL / Wi-Fi).
3. **User Consent:** The UI presents the PIN and sender details; transfer begins only after `ConsentAccept`.

### E. Bandwidth Upgrade (BWU: BLE → Wi-Fi)
- Small payloads (`<= 128 KiB`) stay on Bluetooth to avoid unnecessary Wi-Fi switching.
- Larger payloads automatically upgrade to Wi-Fi:
  - **Same LAN (`WIFI_LAN`):** Exchanges IP/port over the encrypted BLE channel and swaps the underlying `MigratableStream` to TCP.
  - **Direct Wi-Fi / Hotspot (`hotspot.rs`):** Uses `UPGRADE_PATH_REQUEST` (dynamic role switch) so the phone hosts a 5 GHz WPA2 hotspot, or falls back to hosting a local NetworkManager hotspot (`nmcli`). DHCP readiness is polled in-process via `get_if_addrs`.

### F. Multilingual Support (`i18n.rs` & `relay_nautilus.py`)
- Both the GTK4 app and the GNOME Nautilus right-click extension auto-detect the system locale (`LC_ALL`, `LC_MESSAGES`, `LANG`) and support **English, Turkish, German, French, Spanish, Italian, Portuguese, and Russian**.
