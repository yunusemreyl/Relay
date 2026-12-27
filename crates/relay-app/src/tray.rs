use ksni::menu::{RadioGroup, RadioItem, StandardItem};
use ksni::{Handle, MenuItem, ToolTip, Tray, TrayService};
use rqs_lib::Visibility;

use crate::i18n::tr;

#[derive(Debug, Clone)]
pub enum TrayEvent {
    ToggleWindow,
    SetVisibility(Visibility),
    Quit,
}

pub struct RelayTray {
    pub visibility: Visibility,
    tx: async_channel::Sender<TrayEvent>,
}

impl RelayTray {
    fn selected_index(&self) -> usize {
        match self.visibility {
            Visibility::Visible => 0,
            Visibility::Temporarily => 1,
            Visibility::Invisible => 2,
        }
    }

    fn status_text(&self) -> &'static str {
        match self.visibility {
            Visibility::Visible => tr("Receiving: On (Everyone)", "Alıma Açık (Herkes)"),
            Visibility::Temporarily => tr("Receiving: 60 s", "Alıma Açık (60 sn)"),
            Visibility::Invisible => tr("Receiving: Off (Hidden)", "Alıma Kapalı (Gizli)"),
        }
    }
}

impl Tray for RelayTray {
    fn id(&self) -> String {
        "io.github.yunus.Relay".to_string()
    }

    fn icon_name(&self) -> String {
        "io.github.yunus.Relay-symbolic".to_string()
    }

    fn title(&self) -> String {
        "Relay".to_string()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            icon_name: "io.github.yunus.Relay-symbolic".to_string(),
            icon_pixmap: Vec::new(),
            title: "Relay".to_string(),
            description: self.status_text().to_string(),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send_blocking(TrayEvent::ToggleWindow);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: tr("Open Relay", "Relay'i Aç").to_string(),
                icon_name: "window-new-symbolic".to_string(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.tx.send_blocking(TrayEvent::ToggleWindow);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            RadioGroup {
                selected: self.selected_index(),
                select: Box::new(|tray: &mut Self, idx: usize| {
                    let vis = match idx {
                        0 => Visibility::Visible,
                        1 => Visibility::Temporarily,
                        _ => Visibility::Invisible,
                    };
                    tray.visibility = vis;
                    let _ = tray.tx.send_blocking(TrayEvent::SetVisibility(vis));
                }),
                options: vec![
                    RadioItem {
                        label: tr("Receiving: On (Everyone)", "Alıma Açık (Herkes)").to_string(),
                        ..Default::default()
                    },
                    RadioItem {
                        label: tr("Receiving: 60 s", "Alıma Açık (60 sn)").to_string(),
                        ..Default::default()
                    },
                    RadioItem {
                        label: tr("Receiving: Off (Hidden)", "Alıma Kapalı (Gizli)").to_string(),
                        ..Default::default()
                    },
                ],
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: tr("Quit Relay", "Çıkış").to_string(),
                icon_name: "application-exit-symbolic".to_string(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.tx.send_blocking(TrayEvent::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn spawn_tray(
    initial_visibility: Visibility,
    tx: async_channel::Sender<TrayEvent>,
) -> Handle<RelayTray> {
    let service = TrayService::new(RelayTray {
        visibility: initial_visibility,
        tx,
    });
    let handle = service.handle();
    service.spawn();
    handle
}
