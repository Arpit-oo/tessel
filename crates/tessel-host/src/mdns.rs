//! LAN address for the pair QR, and the `_tessel._tcp` mDNS advertisement.
use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::net::{IpAddr, Ipv4Addr};

pub const SERVICE_TYPE: &str = "_tessel._tcp.local.";

/// One IPv4 address of a network interface.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// Interface (friendly) name.
    pub name: String,
    pub ip: Ipv4Addr,
    pub up: bool,
}

/// Adapters a phone on the Wi-Fi can't reach (VMs, WSL, VPNs). Ranked after real ones.
const VIRTUAL_HINTS: &[&str] =
    &["vethernet", "virtualbox", "vmware", "hyper-v", "wsl", "docker", "vpn", "tailscale", "zerotier", "bluetooth"];

fn private_rank(ip: Ipv4Addr) -> u8 {
    match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        [172, b, ..] if (16..32).contains(&b) => 2,
        _ => 3,
    }
}

/// Usable addresses, best first: up, non-loopback, non-link-local IPv4. The address of the
/// default route (`via_default_route`) comes first, then real adapters before virtual ones, then
/// 192.168/16, 10/8, 172.16/12, anything else. Order is otherwise kept.
pub fn rank(cands: &[Candidate], via_default_route: Option<Ipv4Addr>) -> Vec<Ipv4Addr> {
    let mut ok: Vec<&Candidate> = cands
        .iter()
        .filter(|c| c.up && !c.ip.is_loopback() && !c.ip.is_link_local() && !c.ip.is_unspecified())
        .collect();
    ok.sort_by_key(|c| {
        let name = c.name.to_lowercase();
        (Some(c.ip) != via_default_route, VIRTUAL_HINTS.iter().any(|h| name.contains(h)), private_rank(c.ip))
    });
    let mut out: Vec<Ipv4Addr> = Vec::new();
    for c in ok {
        if !out.contains(&c.ip) {
            out.push(c.ip);
        }
    }
    out
}

/// This machine's IPv4 interface addresses.
pub fn candidates() -> Vec<Candidate> {
    match if_addrs::get_if_addrs() {
        Ok(list) => list
            .into_iter()
            .filter_map(|i| match i.ip() {
                IpAddr::V4(ip) => Some(Candidate { up: i.is_oper_up(), name: i.name, ip }),
                IpAddr::V6(_) => None,
            })
            .collect(),
        Err(e) => {
            tracing::warn!("could not list network interfaces: {e}");
            vec![]
        }
    }
}

/// LAN addresses a phone may reach this PC on, best first. Empty when there is no network.
pub fn lan_ips() -> Vec<Ipv4Addr> {
    rank(&candidates(), default_route_ip())
}

/// Local address the OS would use for the default route (the adapter with the gateway, usually
/// the Wi-Fi). Connecting a UDP socket only picks a route; nothing is sent.
fn default_route_ip() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    sock.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?; // TEST-NET-1, never contacted
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Keeps the advertisement alive; dropping it says goodbye on the network.
pub struct Advertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl Drop for Advertiser {
    fn drop(&mut self) {
        if let Ok(rx) = self.daemon.unregister(&self.fullname) {
            let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
        }
        let _ = self.daemon.shutdown();
    }
}

/// TXT records: `version`, and with TLS up (M2c) `id` (stable host instance id) and `tls` (TLS
/// port). The app re-finds its paired host by `id` after an address change, then proves it by
/// the pinned key; the TXT claims alone are never trusted.
pub fn txt(secure: Option<&crate::tls::Secure>) -> Vec<(&'static str, String)> {
    let mut props = vec![("version", env!("CARGO_PKG_VERSION").to_string())];
    if let Some(s) = secure {
        props.push(("id", s.id.clone()));
        props.push(("tls", s.tls_port.to_string()));
    }
    props
}

/// Advertise `_tessel._tcp` on `port`. Failure is logged, not fatal: pairing works without it.
pub fn advertise(port: u16, secure: Option<&crate::tls::Secure>) -> Option<Advertiser> {
    match try_advertise(port, secure) {
        Ok(a) => {
            tracing::info!("mDNS: advertising {}", a.fullname);
            Some(a)
        }
        Err(e) => {
            tracing::warn!("mDNS advertisement unavailable: {e}");
            None
        }
    }
}

