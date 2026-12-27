//! Hosting a Wi-Fi network for the send-side bandwidth upgrade (dynamic role
//! switch): when the phone and PC share no LAN, the phone asks the *sender* to
//! host the upgraded medium — exactly what Quick Share for Windows does. We
//! bring up a NetworkManager hotspot (`shared` mode gives us DHCP/NAT at the
//! gateway address), hand its credentials to the phone over the BLE channel,
//! and tear it down when the transfer ends.
use std::net::Ipv4Addr;

use rand::RngExt;
use tokio::process::Command;

const CON_NAME: &str = "relay-hotspot";
/// Fixed listener port on the hotspot, so a firewall rule can be added once:
/// `sudo firewall-cmd --zone=nm-shared --add-port=61812/tcp`
pub const HOTSPOT_TCP_PORT: u16 = 61812;

/// A live hotspot; dropping it tears the network down (and NetworkManager
/// then reconnects the interface to its previous network).
pub struct HotspotGuard {
    pub ssid: String,
    pub password: String,
    pub gateway: Ipv4Addr,
    pub frequency: i32,
}

impl std::fmt::Debug for HotspotGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the password.
        f.debug_struct("HotspotGuard")
            .field("ssid", &self.ssid)
            .field("gateway", &self.gateway)
            .field("frequency", &self.frequency)
            .finish_non_exhaustive()
    }
}

impl Drop for HotspotGuard {
    fn drop(&mut self) {
        let ssid = self.ssid.clone();
        // Run blocking nmcli teardown off the Tokio async worker thread.
        let _ = std::thread::Builder::new()
            .name("relay-hotspot-teardown".into())
            .spawn(move || {
                let _ = std::process::Command::new("nmcli")
                    .args(["connection", "delete", CON_NAME])
                    .output();
                info!("Hotspot: '{ssid}' torn down");
            });
    }
}

const JOIN_CON_NAME: &str = "relay-qs-join";

/// A temporary membership of a peer-hosted network (the phone's Wi-Fi Direct
/// group / hotspot); dropping it leaves that network and restores the previous
/// Wi-Fi connection.
pub struct JoinGuard {
    ssid: String,
    prior: Option<String>,
}

impl std::fmt::Debug for JoinGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinGuard")
            .field("ssid", &self.ssid)
            .finish_non_exhaustive()
    }
}

impl Drop for JoinGuard {
    fn drop(&mut self) {
        let ssid = self.ssid.clone();
        let prior = self.prior.clone();
        // Run blocking nmcli teardown off the Tokio async worker thread.
        let _ = std::thread::Builder::new()
            .name("relay-join-teardown".into())
            .spawn(move || {
                let _ = std::process::Command::new("nmcli")
                    .args(["connection", "delete", JOIN_CON_NAME])
                    .output();
                if let Some(prior) = prior {
                    let _ = std::process::Command::new("nmcli")
                        .args(["connection", "up", &prior])
                        .output();
                }
                info!("Join: left '{ssid}'");
            });
    }
}

fn iface_ipv4(ifname: &str) -> Option<Ipv4Addr> {
    let ifaces = get_if_addrs::get_if_addrs().ok()?;
    ifaces.into_iter().find_map(|iface| {
        if iface.name != ifname || iface.is_loopback() {
            return None;
        }
        match iface.addr {
            get_if_addrs::IfAddr::V4(v4) => Some(v4.ip),
            _ => None,
        }
    })
}

fn freq_to_channel(freq: i32) -> Option<u32> {
    if (2412..=2472).contains(&freq) && (freq - 2407) % 5 == 0 {
        Some(((freq - 2407) / 5) as u32)
    } else if freq == 2484 {
        Some(14)
    } else if (5180..=5885).contains(&freq) && (freq - 5000) % 5 == 0 {
        Some(((freq - 5000) / 5) as u32)
    } else {
        None
    }
}

