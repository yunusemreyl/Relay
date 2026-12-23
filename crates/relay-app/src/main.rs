mod backend;
mod config;
mod i18n;
mod ui;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::{self as gtk, gdk, gio};
use libadwaita as adw;
use tracing_subscriber::EnvFilter;

use crate::backend::{BackendCmd, spawn_backend};
use crate::config::RelayConfig;
use crate::ui::window::RelayWindow;

const APP_ID: &str = "io.github.yunus.Relay";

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

    let win_slot: Rc<RefCell<Option<Rc<RelayWindow>>>> = Rc::new(RefCell::new(None));
    let ui_rx_slot = Rc::new(RefCell::new(Some(ui_rx)));

    let ensure_window = {
        let win_slot = win_slot.clone();
        let ui_rx_slot = ui_rx_slot.clone();
        let cmd_tx = cmd_tx.clone();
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
            let rw = RelayWindow::new(app, cfg.clone(), cmd_tx.clone(), rx);
            *win_slot.borrow_mut() = Some(rw.clone());
            rw
        }
    };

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
        app.connect_shutdown(move |_| {
            let _ = cmd_tx.send(BackendCmd::Shutdown);
        });
    }

    app.run();
}
