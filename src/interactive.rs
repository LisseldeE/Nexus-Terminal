use std::collections::HashMap;
use std::io::{self, IsTerminal, Write};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal;
use unicode_width::UnicodeWidthStr;

use crate::config::CustomCommandValue;
use crate::i18n;

pub struct InteractiveExit;

struct RawGuard;

impl RawGuard {
    fn new() -> Option<Self> {
        terminal::enable_raw_mode().ok().map(|_| Self)
    }
}

impl Drop for RawGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

fn clear_lines(stdout: &mut impl Write, last_lines: usize) {
    if last_lines > 0 {
        let _ = write!(stdout, "\x1b[{last_lines}A\r\x1b[J");
    }
}

fn truncate(text: &str, width: usize) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if UnicodeWidthStr::width(format!("{out}{ch}").as_str()) > width {
            break;
        }
        out.push(ch);
    }
    out
}

fn render_select(
    stdout: &mut impl Write,
    title: &str,
    subtitle: &str,
    options: &[(String, String)],
    selected: usize,
    page_size: Option<usize>,
    last_lines: usize,
    width: usize,
) -> usize {
    clear_lines(stdout, last_lines);

    let mut out = vec![
        format!("\x1b[36m{title}\x1b[0m"),
        format!("\x1b[90m{subtitle}\x1b[0m"),
        String::new(),
    ];

    let max_len = options
        .iter()
        .map(|(value, _)| UnicodeWidthStr::width(value.as_str()))
        .max()
        .unwrap_or(0);

    let use_window = page_size.is_some_and(|size| options.len() > size);
    let (start, end) = if let Some(size) = page_size.filter(|_| use_window) {
        let half = size / 2;
        let mut start = selected.saturating_sub(half);
        let mut end = (start + size).min(options.len());
        start = end.saturating_sub(size);
        end = end.max(start);
        (start, end)
    } else {
        (0, options.len())
    };

    if use_window && start > 0 {
        out.push(format!("\x1b[90m  ↑ {start}\x1b[0m"));
    }

    for (index, (value, desc)) in options.iter().enumerate().take(end).skip(start) {
        let value_width = UnicodeWidthStr::width(value.as_str());
        let pad = " ".repeat(max_len.saturating_sub(value_width) + 2);
        let desc = truncate(desc, width.saturating_sub(max_len + 4));
        if index == selected {
            out.push(format!(
                "\x1b[32m❯\x1b[0m \x1b[1;32m{value}\x1b[0m{pad}\x1b[90m{desc}\x1b[0m"
            ));
        } else {
            out.push(format!("  {value}{pad}\x1b[90m{desc}\x1b[0m"));
        }
    }

    if use_window && end < options.len() {
        out.push(format!("\x1b[90m  ↓ {}\x1b[0m", options.len() - end));
    }

    out.push(String::new());

    let _ = write!(stdout, "{}", out.join("\n"));
    let _ = stdout.flush();
    out.len() - 1
}

pub fn select_option(
    title: &str,
    subtitle: &str,
    options: &[(String, String)],
    page_size: Option<usize>,
) -> Result<Option<String>, InteractiveExit> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Ok(None);
    }

    let _guard = match RawGuard::new() {
        Some(guard) => guard,
        None => return Ok(None),
    };

    if options.is_empty() {
        return Ok(None);
    }

    let (width, _) = terminal::size().unwrap_or((80, 24));
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    let mut selected = 0usize;
    let mut last_lines =
        render_select(&mut handle, title, subtitle, options, selected, page_size, 0, width as usize);

    loop {
        let event = match event::read() {
            Ok(event) => event,
            Err(_) => {
                clear_lines(&mut handle, last_lines);
                return Ok(None);
            }
        };

        let Event::Key(key) = event else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            clear_lines(&mut handle, last_lines);
            return Err(InteractiveExit);
        }

        match key.code {
            KeyCode::Enter => {
                clear_lines(&mut handle, last_lines);
                return Ok(options.get(selected).map(|(value, _)| value.clone()));
            }
            KeyCode::Esc => {
                clear_lines(&mut handle, last_lines);
                return Ok(None);
            }
            KeyCode::Up => {
                selected = (selected + options.len() - 1) % options.len();
            }
            KeyCode::Down => {
                selected = (selected + 1) % options.len();
            }
            _ => continue,
        }

        last_lines = render_select(
            &mut handle,
            title,
            subtitle,
            options,
            selected,
            page_size,
            last_lines,
            width as usize,
        );
    }
}

pub fn prompt_input(label: &str, default: &str) -> Result<Option<String>, InteractiveExit> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Ok(None);
    }

    let _guard = match RawGuard::new() {
        Some(guard) => guard,
        None => return Ok(None),
    };

    let stdout = io::stdout();
    let mut handle = stdout.lock();
    let mut query = default.to_string();
    let mut last_lines = 0usize;

    loop {
        clear_lines(&mut handle, last_lines);
        let out = [
            format!("\x1b[36m{label}\x1b[0m"),
            String::new(),
            format!("\x1b[36m>\x1b[0m {query}"),
        ];
        let _ = write!(handle, "{}", out.join("\n"));
        let _ = handle.flush();
        last_lines = out.len() - 1;

        let event = match event::read() {
            Ok(event) => event,
            Err(_) => {
                clear_lines(&mut handle, last_lines);
                return Ok(None);
            }
        };

        let Event::Key(key) = event else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            clear_lines(&mut handle, last_lines);
            return Err(InteractiveExit);
        }

        match key.code {
            KeyCode::Enter => {
                let trimmed = query.trim();
                if !trimmed.is_empty() {
                    clear_lines(&mut handle, last_lines);
                    return Ok(Some(trimmed.to_string()));
                }
            }
            KeyCode::Esc => {
                clear_lines(&mut handle, last_lines);
                return Ok(None);
            }
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Char(ch) if ch.is_ascii() && (32..=126).contains(&(ch as u32)) => {
                query.push(ch);
            }
            _ => {}
        }
    }
}

