use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rqs_lib::channel::{ChannelMessage, Message, MessageClient, TransferAction};
use rqs_lib::{EndpointInfo, OutboundPayload, RQS, SendInfo, Visibility};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use crate::config::RelayConfig;
use crate::i18n::tr;

#[derive(Debug, Clone)]
pub enum BackendCmd {
    StartDiscovery,
    StopDiscovery,
    SendFiles {
        endpoint: EndpointInfo,
        paths: Vec<String>,
    },
    AcceptTransfer(String),
    DeclineTransfer(String),
    CancelTransfer(String),
    SetVisibility(Visibility),
    UpdateConfig(RelayConfig),
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    Ready,
    Error(String),
    EndpointUpdated(EndpointInfo),
    ChannelUpdate { id: String, msg: MessageClient },
    VisibilityChanged(Visibility),
    BleNearbyAlert,
}

pub fn spawn_backend(
    initial_cfg: RelayConfig,
    ui_tx: async_channel::Sender<UiEvent>,
) -> mpsc::UnboundedSender<BackendCmd> {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<BackendCmd>();

    std::thread::Builder::new()
        .name("relay-core-rt".to_string())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = ui_tx.send_blocking(UiEvent::Error(format!(
                        "{}: {e}",
                        tr(
                            "Failed to start Tokio runtime",
                            "Tokio çalışma zamanı başlatılamadı"
                        )
                    )));
                    return;
                }
            };

            rt.block_on(async move {
                rqs_lib::set_prefer_lan_bwu(!initial_cfg.prefer_direct_wifi);

                let mut cfg = initial_cfg;
                let port = cfg.use_static_port.then_some(cfg.static_port);
                let mut rqs = RQS::new(
                    cfg.visibility_enum(),
                    port,
                    Some(cfg.download_dir.clone()),
                    Some(cfg.device_name.clone()),
                );

                info!(
                    "Relay core starting (device={:?}, port={:?})",
                    cfg.device_name, port
                );
                let (mut send_tx, mut ble_rx) = match rqs.run().await {
                    Ok(res) => res,
                    Err(e) if rqs.port_number.is_some() => {
                        warn!(
                            "Configured port {:?} failed ({e}); falling back to ephemeral port",
                            rqs.port_number
                        );
                        rqs.port_number = None;
                        match rqs.run().await {
                            Ok(res) => res,
                            Err(e2) => {
                                error!("Quick Share service failed to start: {e2}");
                                let _ = ui_tx.send_blocking(UiEvent::Error(format!(
                                    "{}: {e2}",
                                    tr(
                                        "Failed to start Quick Share service",
                                        "Quick Share servisi başlatılamadı"
                                    )
                                )));
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        error!("Quick Share service failed to start: {e}");
                        let _ = ui_tx.send_blocking(UiEvent::Error(format!(
                            "{}: {e}",
                            tr(
                                "Failed to start Quick Share service",
                                "Quick Share servisi başlatılamadı"
                            )
                        )));
                        return;
                    }
                };

                info!("Relay core ready (TCP + mDNS + BLE/L2CAP/GATT active)");
                let _ = ui_tx.send(UiEvent::Ready).await;

                let (ep_tx, _ep_rx) = tokio::sync::broadcast::channel::<EndpointInfo>(32);
                let discovering = Arc::new(AtomicBool::new(false));

                let mut msg_rx = rqs.message_sender.subscribe();
                let mut vis_rx = rqs.visibility_sender.lock().unwrap().subscribe();
                let mut ep_sub = ep_tx.subscribe();

                let ui_tx_msg = ui_tx.clone();
                tokio::spawn(async move {
                    loop {
                        match msg_rx.recv().await {
                            Ok(ChannelMessage { id, msg: Message::Client(mc) }) => {
                                let _ = ui_tx_msg.send(UiEvent::ChannelUpdate { id, msg: mc }).await;
                            }
                            Ok(_) => {}
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });

                let ui_tx_ep = ui_tx.clone();
                tokio::spawn(async move {
                    loop {
                        match ep_sub.recv().await {
                            Ok(ep) => {
                                let _ = ui_tx_ep.send(UiEvent::EndpointUpdated(ep)).await;
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });

                loop {
                    tokio::select! {
                        cmd = cmd_rx.recv() => {
                            let Some(cmd) = cmd else {
                                break;
                            };
                            match cmd {
                                BackendCmd::StartDiscovery => {
                                    if !discovering.load(Ordering::Relaxed) {
                                        if let Err(e) = rqs.discovery(ep_tx.clone()) {
                                            warn!("Discovery start failed: {e}");
                                            let _ = ui_tx.send(UiEvent::Error(format!(
                                                "{}: {e}",
                                                tr(
                                                    "Failed to start discovery",
                                                    "Tarama başlatılamadı"
                                                )
                                            ))).await;
                                        } else {
                                            discovering.store(true, Ordering::Relaxed);
                                        }
                                    }
                                }
                                BackendCmd::StopDiscovery => {
                                    if discovering.swap(false, Ordering::Relaxed) {
                                        rqs.stop_discovery();
                                    }
                                }
                                BackendCmd::SendFiles { endpoint, paths } => {
                                    let is_ble = endpoint.ip.is_none() && endpoint.ble_addr.is_some();
                                    let addr = if let (Some(ip), Some(port)) = (&endpoint.ip, &endpoint.port) {
                                        format!("{ip}:{port}")
                                    } else if let Some(baddr) = &endpoint.ble_addr {
                                        baddr.clone()
                                    } else {
                                        endpoint.id.clone()
                                    };
                                    let info = SendInfo {
                                        id: endpoint.id.clone(),
                                        name: endpoint.name.clone().unwrap_or_else(|| tr("Device", "Cihaz").to_string()),
                                        addr,
                                        ob: OutboundPayload::Files(paths),
                                        ble: is_ble,
                                    };
                                    if let Err(e) = send_tx.send(info).await {
                                        error!("Failed to queue SendInfo: {e}");
                                        let _ = ui_tx.send(UiEvent::Error(format!(
                                            "{}: {e}",
                                            tr(
                                                "Failed to queue transfer",
                                                "Gönderim kuyruğuna eklenemedi"
                                            )
                                        ))).await;
                                    }
                                }
                                BackendCmd::AcceptTransfer(id) => {
                                    let _ = rqs.message_sender.send(ChannelMessage {
                                        id,
                                        msg: Message::Lib { action: TransferAction::ConsentAccept },
                                    });
                                }
                                BackendCmd::DeclineTransfer(id) => {
                                    let _ = rqs.message_sender.send(ChannelMessage {
                                        id,
                                        msg: Message::Lib { action: TransferAction::ConsentDecline },
                                    });
                                }
                                BackendCmd::CancelTransfer(id) => {
                                    let _ = rqs.message_sender.send(ChannelMessage {
                                        id,
                                        msg: Message::Lib { action: TransferAction::TransferCancel },
                                    });
                                }
                                BackendCmd::SetVisibility(vis) => {
                                    rqs.change_visibility(vis);
                                }
                                BackendCmd::UpdateConfig(new_cfg) => {
                                    let needs_restart = new_cfg.device_name != cfg.device_name
                                        || new_cfg.use_static_port != cfg.use_static_port
                                        || new_cfg.static_port != cfg.static_port;

                                    crate::i18n::set_language(&new_cfg.language);
                                    rqs_lib::set_prefer_lan_bwu(!new_cfg.prefer_direct_wifi);
                                    rqs.set_download_path(Some(new_cfg.download_dir.clone()));
                                    rqs.set_device_name(new_cfg.device_name.clone());
                                    rqs.change_visibility(new_cfg.visibility_enum());
                                    cfg = new_cfg;

                                    if needs_restart {
                                        let was_disc = discovering.swap(false, Ordering::Relaxed);
                                        rqs.stop().await;
                                        rqs.port_number = cfg.use_static_port.then_some(cfg.static_port);
                                        let restarted = match rqs.run().await {
                                            Ok(res) => Ok(res),
                                            Err(e) if rqs.port_number.is_some() => {
                                                warn!(
                                                    "Configured port {:?} failed on restart ({e}); falling back to ephemeral port",
                                                    rqs.port_number
                                                );
                                                rqs.port_number = None;
                                                rqs.run().await
                                            }
                                            Err(e) => Err(e),
                                        };
                                        match restarted {
                                            Ok((new_send_tx, new_ble_rx)) => {
                                                send_tx = new_send_tx;
                                                ble_rx = new_ble_rx;
                                                if was_disc {
                                                    if rqs.discovery(ep_tx.clone()).is_ok() {
                                                        discovering.store(true, Ordering::Relaxed);
                                                    }
                                                }
                                            }
                                            Err(e) => {
                                                let _ = ui_tx.send(UiEvent::Error(format!(
                                                    "{}: {e}",
                                                    tr(
                                                        "Failed to restart service",
                                                        "Servis yeniden başlatılamadı"
                                                    )
                                                ))).await;
                                            }
                                        }
                                    }
                                }
                                BackendCmd::Shutdown => {
                                    info!("Shutting down Relay core");
                                    rqs.stop().await;
                                    break;
                                }
                            }
                        }
                        Ok(()) = vis_rx.changed() => {
                            let vis = vis_rx.borrow().clone();
                            let _ = ui_tx.send(UiEvent::VisibilityChanged(vis)).await;
                        }
                        Ok(()) = ble_rx.recv() => {
                            let _ = ui_tx.send(UiEvent::BleNearbyAlert).await;
                        }
                    }
                }
            });
        })
        .expect("failed to spawn relay-core-rt thread");

    cmd_tx
}
