mod backend;
mod config;
mod i18n;
mod tray;
mod ui;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::{self as gtk, gdk, gio, glib};
use libadwaita as adw;
use tracing::warn;
use tracing_subscriber::EnvFilter;

use crate::backend::{BackendCmd, spawn_backend};
use crate::config::RelayConfig;
use crate::tray::{TrayEvent, spawn_tray};
use crate::ui::window::RelayWindow;

const APP_ID: &str = "io.github.yunus.Relay";

fn open_path_or_uri(uri: &str) {
    if let Err(e) = gio::AppInfo::launch_default_for_uri(uri, gio::AppLaunchContext::NONE) {
        warn!("Failed to launch default handler for {uri}: {e}");
    }
}

fn main() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,mdns_sd=warn,btleplug=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    let cfg = RelayConfig::load();
    i18n::set_language(&cfg.language);
    let (ui_tx, ui_rx) = async_channel::unbounded();
    let cmd_tx = spawn_backend(cfg.clone(), ui_tx);

    let (tray_tx, tray_rx) = async_channel::unbounded::<TrayEvent>();
    let tray_handle = spawn_tray(cfg.visibility_enum(), tray_tx);

    let win_slot: Rc<RefCell<Option<Rc<RelayWindow>>>> = Rc::new(RefCell::new(None));
    let ui_rx_slot = Rc::new(RefCell::new(Some(ui_rx)));
    let tray_rx_slot = Rc::new(RefCell::new(Some(tray_rx)));

    let ensure_window = {
        let win_slot = win_slot.clone();
        let ui_rx_slot = ui_rx_slot.clone();
        let tray_rx_slot = tray_rx_slot.clone();
        let cmd_tx = cmd_tx.clone();
        let tray_handle = tray_handle.clone();
        move |app: &adw::Application| -> Rc<RelayWindow> {
            if let Some(existing) = win_slot.borrow().as_ref() {
                return existing.clone();
            }
            let provider = gtk::CssProvider::new();
            provider.load_from_string(include_str!("ui/style.css"));
            if let Some(display) = gdk::Display::default() {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            }
            let rx = ui_rx_slot
                .borrow_mut()
                .take()
                .expect("ui_rx already taken");
            let trx = tray_rx_slot
                .borrow_mut()
                .take()
                .expect("tray_rx already taken");
            let rw = RelayWindow::new(
                app,
                cfg.clone(),
                cmd_tx.clone(),
                rx,
                tray_handle.clone(),
                trx,
            );
            *win_slot.borrow_mut() = Some(rw.clone());
            rw
        }
    };

    // Interactive desktop notification actions
    {
        let ensure = ensure_window.clone();
        let app_ref = app.clone();
        let act = gio::SimpleAction::new("present-window", None);
        act.connect_activate(move |_, _| {
            let rw = ensure(&app_ref);
            rw.window.present();
        });
        app.add_action(&act);
    }
    {
        let win_slot = win_slot.clone();
        let cmd_tx = cmd_tx.clone();
        let app_ref = app.clone();
        let act = gio::SimpleAction::new("accept-transfer", Some(glib::VariantTy::STRING));
        act.connect_activate(move |_, param| {
            let Some(id) = param.and_then(|v| v.get::<String>()) else {
                return;
            };
            if let Some(rw) = win_slot.borrow().as_ref() {
                rw.accept_transfer(&id);
            } else {
                app_ref.withdraw_notification(&format!("relay-consent-{id}"));
                let _ = cmd_tx.send(BackendCmd::AcceptTransfer(id));
            }
        });
        app.add_action(&act);
    }
    {
        let win_slot = win_slot.clone();
        let cmd_tx = cmd_tx.clone();
        let app_ref = app.clone();
        let act = gio::SimpleAction::new("decline-transfer", Some(glib::VariantTy::STRING));
        act.connect_activate(move |_, param| {
            let Some(id) = param.and_then(|v| v.get::<String>()) else {
                return;
            };
            if let Some(rw) = win_slot.borrow().as_ref() {
                rw.decline_transfer(&id);
            } else {
                app_ref.withdraw_notification(&format!("relay-consent-{id}"));
                let _ = cmd_tx.send(BackendCmd::DeclineTransfer(id));
            }
        });
        app.add_action(&act);
    }
    {
        let act = gio::SimpleAction::new("open-path", Some(glib::VariantTy::STRING));
        act.connect_activate(move |_, param| {
            if let Some(path) = param.and_then(|v| v.get::<String>()) {
                let uri = gio::File::for_path(&path).uri();
                open_path_or_uri(&uri);
            }
        });
        app.add_action(&act);
    }
    {
        let act = gio::SimpleAction::new("open-uri", Some(glib::VariantTy::STRING));
        act.connect_activate(move |_, param| {
            if let Some(uri) = param.and_then(|v| v.get::<String>()) {
                open_path_or_uri(&uri);
            }
        });
        app.add_action(&act);
    }

    {
        let ensure = ensure_window.clone();
        app.connect_activate(move |app| {
            let rw = ensure(app);
            rw.window.present();
        });
    }

    {
        let ensure = ensure_window;
        app.connect_open(move |app, files, _hint| {
            let rw = ensure(app);
            let paths: Vec<PathBuf> = files
                .iter()
                .filter_map(|f| f.path())
                .filter(|p| p.is_file())
                .collect();
            if !paths.is_empty() {
                rw.add_files(paths);
            }
            rw.window.present();
        });
    }

    {
        let cmd_tx = cmd_tx.clone();
        let tray_handle = tray_handle;
        app.connect_shutdown(move |_| {
            tray_handle.shutdown();
            let _ = cmd_tx.send(BackendCmd::Shutdown);
        });
    }

    app.run();
}
