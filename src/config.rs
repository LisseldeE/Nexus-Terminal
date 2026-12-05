use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::i18n;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum CustomCommandValue {
    Detailed {
        command: String,
        #[serde(default)]
        description: String,
    },
    Simple(String),
}

impl CustomCommandValue {
    pub fn command(&self) -> &str {
        match self {
            CustomCommandValue::Detailed { command, .. } => command,
            CustomCommandValue::Simple(command) => command,
        }
    }

    pub fn description(&self) -> &str {
        match self {
            CustomCommandValue::Detailed { description, .. } => description,
            CustomCommandValue::Simple(_) => "",
        }
    }

    pub fn display(&self) -> &str {
        let description = self.description();
        if description.is_empty() {
            self.command()
        } else {
            description
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub cloudflared_path: Option<String>,
    #[serde(default)]
    pub custom_commands: HashMap<String, CustomCommandValue>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

fn default_language() -> String {
    "auto".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: default_language(),
            cloudflared_path: None,
            custom_commands: HashMap::new(),
            extra: HashMap::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".nexusterminal")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub struct ConfigManager {
    config: Config,
}

impl ConfigManager {
    pub fn new() -> Self {
        let mut manager = Self {
            config: Config::default(),
        };
        manager.load();
        manager
    }

    fn load(&mut self) {
        let path = config_file();
        if !path.exists() {
            self.create_default();
            return;
        }

        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(config) => self.config = config,
                Err(err) => {
                    eprintln!("{}", i18n::fmt1("config_error", &err.to_string()));
                }
            },
            Err(err) => {
                eprintln!("{}", i18n::fmt1("config_error", &err.to_string()));
            }
        }
    }

    fn create_default(&self) -> bool {
        if let Err(err) = fs::create_dir_all(config_dir()) {
            eprintln!("{}", i18n::fmt1("config_error", &err.to_string()));
            return false;
        }
        let text = serde_json::to_string_pretty(&Config::default()).unwrap_or_default();
        if let Err(err) = fs::write(config_file(), format!("{text}\n")) {
            eprintln!("{}", i18n::fmt1("config_error", &err.to_string()));
            return false;
        }
        true
    }

    pub fn save(&self) -> bool {
        if let Err(err) = fs::create_dir_all(config_dir()) {
            eprintln!("{}", i18n::fmt1("config_error", &err.to_string()));
            return false;
        }
        let text = serde_json::to_string_pretty(&self.config).unwrap_or_default();
        if let Err(err) = fs::write(config_file(), format!("{text}\n")) {
            eprintln!("{}", i18n::fmt1("config_error", &err.to_string()));
            return false;
        }
        true
    }

    pub fn cloudflared_path(&self) -> Option<&str> {
        self.config.cloudflared_path.as_deref()
    }

    pub fn get_custom_command(&self, prefix: &str) -> Option<&CustomCommandValue> {
        self.config.custom_commands.get(prefix)
    }

    pub fn get_all_custom_commands(&self) -> &HashMap<String, CustomCommandValue> {
        &self.config.custom_commands
    }

    pub fn add_custom_command(&mut self, prefix: &str, command: &str, description: &str) -> bool {
        self.config.custom_commands.insert(
            prefix.to_string(),
            CustomCommandValue::Detailed {
                command: command.to_string(),
                description: description.to_string(),
            },
        );
        self.save()
    }

    /// Returns None when the prefix does not exist, otherwise whether saving
    /// the updated config succeeded.
    pub fn remove_custom_command(&mut self, prefix: &str) -> Option<bool> {
        self.config.custom_commands.remove(prefix)?;
        Some(self.save())
    }
}
