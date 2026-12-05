use std::io::{self, Write};
use std::time::Duration;

use crate::i18n;
use crate::win;

const UPDATE_URL: &str = "https://lisseldee.github.io/version/nexusterminal";
const GITEE_RELEASES_URL: &str = "https://gitee.com/Lisselde_E/Nexus-Terminal/releases";
const GITHUB_RELEASES_URL: &str = "https://github.com/LisseldeE/Nexus-Terminal/releases";

fn get_latest_version() -> (Option<String>, Option<String>) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(15))
        .build();

    let response = match agent
        .get(UPDATE_URL)
        .set("User-Agent", "Nexus-Terminal")
        .call()
    {
        Ok(response) => response,
        Err(err) => return (None, Some(err.to_string())),
    };

    let body = match response.into_string() {
        Ok(body) => body.trim().to_string(),
        Err(err) => return (None, Some(err.to_string())),
    };

    if !valid_version(&body) {
        return (None, None);
    }
    (Some(body), None)
}

fn valid_version(value: &str) -> bool {
    if !value.starts_with('R') {
        return false;
    }
    let rest = &value[1..];
    !rest.is_empty()
        && rest
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch == '.')
}

fn parse_version(value: &str) -> Option<[u32; 4]> {
    let mut parts = [0u32; 4];
    let mut count = 0usize;
    for part in value.split(|ch: char| !ch.is_ascii_digit()).filter(|p| !p.is_empty()) {
        if count >= 4 {
            break;
        }
        parts[count] = part.parse().ok()?;
        count += 1;
    }
    if count == 4 {
        Some(parts)
    } else {
        None
    }
}

fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_version(remote), parse_version(current)) {
        (Some(remote), Some(current)) => remote > current,
        _ => false,
    }
}

pub fn check_update(current: &str) -> i32 {
    let releases_url = if i18n::detect_language() == "zh" {
        GITEE_RELEASES_URL
    } else {
        GITHUB_RELEASES_URL
    };

    println!();
    println!("{}", i18n::msg("renew_checking"));

    let (latest, error) = get_latest_version();
    let Some(latest) = latest else {
        let reason = error.unwrap_or_else(|| i18n::msg("renew_parse_error").to_string());
        println!("{}", i18n::fmt1("renew_failed", &reason));
        return -1;
    };

    if is_newer(&latest, current) {
        println!("{}", i18n::fmt1("renew_new_version", &latest));
        println!("{}", i18n::msg("renew_ask"));
        let _ = io::stdout().flush();

        let mut answer = String::new();
        if io::stdin().read_line(&mut answer).is_err() {
            println!();
            return 0;
        }
        let answer = answer.trim().to_lowercase();
        if answer == "y" || answer == "yes" {
            win::open_url(releases_url);
            println!("{}", i18n::msg("renew_opening"));
            return 1;
        }
        println!("{}", i18n::msg("renew_cancelled"));
        return 0;
    }

    println!("{}", i18n::msg("renew_latest"));
    0
}
