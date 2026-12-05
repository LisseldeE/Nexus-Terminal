use std::process::Command;

use crate::i18n;
use crate::interactive::{self, InteractiveExit};
use crate::ports::{get_listening_ports, PortInfo};
use crate::win;

pub fn kill_process_by_port(port: u16) -> i32 {
    let ports = get_listening_ports();
    let targets: Vec<PortInfo> = ports
        .into_iter()
        .filter(|p| p.port == port && p.pid != 0)
        .collect();

    if targets.is_empty() {
        println!("{}", i18n::fmt1("kill_port_not_found", &port.to_string()));
        return 1;
    }

    for target in targets {
        let pid = target.pid;
        let name = win::process_name(pid);
        match Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .output()
        {
            Ok(output) if output.status.success() => {
                println!(
                    "{}",
                    i18n::fmt(
                        "kill_success",
                        &[
                            ("", &port.to_string()),
                            ("", &name),
                            ("", &pid.to_string()),
                        ],
                    )
                );
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                println!(
                    "{}",
                    i18n::fmt(
                        "kill_failed",
                        &[("", &pid.to_string()), ("", stderr.trim())],
                    )
                );
                return 1;
            }
            Err(err) => {
                println!("{}", i18n::fmt1("kill_error", &err.to_string()));
                return 1;
            }
        }
    }

    0
}

pub fn kill_interactive() -> i32 {
    let ports = get_listening_ports();
    if ports.is_empty() {
        println!("{}", i18n::msg("kill_no_ports"));
        return 1;
    }

    let options: Vec<(String, String)> = ports
        .iter()
        .map(|p| {
            (
                p.port.to_string(),
                format!("{}  PID {}", win::process_name(p.pid), p.pid),
            )
        })
        .collect();

    let choice = match interactive::select_option(
        i18n::msg("kill_select"),
        i18n::msg("interactive_hint"),
        &options,
        None,
    ) {
        Ok(choice) => choice,
        Err(InteractiveExit) => return 0,
    };

    let Some(choice) = choice else {
        return 0;
    };
    let port = match choice.parse::<u16>() {
        Ok(port) => port,
        Err(_) => return 1,
    };

    kill_process_by_port(port)
}
