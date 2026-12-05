mod cloudflared;
mod config;
mod console;
mod dns;
mod downloader;
mod hash;
mod hosts;
mod http;
mod i18n;
mod interactive;
mod kill;
mod monitor;
mod network;
mod ports;
mod renew;
mod scan;
mod server;
mod tool;
mod trace;
mod util;
mod win;
mod wizard;

use std::process::Command;

use config::ConfigManager;
use i18n::{fmt1, msg};

const VERSION: &str = "R1.3.3.0";

fn print_help() {
    println!("\n{}", msg("help_title"));
    println!("{}\n", msg("help_usage"));
    println!("{}", msg("help_modes"));
    for key in [
        "help_u", "help_v6", "help_url", "help_server", "help_c", "help_ls", "help_rm",
        "help_install", "help_ip", "help_ports", "help_kill", "help_download", "help_dns",
        "help_tool", "help_renew", "help_scan", "help_monitor", "help_hash", "help_http",
        "help_trace", "help_hosts", "help_help", "help_version", "help_custom",
    ] {
        println!("{}", msg(key));
    }
    println!();
}

fn check_and_run_tunnel(url: &str) -> i32 {
    let config = ConfigManager::new();
    let cf_path = config.cloudflared_path().map(str::to_string);

    if cloudflared::check_cloudflared(cf_path.as_deref()) {
        return cloudflared::run_tunnel(url, cf_path.as_deref());
    }

    if !cloudflared::ensure_cloudflared(cf_path.as_deref()) {
        println!("{}", msg("cloudflared_hint"));
        println!("{}", msg("cloudflared_url"));
        println!("{}", msg("cloudflared_path_hint"));
        return 1;
    }

    println!("{}", msg("cf_re_executing"));
    cloudflared::run_tunnel(url, cf_path.as_deref())
}

fn handle_tunnel(args: &[String]) -> i32 {
    let mut protocol: Option<char> = None;
    let mut target: Option<String> = None;

    for arg in args {
        match arg.as_str() {
            "-v4" => protocol = Some('4'),
            "-v6" => protocol = Some('6'),
            value if !value.starts_with('-') && target.is_none() => {
                target = Some(value.to_string())
            }
            value => {
                println!("{}", fmt1("unknown_arg", value));
                return 1;
            }
        }
    }

    let Some(target) = target else {
        println!("{}", msg("port_missing"));
        return 1;
    };

    if target.contains("://") {
        return check_and_run_tunnel(&target);
    }

    let port: u16 = match target.parse() {
        Ok(port) if port >= 1 => port,
        _ => {
            println!("{}", msg("port_invalid"));
            return 1;
        }
    };

    let url = if protocol == Some('6') {
        format!("http://[::1]:{port}")
    } else {
        format!("http://127.0.0.1:{port}")
    };

    check_and_run_tunnel(&url)
}

fn handle_server(args: &[String]) -> i32 {
    let mut port_str: Option<String> = None;

    for arg in args {
        if arg == "-http" {
            continue;
        }
        if !arg.starts_with('-') && port_str.is_none() {
            port_str = Some(arg.clone());
        } else {
            println!("{}", fmt1("unknown_arg", arg));
            return 1;
        }
    }

    let Some(port_str) = port_str else {
        println!("{}", msg("server_port_missing"));
        return 1;
    };

    let port: u16 = match port_str.parse() {
        Ok(port) if port >= 1 => port,
        _ => {
            println!("{}", msg("port_invalid"));
            return 1;
        }
    };

    server::start_server(port)
}

fn handle_custom(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-ls") {
        wizard::list_custom_commands();
        return 0;
    }

    if let Some(index) = args.iter().position(|arg| arg == "-rm") {
        if let Some(prefix) = args.get(index + 1) {
            return wizard::remove_custom_command(prefix);
        }
        return wizard::remove_custom_command_interactive();
    }

    if let Some(arg) = args.iter().find(|arg| arg.starts_with('-')) {
        println!("{}", fmt1("unknown_arg", arg));
        return 1;
    }

    wizard::run_wizard();
    0
}

fn handle_install(args: &[String]) -> i32 {
    match args.first().map(|value| value.to_lowercase()) {
        Some(value) if value == "cf" || value == "u" => {}
        _ => {
            println!("{}", msg("install_usage"));
            return 1;
        }
    }

    let config = ConfigManager::new();
    let cf_path = config.cloudflared_path().map(str::to_string);

    if cloudflared::check_cloudflared(cf_path.as_deref()) {
        let binary = cf_path
            .as_deref()
            .filter(|path| std::path::Path::new(path).is_file())
            .unwrap_or("cloudflared");
        match cloudflared::get_cloudflared_version(binary) {
            Some(version) => println!("{}", fmt1("install_already_exists_version", &version)),
            None => println!("{}", msg("install_already_exists")),
        }
        return 0;
    }

    println!("{}", msg("install_starting"));

    match cloudflared::download_and_extract_cf() {
        Ok(download) => {
            if cloudflared::install_cf(&download.exe_path) {
                println!("{}", msg("install_success"));
                0
            } else {
                println!("{}", msg("install_failed"));
                1
            }
        }
        Err(err) => {
            println!("{}", fmt1("cf_download_failed", &err.to_string()));
            1
        }
    }
}

