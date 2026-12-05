use std::collections::HashSet;
use std::net::{ToSocketAddrs, UdpSocket};

use crate::i18n;

pub struct NetworkInfo {
    pub hostname: String,
    pub primary_ipv4: Option<String>,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub ipv6_link_local: HashSet<String>,
}

pub fn get_network_info() -> NetworkInfo {
    let hostname = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();

    let mut ipv4: Vec<String> = Vec::new();
    let mut ipv6_global: Vec<String> = Vec::new();
    let mut ipv6_link_local: HashSet<String> = HashSet::new();
    let mut primary_ipv4: Option<String> = None;

    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                let ip = addr.ip().to_string();
                primary_ipv4 = Some(ip.clone());
                ipv4.push(ip);
            }
        }
    }

    if !hostname.is_empty() {
        if let Ok(addrs) = (hostname.as_str(), 0u16).to_socket_addrs() {
            for addr in addrs {
                match addr.ip() {
                    std::net::IpAddr::V4(ip) => {
                        let value = ip.to_string();
                        if !ipv4.contains(&value) {
                            ipv4.push(value);
                        }
                    }
                    std::net::IpAddr::V6(ip) => {
                        let value = ip.to_string();
                        if value.starts_with("fe80") {
                            ipv6_link_local.insert(value);
                        } else if !ipv6_global.contains(&value) {
                            ipv6_global.push(value);
                        }
                    }
                }
            }
        }
    }

    let mut ipv6 = ipv6_global;
    let mut link_local: Vec<String> = ipv6_link_local.iter().cloned().collect();
    link_local.sort();
    ipv6.extend(link_local);

    NetworkInfo {
        hostname,
        primary_ipv4,
        ipv4,
        ipv6,
        ipv6_link_local,
    }
}

pub fn format_network_info(info: &NetworkInfo) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("{}: {}", i18n::msg("ip_hostname"), info.hostname));

    let ipv4_label = i18n::msg("ip_ipv4");
    if info.ipv4.is_empty() {
        lines.push(format!("{:<8}{}", ipv4_label, i18n::msg("ip_none")));
    } else {
        for (index, ip) in info.ipv4.iter().enumerate() {
            let suffix = if info.primary_ipv4.as_deref() == Some(ip.as_str()) && index == 0 {
                format!("  ({})", i18n::msg("ip_primary"))
            } else {
                String::new()
            };
            let prefix = if index == 0 {
                format!("{ipv4_label:<8}")
            } else {
                "        ".to_string()
            };
            lines.push(format!("{prefix}{ip}{suffix}"));
        }
    }

    if !info.ipv6.is_empty() {
        let ipv6_label = i18n::msg("ip_ipv6");
        for (index, ip) in info.ipv6.iter().enumerate() {
            let suffix = if info.ipv6_link_local.contains(ip) {
                format!("  ({})", i18n::msg("ip_link_local"))
            } else {
                String::new()
            };
            let prefix = if index == 0 {
                format!("{ipv6_label:<8}")
            } else {
                "        ".to_string()
            };
            lines.push(format!("{prefix}{ip}{suffix}"));
        }
    }

    lines
}
