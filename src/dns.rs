use std::net::{IpAddr, ToSocketAddrs};
use std::process::Command;

use crate::i18n;
use crate::interactive::{self, InteractiveExit};

fn split_after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    line.find(marker).map(|index| &line[index + marker.len()..])
}

fn nslookup(domain: &str, record_type: &str) -> Vec<String> {
    let output = match Command::new("nslookup")
        .args(["-type", record_type, domain])
        .output()
    {
        Ok(output) => output,
        Err(_) => return Vec::new(),
    };

    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let lower = text.to_lowercase();
    if lower.contains("non-existent domain")
        || lower.contains("can't find")
        || lower.contains("cant find")
    {
        return Vec::new();
    }

    let mut records = Vec::new();
    for line in text.lines() {
        match record_type {
            "MX" => {
                if let Some(rest) = split_after(line, "MX preference = ") {
                    let mut parts = rest.splitn(2, ',');
                    let preference = parts.next().unwrap_or("").trim();
                    if let Some(exchange_part) = parts.next() {
                        if let Some(exchange) = split_after(exchange_part, "mail exchanger = ") {
                            let exchange = exchange.split_whitespace().next().unwrap_or("");
                            if !exchange.is_empty() {
                                records.push(format!("{exchange}  (priority {preference})"));
                            }
                        }
                    }
                }
            }
            "NS" => {
                if let Some(rest) = split_after(line, "nameserver = ") {
                    let value = rest.split_whitespace().next().unwrap_or("");
                    if !value.is_empty() && value != "Unknown" {
                        records.push(value.to_string());
                    }
                }
            }
            "CNAME" => {
                if let Some(rest) = split_after(line, "canonical name = ") {
                    let value = rest.split_whitespace().next().unwrap_or("");
                    if !value.is_empty() && value != "Unknown" {
                        records.push(value.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    records
}

fn print_records(label: &str, records: &[String]) {
    if records.is_empty() {
        return;
    }
    println!("  {label}:");
    for record in records {
        println!("    {record}");
    }
}

pub fn dns_query(domain: &str) -> i32 {
    if let Ok(ip) = domain.parse::<IpAddr>() {
        match dns_lookup::lookup_addr(&ip) {
            Ok(hostname) => {
                println!();
                println!(
                    "{}",
                    i18n::fmt(
                        "dns_reverse",
                        &[("ip", domain), ("hostname", &hostname)],
                    )
                );
                println!();
                return 0;
            }
            Err(_) => {
                println!();
                println!("{}", i18n::fmt("dns_no_reverse", &[("ip", domain)]));
                println!();
                return 1;
            }
        }
    }

    let domain = domain.trim_end_matches('.');
    println!();
    println!("{}", i18n::fmt("dns_querying", &[("domain", domain)]));
    println!("{}", i18n::msg("dns_separator"));

    let mut a_records: Vec<String> = Vec::new();
    let mut aaaa_records: Vec<String> = Vec::new();

    if let Ok(addrs) = (domain, 0u16).to_socket_addrs() {
        for addr in addrs {
            match addr.ip() {
                IpAddr::V4(ip) => {
                    let value = ip.to_string();
                    if !a_records.contains(&value) {
                        a_records.push(value);
                    }
                }
                IpAddr::V6(ip) => {
                    let value = ip.to_string();
                    if !aaaa_records.contains(&value) {
                        aaaa_records.push(value);
                    }
                }
            }
        }
    }

    print_records("A", &a_records);
    print_records("AAAA", &aaaa_records);

    if a_records.is_empty() && aaaa_records.is_empty() {
        println!("{}", i18n::msg("dns_no_records"));
    }

    print_records("CNAME", &nslookup(domain, "CNAME"));
    print_records("MX", &nslookup(domain, "MX"));
    print_records("NS", &nslookup(domain, "NS"));

    println!("{}", i18n::msg("dns_separator"));
    println!();
    0
}

pub fn handle_dns(args: &[String]) -> i32 {
    if let Some(domain) = args.first() {
        return dns_query(domain);
    }

    match interactive::prompt_input(i18n::msg("dns_input_domain"), "") {
        Ok(Some(domain)) => dns_query(&domain),
        Ok(None) => 0,
        Err(InteractiveExit) => 0,
    }
}
