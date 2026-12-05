use std::io::Write;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessesToUpdate, System};

use crate::i18n;
use crate::interactive::{self, InteractiveExit};
use crate::ports::{get_listening_ports, PortInfo};
use crate::util;
use crate::win;

static MONITOR_STOP: AtomicBool = AtomicBool::new(false);

fn find_pid_by_port(port: u16) -> Option<u32> {
    get_listening_ports()
        .into_iter()
        .find(|p| p.port == port)
        .map(|p| p.pid)
}

fn connection_count(pid: u32) -> u32 {
    let output = match Command::new("netstat").arg("-ano").output() {
        Ok(output) => output,
        Err(_) => return 0,
    };

    let text = String::from_utf8_lossy(&output.stdout);
    let mut count = 0u32;
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 5
            && parts[parts.len() - 1].parse::<u32>().ok() == Some(pid)
            && line.to_uppercase().contains("ESTABLISHED")
        {
            count += 1;
        }
    }
    count
}

pub fn monitor_process(port: u16) -> i32 {
    let Some(pid) = find_pid_by_port(port) else {
        println!("{}", i18n::fmt("monitor_port_not_found", &[("port", &port.to_string())]));
        return 1;
    };

    let proc_name = win::process_name(pid);
    let mut system = System::new_all();
    let pid_key = Pid::from_u32(pid);

    let Some(process) = system.process(pid_key) else {
        println!("{}", i18n::fmt("monitor_process_not_found", &[("pid", &pid.to_string())]));
        return 1;
    };

    let num_cpus = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1) as f32;
    let total_memory = system.total_memory();

    let mut prev_read = process.disk_usage().total_read_bytes;
    let mut prev_write = process.disk_usage().total_written_bytes;
    let mut prev_time = Instant::now();
    let mut first_frame = true;

    MONITOR_STOP.store(false, Ordering::SeqCst);
    let _ = ctrlc::set_handler(|| {
        MONITOR_STOP.store(true, Ordering::SeqCst);
    });

    loop {
        std::thread::sleep(Duration::from_secs(1));
        if MONITOR_STOP.load(Ordering::SeqCst) {
            break;
        }

        let now = Instant::now();
        let elapsed = now.duration_since(prev_time).as_secs_f64().max(0.001);

        system.refresh_processes(ProcessesToUpdate::All, true);

        let Some(process) = system.process(pid_key) else {
            print!("\x1b[J");
            println!(
                "{}",
                i18n::fmt(
                    "monitor_process_exited",
                    &[("name", &proc_name), ("pid", &pid.to_string())],
                )
            );
            return 0;
        };

        let cpu_percent = (process.cpu_usage() / num_cpus).clamp(0.0, 100.0);
        let memory_bytes = process.memory();
        let disk = process.disk_usage();
        let read_bytes = disk.total_read_bytes;
        let write_bytes = disk.total_written_bytes;
        let read_speed = read_bytes.saturating_sub(prev_read) as f64 / elapsed;
        let write_speed = write_bytes.saturating_sub(prev_write) as f64 / elapsed;
        let threads = win::thread_count(pid);

        let memory = util::format_memory(memory_bytes);
        let memory_percent = if total_memory > 0 {
            memory_bytes as f64 / total_memory as f64 * 100.0
        } else {
            0.0
        };

        let lines = [
            i18n::fmt(
                "monitor_header",
                &[
                    ("name", &proc_name),
                    ("pid", &pid.to_string()),
                    ("port", &port.to_string()),
                ],
            ),
            i18n::msg("monitor_separator").to_string(),
            i18n::fmt("monitor_cpu", &[("percent", &format!("{cpu_percent:.1}"))]),
            i18n::fmt(
                "monitor_memory",
                &[
                    ("mem", &memory),
                    ("percent", &format!("{memory_percent:.1}")),
                ],
            ),
            i18n::fmt(
                "monitor_network",
                &[
                    ("down", &util::format_speed(read_speed)),
                    ("up", &util::format_speed(write_speed)),
                ],
            ),
            i18n::fmt("monitor_threads", &[("n", &threads.to_string())]),
            i18n::fmt("monitor_handles", &[("n", &win::handle_count(pid).to_string())]),
            i18n::fmt(
                "monitor_connections",
                &[("n", &connection_count(pid).to_string())],
            ),
            i18n::msg("monitor_separator").to_string(),
            i18n::msg("monitor_footer").to_string(),
        ];

        if !first_frame {
            print!("\x1b[{}A\r\x1b[J", lines.len());
        }
        first_frame = false;

        for line in &lines {
            println!("{line}");
        }
        let _ = std::io::stdout().flush();

        prev_read = read_bytes;
        prev_write = write_bytes;
        prev_time = now;
    }

    if !first_frame {
        print!("\x1b[{}A\r\x1b[J", 10);
        let _ = std::io::stdout().flush();
    }
    0
}

pub fn monitor_interactive() -> i32 {
    let ports = get_listening_ports();
    if ports.is_empty() {
        println!("{}", i18n::msg("monitor_no_ports"));
        return 1;
    }

    let options: Vec<(String, String)> = ports
        .iter()
        .map(|p: &PortInfo| {
            (
                p.port.to_string(),
                format!("{}  {}  PID {}", p.port, win::process_name(p.pid), p.pid),
            )
        })
        .collect();

    let choice = match interactive::select_option(
        i18n::msg("monitor_select_port"),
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
    match choice.parse::<u16>() {
        Ok(port) => monitor_process(port),
        Err(_) => 0,
    }
}
