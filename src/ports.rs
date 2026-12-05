use std::process::Command;

use crate::i18n;
use crate::win;

#[derive(Clone, Debug)]
pub struct PortInfo {
    pub protocol: String,
    pub address: String,
    pub port: u16,
    pub pid: u32,
}

pub fn get_listening_ports() -> Vec<PortInfo> {
    let output = match Command::new("netstat").arg("-ano").output() {
        Ok(output) => output,
        Err(_) => return Vec::new(),
    };

    let text = String::from_utf8_lossy(&output.stdout);
    let mut ports: Vec<PortInfo> = Vec::new();
    let mut seen: Vec<(u16, String)> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.to_uppercase().contains("LISTEN") {
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }

        let protocol = parts[0].to_string();
        let local = parts[1];
        let pid = parts[parts.len() - 1].parse::<u32>().unwrap_or(0);

        let (address, port_part) = if let Some(rest) = local.strip_prefix('[') {
            match rest.split_once(']') {
                Some((addr, tail)) => (addr.to_string(), tail.trim_start_matches(':')),
                None => continue,
            }
        } else {
            match local.rsplit_once(':') {
                Some((addr, port)) => (addr.to_string(), port),
                None => continue,
            }
        };

        let port = match port_part.parse::<u16>() {
            Ok(port) => port,
            Err(_) => continue,
        };

        let key = (port, protocol.clone());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);

        ports.push(PortInfo {
            protocol,
            address,
            port,
            pid,
        });
    }

    ports.sort_by_key(|p| p.port);
    ports
}

pub fn format_ports(ports: &[PortInfo]) -> Vec<String> {
    if ports.is_empty() {
        return vec![i18n::msg("ports_none").to_string()];
    }

    ports
        .iter()
        .map(|p| {
            let name = win::process_name(p.pid);
            let address = if p.address.is_empty() {
                "*"
            } else {
                p.address.as_str()
            };
            format!(
                "  {:<4} {:<24} PID {:<8} {}",
                p.protocol,
                format!("{address}:{}", p.port),
                p.pid,
                name
            )
        })
        .collect()
}
