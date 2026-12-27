use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk4::cairo;
use gtk4::gdk;
use gtk4::glib;
use gtk4::{self as gtk, gio};
use libadwaita as adw;
use rqs_lib::channel::{MessageClient, TransferKind};
use rqs_lib::hdl::info::{TransferPayload, TransferPayloadKind};
use rqs_lib::{DeviceType, EndpointInfo, TransferState, Visibility};
use tokio::sync::mpsc::UnboundedSender;

use crate::backend::{BackendCmd, UiEvent};
use crate::config::RelayConfig;
use crate::i18n::tr;
use crate::tray::{RelayTray, TrayEvent};
use crate::ui::preferences::show_preferences_dialog;

#[derive(Clone)]
struct TransferRecord {
    id: String,
    kind: TransferKind,
    peer_name: String,
    item_label: String,
    state: TransferState,
    ack_bytes: u64,
    total_bytes: u64,
    started_at: Instant,
    data_started_at: Option<Instant>,
    last_tick: Instant,
    last_bytes: u64,
    speed_bps: f64,
    destination: Option<PathBuf>,
    saved_paths: Vec<PathBuf>,
    text_or_url: Option<(bool, String)>,
    finished_at: Option<Instant>,
    tile_dismissed: bool,
}

struct DeviceTileUi {
    key: String,
    peer_name: String,
    default_sub: String,
    drawing: gtk::DrawingArea,
    status_label: gtk::Label,
    progress_frac: Rc<Cell<f64>>,
    is_active: Rc<Cell<bool>>,
    is_pulsing: Rc<Cell<bool>>,
    is_done: Rc<Cell<bool>>,
}

#[derive(Clone)]
pub struct RelayWindow {
    pub window: adw::ApplicationWindow,
    hero_title: gtk::Label,
    status_dot: gtk::Box,
    card_hint: gtk::Label,
    device_count_pill: gtk::Label,
    queued_files: Rc<RefCell<Vec<PathBuf>>>,
    queued_pill: gtk::Box,
    queued_label: gtk::Label,
    flow_box: gtk::FlowBox,
    empty_box: gtk::Box,
    endpoints: Rc<RefCell<HashMap<String, EndpointInfo>>>,
    transfers: Rc<RefCell<HashMap<String, TransferRecord>>>,
    transfer_order: Rc<RefCell<Vec<String>>>,
    tiles: Rc<RefCell<HashMap<String, DeviceTileUi>>>,
    active_consent_dialogs: Rc<RefCell<HashMap<String, adw::AlertDialog>>>,
    toast_overlay: adw::ToastOverlay,
    vis_everyone_btn: gtk::ToggleButton,
    vis_temp_btn: gtk::ToggleButton,
    vis_hidden_btn: gtk::ToggleButton,
    vis_status_lbl: gtk::Label,
    updating_vis_ui: Rc<RefCell<bool>>,
    scan_spinner: gtk::DrawingArea,
    recv_tab_btn: gtk::ToggleButton,
    send_tab_btn: gtk::ToggleButton,
    recv_hidden_banner: gtk::Box,
    recv_idle_box: gtk::Box,
    recv_active_box: gtk::Box,
    recv_active_icon: gtk::DrawingArea,
    recv_cancel_btn: gtk::Button,
    active_inbound_id: Rc<RefCell<Option<String>>>,
    recv_progress_frac: Rc<Cell<f64>>,
    recv_is_finished: Rc<Cell<bool>>,
    recv_peer_lbl: gtk::Label,
    recv_file_lbl: gtk::Label,
    recv_progress_bar: gtk::ProgressBar,
    recv_speed_lbl: gtk::Label,
    cmd_tx: UnboundedSender<BackendCmd>,
    tray_handle: ksni::Handle<RelayTray>,
    config: Rc<RefCell<RelayConfig>>,
    pulse_phase: Rc<Cell<f64>>,
}

impl RelayWindow {
    pub fn new(
        app: &adw::Application,
        config: RelayConfig,
        cmd_tx: UnboundedSender<BackendCmd>,
        ui_rx: async_channel::Receiver<UiEvent>,
        tray_handle: ksni::Handle<RelayTray>,
        tray_rx: async_channel::Receiver<TrayEvent>,
    ) -> Rc<Self> {
        let config_rc = Rc::new(RefCell::new(config.clone()));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Relay")
            .default_width(560)
            .default_height(660)
            .icon_name("io.github.yunus.Relay")
            .hide_on_close(config.keep_running_in_background)
            .build();

        // Native system headerbar
        let header = adw::HeaderBar::new();

        // Main scrollable canvas
        let toast_overlay = adw::ToastOverlay::new();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let clamp = adw::Clamp::builder()
            .maximum_size(560)
            .margin_top(14)
            .margin_bottom(20)
            .margin_start(20)
            .margin_end(20)
            .build();

        let outer_box = gtk::Box::new(gtk::Orientation::Vertical, 14);

        // --- HeaderBar Actions (Native GNOME HIG) ---
        let history_btn = gtk::Button::new();
        history_btn.add_css_class("flat");
        history_btn.set_tooltip_text(Some(tr("Transfer History", "Dosya Geçmişi")));
        let history_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        history_box.append(&gtk::Image::from_icon_name("document-open-recent-symbolic"));
        history_box.append(&gtk::Label::new(Some(tr("History", "Geçmiş"))));
        history_btn.set_child(Some(&history_box));
        header.pack_start(&history_btn);

        let menu_btn = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text(tr("Menu", "Menü"))
            .build();

        let popover = gtk::Popover::new();
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        pop_box.set_margin_top(6);
        pop_box.set_margin_bottom(6);
        pop_box.set_margin_start(6);
        pop_box.set_margin_end(6);

        let menu_item_btn = |icon_name: &str, text: &str| -> gtk::Button {
            let btn = gtk::Button::new();
            btn.add_css_class("flat");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.set_halign(gtk::Align::Start);
            row.append(&gtk::Image::from_icon_name(icon_name));
            let lbl = gtk::Label::new(Some(text));
            lbl.set_xalign(0.0);
            row.append(&lbl);
            btn.set_child(Some(&row));
            btn
        };

        let pop_rename = menu_item_btn(
            "document-edit-symbolic",
            tr("Rename Device", "Cihaz Adını Değiştir"),
        );
        let pop_prefs = menu_item_btn(
            "preferences-system-symbolic",
            tr("Preferences", "Ayarlar"),
        );
        let pop_rescan = menu_item_btn(
            "view-refresh-symbolic",
            tr("Rescan Devices", "Taramayı Yenile"),
        );
        let pop_about = menu_item_btn(
            "help-about-symbolic",
            tr("About Relay", "Relay Hakkında"),
        );

        pop_box.append(&pop_rename);
        pop_box.append(&pop_prefs);
        pop_box.append(&pop_rescan);
        pop_box.append(&pop_about);
        popover.set_child(Some(&pop_box));
        menu_btn.set_popover(Some(&popover));
        header.pack_end(&menu_btn);

        // --- 1. Clean Hero Strip (Device Identity + 3-Way Visibility Pill) ---
        let hero_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        hero_row.set_valign(gtk::Align::Center);

        let hero_left = gtk::Box::new(gtk::Orientation::Vertical, 3);
        hero_left.set_hexpand(true);

        let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        title_row.set_valign(gtk::Align::Center);

        let hero_title = gtk::Label::new(Some(&config.device_name));
        hero_title.set_halign(gtk::Align::Start);
        hero_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        hero_title.add_css_class("device-hero-title");
        title_row.append(&hero_title);

        let rename_btn = gtk::Button::from_icon_name("document-edit-symbolic");
        rename_btn.add_css_class("flat");
        rename_btn.add_css_class("circular");
        rename_btn.add_css_class("hero-edit-btn");
        rename_btn.set_tooltip_text(Some(tr("Rename Device", "Cihaz Adını Değiştir")));
        title_row.append(&rename_btn);
        hero_left.append(&title_row);

        let vis_status_row = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        vis_status_row.set_valign(gtk::Align::Center);

        let status_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        status_dot.set_size_request(8, 8);
        status_dot.set_valign(gtk::Align::Center);
        status_dot.add_css_class("status-dot");
        status_dot.add_css_class(match config.visibility {
            1 => "hidden",
            2 => "temp",
            _ => "visible",
        });
        vis_status_row.append(&status_dot);

        let vis_status_lbl = gtk::Label::new(Some(match config.visibility {
            1 => tr("Receiving: Off (Hidden)", "Alıma Kapalı (Gizli)"),
            2 => tr("Receiving: 60 s", "Alıma Açık (60 sn)"),
            _ => tr("Receiving: On (Everyone)", "Alıma Açık (Herkes)"),
        }));
        vis_status_lbl.add_css_class("vis-caption");
        vis_status_row.append(&vis_status_lbl);
        hero_left.append(&vis_status_row);
        hero_row.append(&hero_left);

        // Tactile 3-way segmented visibility switcher
        let vis_seg = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        vis_seg.add_css_class("vis-seg");
        vis_seg.set_valign(gtk::Align::Center);

        let vis_everyone_btn = gtk::ToggleButton::with_label(tr("Everyone", "Herkes"));
        vis_everyone_btn.add_css_class("vis-seg-btn");
        vis_everyone_btn.set_active(config.visibility == 0);

        let vis_temp_btn = gtk::ToggleButton::with_label(tr("60 s", "60 sn"));
        vis_temp_btn.add_css_class("vis-seg-btn");
        vis_temp_btn.set_group(Some(&vis_everyone_btn));
        vis_temp_btn.set_active(config.visibility == 2);

        let vis_hidden_btn = gtk::ToggleButton::with_label(tr("Hidden", "Gizli"));
        vis_hidden_btn.add_css_class("vis-seg-btn");
        vis_hidden_btn.set_group(Some(&vis_everyone_btn));
        vis_hidden_btn.set_active(config.visibility == 1);

        vis_seg.append(&vis_everyone_btn);
        vis_seg.append(&vis_temp_btn);
        vis_seg.append(&vis_hidden_btn);
        hero_row.append(&vis_seg);
        outer_box.append(&hero_row);

        // --- 2. Central Rounded Card ---
        let relay_card = gtk::Box::new(gtk::Orientation::Vertical, 14);
        relay_card.add_css_class("relay-card");
        relay_card.set_vexpand(true);

        let main_stack = gtk::Stack::new();
        main_stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        main_stack.set_transition_duration(240);
        main_stack.set_vexpand(true);

        // --- Send Page ---
        let send_page = gtk::Box::new(gtk::Orientation::Vertical, 14);
        send_page.set_vexpand(true);

        let card_hint_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        card_hint_bar.add_css_class("card-hint-bar");
        card_hint_bar.set_halign(gtk::Align::Fill);
        let hint_icon = gtk::Image::from_icon_name("document-send-symbolic");
        hint_icon.set_pixel_size(15);
        hint_icon.add_css_class("dim-label");
        let card_hint = gtk::Label::new(Some(
            tr("Drag and drop files here or click a device to send", "Dosyaları buraya sürükleyip bırakın veya göndermek için bir cihaza tıklayın"),
        ));
        card_hint.add_css_class("card-hint");
        card_hint.set_wrap(true);
        card_hint.set_hexpand(true);
        card_hint.set_xalign(0.0);
        card_hint_bar.append(&hint_icon);
        card_hint_bar.append(&card_hint);
        send_page.append(&card_hint_bar);

        // Queued files bar (shown only when files are queued)
        let queued_pill = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        queued_pill.add_css_class("queued-pill");
        queued_pill.set_visible(false);

        let q_icon = gtk::Image::from_icon_name("document-send-symbolic");
        q_icon.add_css_class("accent");
        queued_pill.append(&q_icon);

        let queued_label = gtk::Label::new(None);
        queued_label.set_hexpand(true);
        queued_label.set_halign(gtk::Align::Start);
        queued_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        queued_pill.append(&queued_label);

        let add_more_btn = gtk::Button::from_icon_name("list-add-symbolic");
        add_more_btn.add_css_class("flat");
        add_more_btn.add_css_class("circular");
        add_more_btn.set_tooltip_text(Some(tr("Select Files", "Dosya Seç")));
        queued_pill.append(&add_more_btn);

        let clear_btn = gtk::Button::from_icon_name("window-close-symbolic");
        clear_btn.add_css_class("flat");
        clear_btn.add_css_class("circular");
        clear_btn.set_tooltip_text(Some(tr("Clear Selection", "Seçimi Temizle")));
        queued_pill.append(&clear_btn);

        send_page.append(&queued_pill);

        // Section header inside card
        let sec_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        sec_row.set_valign(gtk::Align::Center);
        let sec_left = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        sec_left.set_hexpand(true);
        sec_left.set_valign(gtk::Align::Center);
        let sec_lbl = gtk::Label::new(Some(tr("Nearby Devices", "Yakındaki Cihazlar")));
        sec_lbl.add_css_class("section-caption");
        sec_lbl.set_halign(gtk::Align::Start);
        sec_left.append(&sec_lbl);

        let device_count_pill = gtk::Label::new(None);
        device_count_pill.add_css_class("count-pill");
        device_count_pill.set_visible(false);
        sec_left.append(&device_count_pill);
        sec_row.append(&sec_left);

        let select_files_btn = gtk::Button::new();
        select_files_btn.add_css_class("flat");
        select_files_btn.add_css_class("select-files-btn");
        let sf_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        sf_box.append(&gtk::Image::from_icon_name("document-open-symbolic"));
        sf_box.append(&gtk::Label::new(Some(tr("Select Files", "Dosya Seç"))));
        select_files_btn.set_child(Some(&sf_box));
        sec_row.append(&select_files_btn);

        let rescan_btn = gtk::Button::from_icon_name("view-refresh-symbolic");
        rescan_btn.add_css_class("flat");
        rescan_btn.add_css_class("circular");
        rescan_btn.add_css_class("rescan-btn");
        rescan_btn.set_tooltip_text(Some(tr("Rescan Devices", "Taramayı Yenile")));
        sec_row.append(&rescan_btn);

        let scan_spinner = gtk::DrawingArea::new();
        scan_spinner.set_content_width(18);
        scan_spinner.set_content_height(18);
        scan_spinner.set_valign(gtk::Align::Center);
        sec_row.append(&scan_spinner);
        send_page.append(&sec_row);

        // Avatar FlowBox
        let flow_box = gtk::FlowBox::new();
        flow_box.set_valign(gtk::Align::Start);
        flow_box.set_min_children_per_line(3);
        flow_box.set_max_children_per_line(4);
        flow_box.set_column_spacing(10);
        flow_box.set_row_spacing(16);
        flow_box.set_homogeneous(true);
        flow_box.set_selection_mode(gtk::SelectionMode::None);
        flow_box.set_visible(false);
        send_page.append(&flow_box);

        // Empty state inside card
        let empty_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        empty_box.set_valign(gtk::Align::Center);
        empty_box.set_vexpand(true);
        empty_box.set_margin_top(42);
        empty_box.set_margin_bottom(42);

        let empty_icon = gtk::Image::from_icon_name("network-wireless-symbolic");
        empty_icon.set_pixel_size(40);
        empty_icon.add_css_class("dim-label");
        empty_box.append(&empty_icon);

        let empty_title = gtk::Label::new(Some(tr("Looking for nearby devices…", "Yakındaki cihazlar aranıyor…")));
        empty_title.add_css_class("heading");
        empty_box.append(&empty_title);

        let empty_sub = gtk::Label::new(Some(
            tr("Make sure Quick Share is turned on and visible on your phone", "Telefonunuzda Quick Share'in açık ve görünür olduğundan emin olun"),
        ));
        empty_sub.add_css_class("dim-label");
        empty_sub.add_css_class("caption");
        empty_sub.set_wrap(true);
        empty_sub.set_justify(gtk::Justification::Center);
        empty_box.append(&empty_sub);

        send_page.append(&empty_box);

        // --- Receive Page ---
        let receive_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        receive_page.set_valign(gtk::Align::Center);
        receive_page.set_vexpand(true);
        receive_page.set_margin_top(36);
        receive_page.set_margin_bottom(36);

        let recv_idle_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
        recv_idle_box.set_valign(gtk::Align::Center);

        let recv_spinner = gtk::DrawingArea::new();
        recv_spinner.set_content_width(92);
        recv_spinner.set_content_height(92);
        recv_spinner.set_halign(gtk::Align::Center);
        recv_idle_box.append(&recv_spinner);

        let recv_title = gtk::Label::new(Some(tr("Ready to Receive", "Alıma Hazır")));
        recv_title.add_css_class("title-2");
        recv_title.set_margin_top(4);
        recv_idle_box.append(&recv_title);

        let recv_sub = gtk::Label::new(Some(tr(
            "Select this computer in Quick Share on your phone",
            "Telefonunuzda Quick Share ile bu bilgisayarı seçin",
        )));
        recv_sub.add_css_class("dim-label");
        recv_sub.set_wrap(true);
        recv_sub.set_justify(gtk::Justification::Center);
        recv_idle_box.append(&recv_sub);

        let recv_chips_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        recv_chips_row.set_halign(gtk::Align::Center);
        recv_chips_row.set_margin_top(10);

        let ble_chip = gtk::Label::new(Some("BLE · 5 GHz Wi-Fi Direct"));
        ble_chip.add_css_class("recv-chip");
        recv_chips_row.append(&ble_chip);

        let folder_chip_btn = gtk::Button::new();
        folder_chip_btn.add_css_class("flat");
        folder_chip_btn.add_css_class("folder-chip");
        let fc_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let fc_icon = gtk::Image::from_icon_name("folder-download-symbolic");
        fc_icon.set_pixel_size(14);
        let folder_name = config
            .download_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr("Open Folder", "Klasörü Aç").to_string());
        fc_box.append(&fc_icon);
        fc_box.append(&gtk::Label::new(Some(&folder_name)));
        folder_chip_btn.set_child(Some(&fc_box));
        folder_chip_btn.set_tooltip_text(Some(tr("Open Folder", "Klasörü Aç")));
        recv_chips_row.append(&folder_chip_btn);

