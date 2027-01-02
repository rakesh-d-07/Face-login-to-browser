//! Small local service the browser extension talks to. Listens on this PC only.
#![cfg_attr(windows, windows_subsystem = "windows")]

use rustface::{data_dir, engine::Engine, pin, CHROMIUM_ORIGIN, PORT};
use std::{
    fs,
    io::{Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};

#[derive(Default)]
struct State {
    engine: Mutex<Option<Engine>>, // locked while a check uses the camera
    frame: Mutex<Option<Vec<u8>>>, // preview, kept in memory only
    cancel: AtomicBool,
    pin: Mutex<(u32, Option<Instant>)>, // wrong tries, blocked until
}

fn log(message: &str) {
    let _ = fs::create_dir_all(data_dir());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(data_dir().join("service.log")) {
        let _ = writeln!(f, "{message}");
    }
}

fn allowed(origin: &str) -> bool {
    origin == CHROMIUM_ORIGIN
        || fs::read_to_string(data_dir().join("firefox-origin.txt"))
            .is_ok_and(|saved| saved.trim() == origin)
}

fn authenticate(state: &State) -> bool {
    let Ok(mut slot) = state.engine.try_lock() else { return false };
    state.cancel.store(false, Ordering::SeqCst);
    if slot.is_none() {
        match Engine::load() {
            Ok(engine) => *slot = Some(engine),
            Err(e) => log(&e.to_string()),
        }
    }
    let Some(engine) = slot.as_mut() else { return false };
    let result = engine.verify(|jpeg, _| {
        *state.frame.lock().unwrap() = Some(jpeg);
        !state.cancel.load(Ordering::SeqCst)
    });
    *state.frame.lock().unwrap() = None;
    result.unwrap_or_else(|e| {
        log(&e.to_string());
        false
    }) && !state.cancel.load(Ordering::SeqCst)
}

fn check_pin(state: &State, entered: &str) -> (bool, String) {
    let mut tries = state.pin.lock().unwrap();
    if let Some(until) = tries.1 {
        if Instant::now() < until {
            return (false, "Too many tries. Wait a minute.".into());
        }
        tries.1 = None;
    }
    match pin::check(entered) {
        None => (false, "No PIN set. Run: rustface set-pin".into()),
        Some(true) => {
            tries.0 = 0;
            (true, String::new())
        }
        Some(false) => {
            tries.0 += 1;
            if tries.0 >= 5 {
                *tries = (0, Some(Instant::now() + Duration::from_secs(60)));
            }
            (false, "Wrong PIN.".into())
        }
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("valid header")
}

fn handle(mut request: Request, state: &State) {
    let value = |name: &'static str| {
        request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string()).unwrap_or_default()
    };
    let (origin, host) = (value("Origin"), value("Host"));
    // The Host check blocks web pages that point a domain name at 127.0.0.1.
    if host != format!("127.0.0.1:{PORT}") || !allowed(&origin) || *request.method() != Method::Post {
        log(&format!("Refused: origin '{origin}', host '{host}'"));
        let _ = request.respond(Response::empty(403));
        return;
    }
    let mut body = String::new();
    let _ = request.as_reader().take(64).read_to_string(&mut body);
    let cors = header("Access-Control-Allow-Origin", &origin);
    let json = header("Content-Type", "application/json");

    let text = match request.url() {
        "/auth" => format!("{{\"ok\":{}}}", authenticate(state)),
        "/cancel" => {
            state.cancel.store(true, Ordering::SeqCst);
            "{\"ok\":true}".into()
        }
        "/pin" => {
            let (ok, message) = check_pin(state, &body);
            format!("{{\"ok\":{ok},\"message\":\"{message}\"}}")
        }
        "/frame" => {
            let frame = state.frame.lock().unwrap().clone();
            let _ = match frame {
                Some(jpeg) => request.respond(Response::from_data(jpeg).with_header(cors).with_header(header("Content-Type", "image/jpeg"))),
                None => request.respond(Response::empty(204).with_header(cors)),
            };
            return;
        }
        _ => {
            let _ = request.respond(Response::empty(404));
            return;
        }
    };
    let _ = request.respond(Response::from_string(text).with_header(cors).with_header(json));
}

fn main() {
    let server = match Server::http(("127.0.0.1", PORT)) {
        Ok(server) => server,
        Err(e) => return log(&format!("Cannot start (already running?): {e}")),
    };
    let state = Arc::new(State::default());
    for request in server.incoming_requests() {
        let state = state.clone();
        thread::spawn(move || handle(request, &state));
    }
}