fn handle_ip() -> i32 {
    let info = network::get_network_info();
    let lines = network::format_network_info(&info);
    println!();
    for line in lines {
        println!("{line}");
    }
    0
}

fn handle_ports() -> i32 {
    let ports = ports::get_listening_ports();
    println!();
    println!("{}", msg("ports_header"));
    for line in ports::format_ports(&ports) {
        println!("{line}");
    }
    0
}

fn handle_kill(args: &[String]) -> i32 {
    if let Some(port) = args.first() {
        return match port.parse::<u16>() {
            Ok(port) if port >= 1 => kill::kill_process_by_port(port),
            _ => {
                println!("{}", msg("port_invalid"));
                1
            }
        };
    }
    kill::kill_interactive()
}

fn handle_download(args: &[String]) -> i32 {
    let Some(url) = args.first() else {
        println!("{}", msg("download_missing_url"));
        println!("{}", msg("download_usage"));
        return 1;
    };

    match downloader::download_file(url) {
        Some(_) => 0,
        None => 1,
    }
}

fn handle_monitor(args: &[String]) -> i32 {
    if let Some(port) = args.first() {
        return match port.parse::<u16>() {
            Ok(port) if port >= 1 => monitor::monitor_process(port),
            _ => {
                println!("{}", msg("monitor_usage"));
                1
            }
        };
    }
    monitor::monitor_interactive()
}

fn handle_hash(args: &[String]) -> i32 {
    match args.first() {
        Some(path) => hash::hash_file(path),
        None => hash::hash_interactive(),
    }
}

fn handle_trace(args: &[String]) -> i32 {
    match args.first() {
        Some(host) => trace::trace_route(host),
        None => {
            println!("{}", msg("trace_usage"));
            1
        }
    }
}

fn custom_command(mode: &str) -> Option<i32> {
    let lookup = mode
        .strip_prefix("--")
        .filter(|rest| !rest.is_empty())
        .unwrap_or(mode);
    let config = ConfigManager::new();

    let entry = config
        .get_all_custom_commands()
        .iter()
        .find(|(prefix, _)| prefix.to_lowercase() == lookup.to_lowercase())
        .map(|(_, value)| value);

    let entry = entry?;
    let command = entry.command().to_string();
    println!("{}", fmt1("custom_executing", &command));
    let _ = Command::new("cmd").args(["/C", &command]).status();
    Some(0)
}

fn dispatch(mode: &str, args: &[String]) -> i32 {
    let lower = mode.to_lowercase();

    match lower.as_str() {
        "help" | "h" => {
            print_help();
            0
        }
        "version" | "v" => {
            println!("{}", fmt1("version_info", VERSION));
            println!("{}", msg("copyright"));
            0
        }
        "u" | "url" => handle_tunnel(args),
        "server" | "s" => handle_server(args),
        "c" => handle_custom(args),
        "install" => handle_install(args),
        "ip" => handle_ip(),
        "ports" => handle_ports(),
        "kill" => handle_kill(args),
        "download" => handle_download(args),
        "tool" => tool::handle_tool_command(args),
        "renew" => renew::check_update(VERSION),
        "monitor" => handle_monitor(args),
        "hash" => handle_hash(args),
        "trace" => handle_trace(args),
        "hosts" => hosts::handle_hosts(args),
        "dns" => dns::handle_dns(args),
        "scan" => scan::handle_scan(args),
        "http" => http::handle_http(args),
        _ => {
            if let Some(code) = custom_command(mode) {
                return code;
            }
            println!("{}", fmt1("unknown_mode", mode));
            1
        }
    }
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().collect();

    if args.len() == 1 {
        let config = ConfigManager::new();
        let custom = config.get_all_custom_commands().clone();

        match interactive::run_interactive(VERSION, &custom) {
            Ok(Some(command)) => {
                let mut parts = command.split_whitespace();
                let first = parts.next().unwrap_or("").to_string();
                let rest: Vec<String> = parts.map(str::to_string).collect();
                return dispatch(&first, &rest);
            }
            Ok(None) => {
                print_help();
                return 0;
            }
            Err(_) => return 0,
        }
    }

    let first = args[1].clone();
    let rest: Vec<String> = args[2..].to_vec();
    dispatch(&first, &rest)
}

fn main() {
    console::setup();
    std::process::exit(run());
}