        recv_idle_box.append(&recv_chips_row);

        let recv_hidden_banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        recv_hidden_banner.add_css_class("hidden-banner");
        recv_hidden_banner.set_halign(gtk::Align::Center);
        recv_hidden_banner.set_visible(config.visibility == 1);
        let hidden_lbl = gtk::Label::new(Some(tr(
            "Your device is hidden",
            "Cihazınız gizli modda",
        )));
        hidden_lbl.add_css_class("caption");
        let make_vis_btn = gtk::Button::with_label(tr("Make Visible", "Görünür Yap"));
        make_vis_btn.add_css_class("suggested-action");
        make_vis_btn.add_css_class("pill");
        recv_hidden_banner.append(&hidden_lbl);
        recv_hidden_banner.append(&make_vis_btn);
        recv_idle_box.append(&recv_hidden_banner);

        receive_page.append(&recv_idle_box);

        let recv_active_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
        recv_active_box.set_valign(gtk::Align::Center);
        recv_active_box.set_halign(gtk::Align::Fill);
        recv_active_box.set_margin_start(28);
        recv_active_box.set_margin_end(28);
        recv_active_box.set_visible(false);

        let recv_active_icon = gtk::DrawingArea::new();
        recv_active_icon.set_content_width(52);
        recv_active_icon.set_content_height(52);
        recv_active_icon.set_halign(gtk::Align::Center);
        recv_active_box.append(&recv_active_icon);

        let recv_peer_lbl = gtk::Label::new(None);
        recv_peer_lbl.add_css_class("title-4");
        recv_active_box.append(&recv_peer_lbl);

        let recv_file_lbl = gtk::Label::new(None);
        recv_file_lbl.add_css_class("dim-label");
        recv_file_lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        recv_active_box.append(&recv_file_lbl);

        let recv_progress_bar = gtk::ProgressBar::new();
        recv_progress_bar.set_show_text(true);
        recv_progress_bar.set_margin_top(6);
        recv_active_box.append(&recv_progress_bar);

        let recv_speed_lbl = gtk::Label::new(None);
        recv_speed_lbl.add_css_class("caption");
        recv_speed_lbl.add_css_class("dim-label");
        recv_active_box.append(&recv_speed_lbl);

        let recv_cancel_btn = gtk::Button::with_label(tr("Cancel", "İptal Et"));
        recv_cancel_btn.add_css_class("destructive-action");
        recv_cancel_btn.add_css_class("pill");
        recv_cancel_btn.set_halign(gtk::Align::Center);
        recv_cancel_btn.set_margin_top(8);
        recv_active_box.append(&recv_cancel_btn);

        receive_page.append(&recv_active_box);

        main_stack.add_named(&receive_page, Some("receive"));
        main_stack.add_named(&send_page, Some("send"));
        main_stack.set_visible_child_name("receive");

        relay_card.append(&main_stack);
        outer_box.append(&relay_card);

        // --- 3. Bottom Centered Segmented Pill (Receive | Send) ---
        let mode_pill = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        mode_pill.add_css_class("mode-pill");
        mode_pill.set_halign(gtk::Align::Center);

        let recv_tab_btn = gtk::ToggleButton::new();
        recv_tab_btn.add_css_class("mode-pill-btn");
        recv_tab_btn.set_active(true);
        let recv_tab_box = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        recv_tab_box.set_halign(gtk::Align::Center);
        let recv_tab_icon = gtk::Image::from_icon_name("folder-download-symbolic");
        recv_tab_icon.set_pixel_size(16);
        let recv_tab_lbl = gtk::Label::new(Some(tr("Receive Files", "Dosya Al")));
        recv_tab_box.append(&recv_tab_icon);
        recv_tab_box.append(&recv_tab_lbl);
        recv_tab_btn.set_child(Some(&recv_tab_box));

        let send_tab_btn = gtk::ToggleButton::new();
        send_tab_btn.add_css_class("mode-pill-btn");
        send_tab_btn.set_group(Some(&recv_tab_btn));
        let send_tab_box = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        send_tab_box.set_halign(gtk::Align::Center);
        let send_tab_icon = gtk::Image::from_icon_name("document-send-symbolic");
        send_tab_icon.set_pixel_size(16);
        let send_tab_lbl = gtk::Label::new(Some(tr("Send Files", "Dosya Gönder")));
        send_tab_box.append(&send_tab_icon);
        send_tab_box.append(&send_tab_lbl);
        send_tab_btn.set_child(Some(&send_tab_box));

        mode_pill.append(&recv_tab_btn);
        mode_pill.append(&send_tab_btn);
        outer_box.append(&mode_pill);

