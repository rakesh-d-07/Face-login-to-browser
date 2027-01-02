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
            Ok(())
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("Error: {e}");
        process::exit(1);
    }
}
