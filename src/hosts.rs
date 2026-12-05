use std::net::IpAddr;
use std::str::FromStr;

use crate::i18n;
use crate::interactive::{self, InteractiveExit};
use crate::win;

const HOSTS_PATH: &str = r"C:\Windows\System32\drivers\etc\hosts";

struct HostEntry {
    ip: String,
    hostname: String,
    line_no: usize,
}

fn read_lines() -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(HOSTS_PATH) else {
        return Vec::new();
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    text.lines().map(|line| line.to_string()).collect()
}

fn write_lines(lines: &[String]) -> std::io::Result<()> {
    std::fs::write(HOSTS_PATH, format!("{}\n", lines.join("\n")))
}

fn parse_entries() -> Vec<HostEntry> {
    let mut entries = Vec::new();
    for (index, raw) in read_lines().iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let ip = parts.next().unwrap_or("").to_string();
        let hostname = parts.next().unwrap_or("").to_string();
        if ip.is_empty() || hostname.is_empty() {
            continue;
        }
        entries.push(HostEntry {
            ip,
            hostname,
            line_no: index + 1,
        });
    }
    entries
}

fn valid_ip(value: &str) -> bool {
    IpAddr::from_str(value).is_ok()
}

fn valid_hostname(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

fn require_admin() -> bool {
    if win::is_admin() {
        return false;
    }
    println!();
    println!("{}", i18n::msg("hosts_no_admin"));
    println!("{}", i18n::msg("hosts_admin_hint"));
    println!();
    true
}

fn page_size() -> usize {
    crossterm::terminal::size()
        .map(|(_, height)| (height as usize).saturating_sub(8).max(5))
        .unwrap_or(16)
}

fn hosts_list() -> i32 {
    let entries = parse_entries();
    println!();
    println!("{}", i18n::msg("hosts_list_title"));
    println!("{}", i18n::msg("hosts_separator"));
    if entries.is_empty() {
        println!("{}", i18n::msg("hosts_empty"));
    } else {
        for (index, entry) in entries.iter().enumerate() {
            println!(
                "  {:>3}.  {:<15}  {}",
                index + 1,
                entry.ip,
                entry.hostname
            );
        }
    }
    println!("{}", i18n::msg("hosts_separator"));
    println!();
    0
}

fn hosts_add(ip: &str, hostname: &str) -> i32 {
    if require_admin() {
        return 1;
    }
    if !valid_ip(ip) {
        println!("{}", i18n::fmt("hosts_invalid_ip", &[("ip", ip)]));
        return 1;
    }
    if !valid_hostname(hostname) {
        println!(
            "{}",
            i18n::fmt("hosts_invalid_hostname", &[("hostname", hostname)])
        );
        return 1;
    }

    let new_line = format!("{ip} {hostname}");
    let mut lines = read_lines();
    if lines.iter().any(|line| line.trim() == new_line) {
        println!("{}", i18n::msg("hosts_exists"));
        return 1;
    }

    lines.push(new_line);
    if let Err(err) = write_lines(&lines) {
        println!("{}", i18n::fmt("hosts_error", &[("error", &err.to_string())]));
        return 1;
    }

    println!(
        "{}",
        i18n::fmt("hosts_added", &[("ip", ip), ("hostname", hostname)])
    );
    0
}

fn hosts_open() -> i32 {
    if win::is_admin() {
        let _ = std::process::Command::new("notepad").arg(HOSTS_PATH).spawn();
    } else if !win::shell_execute_runas("notepad.exe", HOSTS_PATH) {
        let _ = std::process::Command::new("notepad").arg(HOSTS_PATH).spawn();
    }

    println!("{}", i18n::msg("hosts_opening"));
    0
}

fn entry_options(entries: &[HostEntry]) -> Vec<(String, String)> {
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            (
                (index + 1).to_string(),
                format!("{:<15} {}", entry.ip, entry.hostname),
            )
        })
        .collect()
}

fn hosts_add_interactive() -> i32 {
    if require_admin() {
        return 1;
    }

    let ip = match interactive::prompt_input(i18n::msg("hosts_input_ip"), "") {
        Ok(Some(ip)) => ip,
        Ok(None) => return 0,
        Err(InteractiveExit) => return 0,
    };
    let hostname = match interactive::prompt_input(i18n::msg("hosts_input_hostname"), "") {
        Ok(Some(hostname)) => hostname,
        Ok(None) => return 0,
        Err(InteractiveExit) => return 0,
    };

    hosts_add(&ip, &hostname)
}