        {
            let stack = main_stack.clone();
            let tx = cmd_tx.clone();
            recv_tab_btn.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack.set_visible_child_name("receive");
                    let _ = tx.send(BackendCmd::StopDiscovery);
                }
            });
        }
        {
            let stack = main_stack.clone();
            let tx = cmd_tx.clone();
            send_tab_btn.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack.set_visible_child_name("send");
                    let _ = tx.send(BackendCmd::StartDiscovery);
                }
            });
        }

        clamp.set_child(Some(&outer_box));
        scrolled.set_child(Some(&clamp));
        toast_overlay.set_child(Some(&scrolled));

        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.set_top_bar_style(adw::ToolbarStyle::Raised);
        toolbar_view.add_top_bar(&header);
        toolbar_view.set_content(Some(&toast_overlay));
        window.set_content(Some(&toolbar_view));

        let state = Rc::new(Self {
            window: window.clone(),
            hero_title,
            status_dot,
            card_hint,
            device_count_pill,
            queued_files: Rc::new(RefCell::new(Vec::new())),
            queued_pill,
            queued_label,
            flow_box,
            empty_box,
            endpoints: Rc::new(RefCell::new(HashMap::new())),
            transfers: Rc::new(RefCell::new(HashMap::new())),
            transfer_order: Rc::new(RefCell::new(Vec::new())),
            tiles: Rc::new(RefCell::new(HashMap::new())),
            active_consent_dialogs: Rc::new(RefCell::new(HashMap::new())),
            toast_overlay,
            vis_everyone_btn: vis_everyone_btn.clone(),
            vis_temp_btn: vis_temp_btn.clone(),
            vis_hidden_btn: vis_hidden_btn.clone(),
            vis_status_lbl,
            updating_vis_ui: Rc::new(RefCell::new(false)),
            scan_spinner,
            recv_tab_btn,
            send_tab_btn,
            recv_hidden_banner,
            recv_idle_box,
            recv_active_box,
            recv_active_icon,
            recv_cancel_btn,
            active_inbound_id: Rc::new(RefCell::new(None)),
            recv_progress_frac: Rc::new(Cell::new(0.0)),
            recv_is_finished: Rc::new(Cell::new(false)),
            recv_peer_lbl,
            recv_file_lbl,
            recv_progress_bar,
            recv_speed_lbl,
            cmd_tx: cmd_tx.clone(),
            tray_handle,
            config: config_rc,
            pulse_phase: Rc::new(Cell::new(0.0)),
        });

        // Drag & drop directly onto the central card
        let drop_target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        {
            let card = relay_card.clone();
            drop_target.connect_enter(move |_, _, _| {
                card.add_css_class("drag-active");
                gdk::DragAction::COPY
            });
        }
        {
            let card = relay_card.clone();
            drop_target.connect_leave(move |_| {
                card.remove_css_class("drag-active");
            });
        }
        {
            let st = state.clone();
            let card = relay_card.clone();
            drop_target.connect_drop(move |_, value, _, _| {
                card.remove_css_class("drag-active");
                if let Ok(list) = value.get::<gdk::FileList>() {
                    let paths: Vec<PathBuf> = list
                        .files()
                        .into_iter()
                        .filter_map(|f| f.path())
                        .filter(|p| p.is_file())
                        .collect();
                    if !paths.is_empty() {
                        st.add_files(paths);
                        return true;
                    }
                }
                false
            });
        }
        relay_card.add_controller(drop_target);

        // Inline rescan & make-visible buttons
        {
            let st = state.clone();
            rescan_btn.connect_clicked(move |_| {
                let _ = st.cmd_tx.send(BackendCmd::StopDiscovery);
                let _ = st.cmd_tx.send(BackendCmd::StartDiscovery);
                st.scan_spinner.queue_draw();
                st.show_toast(tr(
                    "Rescanning nearby devices…",
                    "Yakındaki cihazlar yeniden taranıyor…",
                ));
            });
        }
        {
            let st = state.clone();
            make_vis_btn.connect_clicked(move |_| {
                st.set_visibility_external(Visibility::Visible);
            });
        }
        {
            let st = state.clone();
            folder_chip_btn.connect_clicked(move |_| {
                let folder = st.config.borrow().download_dir.clone();
                let file = gio::File::for_path(&folder);
                gtk::FileLauncher::new(Some(&file)).launch(
                    Some(&st.window),
                    gio::Cancellable::NONE,
                    |_| {},
                );
            });
        }

        // File picker buttons
        {
            let st = state.clone();
            select_files_btn.connect_clicked(move |_| {
                st.open_file_picker(None);
            });
        }
        {
            let st = state.clone();
            add_more_btn.connect_clicked(move |_| {
                st.open_file_picker(None);
            });
        }
        {
            let st = state.clone();
            clear_btn.connect_clicked(move |_| {
                st.queued_files.borrow_mut().clear();
                st.refresh_file_summary();
            });
        }

        // Visibility 3-way segmented pill controls
        {
            let st = state.clone();
            vis_everyone_btn.connect_toggled(move |btn| {
                if *st.updating_vis_ui.borrow() || !btn.is_active() {
                    return;
                }
                st.apply_visibility_choice(Visibility::Visible);
            });
        }
        {
            let st = state.clone();
            vis_temp_btn.connect_toggled(move |btn| {
                if *st.updating_vis_ui.borrow() || !btn.is_active() {
                    return;
                }
                st.apply_visibility_choice(Visibility::Temporarily);
            });
        }
        {
            let st = state.clone();
            vis_hidden_btn.connect_toggled(move |btn| {
                if *st.updating_vis_ui.borrow() || !btn.is_active() {
                    return;
                }
                st.apply_visibility_choice(Visibility::Invisible);
            });
        }

        // History dialog & rename buttons
        {
            let st = state.clone();
            history_btn.connect_clicked(move |_| {
                st.show_history_dialog();
            });
        }
        {
            let st = state.clone();
            rename_btn.connect_clicked(move |_| {
                st.show_rename_dialog();
            });
        }

        // Popover menu items
        {
            let st = state.clone();
            let pop = popover.clone();
            pop_rename.connect_clicked(move |_| {
                pop.popdown();
                st.show_rename_dialog();
            });
        }
        {
            let st = state.clone();
            let pop = popover.clone();
            pop_prefs.connect_clicked(move |_| {
                pop.popdown();
                let st_inner = st.clone();
                show_preferences_dialog(
                    &st.window,
                    st.config.clone(),
                    st.cmd_tx.clone(),
                    Rc::new(move |new_cfg| {
                        st_inner.hero_title.set_text(&new_cfg.device_name);
                        st_inner
                            .window
                            .set_hide_on_close(new_cfg.keep_running_in_background);
                        st_inner.show_toast(tr("Preferences updated", "Ayarlar güncellendi"));
                    }),
                );
            });
        }
        {
            let st = state.clone();
            let pop = popover.clone();
            pop_rescan.connect_clicked(move |_| {
                pop.popdown();
                let _ = st.cmd_tx.send(BackendCmd::StopDiscovery);
                let _ = st.cmd_tx.send(BackendCmd::StartDiscovery);
                st.scan_spinner.queue_draw();
                st.show_toast(tr("Rescanning nearby devices…", "Yakındaki cihazlar yeniden taranıyor…"));
            });
        }
        {
            let win = window.clone();
            let pop = popover;
            pop_about.connect_clicked(move |_| {
                pop.popdown();
                let about = adw::AboutDialog::builder()
                    .application_name("Relay")
                    .application_icon("io.github.yunus.Relay")
                    .version(env!("CARGO_PKG_VERSION"))
                    .developer_name("yunusemreyl")
                    .developers(vec!["yunusemreyl"])
                    .copyright("© 2026 yunusemreyl")
                    .website("https://github.com/yunusemreyl/relay")
                    .issue_url("https://github.com/yunusemreyl/relay/issues")
                    .license_type(gtk::License::Gpl30)
                    .comments(tr("High-speed GTK4/libadwaita Quick Share client written in pure Rust (BLE + 5 GHz Wi-Fi Direct)", "Saf Rust ile yazılmış yüksek hızlı GTK4/libadwaita Quick Share istemcisi (BLE + 5 GHz Wi-Fi Direct)"))
                    .build();
                about.present(Some(&win));
            });
        }

        {
            let phase = state.pulse_phase.clone();
            state.scan_spinner.set_draw_func(move |_, cr, w, h| {
                let cx = w as f64 / 2.0;
                let cy = h as f64 / 2.0;
                let r = (w.min(h) as f64 / 2.0) - 2.0;
                cr.set_line_width(2.2);
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_source_rgba(0.23, 0.51, 0.96, 0.22);
                cr.arc(cx, cy, r, 0.0, TAU);
                let _ = cr.stroke();
                let start = phase.get() - FRAC_PI_2;
                cr.set_source_rgba(0.23, 0.51, 0.96, 0.95);
                cr.arc(cx, cy, r, start, start + 1.9);
                let _ = cr.stroke();
            });
        }
        {
            let phase = state.pulse_phase.clone();
            recv_spinner.set_draw_func(move |_, cr, w, h| {
                let cx = w as f64 / 2.0;
                let cy = h as f64 / 2.0;
                let max_r = (w.min(h) as f64 / 2.0) - 3.0;
                let t1 = (phase.get() / TAU).fract();
                let t2 = (t1 + 0.5).fract();

                // Dual expanding radar ripples
                for t in [t1, t2] {
                    let r = 20.0 + t * (max_r - 20.0);
                    let alpha = (1.0 - t) * 0.34;
                    cr.set_line_width(1.8);
                    cr.set_source_rgba(0.22, 0.74, 0.97, alpha);
                    cr.arc(cx, cy, r, 0.0, TAU);
                    let _ = cr.stroke();
                }

                // Soft inner circle
                cr.set_source_rgba(0.23, 0.51, 0.96, 0.16);
                cr.arc(cx, cy, 24.0, 0.0, TAU);
                let _ = cr.fill();

                cr.set_line_width(2.0);
                cr.set_source_rgba(0.22, 0.74, 0.97, 0.55);
                cr.arc(cx, cy, 24.0, 0.0, TAU);
                let _ = cr.stroke();

                // Crisp minimalist download emblem in center
                cr.set_source_rgba(0.88, 0.96, 1.0, 0.96);
                cr.set_line_width(2.6);
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_join(cairo::LineJoin::Round);
                cr.move_to(cx, cy - 8.5);
                cr.line_to(cx, cy + 4.5);
                let _ = cr.stroke();
                cr.move_to(cx - 5.5, cy - 0.5);
                cr.line_to(cx, cy + 5.0);
                cr.line_to(cx + 5.5, cy - 0.5);
                let _ = cr.stroke();
                cr.move_to(cx - 7.5, cy + 9.0);
                cr.line_to(cx + 7.5, cy + 9.0);
                let _ = cr.stroke();
            });
        }

        {
            let frac = state.recv_progress_frac.clone();
            let done = state.recv_is_finished.clone();
            state.recv_active_icon.set_draw_func(move |_, cr, w, h| {
                let wf = w as f64;
                let hf = h as f64;
                let cx = wf / 2.0;
                let cy = hf / 2.0;
                let r = (wf.min(hf) / 2.0) - 2.0;

                if done.get() {
                    cr.set_source_rgba(0.16, 0.78, 0.49, 0.95);
                    cr.arc(cx, cy, r, 0.0, TAU);
                    let _ = cr.fill();

                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                    cr.set_line_width(3.6);
                    cr.set_line_cap(cairo::LineCap::Round);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.move_to(cx - 10.0, cy + 1.0);
                    cr.line_to(cx - 3.0, cy + 8.0);
                    cr.line_to(cx + 10.5, cy - 7.5);
                    let _ = cr.stroke();
                    return;
                }

                // Clip to circle and fill from bottom to top according to progress
                cr.save().ok();
                cr.arc(cx, cy, r, 0.0, TAU);
                cr.clip();

                cr.set_source_rgba(0.23, 0.51, 0.96, 0.14);
                cr.rectangle(0.0, 0.0, wf, hf);
                let _ = cr.fill();

                let f = frac.get().clamp(0.0, 1.0);
                let fill_h = hf * f;
                cr.set_source_rgba(0.23, 0.51, 0.96, 0.88);
                cr.rectangle(0.0, hf - fill_h, wf, fill_h);
                let _ = cr.fill();
                cr.restore().ok();

                // Circle border
                cr.set_line_width(2.0);
                cr.set_source_rgba(0.23, 0.51, 0.96, 0.65);
                cr.arc(cx, cy, r, 0.0, TAU);
                let _ = cr.stroke();

                // Crisp download arrow + tray icon
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                cr.set_line_width(2.8);
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_join(cairo::LineJoin::Round);
                cr.move_to(cx, cy - 10.0);
                cr.line_to(cx, cy + 4.5);
                let _ = cr.stroke();
                cr.move_to(cx - 6.0, cy - 1.0);
                cr.line_to(cx, cy + 5.0);
                cr.line_to(cx + 6.0, cy - 1.0);
                let _ = cr.stroke();
                cr.move_to(cx - 8.5, cy + 9.5);
                cr.line_to(cx + 8.5, cy + 9.5);
                let _ = cr.stroke();
            });
        }
        {
            let st = state.clone();
            state.recv_cancel_btn.connect_clicked(move |_| {
                if let Some(tid) = st.active_inbound_id.borrow().clone() {
                    let _ = st.cmd_tx.send(BackendCmd::CancelTransfer(tid.clone()));
                    if let Some(rec) = st.transfers.borrow_mut().get_mut(&tid) {
                        rec.state = TransferState::Cancelled;
                        rec.finished_at = Some(Instant::now());
                    }
                    st.recv_is_finished.set(false);
                    st.recv_cancel_btn.set_visible(false);
                    st.recv_speed_lbl.set_text(tr("Cancelled", "İptal edildi"));
                    let st2 = st.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
                        st2.recv_active_box.set_visible(false);
                        st2.recv_idle_box.set_visible(true);
                    });
                }
            });
        }

        // Smooth animation timer for scanning, receive radar, and connecting rings
        {
            let st = state.clone();
            let recv_sp = recv_spinner.clone();
            let mut tick_count: u32 = 0;
            glib::timeout_add_local(std::time::Duration::from_millis(30), move || {
                tick_count = tick_count.wrapping_add(1);
                let next = (st.pulse_phase.get() + 0.09) % TAU;
                st.pulse_phase.set(next);
                st.scan_spinner.queue_draw();
                recv_sp.queue_draw();
                for tile in st.tiles.borrow().values() {
                    if tile.is_pulsing.get() {
                        tile.drawing.queue_draw();
                    }
                }
                // Update stage-by-stage elapsed feedback (~2 Hz) so long BLE/Wi-Fi Direct handshakes feel alive
                if tick_count % 16 == 0 {
                    let active_transfers: Vec<TransferRecord> = st
                        .transfers
                        .borrow()
                        .values()
                        .filter(|r| is_transfer_active(&r.state) && r.ack_bytes == 0)
                        .cloned()
                        .collect();
                    for rec in &active_transfers {
                        if rec.kind == TransferKind::Inbound && st.recv_active_box.is_visible() {
                            st.recv_progress_bar.pulse();
                            let secs = rec.started_at.elapsed().as_secs();
                            let stage = if secs >= 4 {
                                tr("Starting transfer shortly…", "Aktarım birazdan başlayacak…")
                            } else {
                                tr("Connected · Preparing Wi-Fi Direct…", "Cihazla bağlantı kuruldu · Wi-Fi Direct hazırlanıyor…")
                            };
                            st.recv_speed_lbl.set_text(&format!("{stage} ({secs}s)"));
                        }
                        for tile in st.tiles.borrow().values() {
                            if tile.key == rec.id || tile.peer_name == rec.peer_name {
                                apply_transfer_to_tile(tile, rec);
                            }
                        }
                    }
                }
                glib::ControlFlow::Continue
            });
        }

        // UI event receiver loop
        {
            let st = state.clone();
            glib::spawn_future_local(async move {
                while let Ok(ev) = ui_rx.recv().await {
                    st.handle_ui_event(ev);
                }
            });
        }

        // System tray event receiver loop
        {
            let st = state.clone();
            glib::spawn_future_local(async move {
                while let Ok(ev) = tray_rx.recv().await {
                    match ev {
                        TrayEvent::ToggleWindow => {
                            if st.window.is_visible() && st.window.is_active() {
                                st.window.set_visible(false);
                            } else {
                                st.window.present();
                            }
                        }
                        TrayEvent::SetVisibility(vis) => {
                            st.set_visibility_external(vis);
                        }
                        TrayEvent::Quit => {
                            st.window.set_hide_on_close(false);
                            if let Some(app) = st.window.application() {
                                app.quit();
                            } else {
                                st.window.close();
                            }
                        }
                    }
                }
            });
        }

        {
            let tx = cmd_tx.clone();
            window.connect_hide(move |_| {
                let _ = tx.send(BackendCmd::StopDiscovery);
            });
        }
        {
            let tx = cmd_tx.clone();
            let st = state.clone();
            window.connect_show(move |_| {
                if st.send_tab_btn.is_active() {
                    let _ = tx.send(BackendCmd::StartDiscovery);
                }
            });
        }

        state
    }

    fn update_visibility_indicators(&self, vis: &Visibility) {
        self.status_dot.remove_css_class("visible");
        self.status_dot.remove_css_class("temp");
        self.status_dot.remove_css_class("hidden");
        match vis {
            Visibility::Visible => {
                self.status_dot.add_css_class("visible");
                self.vis_status_lbl
                    .set_text(tr("Receiving: On (Everyone)", "Alıma Açık (Herkes)"));
                self.recv_hidden_banner.set_visible(false);
            }
            Visibility::Temporarily => {
                self.status_dot.add_css_class("temp");
                self.vis_status_lbl
                    .set_text(tr("Receiving: 60 s", "Alıma Açık (60 sn)"));
                self.recv_hidden_banner.set_visible(false);
            }
            Visibility::Invisible => {
                self.status_dot.add_css_class("hidden");
                self.vis_status_lbl
                    .set_text(tr("Receiving: Off (Hidden)", "Alıma Kapalı (Gizli)"));
                self.recv_hidden_banner.set_visible(true);
            }
        }
    }

    fn sync_vis_buttons(&self, vis: &Visibility) {
        *self.updating_vis_ui.borrow_mut() = true;
        match vis {
            Visibility::Visible => self.vis_everyone_btn.set_active(true),
            Visibility::Temporarily => self.vis_temp_btn.set_active(true),
            Visibility::Invisible => self.vis_hidden_btn.set_active(true),
        }
        *self.updating_vis_ui.borrow_mut() = false;
    }

    fn apply_visibility_choice(&self, vis: Visibility) {
        {
            let mut cfg = self.config.borrow_mut();
            cfg.visibility = RelayConfig::visibility_to_u8(&vis);
            let _ = cfg.save();
        }
        self.update_visibility_indicators(&vis);
        self.tray_handle.update(move |t| {
            t.visibility = vis;
        });
        let _ = self.cmd_tx.send(BackendCmd::SetVisibility(vis));
    }

    pub fn set_visibility_external(&self, vis: Visibility) {
        self.sync_vis_buttons(&vis);
        self.apply_visibility_choice(vis);
    }

    pub fn accept_transfer(&self, id: &str) {
        let dlg = self.active_consent_dialogs.borrow_mut().remove(id);
        if let Some(dlg) = dlg {
            dlg.force_close();
        }
        if let Some(app) = self.window.application() {
            app.withdraw_notification(&format!("relay-consent-{id}"));
        }
        let _ = self.cmd_tx.send(BackendCmd::AcceptTransfer(id.to_string()));
    }

    pub fn decline_transfer(&self, id: &str) {
        let dlg = self.active_consent_dialogs.borrow_mut().remove(id);
        if let Some(dlg) = dlg {
            dlg.force_close();
        }
        if let Some(app) = self.window.application() {
            app.withdraw_notification(&format!("relay-consent-{id}"));
        }
        let _ = self.cmd_tx.send(BackendCmd::DeclineTransfer(id.to_string()));
    }

    pub fn add_files(&self, paths: Vec<PathBuf>) {
        let mut added = false;
        {
            let mut q = self.queued_files.borrow_mut();
            for p in paths {
                if p.is_file() && !q.contains(&p) {
                    q.push(p);
                    added = true;
                }
            }
        }
        if added && !self.send_tab_btn.is_active() {
            self.send_tab_btn.set_active(true);
        }
        self.refresh_file_summary();
    }

    fn refresh_file_summary(&self) {
        let q = self.queued_files.borrow();
        if q.is_empty() {
            self.queued_pill.set_visible(false);
            self.card_hint.set_text(tr(
                "Drag and drop files here or click a device to send",
                "Dosyaları buraya sürükleyip bırakın veya göndermek için bir cihaza tıklayın",
            ));
        } else {
            let total_bytes: u64 = q
                .iter()
                .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
                .sum();
            let summary = if q.len() == 1 {
                let name = q[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("1 {}", tr("files", "dosya")));
                format!("{name} · {}", format_bytes(total_bytes))
            } else {
                format!(
                    "{} {} · {}",
                    q.len(),
                    tr("files", "dosya"),
                    format_bytes(total_bytes)
                )
            };
            self.queued_label.set_text(&summary);
            self.queued_pill.set_visible(true);
            self.card_hint.set_text(tr(
                "Click a device below to send",
                "Göndermek için aşağıdaki bir cihaza tıklayın",
            ));
        }
    }

    fn open_file_picker(self: &Rc<Self>, send_to_after: Option<EndpointInfo>) {
        let fd = gtk::FileDialog::builder()
            .title(tr("Select Files to Send", "Gönderilecek Dosyaları Seç"))
            .modal(true)
            .build();
        let st = self.clone();
        fd.open_multiple(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let Ok(list) = res {
                let mut paths = Vec::new();
                for i in 0..list.n_items() {
                    if let Some(obj) = list.item(i) {
                        if let Ok(f) = obj.downcast::<gio::File>() {
                            if let Some(p) = f.path() {
                                if p.is_file() {
                                    paths.push(p);
                                }
                            }
                        }
                    }
                }
                if !paths.is_empty() {
                    st.add_files(paths);
                    if let Some(ep) = send_to_after {
                        st.send_queued_to(ep);
                    }
                }
            }
        });
    }

    fn has_active_transfer(&self) -> bool {
        self.transfers
            .borrow()
            .values()
            .any(|r| is_transfer_active(&r.state))
    }

    fn apply_device_name(&self, raw_name: &str) {
        let new_name = raw_name.trim().to_string();
        if new_name.is_empty() {
            return;
        }
        let cloned = {
            let mut cfg = self.config.borrow_mut();
            if cfg.device_name == new_name {
                return;
            }
            cfg.device_name = new_name.clone();
            let _ = cfg.save();
            cfg.clone()
        };
        self.hero_title.set_text(&new_name);
        let _ = self.cmd_tx.send(BackendCmd::UpdateConfig(cloned));
        self.show_toast(&format!("{} \"{new_name}\"", tr("Device name updated to", "Cihaz adı güncellendi:")));
    }

    fn show_rename_dialog(self: &Rc<Self>) {
        if self.has_active_transfer() {
            self.show_toast(tr("Cannot rename device while a transfer is in progress", "Aktarım devam ederken cihaz adı değiştirilemez"));
            return;
        }
        let current_name = self.config.borrow().device_name.clone();
        let dialog = adw::AlertDialog::builder()
            .heading(tr("Rename Device", "Cihaz Adını Değiştir"))
            .body(tr("Nearby devices will see your computer with this name.", "Yakındaki cihazlar bilgisayarınızı bu adla görecek."))
            .build();

        let entry = gtk::Entry::new();
        entry.set_text(&current_name);
        entry.set_max_length(32);
        entry.set_placeholder_text(Some(tr("Device name", "Cihaz adı")));
        entry.set_margin_top(6);
        dialog.set_extra_child(Some(&entry));

        dialog.add_response("cancel", tr("Cancel", "İptal"));
        dialog.add_response("save", tr("Save", "Kaydet"));
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");

        {
            let st = self.clone();
            let dlg = dialog.clone();
            entry.connect_activate(move |e| {
                st.apply_device_name(&e.text());
                dlg.force_close();
            });
        }
        {
            let st = self.clone();
            let ent = entry.clone();
            dialog.connect_response(None, move |_, resp| {
                if resp == "save" {
                    st.apply_device_name(&ent.text());
                }
            });
        }

        dialog.present(Some(&self.window));
        entry.grab_focus();
        entry.select_region(0, -1);
    }

    fn send_queued_to(self: &Rc<Self>, endpoint: EndpointInfo) {
        let paths: Vec<String> = self
            .queued_files
            .borrow()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        if paths.is_empty() {
            self.open_file_picker(Some(endpoint));
            return;
        }
        let dev_name = endpoint
            .name
            .clone()
            .unwrap_or_else(|| tr("Device", "Cihaz").to_string());
        let total_bytes: u64 = paths
            .iter()
            .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
            .sum();
        let item_label = if paths.len() == 1 {
            std::path::Path::new(&paths[0])
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| tr("File transfer", "Dosya aktarımı").to_string())
        } else {
            format!("{} {}", paths.len(), tr("files", "dosya"))
        };
        let now = Instant::now();
        let pre_rec = TransferRecord {
            id: endpoint.id.clone(),
            kind: TransferKind::Outbound,
            peer_name: dev_name.clone(),
            item_label,
            state: TransferState::Initial,
            ack_bytes: 0,
            total_bytes,
            started_at: now,
            data_started_at: None,
            last_tick: now,
            last_bytes: 0,
            speed_bps: 0.0,
            destination: None,
            saved_paths: Vec::new(),
            text_or_url: None,
            finished_at: None,
            tile_dismissed: false,
        };
        {
            let mut map = self.transfers.borrow_mut();
            map.insert(endpoint.id.clone(), pre_rec.clone());
        }
        {
            let mut order = self.transfer_order.borrow_mut();
            order.retain(|tid| tid != &endpoint.id);
            order.push(endpoint.id.clone());
        }
        let mut matched = false;
        for tile in self.tiles.borrow().values() {
            if tile.key == pre_rec.id || tile.peer_name == pre_rec.peer_name {
                apply_transfer_to_tile(tile, &pre_rec);
                matched = true;
            }
        }
        if !matched {
            self.rebuild_grid();
        }

        let _ = self.cmd_tx.send(BackendCmd::SendFiles { endpoint, paths });
        self.show_toast(&format!("{} {dev_name}…", tr("Connecting to", "Bağlanılıyor:")));
    }

    fn show_toast(&self, msg: &str) {
        let toast = adw::Toast::new(msg);
        toast.set_timeout(3);
        self.toast_overlay.add_toast(toast);
    }

    fn handle_ui_event(self: &Rc<Self>, ev: UiEvent) {
        match ev {
            UiEvent::Ready => {}
            UiEvent::Error(err) => {
                self.show_toast(&err);
            }
            UiEvent::VisibilityChanged(vis) => {
                self.sync_vis_buttons(&vis);
                self.update_visibility_indicators(&vis);
                self.tray_handle.update(move |t| {
                    t.visibility = vis;
                });
            }
            UiEvent::BleNearbyAlert => {
                if self.config.borrow().visibility == 1 {
                    self.show_toast(tr("A nearby device wants to share", "Yakında paylaşım yapmak isteyen bir cihaz var"));
                }
            }
            UiEvent::EndpointUpdated(ep) => {
                self.handle_endpoint_update(ep);
            }
            UiEvent::ChannelUpdate { id, msg } => {
                self.handle_channel_update(id, msg);
            }
        }
    }

    fn handle_endpoint_update(self: &Rc<Self>, ep: EndpointInfo) {
        let removed = ep.present == Some(false)
            || (ep.name.is_none() && ep.ip.is_none() && ep.ble_addr.is_none());
        {
            let mut map = self.endpoints.borrow_mut();
            if removed {
                map.remove(&ep.id);
            } else {
                map.insert(ep.id.clone(), ep);
            }
        }
        self.rebuild_grid();
    }

    fn find_transfer_for_peer(&self, key: &str, peer_name: &str) -> Option<TransferRecord> {
        let map = self.transfers.borrow();
        if let Some(rec) = map.get(key) {
            if !rec.tile_dismissed {
                return Some(rec.clone());
            }
        }
        // Most recent active or non-dismissed transfer matching peer_name
        let order = self.transfer_order.borrow();
        for tid in order.iter().rev() {
            if let Some(rec) = map.get(tid) {
                if rec.peer_name == peer_name && !rec.tile_dismissed {
                    return Some(rec.clone());
                }
            }
        }
        None
    }

    fn rebuild_grid(self: &Rc<Self>) {
        while let Some(child) = self.flow_box.first_child() {
            self.flow_box.remove(&child);
        }
        self.tiles.borrow_mut().clear();

        let eps: Vec<EndpointInfo> = {
            let map = self.endpoints.borrow();
            let mut v: Vec<_> = map.values().cloned().collect();
            v.sort_by(|a, b| a.name.cmp(&b.name));
            v
        };

        // Also include any active/recent transfer peers not currently in discovered endpoints
        let extra_peers: Vec<TransferRecord> = {
            let order = self.transfer_order.borrow();
            let tmap = self.transfers.borrow();
            let mut seen_names: Vec<String> = eps
                .iter()
                .filter_map(|e| e.name.clone())
                .collect();
            let mut extras = Vec::new();
            for tid in order.iter().rev() {
                if let Some(rec) = tmap.get(tid) {
                    if rec.kind == TransferKind::Outbound
                        && !rec.tile_dismissed
                        && !eps.iter().any(|e| e.id == rec.id)
                        && !seen_names.contains(&rec.peer_name)
                    {
                        seen_names.push(rec.peer_name.clone());
                        extras.push(rec.clone());
                    }
                }
            }
            extras
        };

        let total_devices = eps.len() + extra_peers.len();
        let is_empty = total_devices == 0;
        self.device_count_pill.set_text(&total_devices.to_string());
        self.device_count_pill.set_visible(!is_empty);
        self.empty_box.set_visible(is_empty);
        self.flow_box.set_visible(!is_empty);
        if is_empty {
            return;
        }

        for ep in eps {
            let name = ep
                .name
                .clone()
                .unwrap_or_else(|| tr("Unknown Device", "Bilinmeyen Cihaz").to_string());
            let default_sub = if ep.ip.is_some() {
                "Wi-Fi LAN"
            } else {
                "Wi-Fi Direct"
            };
            let icon_name = match ep.rtype {
                Some(DeviceType::Phone) => "phone-symbolic",
                Some(DeviceType::Tablet) => "tablet-symbolic",
                Some(DeviceType::Laptop) => "computer-symbolic",
                _ => "phone-symbolic",
            };
            let tr = self.find_transfer_for_peer(&ep.id, &name);
            let tile = self.create_tile(
                ep.id.clone(),
                name,
                default_sub.to_string(),
                icon_name,
                Some(ep),
                tr,
            );
            self.flow_box.insert(&tile, -1);
        }

        for rec in extra_peers {
            let tile = self.create_tile(
                rec.id.clone(),
                rec.peer_name.clone(),
                String::new(),
                "phone-symbolic",
                None,
                Some(rec),
            );
            self.flow_box.insert(&tile, -1);
        }
    }

    fn create_tile(
        self: &Rc<Self>,
        key: String,
        peer_name: String,
        default_sub: String,
        badge_icon: &str,
        endpoint: Option<EndpointInfo>,
        transfer: Option<TransferRecord>,
    ) -> gtk::Button {
        let btn = gtk::Button::new();
        btn.add_css_class("device-tile");

        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 6);
        vbox.set_halign(gtk::Align::Center);

        let overlay = gtk::Overlay::new();
        overlay.set_size_request(76, 76);
        overlay.set_halign(gtk::Align::Center);

        // 64x64 circular gradient avatar
        let avatar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        avatar.set_size_request(64, 64);
        avatar.set_halign(gtk::Align::Center);
        avatar.set_valign(gtk::Align::Center);
        avatar.add_css_class("avatar-circle");
        avatar.add_css_class(&avatar_color_class(&peer_name));

        let initial_char = peer_name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string());
        let initial_lbl = gtk::Label::new(Some(&initial_char));
        initial_lbl.add_css_class("avatar-initial");
        initial_lbl.set_vexpand(true);
        initial_lbl.set_valign(gtk::Align::Center);
        initial_lbl.set_halign(gtk::Align::Center);
        avatar.append(&initial_lbl);
        overlay.set_child(Some(&avatar));

        // 76x76 Cairo progress ring overlay
        let progress_frac = Rc::new(Cell::new(0.0f64));
        let is_active = Rc::new(Cell::new(false));
        let is_pulsing = Rc::new(Cell::new(false));
        let is_done = Rc::new(Cell::new(false));

        let drawing = gtk::DrawingArea::new();
        drawing.set_content_width(76);
        drawing.set_content_height(76);
        {
            let pf = progress_frac.clone();
            let act = is_active.clone();
            let pul = is_pulsing.clone();
            let don = is_done.clone();
            let phase = self.pulse_phase.clone();
            drawing.set_draw_func(move |_, cr, w, h| {
                let cx = w as f64 / 2.0;
                let cy = h as f64 / 2.0;
                let radius = (w.min(h) as f64 / 2.0) - 2.5;
                cr.set_line_width(3.5);
                cr.set_line_cap(cairo::LineCap::Round);

                if pul.get() {
                    cr.set_source_rgba(0.23, 0.51, 0.96, 0.16);
                    cr.arc(cx, cy, radius, 0.0, TAU);
                    let _ = cr.stroke();

                    let start = phase.get() - FRAC_PI_2;
                    let sweep = 1.15 + 0.65 * (phase.get() * 0.5).sin().abs();
                    cr.set_source_rgba(0.23, 0.51, 0.96, 0.95);
                    cr.arc(cx, cy, radius, start, start + sweep);
                    let _ = cr.stroke();
                } else if act.get() {
                    cr.set_source_rgba(0.23, 0.51, 0.96, 0.18);
                    cr.arc(cx, cy, radius, 0.0, TAU);
                    let _ = cr.stroke();

                    let frac = pf.get().clamp(0.02, 1.0);
                    cr.set_source_rgba(0.23, 0.51, 0.96, 0.95);
                    cr.arc(cx, cy, radius, -FRAC_PI_2, -FRAC_PI_2 + TAU * frac);
                    let _ = cr.stroke();
                } else if don.get() {
                    cr.set_source_rgba(0.16, 0.78, 0.49, 0.96);
                    cr.arc(cx, cy, radius, 0.0, TAU);
                    let _ = cr.stroke();

                    cr.set_source_rgba(0.14, 0.74, 0.46, 0.94);
                    cr.arc(cx, cy, 32.0, 0.0, TAU);
                    let _ = cr.fill();

                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.98);
                    cr.set_line_width(4.0);
                    cr.set_line_join(cairo::LineJoin::Round);
                    cr.move_to(cx - 11.0, cy + 1.0);
                    cr.line_to(cx - 3.0, cy + 9.0);
                    cr.line_to(cx + 12.0, cy - 8.5);
                    let _ = cr.stroke();
                }
            });
        }
        overlay.add_overlay(&drawing);

        // Bottom-right device type badge
        let badge = gtk::Box::new(gtk::Orientation::Vertical, 0);
        badge.add_css_class("device-badge");
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::End);
        let badge_img = gtk::Image::from_icon_name(badge_icon);
        badge_img.set_pixel_size(13);
        badge.append(&badge_img);
        overlay.add_overlay(&badge);

        vbox.append(&overlay);

        let name_lbl = gtk::Label::new(Some(&peer_name));
        name_lbl.add_css_class("device-name");
        name_lbl.set_max_width_chars(14);
        name_lbl.set_lines(2);
        name_lbl.set_wrap(true);
        name_lbl.set_justify(gtk::Justification::Center);
        name_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        vbox.append(&name_lbl);

        let status_lbl = gtk::Label::new(Some(&default_sub));
        status_lbl.add_css_class("device-status");
        status_lbl.set_max_width_chars(16);
        status_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        vbox.append(&status_lbl);

        btn.set_child(Some(&vbox));

        let tile_ui = DeviceTileUi {
            key: key.clone(),
            peer_name: peer_name.clone(),
            default_sub,
            drawing: drawing.clone(),
            status_label: status_lbl,
            progress_frac,
            is_active,
            is_pulsing,
            is_done,
        };
        if let Some(ref tr) = transfer {
            apply_transfer_to_tile(&tile_ui, tr);
        }
        self.tiles.borrow_mut().insert(key.clone(), tile_ui);

        // Click behavior
        {
            let st = self.clone();
            let k = key;
            let pname = peer_name;
            btn.connect_clicked(move |_| {
                if let Some(tr) = st.find_transfer_for_peer(&k, &pname) {
                    if is_transfer_active(&tr.state) {
                        st.show_history_dialog();
                        return;
                    }
                    if matches!(tr.state, TransferState::Finished)
                        && st.queued_files.borrow().is_empty()
                    {
                        if let Some((is_url, val)) = tr.text_or_url {
                            if is_url {
                                gtk::UriLauncher::new(&val).launch(
                                    Some(&st.window),
                                    gio::Cancellable::NONE,
                                    |_| {},
                                );
                            } else {
                                st.window.clipboard().set_text(&val);
                                st.show_toast(crate::i18n::tr("Text copied to clipboard", "Metin panoya kopyalandı"));
                            }
                            return;
                        } else if matches!(tr.kind, TransferKind::Inbound) {
                            let folder = tr
                                .destination
                                .unwrap_or_else(|| st.config.borrow().download_dir.clone());
                            let file = gio::File::for_path(&folder);
                            gtk::FileLauncher::new(Some(&file)).launch(
                                Some(&st.window),
                                gio::Cancellable::NONE,
                                |_| {},
                            );
                            return;
                        }
                    }
                }
                if let Some(ref ep) = endpoint {
                    st.send_queued_to(ep.clone());
                }
            });
        }

        btn
    }

    fn handle_channel_update(self: &Rc<Self>, id: String, msg: MessageClient) {
        let Some(state) = msg.state else {
            return;
        };
        let meta = msg.metadata;

        if matches!(state, TransferState::WaitingForUserConsent)
            && matches!(msg.kind, TransferKind::Inbound)
        {
            if !self.recv_tab_btn.is_active() {
                self.recv_tab_btn.set_active(true);
            }
            self.show_consent_dialog(&id, meta.as_ref());
        }

        if !matches!(state, TransferState::WaitingForUserConsent) {
            let dlg = self.active_consent_dialogs.borrow_mut().remove(&id);
            if let Some(dlg) = dlg {
                dlg.force_close();
            }
        }

        if matches!(
            state,
            TransferState::Initial
                | TransferState::ReceivedConnectionRequest
                | TransferState::SentUkeyServerInit
                | TransferState::SentUkeyClientInit
                | TransferState::SentUkeyClientFinish
                | TransferState::SentPairedKeyEncryption
                | TransferState::ReceivedUkeyClientFinish
                | TransferState::SentConnectionResponse
                | TransferState::SentPairedKeyResult
                | TransferState::SentIntroduction
                | TransferState::ReceivedPairedKeyResult
        ) && matches!(msg.kind, TransferKind::Inbound)
        {
            return;
        }

        let peer_name = meta
            .as_ref()
            .and_then(|m| m.source.as_ref())
            .map(|s| s.name.clone())
            .unwrap_or_else(|| tr("Device", "Cihaz").to_string());

        let item_label = meta
            .as_ref()
            .and_then(|m| match &m.payload {
                Some(TransferPayload::Files(files)) if files.len() == 1 => {
                    std::path::Path::new(&files[0])
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                }
                Some(TransferPayload::Files(files)) if !files.is_empty() => {
                    Some(format!("{} {}", files.len(), tr("files", "dosya")))
                }
                Some(TransferPayload::Text(_)) => Some(tr("Text", "Metin").to_string()),
                Some(TransferPayload::Url(u)) => Some(u.clone()),
                _ => m.payload_preview.clone(),
            })
            .unwrap_or_else(|| tr("File transfer", "Dosya aktarımı").to_string());

        let (ack, total) = meta
            .as_ref()
            .map(|m| (m.ack_bytes, m.total_bytes))
            .unwrap_or((0, 0));

        let is_new;
        let mut schedule_reset_at: Option<Instant> = None;
        let updated_rec = {
            let mut map = self.transfers.borrow_mut();
            is_new = !map.contains_key(&id);
            let now = Instant::now();
            let rec = map.entry(id.clone()).or_insert_with(|| TransferRecord {
                id: id.clone(),
                kind: msg.kind.clone(),
                peer_name: peer_name.clone(),
                item_label: item_label.clone(),
                state: state.clone(),
                ack_bytes: ack,
                total_bytes: total,
                started_at: now,
                data_started_at: (ack > 0).then_some(now),
                last_tick: now,
                last_bytes: 0,
                speed_bps: 0.0,
                destination: None,
                saved_paths: Vec::new(),
                text_or_url: None,
                finished_at: None,
                tile_dismissed: false,
            });

            rec.state = state.clone();
            rec.ack_bytes = ack;
            if is_transfer_active(&state) {
                rec.finished_at = None;
                rec.tile_dismissed = false;
            } else if rec.finished_at.is_none() {
                rec.finished_at = Some(now);
                rec.tile_dismissed = false;
                schedule_reset_at = Some(now);
            }
            if ack > 0 && rec.data_started_at.is_none() {
                rec.data_started_at = Some(now);
            }
            if total > 0 {
                rec.total_bytes = total;
            }
            if !peer_name.is_empty() && peer_name != tr("Device", "Cihaz") {
                rec.peer_name = peer_name;
            }
            if item_label != tr("File transfer", "Dosya aktarımı") {
                rec.item_label = item_label;
            }
            if let Some(dest) = meta.as_ref().and_then(|m| m.destination.as_ref()) {
                rec.destination = Some(PathBuf::from(dest));
            }
            if let Some(saved) = meta.as_ref().and_then(|m| m.saved_paths.as_ref()) {
                rec.saved_paths = saved.iter().map(PathBuf::from).collect();
            }
            if let Some(payload) = meta.as_ref().and_then(|m| m.payload.as_ref()) {
                match payload {
                    TransferPayload::Text(t) => rec.text_or_url = Some((false, t.clone())),
                    TransferPayload::Url(u) => rec.text_or_url = Some((true, u.clone())),
                    _ => {}
                }
            }

            let dt = now.duration_since(rec.last_tick).as_secs_f64();
            if dt >= 0.25 && ack > rec.last_bytes {
                let inst_bps = (ack - rec.last_bytes) as f64 / dt;
                rec.speed_bps = if rec.speed_bps <= 0.0 {
                    inst_bps
                } else {
                    0.7 * rec.speed_bps + 0.3 * inst_bps
                };
                rec.last_tick = now;
                rec.last_bytes = ack;
            }
            rec.clone()
        };

        if let Some(done_at) = schedule_reset_at {
            let st = self.clone();
            let tid = id.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(3200), move || {
                let target_peer = {
                    let mut map = st.transfers.borrow_mut();
                    let Some(rec) = map.get_mut(&tid) else {
                        return;
                    };
                    if rec.finished_at != Some(done_at) {
                        return;
                    }
                    rec.tile_dismissed = true;
                    (rec.id.clone(), rec.peer_name.clone())
                };
                let still_discovered = {
                    let eps = st.endpoints.borrow();
                    eps.contains_key(&target_peer.0)
                        || eps
                            .values()
                            .any(|e| e.name.as_deref() == Some(target_peer.1.as_str()))
                };
                if still_discovered {
                    for tile in st.tiles.borrow().values() {
                        if tile.key == target_peer.0 || tile.peer_name == target_peer.1 {
                            reset_tile_to_idle(tile);
                        }
                    }
                } else {
                    st.rebuild_grid();
                }
            });
        }

        if updated_rec.kind == TransferKind::Inbound {
            *self.active_inbound_id.borrow_mut() = Some(updated_rec.id.clone());
            self.recv_idle_box.set_visible(false);
            self.recv_active_box.set_visible(true);
            self.recv_peer_lbl.set_text(&updated_rec.peer_name);
            self.recv_file_lbl.set_text(&updated_rec.item_label);
            let frac = if updated_rec.total_bytes > 0 {
                (updated_rec.ack_bytes as f64 / updated_rec.total_bytes as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.recv_progress_frac.set(frac);
            self.recv_progress_bar.set_fraction(frac);
            match updated_rec.state {
                TransferState::ReceivingFiles => {
                    if !self.recv_tab_btn.is_active() {
                        self.recv_tab_btn.set_active(true);
                    }
                    self.recv_is_finished.set(false);
                    self.recv_cancel_btn.set_visible(true);
                    self.recv_active_box.remove_css_class("recv-fly-to-history");
                    let pct = (frac * 100.0).round() as u32;
                    self.recv_progress_bar.set_text(Some(&format!("{pct}%")));
                    let speed = if updated_rec.speed_bps > 0.0 {
                        format!("{}/s", format_bytes(updated_rec.speed_bps as u64))
                    } else {
                        tr("Receiving", "Alınıyor").to_string()
                    };
                    self.recv_speed_lbl.set_text(&format!(
                        "{} / {} · {}",
                        format_bytes(updated_rec.ack_bytes),
                        format_bytes(updated_rec.total_bytes),
                        speed
                    ));
                }
                TransferState::Finished => {
                    self.recv_is_finished.set(true);
                    self.recv_progress_frac.set(1.0);
                    self.recv_cancel_btn.set_visible(false);
                    self.recv_progress_bar.set_fraction(1.0);
                    self.recv_progress_bar.set_text(Some("100%"));
                    self.recv_speed_lbl.set_text(tr("Completed", "Tamamlandı"));
                    self.send_completed_notification(&updated_rec);
                    let st = self.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
                        st.recv_active_box.add_css_class("recv-fly-to-history");
                        let st2 = st.clone();
                        glib::timeout_add_local_once(std::time::Duration::from_millis(420), move || {
                            st2.recv_active_box.set_visible(false);
                            st2.recv_active_box.remove_css_class("recv-fly-to-history");
                            st2.recv_idle_box.set_visible(true);
                        });
                    });
                }
                TransferState::Cancelled => {
                    self.recv_is_finished.set(false);
                    self.recv_cancel_btn.set_visible(false);
                    self.recv_speed_lbl.set_text(tr("Cancelled", "İptal edildi"));
                    let st = self.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
                        st.recv_active_box.set_visible(false);
                        st.recv_idle_box.set_visible(true);
                    });
                }
                TransferState::Disconnected => {
                    self.recv_is_finished.set(false);
                    self.recv_cancel_btn.set_visible(false);
                    self.recv_speed_lbl.set_text(tr("Disconnected", "Bağlantı kesildi"));
                    self.show_toast(tr("Transfer failed — disconnected", "Aktarım başarısız — bağlantı kesildi"));
                    let st = self.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(2400), move || {
                        st.recv_active_box.set_visible(false);
                        st.recv_idle_box.set_visible(true);
                    });
                }
                _ => {
                    self.recv_is_finished.set(false);
                    self.recv_cancel_btn.set_visible(true);
                    self.recv_progress_bar.set_text(Some(tr("Preparing Wi-Fi…", "Wi-Fi hazırlanıyor…")));
                    self.recv_progress_bar.pulse();
                    self.recv_speed_lbl.set_text(tr(
                        "Connected · Preparing Wi-Fi Direct…",
                        "Cihazla bağlantı kuruldu · Wi-Fi Direct hazırlanıyor…",
                    ));
                }
            }
            self.recv_active_icon.queue_draw();
        }

        if updated_rec.kind == TransferKind::Outbound {
            match updated_rec.state {
                TransferState::Disconnected => {
                    self.show_toast(&format!(
                        "{}: {}",
                        updated_rec.peer_name,
                        tr("Transfer failed — disconnected", "Aktarım başarısız — bağlantı kesildi")
                    ));
                }
                TransferState::Rejected => {
                    self.show_toast(&format!(
                        "{}: {}",
                        updated_rec.peer_name,
                        tr("Rejected", "Reddedildi")
                    ));
                }
                _ => {}
            }
        }

        if is_new {
            self.transfer_order.borrow_mut().push(id.clone());
            self.rebuild_grid();
            return;
        }

        // Fast-path: update matching tile in place without rebuilding FlowBox!
        let mut matched = false;
        for tile in self.tiles.borrow().values() {
            if tile.key == updated_rec.id || tile.peer_name == updated_rec.peer_name {
                apply_transfer_to_tile(tile, &updated_rec);
                matched = true;
            }
        }
        if !matched {
            self.rebuild_grid();
        }
    }

    fn show_history_dialog(self: &Rc<Self>) {
        let dialog = adw::Dialog::builder()
            .title(tr("Transfer History", "Dosya Geçmişi"))
            .content_width(440)
            .content_height(460)
            .build();

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let list = gtk::ListBox::new();
        list.add_css_class("boxed-list");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_margin_top(14);
        list.set_margin_bottom(14);
        list.set_margin_start(14);
        list.set_margin_end(14);

        let order = self.transfer_order.borrow();
        let map = self.transfers.borrow();

        if order.is_empty() {
            let empty = adw::StatusPage::builder()
                .icon_name("document-open-recent-symbolic")
                .title(tr("No Transfers Yet", "Henüz Aktarım Yok"))
                .description(tr("Files you send or receive will appear here", "Gönderdiğiniz veya aldığınız dosyalar burada görünecek"))
                .build();
            toolbar.set_content(Some(&empty));
        } else {
            for tid in order.iter().rev() {
                let Some(rec) = map.get(tid) else {
                    continue;
                };
                let row = gtk::ListBoxRow::new();
                row.set_activatable(false);

                let vbox = gtk::Box::new(gtk::Orientation::Vertical, 6);
                vbox.set_margin_top(12);
                vbox.set_margin_bottom(12);
                vbox.set_margin_start(14);
                vbox.set_margin_end(14);

                let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let title = gtk::Label::new(Some(&format!("{} · {}", rec.peer_name, rec.item_label)));
                title.set_halign(gtk::Align::Start);
                title.set_hexpand(true);
                title.set_ellipsize(gtk::pango::EllipsizeMode::End);
                title.add_css_class("heading");
                top.append(&title);

                if is_transfer_active(&rec.state) {
                    let cancel_btn = gtk::Button::from_icon_name("process-stop-symbolic");
                    cancel_btn.add_css_class("flat");
                    cancel_btn.set_tooltip_text(Some(tr("Cancel", "İptal Et")));
                    let st_c = self.clone();
                    let id_c = rec.id.clone();
                    let dlg_c = dialog.clone();
                    cancel_btn.connect_clicked(move |_| {
                        let _ = st_c.cmd_tx.send(BackendCmd::CancelTransfer(id_c.clone()));
                        let updated = {
                            let mut map = st_c.transfers.borrow_mut();
                            if let Some(r) = map.get_mut(&id_c) {
                                r.state = TransferState::Cancelled;
                                r.finished_at = Some(Instant::now());
                                r.tile_dismissed = true;
                                Some(r.clone())
                            } else {
                                None
                            }
                        };
                        if let Some(rec_u) = updated {
                            for tile in st_c.tiles.borrow().values() {
                                if tile.key == rec_u.id || tile.peer_name == rec_u.peer_name {
                                    reset_tile_to_idle(tile);
                                }
                            }
                        }
                        dlg_c.close();
                    });
                    top.append(&cancel_btn);
                } else if matches!(rec.state, TransferState::Finished) {
                    if let Some((is_url, val)) = rec.text_or_url.clone() {
                        let btn = gtk::Button::with_label(if is_url {
                            tr("Open Link", "Bağlantıyı Aç")
                        } else {
                            tr("Copy", "Kopyala")
                        });
                        btn.add_css_class("flat");
                        let win = self.window.clone();
                        btn.connect_clicked(move |_| {
                            if is_url {
                                gtk::UriLauncher::new(&val).launch(
                                    Some(&win),
                                    gio::Cancellable::NONE,
                                    |_| {},
                                );
                            } else {
                                win.clipboard().set_text(&val);
                            }
                        });
                        top.append(&btn);
                    } else if matches!(rec.kind, TransferKind::Inbound) {
                        if rec.saved_paths.len() == 1 {
                            let open_file_btn =
                                gtk::Button::with_label(tr("Open File", "Dosyayı Aç"));
                            open_file_btn.add_css_class("flat");
                            let path = rec.saved_paths[0].clone();
                            let win = self.window.clone();
                            open_file_btn.connect_clicked(move |_| {
                                let file = gio::File::for_path(&path);
                                gtk::FileLauncher::new(Some(&file)).launch(
                                    Some(&win),
                                    gio::Cancellable::NONE,
                                    |_| {},
                                );
                            });
                            top.append(&open_file_btn);
                        }
                        let btn = gtk::Button::with_label(tr("Open Folder", "Klasörü Aç"));
                        btn.add_css_class("flat");
                        let folder = rec
                            .destination
                            .clone()
                            .unwrap_or_else(|| self.config.borrow().download_dir.clone());
                        let win = self.window.clone();
                        btn.connect_clicked(move |_| {
                            let file = gio::File::for_path(&folder);
                            gtk::FileLauncher::new(Some(&file)).launch(
                                Some(&win),
                                gio::Cancellable::NONE,
                                |_| {},
                            );
                        });
                        top.append(&btn);
                    }
                }

                vbox.append(&top);

                if is_transfer_active(&rec.state) || matches!(rec.state, TransferState::Finished) {
                    let pb = gtk::ProgressBar::new();
                    let frac = if matches!(rec.state, TransferState::Finished) {
                        1.0
                    } else if rec.total_bytes > 0 {
                        (rec.ack_bytes as f64 / rec.total_bytes as f64).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    pb.set_fraction(frac);
                    vbox.append(&pb);
                }

                let sub = gtk::Label::new(Some(&format_transfer_detail(rec)));
                sub.set_halign(gtk::Align::Start);
                sub.add_css_class("caption");
                sub.add_css_class("dim-label");
                sub.add_css_class("speed-caption");
                vbox.append(&sub);

                row.set_child(Some(&vbox));
                list.append(&row);
            }
            scrolled.set_child(Some(&list));
            toolbar.set_content(Some(&scrolled));
        }

        dialog.set_child(Some(&toolbar));
        dialog.present(Some(&self.window));
    }

    fn show_consent_dialog(
        self: &Rc<Self>,
        id: &str,
        meta: Option<&rqs_lib::hdl::info::TransferMetadata>,
    ) {
        if self.active_consent_dialogs.borrow().contains_key(id) {
            return;
        }
        let sender_name = meta
            .and_then(|m| m.source.as_ref())
            .map(|s| s.name.clone())
            .unwrap_or_else(|| tr("Unknown Device", "Bilinmeyen Cihaz").to_string());
        let size_str = meta
            .map(|m| format_bytes(m.total_bytes))
            .unwrap_or_default();
        let kind_desc = match meta.map(|m| &m.payload_kind) {
            Some(TransferPayloadKind::Text) => tr("wants to send text", "metin göndermek istiyor"),
            Some(TransferPayloadKind::Url) => tr("wants to send a link", "bağlantı göndermek istiyor"),
            Some(TransferPayloadKind::WiFi) => tr("wants to send Wi-Fi credentials", "Wi-Fi bilgisi göndermek istiyor"),
            _ => tr("wants to send files", "dosya göndermek istiyor"),
        };
        let pin = meta.and_then(|m| m.pin_code.as_deref()).unwrap_or("----");

        let body = if let Some(preview) = meta.and_then(|m| m.payload_preview.as_deref()) {
            format!("{sender_name} {kind_desc} ({size_str})\n\n\"{preview}\"")
        } else {
            format!("{sender_name} {kind_desc} ({size_str})")
        };

        let dialog = adw::AlertDialog::builder()
            .heading(tr("Incoming Share", "Gelen Paylaşım"))
            .body(&body)
            .build();

        let pin_label = gtk::Label::new(Some(&format!("PIN: {pin}")));
        pin_label.add_css_class("pin-badge");
        pin_label.set_halign(gtk::Align::Center);
        dialog.set_extra_child(Some(&pin_label));

        dialog.add_response("decline", tr("Decline", "Reddet"));
        dialog.add_response("accept", tr("Accept", "Kabul Et"));
        dialog.set_response_appearance("decline", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("accept"));
        dialog.set_close_response("decline");

        let cmd_tx = self.cmd_tx.clone();
        let tid = id.to_string();
        let dialogs_ref = self.active_consent_dialogs.clone();
        let app_for_withdraw = self.window.application();
        let notif_id = format!("relay-consent-{id}");
        if let Some(ref app) = app_for_withdraw {
            let notif = gio::Notification::new(tr("Relay — Incoming Share", "Relay — Gelen Paylaşım"));
            notif.set_body(Some(&format!("{sender_name} {kind_desc} ({size_str}) · PIN: {pin}")));
            notif.set_priority(gio::NotificationPriority::Urgent);
            notif.set_default_action("app.present-window");
            notif.add_button_with_target_value(
                tr("Accept", "Kabul Et"),
                "app.accept-transfer",
                Some(&id.to_variant()),
            );
            notif.add_button_with_target_value(
                tr("Decline", "Reddet"),
                "app.decline-transfer",
                Some(&id.to_variant()),
            );
            app.send_notification(Some(&notif_id), &notif);
        }
        dialog.connect_response(None, move |_, resp| {
            if dialogs_ref.borrow_mut().remove(&tid).is_none() {
                return;
            }
            if let Some(ref app) = app_for_withdraw {
                app.withdraw_notification(&notif_id);
            }
            if resp == "accept" {
                let _ = cmd_tx.send(BackendCmd::AcceptTransfer(tid.clone()));
            } else {
                let _ = cmd_tx.send(BackendCmd::DeclineTransfer(tid.clone()));
            }
        });

        self.active_consent_dialogs
            .borrow_mut()
            .insert(id.to_string(), dialog.clone());

        dialog.present(Some(&self.window));
    }

    fn send_completed_notification(&self, rec: &TransferRecord) {
        let Some(app) = self.window.application() else {
            return;
        };
        let notif = gio::Notification::new(tr("Transfer Completed", "Aktarım Tamamlandı"));
        notif.set_body(Some(&format!("{} · {}", rec.peer_name, rec.item_label)));
        if let Some((true, ref url)) = rec.text_or_url {
            notif.set_default_action_and_target_value("app.open-uri", Some(&url.to_variant()));
            notif.add_button_with_target_value(
                tr("Open Link", "Bağlantıyı Aç"),
                "app.open-uri",
                Some(&url.to_variant()),
            );
        } else {
            let folder = rec
                .destination
                .clone()
                .unwrap_or_else(|| self.config.borrow().download_dir.clone());
            let folder_str = folder.to_string_lossy().into_owned();
            if rec.saved_paths.len() == 1 {
                let file_str = rec.saved_paths[0].to_string_lossy().into_owned();
                notif.set_default_action_and_target_value(
                    "app.open-path",
                    Some(&file_str.to_variant()),
                );
                notif.add_button_with_target_value(
                    tr("Open File", "Dosyayı Aç"),
                    "app.open-path",
                    Some(&file_str.to_variant()),
                );
                notif.add_button_with_target_value(
                    tr("Open Folder", "Klasörü Aç"),
                    "app.open-path",
                    Some(&folder_str.to_variant()),
                );
            } else {
                notif.set_default_action_and_target_value(
                    "app.open-path",
                    Some(&folder_str.to_variant()),
                );
                notif.add_button_with_target_value(
                    tr("Open Folder", "Klasörü Aç"),
                    "app.open-path",
                    Some(&folder_str.to_variant()),
                );
            }
        }
        app.send_notification(Some(&format!("relay-done-{}", rec.id)), &notif);
    }
}

