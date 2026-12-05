use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::i18n;
use crate::util;

static CANCEL: AtomicBool = AtomicBool::new(false);

struct RemoteInfo {
    size: Option<u64>,
    supports_range: bool,
    final_url: String,
    filename: Option<String>,
}

fn filename_from_disposition(value: &str) -> Option<String> {
    let lower = value.to_lowercase();
    let index = lower.find("filename=")?;
    let rest = value[index + "filename=".len()..].trim_start_matches('"');
    let end = rest
        .find(|ch| ch == '"' || ch == ';')
        .unwrap_or(rest.len());
    let name = rest[..end].trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn filename_from_url(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let last = parsed.path_segments()?.last()?;
    let last = Path::new(last).file_name()?.to_str()?;
    if last.is_empty() || last == "/" {
        None
    } else {
        Some(last.to_string())
    }
}

fn probe(agent: &ureq::Agent, url: &str) -> RemoteInfo {
    match agent
        .head(url)
        .set("User-Agent", "Nexus-Terminal")
        .call()
    {
        Ok(response) => {
            let size = response
                .header("Content-Length")
                .and_then(|value| value.parse::<u64>().ok());
            let supports_range = response
                .header("Accept-Ranges")
                .map(|value| value.to_ascii_lowercase().contains("bytes"))
                .unwrap_or(false);
            let filename = response
                .header("Content-Disposition")
                .and_then(filename_from_disposition);
            RemoteInfo {
                size,
                supports_range,
                final_url: response.get_url().to_string(),
                filename,
            }
        }
        Err(_) => RemoteInfo {
            size: None,
            supports_range: false,
            final_url: url.to_string(),
            filename: None,
        },
    }
}

fn print_progress(percent: u32) {
    print!("\r  [{}] {percent}%", util::progress_bar(percent, 30));
    let _ = std::io::stdout().flush();
    if percent >= 100 {
        println!();
    }
}

fn download_single(agent: &ureq::Agent, url: &str, path: &Path) -> Result<(), String> {
    println!("{}", i18n::msg("download_single_mode"));

    let response = agent
        .get(url)
        .set("User-Agent", "Nexus-Terminal")
        .call()
        .map_err(|err| err.to_string())?;

    let total = response
        .header("Content-Length")
        .and_then(|value| value.parse::<u64>().ok());
    let mut reader = response.into_reader();
    let mut file = File::create(path).map_err(|err| err.to_string())?;
    let mut buffer = [0u8; 65536];
    let mut downloaded = 0u64;
    let mut last_percent = 101u32;

    loop {
        if CANCEL.load(Ordering::SeqCst) {
            drop(file);
            let _ = fs::remove_file(path);
            return Err("cancelled".to_string());
        }

        let read = reader.read(&mut buffer).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|err| err.to_string())?;
        downloaded += read as u64;

        if let Some(total) = total.filter(|total| *total > 0) {
            let percent = ((downloaded * 100) / total).min(100) as u32;
            if percent != last_percent {
                last_percent = percent;
                print_progress(percent);
            }
        }
    }

    Ok(())
}

