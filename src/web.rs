//! Answers the browser extension on this computer only.
use crate::store;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::{thread, time::Duration};

const ADDRESS: &str = "127.0.0.1:47831";

pub fn start() -> io::Result<()> {
    let listener = TcpListener::bind(ADDRESS)?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(stream);
        }
    });
    Ok(())
}

fn answer(mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(stream.try_clone()?.take(4096));
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut length, mut from_extension, mut right_host) = (0usize, false, false);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap_or(0),
            // Web pages cannot fake this header.
            "origin" => from_extension = value.starts_with("chrome-extension://"),
            "host" => right_host = value == ADDRESS,
            _ => {}
        }
    }
    let mut body = vec![0; length.min(512)];
    reader.read_exact(&mut body)?;

    let (status, reply) = if !from_extension || !right_host {
        ("403 Forbidden", "not allowed".to_string())
    } else if first.starts_with("POST /sites ") {
        let sites: Vec<String> = store::load()?.sites.into_iter().collect();
        ("200 OK", sites.join("\n"))
    } else if first.starts_with("POST /unlock ") {
        match store::verify(&String::from_utf8_lossy(&body)) {
            Ok(_) => ("200 OK", "ok".to_string()),
            Err(e) => ("403 Forbidden", e.to_string()),
        }
    } else {
        ("404 Not Found", String::new())
    };
    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len())
}
