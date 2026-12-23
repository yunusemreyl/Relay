use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::{self as gtk, gio};
use libadwaita as adw;
use tokio::sync::mpsc::UnboundedSender;

use crate::backend::BackendCmd;
use crate::config::RelayConfig;

pub fn show_preferences_dialog(
    parent: &adw::ApplicationWindow,
    config: Rc<RefCell<RelayConfig>>,
    cmd_tx: UnboundedSender<BackendCmd>,
    on_saved: Rc<dyn Fn(&RelayConfig)>,
) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Relay Ayarları")
        .build();

    let page = adw::PreferencesPage::new();

    // --- Cihaz & Görünürlük ---
    let dev_group = adw::PreferencesGroup::builder()
        .title("Cihaz ve Kimlik")
        .build();

    let current = config.borrow().clone();

    let name_row = adw::EntryRow::builder()
        .title("Cihaz Adı")
        .text(&current.device_name)
        .show_apply_button(true)
        .build();
    dev_group.add(&name_row);

    let folder_row = adw::ActionRow::builder()
        .title("İndirme Klasörü")
        .subtitle(current.download_dir.to_string_lossy().as_ref())
        .activatable(true)
        .build();
    let folder_icon = gtk::Image::from_icon_name("folder-open-symbolic");
    folder_row.add_suffix(&folder_icon);
    dev_group.add(&folder_row);

    let bg_row = adw::SwitchRow::builder()
        .title("Arka Planda Çalışmaya Devam Et")
        .subtitle("Pencere kapatıldığında gelen aktarımları dinlemeyi sürdür")
        .active(current.keep_running_in_background)
        .build();
    dev_group.add(&bg_row);

    page.add(&dev_group);

    // --- Ağ & Hız Optimizasyonu ---
    let net_group = adw::PreferencesGroup::builder()
        .title("Ağ ve Hız")
        .description("Ortak Wi-Fi olmayan veya istemci izolasyonlu ağlar (ör. GSBWiFi) için doğrudan bağlantı ayarları")
        .build();

    let direct_wifi_row = adw::SwitchRow::builder()
        .title("Doğrudan Wi-Fi Direct / Hotspot Önceliği")
        .subtitle("Telefonun Wi-Fi Direct/Hotspot teklifini reddetmeden anında bağlan (en yüksek hız)")
        .active(current.prefer_direct_wifi)
        .build();
    net_group.add(&direct_wifi_row);

    let static_port_row = adw::SwitchRow::builder()
        .title("Sabit TCP Portu Kullan")
        .subtitle("Güvenlik duvarı kuralları için önerilir")
        .active(current.use_static_port)
        .build();
    net_group.add(&static_port_row);

    let port_adj = gtk::Adjustment::new(
        current.static_port as f64,
        1024.0,
        65535.0,
        1.0,
        10.0,
        0.0,
    );
    let port_row = adw::SpinRow::builder()
        .title("Port Numarası")
        .adjustment(&port_adj)
        .sensitive(current.use_static_port)
        .build();
    net_group.add(&port_row);

    page.add(&net_group);
    dialog.add(&page);

    let apply_change = {
        let config = config.clone();
        let cmd_tx = cmd_tx.clone();
        let on_saved = on_saved.clone();
        move |mutator: Box<dyn FnOnce(&mut RelayConfig)>| {
            let mut cfg = config.borrow_mut();
            mutator(&mut cfg);
            let _ = cfg.save();
            let cloned = cfg.clone();
            drop(cfg);
            let _ = cmd_tx.send(BackendCmd::UpdateConfig(cloned.clone()));
            on_saved(&cloned);
        }
    };

    // Device name apply
    {
        let apply = apply_change.clone();
        name_row.connect_apply(move |row| {
            let new_name = row.text().trim().to_string();
            if !new_name.is_empty() {
                apply(Box::new(move |cfg| {
                    cfg.device_name = new_name;
                }));
            }
        });
    }

    // Download folder picker
    {
        let parent_weak = parent.downgrade();
        let folder_row_weak = folder_row.downgrade();
        let apply = apply_change.clone();
        folder_row.connect_activated(move |_| {
            let Some(win) = parent_weak.upgrade() else {
                return;
            };
            let fd = gtk::FileDialog::builder()
                .title("İndirme Klasörü Seç")
                .modal(true)
                .build();
            let apply = apply.clone();
            let folder_row_weak = folder_row_weak.clone();
            fd.select_folder(Some(&win), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        if let Some(row) = folder_row_weak.upgrade() {
                            row.set_subtitle(path.to_string_lossy().as_ref());
                        }
                        let p: PathBuf = path;
                        apply(Box::new(move |cfg| {
                            cfg.download_dir = p;
                        }));
                    }
                }
            });
        });
    }

    // Background switch
    {
        let apply = apply_change.clone();
        bg_row.connect_active_notify(move |row| {
            let active = row.is_active();
            apply(Box::new(move |cfg| {
                cfg.keep_running_in_background = active;
            }));
        });
    }

    // Direct Wi-Fi switch
    {
        let apply = apply_change.clone();
        direct_wifi_row.connect_active_notify(move |row| {
            let active = row.is_active();
            apply(Box::new(move |cfg| {
                cfg.prefer_direct_wifi = active;
            }));
        });
    }

    // Static port switch & spin
    {
        let port_row_weak = port_row.downgrade();
        let apply = apply_change.clone();
        static_port_row.connect_active_notify(move |row| {
            let active = row.is_active();
            if let Some(pr) = port_row_weak.upgrade() {
                pr.set_sensitive(active);
            }
            apply(Box::new(move |cfg| {
                cfg.use_static_port = active;
            }));
        });
    }

    {
        let apply = apply_change;
        port_row.connect_value_notify(move |row| {
            let val = row.value().round() as u32;
            apply(Box::new(move |cfg| {
                cfg.static_port = val;
            }));
        });
    }

    dialog.present(Some(parent));
}