pub fn download_file(url: &str) -> Option<PathBuf> {
    CANCEL.store(false, Ordering::SeqCst);
    let _ = ctrlc::set_handler(|| {
        CANCEL.store(true, Ordering::SeqCst);
    });

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(30))
        .build();

    let info = probe(&agent, url);
    let filename = info
        .filename
        .or_else(|| filename_from_url(&info.final_url))
        .unwrap_or_else(|| "download".to_string());
    let output_path = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(filename);

    let Some(size) = info.size.filter(|size| *size > 0) else {
        return finish_single(&agent, &info.final_url, &output_path);
    };

    if !info.supports_range || size < 4 {
        if !info.supports_range {
            println!("{}", i18n::msg("download_no_range"));
        }
        return finish_single(&agent, &info.final_url, &output_path);
    }

    println!(
        "{}",
        i18n::fmt(
            "download_starting",
            &[
                ("", &output_path.file_name().unwrap_or_default().to_string_lossy()),
                ("", &util::format_size(size as f64)),
            ],
        )
    );

    let file = match File::create(&output_path) {
        Ok(file) => file,
        Err(err) => {
            println!("{}", i18n::fmt1("download_failed", &err.to_string()));
            return None;
        }
    };
    if let Err(err) = file.set_len(size) {
        println!("{}", i18n::fmt1("download_failed", &err.to_string()));
        return None;
    }
    drop(file);

    let threads = 4u64;
    let chunk_size = size / threads;
    let mut chunks = Vec::new();
    for index in 0..threads {
        let start = index * chunk_size;
        let end = if index < threads - 1 {
            (index + 1) * chunk_size - 1
        } else {
            size - 1
        };
        chunks.push((start, end));
    }

    let downloaded = Arc::new(AtomicU64::new(0));
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let mut handles = Vec::new();

    for (start, end) in chunks {
        let agent = agent.clone();
        let url = info.final_url.clone();
        let path = output_path.clone();
        let downloaded = Arc::clone(&downloaded);
        let errors = Arc::clone(&errors);

        handles.push(std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let mut file = OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .map_err(|err| err.to_string())?;
                file.seek(SeekFrom::Start(start))
                    .map_err(|err| err.to_string())?;

                let response = agent
                    .get(&url)
                    .set("User-Agent", "Nexus-Terminal")
                    .set("Range", &format!("bytes={start}-{end}"))
                    .call()
                    .map_err(|err| err.to_string())?;
                let mut reader = response.into_reader();
                let mut remaining = end - start + 1;
                let mut buffer = [0u8; 65536];

                while remaining > 0 {
                    if CANCEL.load(Ordering::SeqCst) {
                        return Err("cancelled".to_string());
                    }
                    let read = reader.read(&mut buffer).map_err(|err| err.to_string())?;
                    if read == 0 {
                        break;
                    }
                    let count = read.min(remaining as usize);
                    file.write_all(&buffer[..count])
                        .map_err(|err| err.to_string())?;
                    downloaded.fetch_add(count as u64, Ordering::SeqCst);
                    remaining -= count as u64;
                }
                Ok(())
            })();

            if let Err(err) = result {
                if let Ok(mut list) = errors.lock() {
                    list.push(err);
                }
            }
        }));
    }

    let mut last_percent = 101u32;
    while handles.iter().any(|handle| !handle.is_finished()) {
        if CANCEL.load(Ordering::SeqCst) {
            break;
        }
        let percent = ((downloaded.load(Ordering::SeqCst) * 100) / size).min(100) as u32;
        if percent != last_percent {
            last_percent = percent;
            print_progress(percent);
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    for handle in handles {
        let _ = handle.join();
    }

    if CANCEL.load(Ordering::SeqCst) {
        if last_percent < 100 {
            println!();
        }
        let _ = fs::remove_file(&output_path);
        println!("{}", i18n::msg("download_cancelled"));
        return None;
    }

    if let Ok(list) = errors.lock() {
        if let Some(error) = list.first() {
            println!();
            println!("{}", i18n::fmt1("download_failed", error));
            let _ = fs::remove_file(&output_path);
            return None;
        }
    }

    println!("\r  [{}] 100%", util::progress_bar(100, 30));
    println!("{}", i18n::fmt1("download_success", &output_path.display().to_string()));
    Some(output_path)
}

fn finish_single(agent: &ureq::Agent, url: &str, output_path: &Path) -> Option<PathBuf> {
    match download_single(agent, url, output_path) {
        Ok(()) => {
            println!("{}", i18n::fmt1("download_success", &output_path.display().to_string()));
            Some(output_path.to_path_buf())
        }
        Err(err) if err == "cancelled" => {
            println!("{}", i18n::msg("download_cancelled"));
            None
        }
        Err(err) => {
            println!("{}", i18n::fmt1("download_failed", &err));
            None
        }
    }
}