/// Joins a peer-hosted Wi-Fi network (the phone's Wi-Fi Direct group appears
/// as a WPA2 AP) and waits for an address. Takes the Wi-Fi interface off its
/// current network for the duration; the guard restores it on drop.
pub async fn join_wifi(ssid: &str, password: &str, freq: i32) -> Result<JoinGuard, anyhow::Error> {
    let (devs_res, active_res, _) = tokio::join!(
        nmcli(&["-t", "-f", "DEVICE,TYPE", "device"]),
        nmcli(&["-t", "-f", "NAME,DEVICE", "connection", "show", "--active"]),
        nmcli(&["connection", "delete", JOIN_CON_NAME]),
    );
    let devs = devs_res?;
    let ifname = devs
        .lines()
        .find_map(|l| l.strip_suffix(":wifi").map(str::to_owned))
        .ok_or_else(|| anyhow::anyhow!("no Wi-Fi interface"))?;

    // Remember the current Wi-Fi connection so it can be restored afterwards.
    // `nmcli -t` escapes literal `:` in connection names as `\:`.
    let suffix = format!(":{ifname}");
    let prior = active_res.ok().and_then(|out| {
        out.lines().find_map(|l| {
            l.strip_suffix(suffix.as_str())
                .map(|s| s.replace("\\:", ":"))
        })
    });

    // Create a profile directly instead of `device wifi connect`: the latter
    // checks NetworkManager's cached scan list and fails with "No network with
    // SSID ... found" even with `hidden yes` when a freshly spawned phone AP
    // hasn't landed in a scan yet (and rapid `rescan` calls get rejected by
    // wpa_supplicant). Adding a hidden=yes profile hands `scan_ssid=1` straight
    // to wpa_supplicant so it actively probes and associates immediately.
    let band = if freq >= 5000 {
        Some("a")
    } else if (2400..2500).contains(&freq) {
        Some("bg")
    } else {
        None
    };

    let mut add_args = vec![
        "connection",
        "add",
        "type",
        "wifi",
        "con-name",
        JOIN_CON_NAME,
        "ifname",
        &ifname,
        "ssid",
        ssid,
        "wifi-sec.key-mgmt",
        "wpa-psk",
        "wifi-sec.psk",
        password,
        "802-11-wireless.hidden",
        "yes",
        "802-11-wireless.powersave",
        "2",
        "connection.autoconnect",
        "no",
        "ipv6.method",
        "disabled",
    ];
    let channel_str = freq_to_channel(freq).map(|c| c.to_string());
    if let Some(b) = band {
        add_args.push("802-11-wireless.band");
        add_args.push(b);
    }
    if let Some(ref ch) = channel_str {
        add_args.push("802-11-wireless.channel");
        add_args.push(ch);
    }
    nmcli(&add_args).await?;

    let guard = JoinGuard {
        ssid: ssid.to_string(),
        prior,
    };

    // Brief settle for phone's SoftAP beacon to go on-air, then fast probe ladder.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    const WAITS: [&str; 3] = ["6", "8", "10"];
    let mut last_err = None;
    for (idx, wait) in WAITS.iter().enumerate() {
        match nmcli(&["--wait", wait, "connection", "up", JOIN_CON_NAME]).await {
            Ok(_) => {
                last_err = None;
                break;
            }
            Err(e) => {
                debug!("Join: attempt {} to activate '{ssid}' failed: {e}", idx + 1);
                last_err = Some(e);
                if idx + 1 < WAITS.len() {
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                }
            }
        }
    }
    if let Some(e) = last_err {
        drop(guard); // deletes profile and restores the prior connection
        anyhow::bail!("couldn't join '{ssid}': {e}");
    }

    // Confirm an IPv4 address (DHCP from the phone) in-process without spawning nmcli.
    for _ in 0..150 {
        if iface_ipv4(&ifname).is_some() {
            let ifname_log = ifname.clone();
            let ssid_log = ssid.to_string();
            tokio::spawn(async move {
                let link = Command::new("iw")
                    .args(["dev", &ifname_log, "link"])
                    .output()
                    .await
                    .ok()
                    .map(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .filter(|l| {
                                l.contains("freq:")
                                    || l.contains("signal:")
                                    || l.contains("bitrate:")
                            })
                            .map(str::trim)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                if link.is_empty() {
                    info!("Join: on '{ssid_log}'");
                } else {
                    info!("Join: on '{ssid_log}' ({link})");
                }
            });
            return Ok(guard);
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    drop(guard);
    anyhow::bail!("joined '{ssid}' but got no address")
}

async fn nmcli(args: &[&str]) -> Result<String, anyhow::Error> {
    let out = Command::new("nmcli").args(args).output().await?;
    if !out.status.success() {
        anyhow::bail!(
            "nmcli {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Brings up a WPA2 hotspot on the Wi-Fi interface and returns its live
/// credentials. Single-channel radios are taken off their current network for
/// the duration; NetworkManager reconnects them after teardown.
pub async fn start_hotspot() -> Result<HotspotGuard, anyhow::Error> {
    let (devs_res, _) = tokio::join!(
        nmcli(&["-t", "-f", "DEVICE,TYPE", "device"]),
        nmcli(&["connection", "delete", CON_NAME]),
    );
    let devs = devs_res?;
    let ifname = devs
        .lines()
        .find_map(|l| l.strip_suffix(":wifi").map(str::to_owned))
        .ok_or_else(|| anyhow::anyhow!("no Wi-Fi interface"))?;

    // Scoped: ThreadRng is !Send and must not live across an await.
    let (ssid, password) = {
        let mut rng = rand::rng();
        let suffix: String = (0..2)
            .map(|_| rng.sample(rand::distr::Alphanumeric) as char)
            .collect();
        let password: String = (0..12)
            .map(|_| rng.sample(rand::distr::Alphanumeric) as char)
            .collect();
        // P2P-style name; the phone treats it as the group to join.
        (format!("DIRECT-{suffix}-relay"), password)
    };

    // Bring the hotspot up. Prefer 5 GHz (`a`) for maximum throughput,
    // falling back to 2.4 GHz (`bg`) if unavailable.
    let used_5ghz = match nmcli(&[
        "device", "wifi", "hotspot", "ifname", &ifname, "con-name", CON_NAME, "ssid", &ssid,
        "band", "a", "password", &password,
    ])
    .await
    {
        Ok(_) => true,
        Err(e) => {
            info!("Hotspot 5 GHz (band a) unavailable ({e}); falling back to 2.4 GHz (band bg)");
            let _ = nmcli(&["connection", "delete", CON_NAME]).await;
            nmcli(&[
                "device", "wifi", "hotspot", "ifname", &ifname, "con-name", CON_NAME, "ssid", &ssid,
                "band", "bg", "password", &password,
            ])
            .await?;
            false
        }
    };

    // Our address on the hotspot (the DHCP gateway) appears once activation
    // completes.
    let mut gateway = None;
    for _ in 0..150 {
        if let Some(ip) = iface_ipv4(&ifname) {
            gateway = Some(ip);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    let Some(gateway) = gateway else {
        let _ = nmcli(&["connection", "delete", CON_NAME]).await;
        anyhow::bail!("hotspot came up without an IPv4 gateway");
    };

    // Operating frequency (MHz) for the credentials; best-effort.
    let mut frequency = if used_5ghz { 5180 } else { 2437 };
    if let Ok(Ok(o)) = tokio::time::timeout(
        std::time::Duration::from_millis(400),
        Command::new("iw").args(["dev", &ifname, "info"]).output(),
    )
    .await
    {
        let s = String::from_utf8_lossy(&o.stdout).into_owned();
        if let Some(pos) = s.find(" MHz") {
            let head = &s[..pos];
            if let Some(start) = head.rfind(|c: char| !c.is_ascii_digit()) {
                if let Ok(f) = head[start + 1..].parse::<i32>() {
                    frequency = f;
                }
            }
        }
    }

    info!(
        "Hotspot: '{ssid}' up on {ifname}, gateway {gateway}, freq {frequency} MHz. If the phone \
         joins but can't connect, allow the port once: sudo firewall-cmd --zone=nm-shared \
         --add-port={HOTSPOT_TCP_PORT}/tcp"
    );

    Ok(HotspotGuard {
        ssid,
        password,
        gateway,
        frequency,
    })
}
