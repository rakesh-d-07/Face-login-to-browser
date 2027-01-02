<<<<<<< HEAD
<<<<<<< HEAD
mod camera;
mod detector;
mod enrollment;
mod liveness;
mod recognizer;
mod server;

use std::{env, path::PathBuf, process};

/// Folder holding rustface.exe (C:\Program Files\RustFace once installed).
pub fn app_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .expect("cannot find the program folder")
}

/// Per-user private data: %LOCALAPPDATA%\RustFace
pub fn data_dir() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is not set")).join("RustFace")
}

fn run() -> opencv::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("enroll") => enrollment::enroll(),
        Some("preview") => camera::preview(),
        Some("test") => liveness::verify_blink(true).map(|_| ()),
        Some("serve") => server::serve().map_err(io_error),
        Some("allow") if args.len() == 2 => server::allow(&args[1]).map_err(io_error),
        _ => {
            println!("rustface enroll | preview | test | serve | allow <extension-origin>");
=======
//! The `rustface` command: install, enroll, set the PIN, test, uninstall.
use rustface::{app_dir, data_dir, engine, pin};
use std::{fs, path::{Path, PathBuf}, process::Command};

type Res = Result<(), Box<dyn std::error::Error + Send + Sync>>;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn install_dir() -> Result<PathBuf, &'static str> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("install only works on Windows")?;
    Ok(PathBuf::from(local).join("Programs").join("RustFace"))
}

fn stop_service() {
    let _ = Command::new("taskkill").args(["/IM", "rustface-service.exe", "/F"]).output();
}

fn copy(from: &Path, to: &Path) -> Res {
    fs::copy(from, to).map_err(|e| format!("Cannot copy {}: {e}", from.display()))?;
    Ok(())
}

fn install() -> Res {
    let dir = install_dir()?;
    if app_dir() == dir {
        return Err("Run install from the project folder (target\\release), not the installed copy.".into());
    }
    let opencv = PathBuf::from(std::env::var_os("RUSTFACE_OPENCV").unwrap_or_else(|| r"C:\opencv\build".into()));
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("models");
    stop_service();
    std::thread::sleep(std::time::Duration::from_secs(1));
    for sub in ["models", r"extension\chromium", r"extension\firefox"] {
        fs::create_dir_all(dir.join(sub))?;
    }
    for name in ["rustface.exe", "rustface-service.exe"] {
        copy(&app_dir().join(name), &dir.join(name))?;
    }
    for name in [engine::DETECT_MODEL, engine::RECOGNIZE_MODEL] {
        copy(&models.join(name), &dir.join("models").join(name))?;
    }
    copy(&opencv.join(r"x64\vc16\bin\opencv_world4100.dll"), &dir.join("opencv_world4100.dll"))?;
    copy(&opencv.join(r"etc\haarcascades").join(engine::EYE_CASCADE), &dir.join(engine::EYE_CASCADE))?;

    for (folder, manifest) in [
        ("chromium", include_str!("../extension/manifest.chromium.json")),
        ("firefox", include_str!("../extension/manifest.firefox.json")),
    ] {
        let out = dir.join("extension").join(folder);
        fs::write(out.join("manifest.json"), manifest)?;
        fs::write(out.join("sites.js"), include_str!("../extension/sites.js"))?;
        fs::write(out.join("background.js"), include_str!("../extension/background.js"))?;
        fs::write(out.join("lock.html"), include_str!("../extension/lock.html"))?;
        fs::write(out.join("lock.js"), include_str!("../extension/lock.js"))?;
    }

    let service = dir.join("rustface-service.exe");
    let quoted = format!("\"{}\"", service.display());
    let added = Command::new("reg")
        .args(["add", RUN_KEY, "/v", "RustFace", "/t", "REG_SZ", "/d", &quoted, "/f"])
        .status()?;
    if !added.success() {
        return Err("Could not add the sign-in startup entry.".into());
    }
    Command::new(&service).spawn()?;
    println!("Installed in {}", dir.display());
    println!("Next: run enroll and set-pin, then load the extension (see README.md).");
    Ok(())
}

fn uninstall() -> Res {
    stop_service();
    let _ = Command::new("reg").args(["delete", RUN_KEY, "/v", "RustFace", "/f"]).output();
    println!("Stopped and removed from startup.");
    println!("Now remove the extension in each browser, then delete these folders:");
    println!("  {}", install_dir()?.display());
    println!("  {}   (your face and PIN data)", data_dir().display());
    Ok(())
}

