use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};

use crate::i18n;
use crate::util;

const CF_INSTALL_DIR: &str = r"C:\Windows\System32";
const CF_EXE_NAME: &str = "cloudflared.exe";
static TUNNEL_STOP: AtomicBool = AtomicBool::new(false);

pub struct CfDownload {
    pub _temp_dir: tempfile::TempDir,
    pub exe_path: PathBuf,
}

fn cf_download_url() -> &'static str {
    if i18n::detect_language() == "zh" {
        "https://gitee.com/Lisselde_E/Nexus-Terminal/releases/download/plugins/cloudflared.zip"
    } else {
        "https://github.com/LisseldeE/Nexus-Terminal/releases/download/plugins/cloudflared.zip"
    }
}

pub fn check_cloudflared(path: Option<&str>) -> bool {
    if let Some(path) = path {
        if Path::new(path).is_file() {
            return true;
        }
    }
    which::which("cloudflared").is_ok()
}

pub fn get_cloudflared_version(binary: &str) -> Option<String> {
    let output = Command::new(binary).arg("version").output().ok()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let mut digits = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            digits.push(ch);
        } else if !digits.is_empty() {
            if let Some(version) = normalize_version(&digits) {
                return Some(version);
            }
            digits.clear();
        }
    }
    normalize_version(&digits)
}

fn normalize_version(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches('.');
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() >= 3 && parts.iter().all(|part| !part.is_empty()) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn run_tunnel(url: &str, cloudflared_path: Option<&str>) -> i32 {
    let binary = cloudflared_path
        .filter(|path| Path::new(path).is_file())
        .unwrap_or("cloudflared");

    println!("{}", i18n::msg("tunnel_starting"));

    let mut child = match Command::new(binary).args(["tunnel", "--url", url]).spawn() {
        Ok(child) => child,
        Err(err) => {
            eprintln!("{err}");
            return 1;
        }
    };

    let _ = ctrlc::set_handler(|| {
        TUNNEL_STOP.store(true, Ordering::SeqCst);
    });

    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().unwrap_or(0),
            Ok(None) => {}
            Err(err) => {
                eprintln!("{err}");
                let _ = child.kill();
                return 1;
            }
        }

        if TUNNEL_STOP.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            println!("{}", i18n::msg("tunnel_stopped"));
            return 0;
        }

        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn download_and_extract_cf() -> Result<CfDownload> {
    let temp_dir = tempfile::tempdir().context("create temp dir")?;
    let zip_path = temp_dir.path().join("cloudflared.zip");

    println!("{}", i18n::msg("cf_downloading"));

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .build();
    let response = agent
        .get(cf_download_url())
        .set("User-Agent", "Nexus-Terminal")
        .call()
        .context("download cloudflared")?;

    let total = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok());
    let mut reader = response.into_reader();
    let mut file = File::create(&zip_path)?;
    let mut downloaded = 0u64;
    let mut buffer = [0u8; 65536];
    let mut last_percent = 101u32;

    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
        downloaded += read as u64;
        if let Some(total) = total.filter(|total| *total > 0) {
            let percent = ((downloaded * 100) / total).min(100) as u32;
            if percent != last_percent {
                last_percent = percent;
                print!(
                    "\r  [{}] {percent}%",
                    util::progress_bar(percent, 30)
                );
                let _ = std::io::stdout().flush();
                if percent >= 100 {
                    println!();
                }
            }
        }
    }
    file.flush()?;
    drop(file);

    println!("{}", i18n::msg("cf_extracting"));

    let archive_file = File::open(&zip_path)?;
    let mut archive = zip::ZipArchive::new(archive_file)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let output_path = temp_dir.path().join(relative);

        if entry.is_dir() {
            fs::create_dir_all(&output_path)?;
            continue;
        }

        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::create(&output_path)?;
        std::io::copy(&mut entry, &mut output)?;
    }

    let exe_path = walkdir::WalkDir::new(temp_dir.path())
        .into_iter()
        .filter_map(|entry| entry.ok())
        .find(|entry| entry.file_name() == std::ffi::OsStr::new(CF_EXE_NAME))
        .map(|entry| entry.into_path())
        .ok_or_else(|| anyhow!("cloudflared.exe not found in archive"))?;

    Ok(CfDownload {
        _temp_dir: temp_dir,
        exe_path,
    })
}

fn install_elevated(exe_path: &Path, target: &Path) -> bool {
    println!("{}", i18n::msg("cf_uac_prompt"));

    let bat_path = std::env::temp_dir().join("nt_install_cf.bat");
    let content = format!(
        "@echo off\r\ncopy /Y \"{}\" \"{}\"\r\n",
        exe_path.display(),
        target.display()
    );
    if fs::write(&bat_path, content).is_err() {
        return false;
    }

    let script = format!(
        "Start-Process cmd -ArgumentList '/c \"{}\"' -Verb RunAs -Wait",
        bat_path.display()
    );

    let _ = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output();

    target.exists()
}

pub fn install_cf(exe_path: &Path) -> bool {
    println!("{}", i18n::msg("cf_installing"));
    let target = Path::new(CF_INSTALL_DIR).join(CF_EXE_NAME);

    if fs::copy(exe_path, &target).is_ok() {
        return true;
    }

    install_elevated(exe_path, &target)
}

pub fn ensure_cloudflared(config_path: Option<&str>) -> bool {
    if check_cloudflared(config_path) {
        return true;
    }

    println!("{}", i18n::msg("cf_not_found"));
    print!("{}", i18n::msg("cf_download_prompt"));
    let _ = std::io::stdout().flush();

    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    let answer = answer.trim().to_lowercase();
    if answer != "y" && answer != "yes" {
        return false;
    }

    match download_and_extract_cf() {
        Ok(download) => {
            if !install_cf(&download.exe_path) {
                println!("{}", i18n::msg("cf_install_failed"));
                return false;
            }
            println!("{}", i18n::msg("cf_install_success"));
            check_cloudflared(None)
        }
        Err(err) => {
            println!("{}", i18n::fmt1("cf_download_failed", &err.to_string()));
            false
        }
    }
}
