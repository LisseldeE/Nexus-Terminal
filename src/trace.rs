use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use crate::i18n;

pub fn trace_route(host: &str) -> i32 {
    println!();
    println!("{}", i18n::fmt("trace_header", &[("host", host)]));
    println!();

    let mut child = match Command::new("tracert")
        .args(["-d", host])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            println!("{}", i18n::msg("trace_not_found"));
            return 1;
        }
        Err(err) => {
            println!("{}", i18n::fmt1("trace_error", &err.to_string()));
            return 1;
        }
    };

    let stderr = child.stderr.take();
    let stderr_thread = stderr.map(|stream| {
        std::thread::spawn(move || {
            let reader = BufReader::new(stream);
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            for line in reader.lines().map_while(Result::ok) {
                let _ = writeln!(handle, "{line}");
                let _ = handle.flush();
            }
        })
    });

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        let out = std::io::stdout();
        let mut handle = out.lock();
        for line in reader.lines().map_while(Result::ok) {
            let _ = writeln!(handle, "{line}");
            let _ = handle.flush();
        }
    }

    let _ = child.wait();
    if let Some(thread) = stderr_thread {
        let _ = thread.join();
    }

    println!();
    0
}
