use std::io::{self, Write};

use crate::config::ConfigManager;
use crate::i18n;

const RESERVED_PREFIXES: [&str; 18] = [
    "help", "url", "version", "u", "c", "install", "ip", "server", "s", "ports", "kill",
    "download", "tool", "renew", "monitor", "hash", "trace", "help",
];

fn read_input(prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() {
        return None;
    }
    Some(line.trim().to_string())
}

fn valid_prefix(prefix: &str) -> bool {
    !prefix.is_empty()
        && prefix
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

pub fn run_wizard() {
    let prefix = match read_input(i18n::msg("wizard_prefix_prompt")) {
        Some(prefix) => prefix,
        None => return,
    };

    if prefix.is_empty() {
        println!("{}", i18n::msg("wizard_prefix_empty"));
        return;
    }
    if !valid_prefix(&prefix) {
        println!("{}", i18n::msg("wizard_prefix_invalid"));
        return;
    }
    if RESERVED_PREFIXES.contains(&prefix.as_str()) {
        println!("{}", i18n::fmt1("wizard_prefix_reserved", &prefix));
        return;
    }

    let mut config = ConfigManager::new();
    if config.get_custom_command(&prefix).is_some() {
        println!("{}", i18n::fmt1("wizard_prefix_exists", &prefix));
        return;
    }

    let command = match read_input(i18n::msg("wizard_command_prompt")) {
        Some(command) => command,
        None => return,
    };
    if command.is_empty() {
        println!("{}", i18n::msg("wizard_command_empty"));
        return;
    }

    let description = read_input(i18n::msg("wizard_desc_prompt")).unwrap_or_default();

    if config.add_custom_command(&prefix, &command, &description) {
        println!("{}", i18n::fmt1("wizard_added", &prefix));
    }
}

pub fn list_custom_commands() {
    let config = ConfigManager::new();
    let commands = config.get_all_custom_commands();

    println!("{}", i18n::msg("wizard_list_header"));
    if commands.is_empty() {
        println!("{}", i18n::msg("wizard_list_empty"));
        return;
    }

    let mut entries: Vec<(&String, &crate::config::CustomCommandValue)> =
        commands.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));

    for (prefix, data) in entries {
        println!("  {prefix:<18} {}", data.display());
    }
}

pub fn remove_custom_command(prefix: &str) -> i32 {
    let mut config = ConfigManager::new();
    match config.remove_custom_command(prefix) {
        None => {
            println!("{}", i18n::fmt1("wizard_rm_not_found", prefix));
            1
        }
        Some(true) => {
            println!("{}", i18n::fmt1("wizard_rm_success", prefix));
            0
        }
        Some(false) => 1,
    }
}

pub fn remove_custom_command_interactive() -> i32 {
    let prefix = match read_input(i18n::msg("wizard_rm_prompt")) {
        Some(prefix) => prefix,
        None => return 1,
    };
    if prefix.is_empty() {
        println!("{}", i18n::msg("wizard_rm_empty"));
        return 1;
    }
    remove_custom_command(&prefix)
}
