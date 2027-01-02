//! Tiny local service for the extension. Listens on 127.0.0.1 only.
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use crate::{data_dir, liveness};

const ADDRESS: &str = "127.0.0.1:47831";
/// Only one check may use the camera at a time.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Trust one browser's copy of the extension.
pub fn allow(origin: &str) -> io::Result<()> {
    let origin = origin.trim_end_matches('/');
    if !(origin.starts_with("chrome-extension://") || origin.starts_with("moz-extension://")) {
        return Err(io::Error::other("Copy the address exactly as the lock page shows it"));
    }
    fs::create_dir_all(data_dir())?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir().join("origins.txt"))?;
    writeln!(file, "{origin}")?;
    println!("Allowed: {origin}");
    Ok(())
}

pub fn serve() -> io::Result<()> {
    let listener = TcpListener::bind(ADDRESS)?;
    fs::create_dir_all(data_dir())?;
    // Set before any thread starts; liveness.rs writes preview frames here.
    std::env::set_var("RUSTFACE_PREVIEW", data_dir().join("preview.jpg"));
    for stream in listener.incoming().flatten() {
        thread::spawn(move || {
            let _ = handle(stream);
        });
    }
    Ok(())
}

fn handle(mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut lines = BufReader::new((&stream).take(8192)).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    let (mut origin, mut host) = (String::new(), String::new());
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "origin" => origin = value.trim().to_string(),
                "host" => host = value.trim().to_string(),
                _ => {}
            }
        }
    }
    let allowed = fs::read_to_string(data_dir().join("origins.txt"))
        .unwrap_or_default()
        .lines()
        .any(|l| l == origin);
    if host != ADDRESS || !allowed {
        return reply(&mut stream, "403 Forbidden", &origin, "text/plain", b"");
    }
    if request.starts_with("POST /auth ") {
        let ok = !BUSY.swap(true, Ordering::SeqCst) && {
            let result = liveness::verify_blink(false).unwrap_or(false);
            let _ = fs::remove_file(data_dir().join("preview.jpg"));
            BUSY.store(false, Ordering::SeqCst);
            result
        };
        let body = format!("{{\"ok\":{ok}}}");
        reply(&mut stream, "200 OK", &origin, "application/json", body.as_bytes())
    } else if request.starts_with("POST /frame ") {
        match fs::read(data_dir().join("preview.jpg")) {
            Ok(jpeg) => reply(&mut stream, "200 OK", &origin, "image/jpeg", &jpeg),
            Err(_) => reply(&mut stream, "204 No Content", &origin, "image/jpeg", b""),
        }
    } else {
        reply(&mut stream, "404 Not Found", &origin, "text/plain", b"")
    }
}

fn reply(s: &mut TcpStream, status: &str, origin: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    write!(s, "HTTP/1.1 {status}\r\nAccess-Control-Allow-Origin: {origin}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    s.write_all(body)
}