fn reset_tile_to_idle(tile: &DeviceTileUi) {
    tile.progress_frac.set(0.0);
    tile.is_active.set(false);
    tile.is_pulsing.set(false);
    tile.is_done.set(false);
    tile.status_label.remove_css_class("active");
    tile.status_label.remove_css_class("done");
    tile.status_label.set_text(&tile.default_sub);
    tile.drawing.queue_draw();
}

fn apply_transfer_to_tile(tile: &DeviceTileUi, rec: &TransferRecord) {
    tile.status_label.remove_css_class("active");
    tile.status_label.remove_css_class("done");

    match rec.state {
        TransferState::SendingFiles | TransferState::ReceivingFiles => {
            if rec.ack_bytes == 0 {
                tile.progress_frac.set(0.0);
                tile.is_active.set(false);
                tile.is_pulsing.set(true);
                tile.is_done.set(false);
                let secs = rec.started_at.elapsed().as_secs();
                let stage = match rec.kind {
                    TransferKind::Outbound => {
                        if secs >= 6 {
                            tr("Starting transfer shortly…", "Aktarım başlamak üzere…")
                        } else if secs >= 2 {
                            tr("Joining Wi-Fi Direct…", "Wi-Fi Direct bağlanıyor…")
                        } else {
                            tr("Preparing Wi-Fi…", "Wi-Fi Direct hazırlanıyor…")
                        }
                    }
                    TransferKind::Inbound => {
                        tr("Joining Wi-Fi Direct…", "Wi-Fi Direct bağlanıyor…")
                    }
                };
                if secs > 0 {
                    tile.status_label.set_text(&format!("{stage} ({secs}s)"));
                } else {
                    tile.status_label.set_text(stage);
                }
                tile.status_label.add_css_class("active");
            } else {
                let frac = if rec.total_bytes > 0 {
                    (rec.ack_bytes as f64 / rec.total_bytes as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                tile.progress_frac.set(frac);
                tile.is_active.set(true);
                tile.is_pulsing.set(false);
                tile.is_done.set(false);

                let pct = (frac * 100.0).round() as u32;
                let verb = match rec.kind {
                    TransferKind::Inbound => tr("Receiving", "Alınıyor"),
                    TransferKind::Outbound => tr("Sending", "Gönderiliyor"),
                };
                let txt = if rec.speed_bps > 1.0 {
                    format!("{verb} · {}/s", format_bytes(rec.speed_bps as u64))
                } else {
                    format!("{verb} · {pct}%")
                };
                tile.status_label.set_text(&txt);
                tile.status_label.add_css_class("active");
            }
        }
        TransferState::SentUkeyClientInit
        | TransferState::SentUkeyServerInit
        | TransferState::SentUkeyClientFinish
        | TransferState::SentPairedKeyEncryption
        | TransferState::SentPairedKeyResult
        | TransferState::ReceivedPairedKeyResult
        | TransferState::SentConnectionResponse => {
            tile.is_active.set(false);
            tile.is_pulsing.set(true);
            tile.is_done.set(false);
            tile.status_label
                .set_text(tr("Securing connection…", "Güvenli bağlantı kuruluyor…"));
            tile.status_label.add_css_class("active");
        }
        TransferState::SentIntroduction | TransferState::WaitingForUserConsent => {
            tile.is_active.set(false);
            tile.is_pulsing.set(true);
            tile.is_done.set(false);
            tile.status_label
                .set_text(tr("Waiting for approval…", "Onay bekleniyor…"));
            tile.status_label.add_css_class("active");
        }
        TransferState::Finished => {
            tile.progress_frac.set(1.0);
            tile.is_active.set(false);
            tile.is_pulsing.set(false);
            tile.is_done.set(true);
            let origin = rec.data_started_at.unwrap_or(rec.started_at);
            let elapsed = origin.elapsed().as_secs_f64().max(0.05);
            let avg = (rec.total_bytes as f64 / elapsed) as u64;
            if avg > 0 {
                tile.status_label.set_text(&format!(
                    "{} · {}/s",
                    tr("Completed", "Tamamlandı"),
                    format_bytes(avg)
                ));
            } else {
                tile.status_label.set_text(tr("Completed", "Tamamlandı"));
            }
            tile.status_label.add_css_class("done");
        }
        TransferState::Rejected => {
            tile.is_active.set(false);
            tile.is_pulsing.set(false);
            tile.is_done.set(false);
            tile.status_label.set_text(tr("Rejected", "Reddedildi"));
        }
        TransferState::Cancelled => {
            tile.is_active.set(false);
            tile.is_pulsing.set(false);
            tile.is_done.set(false);
            tile.status_label.set_text(tr("Cancelled", "İptal edildi"));
        }
        TransferState::Disconnected => {
            tile.is_active.set(false);
            tile.is_pulsing.set(false);
            tile.is_done.set(false);
            tile.status_label.set_text(tr("Disconnected", "Bağlantı kesildi"));
        }
        _ => {
            tile.is_active.set(false);
            tile.is_pulsing.set(true);
            tile.is_done.set(false);
            tile.status_label.set_text(tr("Connecting…", "Bağlanıyor…"));
            tile.status_label.add_css_class("active");
        }
    }
    tile.drawing.queue_draw();
}

fn is_transfer_active(state: &TransferState) -> bool {
    !matches!(
        state,
        TransferState::Finished
            | TransferState::Rejected
            | TransferState::Cancelled
            | TransferState::Disconnected
    )
}

fn format_transfer_detail(rec: &TransferRecord) -> String {
    let dir = match rec.kind {
        TransferKind::Inbound => tr("Receiving", "Alınıyor"),
        TransferKind::Outbound => tr("Sending", "Gönderiliyor"),
    };
    match rec.state {
        TransferState::SendingFiles | TransferState::ReceivingFiles => {
            let speed = if rec.speed_bps > 1.0 {
                format!(" · {}/s", format_bytes(rec.speed_bps as u64))
            } else {
                String::new()
            };
            let eta = if rec.speed_bps > 1024.0 && rec.total_bytes > rec.ack_bytes {
                let s = ((rec.total_bytes - rec.ack_bytes) as f64 / rec.speed_bps).ceil() as u64;
                format!(" · ~{s}s")
            } else {
                String::new()
            };
            format!(
                "{dir} · {} / {}{}{}",
                format_bytes(rec.ack_bytes),
                format_bytes(rec.total_bytes),
                speed,
                eta
            )
        }
        TransferState::Finished => {
            let origin = rec.data_started_at.unwrap_or(rec.started_at);
            let elapsed = rec
                .last_tick
                .duration_since(origin)
                .as_secs_f64()
                .max(0.05);
            let avg = (rec.total_bytes as f64 / elapsed) as u64;
            format!(
                "{} · {} ({}/s)",
                tr("Completed", "Tamamlandı"),
                format_bytes(rec.total_bytes),
                format_bytes(avg)
            )
        }
        TransferState::Rejected => tr("Rejected", "Reddedildi").to_string(),
        TransferState::Cancelled => tr("Cancelled", "İptal edildi").to_string(),
        TransferState::Disconnected => tr("Disconnected", "Bağlantı kesildi").to_string(),
        _ => format!("{dir} · {}", tr("Connecting…", "Bağlanılıyor…")),
    }
}

fn avatar_color_class(name: &str) -> &'static str {
    let hash = name
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    match hash % 6 {
        0 => "avatar-c0",
        1 => "avatar-c1",
        2 => "avatar-c2",
        3 => "avatar-c3",
        4 => "avatar-c4",
        _ => "avatar-c5",
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
