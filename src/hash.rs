use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::i18n;
use crate::interactive::{self, InteractiveExit};

fn calculate_hashes(path: &Path) -> std::io::Result<(String, String, String)> {
    let mut file = File::open(path)?;
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    let mut buffer = [0u8; 65536];

    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        md5.update(&buffer[..read]);
        sha1.update(&buffer[..read]);
        sha256.update(&buffer[..read]);
    }

    Ok((
        format!("{:x}", md5.finalize()),
        format!("{:x}", sha1.finalize()),
        format!("{:x}", sha256.finalize()),
    ))
}

pub fn hash_file(filepath: &str) -> i32 {
    let path = if Path::new(filepath).is_absolute() {
        PathBuf::from(filepath)
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(filepath)
    };

    if !path.is_file() {
        println!("{}", i18n::fmt1("hash_file_not_found", filepath));
        return 1;
    }

    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(filepath);

    let (md5, sha1, sha256) = match calculate_hashes(&path) {
        Ok(values) => values,
        Err(err) => {
            println!("{}", i18n::fmt1("hash_error", &err.to_string()));
            return 1;
        }
    };

    println!();
    println!("{}", i18n::msg("hash_separator"));
    println!("{}", i18n::fmt("hash_header", &[("name", filename)]));
    println!("{}", i18n::msg("hash_separator"));
    println!("{}", i18n::fmt("hash_md5", &[("hash", &md5)]));
    println!("{}", i18n::fmt("hash_sha1", &[("hash", &sha1)]));
    println!("{}", i18n::fmt("hash_sha256", &[("hash", &sha256)]));
    println!("{}", i18n::msg("hash_separator"));
    println!();
    0
}

pub fn hash_interactive() -> i32 {
    let mut files: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    files.push(name.to_string());
                }
            }
        }
    }

    if files.is_empty() {
        println!("{}", i18n::msg("hash_no_files"));
        return 1;
    }

    files.sort();

    let options: Vec<(String, String)> = files
        .iter()
        .map(|file| (file.clone(), String::new()))
        .collect();

    let choice = match interactive::select_option(
        i18n::msg("hash_select_file"),
        i18n::msg("interactive_hint"),
        &options,
        None,
    ) {
        Ok(choice) => choice,
        Err(InteractiveExit) => return 0,
    };

    match choice {
        Some(file) => hash_file(&file),
        None => 0,
    }
}
