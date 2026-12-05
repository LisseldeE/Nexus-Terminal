use std::io::Read;
use std::time::{Duration, Instant};

use crate::i18n;
use crate::interactive::{self, InteractiveExit};
use crate::util;

fn truncate_body(text: &str) -> (String, bool, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let mut truncated = false;

    let mut selected: Vec<&str> = lines.clone();
    if total > 20 {
        selected.truncate(20);
        truncated = true;
    }

    let mut out = selected.join("\n");
    if out.chars().count() > 2000 {
        out = out.chars().take(2000).collect();
        truncated = true;
    }

    (out, truncated, total)
}

pub fn http_request(url: &str) -> i32 {
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("http://{url}")
    };

    println!();
    println!("{}", i18n::fmt("http_connecting", &[("url", &url)]));

    let started = Instant::now();
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(15))
        .build();

    let result = agent
        .get(&url)
        .set(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .call();

    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::Status(code, response)) => {
            println!(
                "{}",
                i18n::fmt(
                    "http_error",
                    &[("error", &format!("{} {}", code, response.status_text()))],
                )
            );
            println!();
            return 1;
        }
        Err(err) => {
            println!("{}", i18n::fmt("http_error", &[("error", &err.to_string())]));
            println!();
            return 1;
        }
    };

    let elapsed = started.elapsed().as_secs_f64();
    let status = response.status();
    let reason = response.status_text().to_string();
    let headers: Vec<(String, String)> = response
        .headers_names()
        .into_iter()
        .map(|name| {
            let value = response
                .header(&name)
                .unwrap_or("<binary>")
                .to_string();
            (name, value)
        })
        .collect();
    let content_type = response
        .header("Content-Type")
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut body = Vec::new();
    if let Err(err) = response.into_reader().read_to_end(&mut body) {
        println!("{}", i18n::fmt("http_error", &[("error", &err.to_string())]));
        println!();
        return 1;
    }
    let size = body.len();

    println!("{}", i18n::msg("http_separator"));
    println!("  {}:  {} {}", i18n::msg("http_status"), status, reason);
    println!("  {}:    {elapsed:.3}s", i18n::msg("http_time"));
    println!("  {}:    {}", i18n::msg("http_size"), util::format_size(size as f64));
    println!();

    println!("  {}:", i18n::msg("http_headers"));
    for (name, value) in &headers {
        println!("    {name}: {value}");
    }
    println!();

    if content_type.contains("text")
        || content_type.contains("json")
        || content_type.contains("xml")
    {
        let body_text = match String::from_utf8(body) {
            Ok(text) => text,
            Err(err) => err
                .into_bytes()
                .iter()
                .map(|byte| *byte as char)
                .collect::<String>(),
        };

        let (preview, truncated, total_lines) = truncate_body(&body_text);
        println!("  {}:", i18n::msg("http_body"));
        println!();
        for line in preview.lines() {
            let line = if line.chars().count() > 200 {
                let mut truncated_line: String = line.chars().take(197).collect();
                truncated_line.push_str("...");
                truncated_line
            } else {
                line.to_string()
            };
            println!("    {line}");
        }
        if truncated {
            let more = total_lines.saturating_sub(20);
            println!(
                "    ... ({})",
                i18n::fmt("http_more_lines", &[("n", &more.to_string())])
            );
        }
        println!();
    }

    println!("{}", i18n::msg("http_separator"));
    println!();
    0
}

pub fn handle_http(args: &[String]) -> i32 {
    if let Some(url) = args.first() {
        return http_request(url);
    }

    match interactive::prompt_input("URL:", "") {
        Ok(Some(url)) => http_request(&url),
        Ok(None) => 0,
        Err(InteractiveExit) => 0,
    }
}
