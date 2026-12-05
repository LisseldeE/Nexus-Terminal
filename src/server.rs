use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::i18n;

static SERVER_STOP: AtomicBool = AtomicBool::new(false);

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn respond_text(request: Request, status: u16, text: &str) {
    let response = Response::from_string(text).with_status_code(StatusCode(status));
    let _ = request.respond(response);
}

fn safe_path(root: &Path, url_path: &str) -> Option<PathBuf> {
    let decoded = urlencoding::decode(url_path).map(|value| value.into_owned()).ok()?;
    let mut path = root.to_path_buf();
    for segment in decoded.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return None;
        }
        path.push(segment);
    }
    Some(path)
}

fn directory_listing(root: &Path, directory: &Path) -> String {
    let relative = directory.strip_prefix(root).unwrap_or(Path::new(""));
    let mut entries: Vec<(bool, String)> = Vec::new();

    if let Ok(read_dir) = std::fs::read_dir(directory) {
        for entry in read_dir.flatten() {
            if let Ok(file_type) = entry.file_type() {
                if let Some(name) = entry.file_name().to_str() {
                    entries.push((file_type.is_dir(), name.to_string()));
                }
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let display_path = if relative.as_os_str().is_empty() {
        "/".to_string()
    } else {
        format!("/{}", relative.display()).replace('\\', "/")
    };

    let mut html = String::from(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Directory listing</title></head><body>",
    );
    html.push_str(&format!("<h1>Index of {display_path}</h1><hr><ul>"));
    if !relative.as_os_str().is_empty() {
        html.push_str("<li><a href=\"../\">../</a></li>");
    }
    for (is_dir, name) in entries {
        let suffix = if is_dir { "/" } else { "" };
        let href = format!("{}{suffix}", urlencoding::encode(&name));
        html.push_str(&format!(
            "<li><a href=\"{href}\">{name}{suffix}</a></li>"
        ));
    }
    html.push_str("</ul><hr></body></html>");
    html
}

fn parse_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let value = value.strip_prefix("bytes=")?;
    let (start, end) = value.split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end: u64 = if end.trim().is_empty() {
        size.saturating_sub(1)
    } else {
        end.trim().parse().ok()?
    };
    if start > end || end >= size {
        return None;
    }
    Some((start, end))
}

fn serve_file(request: Request, root: &Path, path: &Path) {
    let is_head = request.method() == &Method::Head;
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => {
            respond_text(request, 404, "Not Found");
            return;
        }
    };

    if metadata.is_dir() {
        let index = path.join("index.html");
        if index.is_file() {
            return serve_file(request, root, &index);
        }
        let html = directory_listing(root, path);
        let response = Response::from_string(html)
            .with_status_code(StatusCode(200))
            .with_header(header("Content-Type", "text/html; charset=utf-8").unwrap());
        let _ = request.respond(response);
        return;
    }

    let size = metadata.len();
    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();

    let range = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .and_then(|h| parse_range(h.value.as_str(), size));

    if is_head {
        let mut response = Response::empty(StatusCode(200));
        if let Some(h) = header("Content-Type", &mime) {
            response = response.with_header(h);
        }
        if let Some(h) = header("Content-Length", &size.to_string()) {
            response = response.with_header(h);
        }
        if let Some(h) = header("Accept-Ranges", "bytes") {
            response = response.with_header(h);
        }
        let _ = request.respond(response);
        return;
    }

    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(_) => {
            respond_text(request, 403, "Forbidden");
            return;
        }
    };

    let (start, end) = range.unwrap_or((0, size.saturating_sub(1)));
    let length = end.saturating_sub(start) + 1;
    let _ = file.seek(SeekFrom::Start(start));
    let mut data = Vec::with_capacity(length as usize);
    if file.take(length).read_to_end(&mut data).is_err() {
        respond_text(request, 500, "Internal Server Error");
        return;
    }

    let status = if range.is_some() { 206 } else { 200 };
    let mut response = Response::from_data(data).with_status_code(StatusCode(status));
    if let Some(h) = header("Content-Type", &mime) {
        response = response.with_header(h);
    }
    if let Some(h) = header("Accept-Ranges", "bytes") {
        response = response.with_header(h);
    }
    if range.is_some() {
        if let Some(h) = header(
            "Content-Range",
            &format!("bytes {start}-{end}/{size}"),
        ) {
            response = response.with_header(h);
        }
    }
    let _ = request.respond(response);
}

fn handle_request(request: Request, root: PathBuf) {
    let method = request.method().clone();
    if method != Method::Get && method != Method::Head {
        respond_text(request, 405, "Method Not Allowed");
        return;
    }

    let url = request.url().to_string();
    let path_part = url.split('?').next().unwrap_or("/");
    let Some(path) = safe_path(&root, path_part) else {
        respond_text(request, 403, "Forbidden");
        return;
    };

    let Ok(canonical) = path.canonicalize() else {
        respond_text(request, 404, "Not Found");
        return;
    };
    if !canonical.starts_with(&root) {
        respond_text(request, 403, "Forbidden");
        return;
    }

    serve_file(request, &root, &canonical);
}

pub fn start_server(port: u16) -> i32 {
    let server = match Server::http(("0.0.0.0", port)) {
        Ok(server) => server,
        Err(err) => {
            let kind = err
                .downcast_ref::<std::io::Error>()
                .map(|error| error.kind());
            match kind {
                Some(std::io::ErrorKind::AddrInUse) => {
                    println!("{}", i18n::fmt1("server_port_in_use", &port.to_string()))
                }
                Some(std::io::ErrorKind::PermissionDenied) => {
                    println!("{}", i18n::fmt1("server_port_denied", &port.to_string()))
                }
                _ => println!("{}", i18n::fmt1("server_error", &err.to_string())),
            }
            return 1;
        }
    };

    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let root = match root.canonicalize() {
        Ok(root) => root,
        Err(_) => root,
    };

    println!();
    println!("{}", i18n::msg("server_running"));
    println!("  {}: {port}", i18n::msg("server_port_label"));
    println!("  {}: {}", i18n::msg("server_directory"), root.display());
    println!("  URL: http://localhost:{port}");
    println!("{}", i18n::msg("server_stop_hint"));

    SERVER_STOP.store(false, Ordering::SeqCst);
    let _ = ctrlc::set_handler(|| {
        SERVER_STOP.store(true, Ordering::SeqCst);
    });

    loop {
        if SERVER_STOP.load(Ordering::SeqCst) {
            break;
        }

        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => {
                let root = root.clone();
                std::thread::spawn(move || handle_request(request, root));
            }
            Ok(None) => {}
            Err(_) => break,
        }
    }

    println!("{}", i18n::msg("server_stopped"));
    0
}
