use std::collections::{HashMap, HashSet};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use tokio::net::TcpStream;
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::DeviceType;
use crate::utils::{is_not_self_ip, parse_mdns_endpoint_info};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EndpointInfo {
    pub fullname: String,
    pub id: String,
    pub name: Option<String>,
    pub ip: Option<String>,
    pub port: Option<String>,
    pub rtype: Option<DeviceType>,
    pub present: Option<bool>,
    /// Set for a recipient discovered over BLE (a phone on its receive screen).
    /// `ble_addr` is the peer's current LE address; `ble_psm` its L2CAP PSM.
    /// Both rotate, so the send path re-scans by name before dialing — these are
    /// a hint and the marker that this endpoint is reachable over BLE.
    pub ble_addr: Option<String>,
    pub ble_psm: Option<u16>,
}

pub struct MDnsDiscovery {
    daemon: ServiceDaemon,
    sender: broadcast::Sender<EndpointInfo>,
}

impl MDnsDiscovery {
    pub fn new(sender: broadcast::Sender<EndpointInfo>) -> Result<Self, anyhow::Error> {
        let daemon = ServiceDaemon::new()?;

        Ok(Self { daemon, sender })
    }

    pub async fn run(self, ctk: CancellationToken) -> Result<(), anyhow::Error> {
        info!("MDnsDiscovery: service starting");

        let service_type = "_FC9F5ED42C8A._tcp.local.";
        let receiver = self.daemon.browse(service_type)?;

        // Map with fullname as key and EndpointInfo as value
        let mut cache: HashMap<String, EndpointInfo> = HashMap::new();
        let mut active_fullnames: HashSet<String> = HashSet::new();
        let (probe_tx, mut probe_rx) = mpsc::channel::<(String, EndpointInfo)>(32);

        loop {
            tokio::select! {
                _ = ctk.cancelled() => {
                    info!("MDnsDiscovery: tracker cancelled, breaking");
                    let _ = self.daemon.shutdown();
                    break;
                }
                Some((fullname, ei)) = probe_rx.recv() => {
                    if !active_fullnames.contains(&fullname) {
                        continue;
                    }
                    info!("ServiceResolved: Resolved a new service: {:?}", ei);
                    cache.insert(fullname, ei.clone());
                    let _ = self.sender.send(ei);
                }
                r = receiver.recv_async() => {
                    match r {
                        Ok(event) => {
                            match event {
                                ServiceEvent::ServiceResolved(info) => {
                                    let port = info.get_port();

                                    let ips: Vec<std::net::Ipv4Addr> = info
                                        .get_addresses_v4()
                                        .into_iter()
                                        .copied()
                                        .filter(|ip| is_not_self_ip(ip))
                                        .collect();
                                    if ips.is_empty() {
                                        continue;
                                    }

                                    // Decode the "n" text properties
                                    let n = match info.get_property("n") {
                                        Some(_n) => _n,
                                        None => continue,
                                    };

                                    // Parse the endpoint info
                                    let (dt, dn) = match parse_mdns_endpoint_info(n.val_str()) {
                                        Ok(r) => r,
                                        Err(_) => continue
                                    };

                                    let fullname = info.get_fullname().to_string();
                                    active_fullnames.insert(fullname.clone());
                                    let probe_tx = probe_tx.clone();
                                    tokio::spawn(async move {
                                        let mut set = JoinSet::new();
                                        for ip in ips {
                                            let ip_port = format!("{ip}:{port}");
                                            set.spawn(async move {
                                                TcpStream::connect(&ip_port).await.map(|_| (ip, ip_port))
                                            });
                                        }
                                        let deadline = tokio::time::Instant::now()
                                            + std::time::Duration::from_millis(600);
                                        let mut winner = None;
                                        while let Ok(Some(res)) =
                                            tokio::time::timeout_at(deadline, set.join_next()).await
                                        {
                                            if let Ok(Ok((ip, ip_port))) = res {
                                                winner = Some((ip, ip_port));
                                                set.abort_all();
                                                break;
                                            }
                                        }
                                        if let Some((ip, ip_port)) = winner {
                                            let ei = EndpointInfo {
                                                fullname: fullname.clone(),
                                                id: ip_port,
                                                name: Some(dn),
                                                ip: Some(ip.to_string()),
                                                port: Some(port.to_string()),
                                                rtype: Some(dt),
                                                present: Some(true),
                                                ble_addr: None,
                                                ble_psm: None,
                                            };
                                            let _ = probe_tx.send((fullname, ei)).await;
                                        }
                                    });
                                }
                                ServiceEvent::ServiceRemoved(_, fullname) => {
                                    trace!("ServiceRemoved: checking if should remove {}", fullname);
                                    active_fullnames.remove(&fullname);
                                    // Only remove if it has not been seen in the last cleanup_threshold
                                    let should_remove = cache.get(&fullname).map(|ei| ei.id.clone());

                                    if let Some(id) = should_remove {
                                        info!("ServiceRemoved: Remove a previous service: {}", fullname);
                                        cache.remove(&fullname);
                                        let _ = self.sender.send(EndpointInfo {
                                            id,
                                            ..Default::default()
                                        });
                                    }
                                }
                                ServiceEvent::SearchStarted(_) | ServiceEvent::SearchStopped(_) => {}
                                _ => {}
                            }
                        },
                        Err(err) => error!("MDnsDiscovery: error: {}", err),
                    }
                }
            }
        }

        Ok(())
    }
}
