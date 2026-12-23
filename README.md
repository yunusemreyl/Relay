# Relay

Linux masaüstü (GNOME / GTK4 / libadwaita) için saf Rust ile geliştirilmiş yüksek hızlı **Quick Share / Nearby Share** istemcisi. BLE (L2CAP CoC / GATT / RFCOMM), mDNS ve 5 GHz Wi-Fi Direct / Hotspot yükseltmesi (Bandwidth Upgrade) ile Android ve diğer uyumlu cihazlarla hızlı dosya paylaşımı sağlar.

![Relay UI](data/screenshot.png)

## Özellikler

- **Çift Yönlü Aktarım:** PC → Telefon ve Telefon → PC dosya gönderimi ve alımı
- **Hızlı Keşif & Bağlantı:**
  - Canlı BLE hedef önbelleği, cihaz bazlı taşıma belleği (L2CAP / RFCOMM) ve SDP kanal önbelleği
  - Paralel IPv4 mDNS yoklaması
  - Küçük dosyalar için doğrudan Bluetooth üzerinden aktarım, büyük dosyalar için otomatik Wi-Fi LAN / 5 GHz Wi-Fi Direct / Hotspot yükseltmesi
- **Modern GNOME Arayüzü:** GTK4 + libadwaita tabanlı arayüz, GNOME HIG uyumlu uygulama ve sembolik simgeler
- **Nautilus Entegrasyonu:** Dosya yöneticisinden sağ tık *"Relay ile Gönder"* desteği

## Proje Yapısı

```text
relay/
├── Cargo.toml
├── Cargo.lock
├── Makefile
├── crates/
│   ├── relay-core/        # Çekirdek protokol, BLE/L2CAP/RFCOMM/GATT, mDNS ve BWU motoru (rqs_lib)
│   │   ├── proto/         # Protobuf şemaları (.proto)
│   │   ├── examples/
│   │   └── src/
│   └── relay-app/         # GTK4 / libadwaita masaüstü istemcisi (relay)
├── data/
│   ├── io.github.yunus.Relay.desktop
│   ├── icons/hicolor/     # GNOME HIG uygulama ve sembolik SVG simgeler
│   └── nautilus/          # Nautilus sağ tık eklentisi
└── scripts/
    └── install.sh         # Kurulum betiği
```

## Kurulum ve Derleme

### Gereksinimler (Linux)
- Rust (Edition 2024 uyumlu toolchain)
- GTK4 (`gtk4`), libadwaita (`libadwaita-1`), BlueZ (`bluez`), NetworkManager (`nmcli`), `protobuf-compiler`

### Komutlar

```bash
make test      # Birim testlerini çalıştır
make build     # Debug derleme
make release   # Optimize release derleme
make run       # Uygulamayı çalıştır
make install   # Release derle ve sisteme kur (/usr/local/bin/relay, simgeler, .desktop, Nautilus)
```

## Çalışma Zamanı Ayarları

Kullanıcı ayarları `~/.config/relay/config.json` dosyasında saklanır. Aynı Wi-Fi ağındaki cihazlar arasında hotspot geçişini beklememek için Ayarlar'dan **Doğrudan Wi-Fi Direct / Hotspot Önceliği** (`prefer_direct_wifi`) seçeneğini kapatabilirsiniz.

## Atıflar ve Teşekkürler (Attributions)

Bu proje aşağıdaki açık kaynak projeler ve kütüphaneler üzerine inşa edilmiştir:

- **[rquickshare / rqs_lib](https://github.com/Martichou/rquickshare)** (Martichou) — Çekirdek Nearby Share / Quick Share protokolü, UKey2 şifreleme el sıkışması ve mDNS/BLE temel altyapısı
- **[Google Nearby Connections](https://github.com/google/nearby)** — Protokol ve BLE/L2CAP/BWU çerçeve spesifikasyonları
- **[mdns-sd](https://github.com/Martichou/mdns-sd)** — mDNS servis keşfi ve yayını
- **[bluer](https://github.com/bluez/bluer)** & **[btleplug](https://github.com/deviceplug/btleplug)** — Linux BlueZ D-Bus, L2CAP CoC, RFCOMM ve GATT entegrasyonu
- **[gtk4-rs](https://github.com/gtk-rs/gtk4-rs)** & **[libadwaita-rs](https://gitlab.gnome.org/World/Rust/libadwaita-rs)** — GNOME / GTK4 masaüstü arayüzü
- **[prost](https://github.com/tokio-rs/prost)** & **[tokio](https://github.com/tokio-rs/tokio)** — Protobuf serileştirme ve asenkron çalışma zamanı
