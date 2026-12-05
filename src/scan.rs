use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::i18n;
use crate::interactive::{self, InteractiveExit};

const COMMON_PORTS: [(u16, &str); 22] = [
    (21, "FTP"),
    (22, "SSH"),
    (23, "Telnet"),
    (25, "SMTP"),
    (53, "DNS"),
    (80, "HTTP"),
    (110, "POP3"),
    (143, "IMAP"),
    (443, "HTTPS"),
    (445, "SMB"),
    (993, "IMAPS"),
    (995, "POP3S"),
    (1433, "MSSQL"),
    (1521, "Oracle"),
    (3306, "MySQL"),
    (3389, "RDP"),
    (5432, "PostgreSQL"),
    (5900, "VNC"),
    (6379, "Redis"),
    (8080, "HTTP-Alt"),
    (8443, "HTTPS-Alt"),
    (27017, "MongoDB"),
];

const SCAN_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_THREADS: usize = 100;

fn service_name(port: u16) -> &'static str {
    COMMON_PORTS
        .iter()
        .find(|(candidate, _)| *candidate == port)
        .map(|(_, name)| *name)
        .unwrap_or("")
}

fn parse_port_spec(spec: &str) -> Option<Vec<u16>> {
    if spec.trim().is_empty() {
        return None;
    }

    let mut ports: Vec<u16> = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if let Some((start, end)) = part.split_once('-') {
            let start: u16 = start.trim().parse().ok()?;
            let end: u16 = end.trim().parse().ok()?;
            if start < 1 || end < start {
                return None;
            }
            for port in start..=end {
                ports.push(port);
            }
        } else {
            let port: u16 = part.parse().ok()?;
            if port < 1 {
                return None;
            }
            ports.push(port);
        }
    }

    ports.sort_unstable();
    ports.dedup();
    Some(ports)
}

pub fn scan_ports(host: &str, ports: Option<Vec<u16>>) -> i32 {
    let target_ip = match (host, 0u16).to_socket_addrs() {
        Ok(addrs) => addrs
            .map(|addr| addr.ip())
            .find(|ip| ip.is_ipv4()),
        Err(_) => None,
    };

    let Some(target_ip) = target_ip else {
        println!("{}", i18n::fmt("scan_host_not_found", &[("host", host)]));
        return 1;
    };

    let port_list: Vec<u16> = ports.unwrap_or_else(|| COMMON_PORTS.iter().map(|(p, _)| *p).collect());
    let total = port_list.len();

    println!();
    println!(
        "{}",
        i18n::fmt(
            "scan_starting",
            &[
                ("host", host),
                ("ip", &target_ip.to_string()),
                ("count", &total.to_string()),
            ],
        )
    );
    println!("{}", i18n::msg("scan_separator"));
    println!();

    let port_list = Arc::new(port_list);
    let next = Arc::new(AtomicUsize::new(0));
    let scanned = Arc::new(AtomicUsize::new(0));
    let last_bucket = Arc::new(AtomicUsize::new(0));
    let open_ports = Arc::new(Mutex::new(Vec::<(u16, bool)>::new()));
    let workers = MAX_THREADS.min(total.max(1));

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let port_list = Arc::clone(&port_list);
            let next = Arc::clone(&next);
            let scanned = Arc::clone(&scanned);
            let last_bucket = Arc::clone(&last_bucket);
            let open_ports = Arc::clone(&open_ports);

            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                if index >= port_list.len() {
                    break;
                }

                let port = port_list[index];
                let address = SocketAddr::new(target_ip, port);
                let is_open = TcpStream::connect_timeout(&address, SCAN_TIMEOUT).is_ok();

                if is_open {
                    if let Ok(mut list) = open_ports.lock() {
                        list.push((port, true));
                    }
                }

                let done = scanned.fetch_add(1, Ordering::SeqCst) + 1;
                let percent = (done * 100 / total) as u32;
                let bucket = (percent / 10) as usize;
                if bucket > last_bucket.load(Ordering::SeqCst) {
                    last_bucket.store(bucket, Ordering::SeqCst);
                    print!("\r  {}", i18n::fmt("scan_progress", &[("pct", &percent.to_string())]));
                    let _ = std::io::stdout().flush();
                }
            });
        }
    });

    print!("\r{}\r", " ".repeat(60));

    println!("{}", i18n::msg("scan_separator"));
    let opened = open_ports.lock().map(|list| list.clone()).unwrap_or_default();
    if opened.is_empty() {
        println!("  {}", i18n::msg("scan_no_open"));
    } else {
        println!(
            "  {} ({}/{}):",
            i18n::msg("scan_open_ports"),
            opened.len(),
            total
        );
        println!();
        let mut opened = opened;
        opened.sort_by_key(|(port, _)| *port);
        for (port, _) in opened {
            let service = service_name(port);
            let tag = if service.is_empty() {
                String::new()
            } else {
                format!("  ({service})")
            };
            println!("    {port:<5} {tag}");
        }
    }
    println!("{}", i18n::msg("scan_separator"));
    println!();
    0
}

pub fn handle_scan(args: &[String]) -> i32 {
    if let Some(host) = args.first() {
        let ports = if args.len() >= 2 {
            match parse_port_spec(&args[1]) {
                Some(ports) => Some(ports),
                None => {
                    println!("{}", i18n::msg("scan_invalid_ports"));
                    return 1;
                }
            }
        } else {
            None
        };
        return scan_ports(host, ports);
    }

    match interactive::prompt_input(i18n::msg("scan_input_host"), "") {
        Ok(Some(host)) => scan_ports(&host, None),
        Ok(None) => 0,
        Err(InteractiveExit) => 0,
    }
}