fn try_advertise(port: u16, secure: Option<&crate::tls::Secure>) -> anyhow::Result<Advertiser> {
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "tessel-pc".into());
    let host_label: String =
        host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    let daemon = ServiceDaemon::new()?;
    let props = txt(secure);
    let info = ServiceInfo::new(
        SERVICE_TYPE,
        &format!("Tessel on {host}"),
        &format!("{host_label}.local."),
        (),
        port,
        &props[..],
    )?
    .enable_addr_auto();
    let fullname = info.get_fullname().to_string();
    daemon.register(info)?;
    Ok(Advertiser { daemon, fullname })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, ip: [u8; 4], up: bool) -> Candidate {
        Candidate { name: name.into(), ip: Ipv4Addr::from(ip), up }
    }

    #[test]
    fn prefers_192_168_then_10_then_172() {
        let got = rank(&[c("a", [172, 20, 0, 5], true), c("b", [10, 0, 0, 7], true), c("c", [192, 168, 1, 9], true)], None);
        assert_eq!(got, vec![Ipv4Addr::new(192, 168, 1, 9), Ipv4Addr::new(10, 0, 0, 7), Ipv4Addr::new(172, 20, 0, 5)]);
    }

    #[test]
    fn skips_down_loopback_and_link_local() {
        let got = rank(&[
            c("lo", [127, 0, 0, 1], true),
            c("apipa", [169, 254, 3, 4], true),
            c("down", [192, 168, 0, 2], false),
            c("wifi", [10, 1, 1, 1], true),
        ], None);
        assert_eq!(got, vec![Ipv4Addr::new(10, 1, 1, 1)]);
    }

    #[test]
    fn public_address_is_last_resort() {
        let got = rank(&[c("x", [100, 64, 1, 1], true), c("y", [172, 16, 0, 1], true)], None);
        assert_eq!(got, vec![Ipv4Addr::new(172, 16, 0, 1), Ipv4Addr::new(100, 64, 1, 1)]);
        // 172.32/16 is not private.
        assert_eq!(rank(&[c("z", [172, 32, 0, 1], true), c("w", [8, 8, 8, 8], true)], None)[0], Ipv4Addr::new(172, 32, 0, 1));
    }

    #[test]
    fn virtual_adapters_rank_after_real_ones() {
        let got = rank(&[
            c("VirtualBox Host-Only Network", [192, 168, 56, 1], true),
            c("vEthernet (WSL)", [172, 28, 160, 1], true),
            c("Wi-Fi", [10, 0, 0, 12], true),
        ], None);
        assert_eq!(got[0], Ipv4Addr::new(10, 0, 0, 12));
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn default_route_address_ranks_first() {
        // Windows Mobile Hotspot (192.168.137.1) must not beat the Wi-Fi that has the gateway.
        let cands = [c("Local Area Connection* 2", [192, 168, 137, 1], true), c("Wi-Fi", [172, 16, 38, 221], true)];
        let got = rank(&cands, Some(Ipv4Addr::new(172, 16, 38, 221)));
        assert_eq!(got, vec![Ipv4Addr::new(172, 16, 38, 221), Ipv4Addr::new(192, 168, 137, 1)]);
        // A route address that is not a usable interface address is ignored.
        assert_eq!(rank(&cands, Some(Ipv4Addr::new(10, 9, 9, 9)))[0], Ipv4Addr::new(192, 168, 137, 1));
    }

    #[test]
    fn txt_has_id_and_tls_port_only_with_tls() {
        assert_eq!(txt(None).iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["version"]);
        let sec = crate::tls::Secure { fp: "f".repeat(43), id: "abcDEF123_-x".into(), tls_port: 7443 };
        let t = txt(Some(&sec));
        assert!(t.contains(&("id", "abcDEF123_-x".to_string())));
        assert!(t.contains(&("tls", "7443".to_string())));
        assert!(!t.iter().any(|(k, _)| *k == "fp"), "the pin comes from the QR, not the network");
    }

    #[test]
    fn nothing_usable_is_empty() {
        assert!(rank(&[c("lo", [127, 0, 0, 1], true)], None).is_empty());
    }
}