fn set_pin() -> Res {
    let first = rpassword::prompt_password("New PIN (6 to 12 digits, hidden): ")?;
    if first != rpassword::prompt_password("Type it again: ")? {
        return Err("The two PINs do not match.".into());
    }
    pin::set(&first)?;
    println!("PIN saved.");
    Ok(())
}

fn allow_firefox(uuid: &str) -> Res {
    let ok = uuid.len() == 36 && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if !ok {
        return Err("Give the Internal UUID, like 1a2b3c4d-1111-2222-3333-123456789abc".into());
    }
    fs::create_dir_all(data_dir())?;
    fs::write(data_dir().join("firefox-origin.txt"), format!("moz-extension://{}", uuid.to_lowercase()))?;
    println!("Firefox add-on allowed.");
    Ok(())
}

fn test() -> Res {
    println!("Look at the camera and blink once.");
    let mut last = String::new();
    let ok = engine::Engine::load()?.verify(|_, status| {
        if status != last {
            println!("  {status}");
            last = status.to_string();
        }
        true
    })?;
    println!("{}", if ok { "MATCH" } else { "NO MATCH" });
    Ok(())
}

fn main() -> Res {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["install"] => install(),
        ["uninstall"] => uninstall(),
        ["enroll"] => engine::Engine::load()?.enroll(),
        ["set-pin"] => set_pin(),
        ["test"] => test(),
        ["delete-face"] => Ok(fs::remove_file(engine::template_path())?),
        ["allow-firefox", uuid] => allow_firefox(uuid),
        _ => {
            println!("Commands: install, enroll, set-pin, test, delete-face, allow-firefox <UUID>, uninstall");
>>>>>>> 6660661 (New)
=======
mod apps;
mod background;
mod sites;
mod store;
mod ui;
mod web;

use std::{io, process, thread, time::Duration};

const HELP: &str = "WinLock (run as Administrator)
  setup                       choose your PIN
  add-app chrome.exe          lock an app
  remove-app chrome.exe
  add-site instagram.com      lock a website
  remove-site instagram.com
  list                        show what is locked
  on                          turn the lock on, hidden
  stop                        turn the lock off";

/// Never lock these: Windows or WinLock itself would stop working.
const NEVER: &[&str] = &["explorer.exe", "winlogon.exe", "csrss.exe", "services.exe",
    "lsass.exe", "svchost.exe", "dwm.exe", "conhost.exe", "winlock.exe"];

fn run(args: &[String]) -> io::Result<()> {
    let command = args.first().map(String::as_str).unwrap_or("ui");
    let value = args.get(1).map(|v| v.trim().to_ascii_lowercase()).unwrap_or_default();
    match command {
        "ui" => ui::open(),
        "setup" => store::setup(),
        "start" => apps::guard(),
        "on" => store::check_pin().and_then(|_| background::on()),
        "stop" => store::check_pin().and_then(|_| background::off()),
        "prompt" => {
            println!("{value} is locked.");
            let result = store::check_pin().map(|_| ());
            if let Err(e) = &result {
                println!("{e}");
                thread::sleep(Duration::from_secs(3));
            }
            result
        }
        "list" => {
            let config = store::check_pin()?;
            println!("Apps: {:?}\nWebsites: {:?}", config.apps, config.sites);
            Ok(())
        }
        "add-app" | "remove-app" | "add-site" | "remove-site" => {
            let is_app = command.ends_with("app");
            let valid = if is_app {
                value.ends_with(".exe") && !NEVER.contains(&value.as_str())
            } else {
                value.contains('.')
                    && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            };
            if !valid {
                return Err(io::Error::other("give a name like chrome.exe or instagram.com"));
            }
            let mut config = store::check_pin()?;
            match command {
                "add-app" => { config.apps.insert(value); }
                "remove-app" => { config.apps.remove(&value); }
                "add-site" => { config.sites.insert(value); }
                _ => { config.sites.remove(&value); }
            }
            store::save(&config)?;
            sites::clean_hosts()
        }
        _ => {
            println!("{HELP}");
>>>>>>> a96ee73 (Rakesh D updates)
            Ok(())
        }
    }
}
<<<<<<< HEAD
<<<<<<< HEAD

fn io_error(e: std::io::Error) -> opencv::Error {
    opencv::Error::new(opencv::core::StsError, e.to_string())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("RustFace error: {error}");
        process::exit(1);
    }
}
=======
>>>>>>> 6660661 (New)
=======

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("Error: {e}");
        process::exit(1);
    }
}
>>>>>>> a96ee73 (Rakesh D updates)