fn build_main_options(custom_commands: &HashMap<String, CustomCommandValue>) -> Vec<(String, String)> {
    let builtin_keys = [
        "dns", "download", "hash", "hosts", "http", "install", "ip", "kill", "monitor",
        "ports", "renew", "scan", "server", "tool", "trace", "url", "version",
    ];

    let mut options: Vec<(String, String)> = builtin_keys
        .iter()
        .map(|key| {
            (
                (*key).to_string(),
                i18n::msg(&format!("cmd_desc_{key}")).to_string(),
            )
        })
        .collect();

    options.push((
        "custom".to_string(),
        i18n::msg("cmd_desc_custom").to_string(),
    ));

    let mut custom: Vec<(&String, &CustomCommandValue)> = custom_commands.iter().collect();
    custom.sort_by(|a, b| a.0.cmp(b.0));
    for (prefix, data) in custom {
        options.push((
            prefix.clone(),
            format!("[{}] {}", i18n::msg("interactive_custom"), data.display()),
        ));
    }

    options.push(("help".to_string(), i18n::msg("cmd_desc_help").to_string()));
    options.push(("exit".to_string(), i18n::msg("cmd_desc_exit").to_string()));
    options
}

fn handle_url() -> Result<Option<String>, InteractiveExit> {
    let proto = select_option(
        i18n::msg("url_select_protocol"),
        i18n::msg("interactive_hint"),
        &[
            ("v4".to_string(), i18n::msg("url_ipv4").to_string()),
            ("v6".to_string(), i18n::msg("url_ipv6").to_string()),
        ],
        None,
    )?;

    let Some(proto) = proto else {
        return Ok(None);
    };

    let port = prompt_input(i18n::msg("url_input_port"), "")?;
    Ok(port.map(|port| format!("url -{proto} {port}")))
}

fn handle_server() -> Result<Option<String>, InteractiveExit> {
    let port = prompt_input(i18n::msg("server_input_port"), "")?;
    Ok(port.map(|port| format!("server {port}")))
}

fn handle_custom(
    custom_commands: &HashMap<String, CustomCommandValue>,
) -> Result<Option<String>, InteractiveExit> {
    let action = select_option(
        i18n::msg("custom_select_action"),
        i18n::msg("interactive_hint"),
        &[
            (
                "wizard".to_string(),
                i18n::msg("custom_action_wizard").to_string(),
            ),
            (
                "list".to_string(),
                i18n::msg("custom_action_list").to_string(),
            ),
            (
                "remove".to_string(),
                i18n::msg("custom_action_remove").to_string(),
            ),
        ],
        None,
    )?;

    let Some(action) = action else {
        return Ok(None);
    };

    if action == "wizard" {
        return Ok(Some("c".to_string()));
    }
    if action == "list" {
        return Ok(Some("c -ls".to_string()));
    }
    if custom_commands.is_empty() {
        return Ok(Some("c -rm".to_string()));
    }

    let options: Vec<(String, String)> = custom_commands
        .iter()
        .map(|(prefix, data)| (prefix.clone(), data.display().to_string()))
        .collect();

    let target = select_option(
        i18n::msg("custom_select_remove"),
        i18n::msg("interactive_hint"),
        &options,
        None,
    )?;

    Ok(target.map(|target| format!("c -rm {target}")))
}

fn handle_install() -> Result<Option<String>, InteractiveExit> {
    let target = select_option(
        i18n::msg("install_select"),
        i18n::msg("interactive_hint"),
        &[("cf".to_string(), i18n::msg("install_desc_cf").to_string())],
        None,
    )?;

    Ok(target.map(|target| format!("install {target}")))
}

fn handle_download() -> Result<Option<String>, InteractiveExit> {
    let url = prompt_input("URL:", "")?;
    Ok(url.map(|url| format!("download {url}")))
}

fn handle_trace() -> Result<Option<String>, InteractiveExit> {
    let host = prompt_input("Host/IP:", "")?;
    Ok(host.map(|host| format!("trace {host}")))
}

pub fn run_interactive(
    version: &str,
    custom_commands: &HashMap<String, CustomCommandValue>,
) -> Result<Option<String>, InteractiveExit> {
    let main_options = build_main_options(custom_commands);

    let choice = select_option(
        &i18n::fmt1("interactive_title", version),
        i18n::msg("interactive_hint"),
        &main_options,
        None,
    )?;

    let Some(choice) = choice else {
        return Ok(None);
    };

    let simple_commands = [
        "url", "server", "custom", "install", "ip", "ports", "kill", "download", "monitor",
        "tool", "renew", "hash", "hosts", "http", "dns", "scan", "trace", "help", "version",
        "exit",
    ];

    if !simple_commands.contains(&choice.as_str()) {
        return Ok(Some(choice));
    }

    match choice.as_str() {
        "exit" => Err(InteractiveExit),
        "url" => handle_url(),
        "server" => handle_server(),
        "custom" => handle_custom(custom_commands),
        "install" => handle_install(),
        "download" => handle_download(),
        "trace" => handle_trace(),
        "tool" => Ok(Some("tool".to_string())),
        "hosts" => Ok(Some("hosts".to_string())),
        "dns" => Ok(Some("dns".to_string())),
        "scan" => Ok(Some("scan".to_string())),
        "http" => Ok(Some("http".to_string())),
        other => Ok(Some(other.to_string())),
    }
}