fn hosts_delete_interactive() -> i32 {
    if require_admin() {
        return 1;
    }

    let entries = parse_entries();
    if entries.is_empty() {
        println!("{}", i18n::msg("hosts_empty"));
        return 1;
    }

    let choice = match interactive::select_option(
        i18n::msg("hosts_select_delete"),
        i18n::msg("interactive_hint"),
        &entry_options(&entries),
        Some(page_size()),
    ) {
        Ok(choice) => choice,
        Err(InteractiveExit) => return 0,
    };
    let Some(choice) = choice else {
        return 0;
    };

    let index = match choice.parse::<usize>() {
        Ok(index) if index >= 1 && index <= entries.len() => index - 1,
        _ => return 1,
    };
    let selected = &entries[index];

    let mut lines = read_lines();
    if selected.line_no == 0 || selected.line_no > lines.len() {
        return 1;
    }
    lines.remove(selected.line_no - 1);
    if let Err(err) = write_lines(&lines) {
        println!("{}", i18n::fmt("hosts_error", &[("error", &err.to_string())]));
        return 1;
    }

    println!(
        "{}",
        i18n::fmt(
            "hosts_deleted",
            &[("ip", &selected.ip), ("hostname", &selected.hostname)],
        )
    );
    0
}

fn hosts_edit_interactive() -> i32 {
    if require_admin() {
        return 1;
    }

    let entries = parse_entries();
    if entries.is_empty() {
        println!("{}", i18n::msg("hosts_empty"));
        return 1;
    }

    let choice = match interactive::select_option(
        i18n::msg("hosts_select_edit"),
        i18n::msg("interactive_hint"),
        &entry_options(&entries),
        Some(page_size()),
    ) {
        Ok(choice) => choice,
        Err(InteractiveExit) => return 0,
    };
    let Some(choice) = choice else {
        return 0;
    };

    let index = match choice.parse::<usize>() {
        Ok(index) if index >= 1 && index <= entries.len() => index - 1,
        _ => return 1,
    };
    let selected = &entries[index];

    let new_ip = match interactive::prompt_input(i18n::msg("hosts_input_new_ip"), &selected.ip) {
        Ok(Some(value)) => value,
        Ok(None) => return 0,
        Err(InteractiveExit) => return 0,
    };
    let new_hostname =
        match interactive::prompt_input(i18n::msg("hosts_input_new_hostname"), &selected.hostname) {
            Ok(Some(value)) => value,
            Ok(None) => return 0,
            Err(InteractiveExit) => return 0,
        };

    if !valid_ip(&new_ip) {
        println!("{}", i18n::fmt("hosts_invalid_ip", &[("ip", &new_ip)]));
        return 1;
    }
    if !valid_hostname(&new_hostname) {
        println!(
            "{}",
            i18n::fmt("hosts_invalid_hostname", &[("hostname", &new_hostname)])
        );
        return 1;
    }

    let mut lines = read_lines();
    if selected.line_no == 0 || selected.line_no > lines.len() {
        return 1;
    }
    lines[selected.line_no - 1] = format!("{new_ip} {new_hostname}");
    if let Err(err) = write_lines(&lines) {
        println!("{}", i18n::fmt("hosts_error", &[("error", &err.to_string())]));
        return 1;
    }

    println!(
        "{}",
        i18n::fmt(
            "hosts_edited",
            &[("ip", &new_ip), ("hostname", &new_hostname)],
        )
    );
    0
}

pub fn handle_hosts(args: &[String]) -> i32 {
    if let Some(sub) = args.first() {
        match sub.to_lowercase().as_str() {
            "list" | "-ls" | "ls" => return hosts_list(),
            "open" => return hosts_open(),
            "add" => {
                if args.len() >= 3 {
                    return hosts_add(&args[1], &args[2]);
                }
                return hosts_add_interactive();
            }
            "del" | "delete" | "rm" => return hosts_delete_interactive(),
            "edit" | "mod" => return hosts_edit_interactive(),
            _ => {
                println!("{}", i18n::msg("hosts_usage"));
                return 1;
            }
        }
    }

    let action = match interactive::select_option(
        i18n::msg("hosts_title"),
        i18n::msg("interactive_hint"),
        &[
            (
                "add".to_string(),
                i18n::msg("hosts_action_add").to_string(),
            ),
            (
                "del".to_string(),
                i18n::msg("hosts_action_del").to_string(),
            ),
            (
                "edit".to_string(),
                i18n::msg("hosts_action_edit").to_string(),
            ),
            (
                "list".to_string(),
                i18n::msg("hosts_action_list").to_string(),
            ),
            (
                "open".to_string(),
                i18n::msg("hosts_action_open").to_string(),
            ),
        ],
        None,
    ) {
        Ok(action) => action,
        Err(InteractiveExit) => return 0,
    };

    match action.as_deref() {
        Some("add") => hosts_add_interactive(),
        Some("del") => hosts_delete_interactive(),
        Some("edit") => hosts_edit_interactive(),
        Some("list") => hosts_list(),
        Some("open") => hosts_open(),
        _ => 0,
    }
}
