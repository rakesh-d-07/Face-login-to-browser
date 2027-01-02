//! Closes a locked app, asks for the PIN in a new window, then reopens it.
use crate::{sites, store, web};
use std::collections::HashMap;
use std::{io, path::PathBuf, process::{Child, Command}, thread, time::Duration};
use sysinfo::{ProcessesToUpdate, System};

pub fn guard() -> io::Result<()> {
    let me = std::env::current_exe()?;
    web::start()?;
    if let Err(e) = sites::clean_hosts() {
        eprintln!("Could not clean the hosts file: {e}");
    }
    let mut system = System::new();
    let mut prompts: HashMap<String, (Child, Option<PathBuf>)> = HashMap::new();
    // App -> time it was unlocked. It locks again once the app is closed.
    let mut unlocked: HashMap<String, u64> = HashMap::new();
    println!("WinLock is running. Keep this window open.");
    loop {
        if let Ok(config) = store::load() {
            system.refresh_processes(ProcessesToUpdate::All, true);
            for app in &config.apps {
                let running: Vec<_> = system
                    .processes()
                    .values()
                    .filter(|p| p.name().to_string_lossy().eq_ignore_ascii_case(app))
                    .collect();
                if let Some(&since) = unlocked.get(app) {
                    // 10 seconds of grace while the app starts.
                    if running.is_empty() && store::now() > since + 10 {
                        unlocked.remove(app);
                    }
                    continue;
                }
                if running.is_empty() {
                    continue;
                }
                let path = running.iter().find_map(|p| p.exe().map(PathBuf::from));
                for process in &running {
                    process.kill();
                }
                if !prompts.contains_key(app) {
                    // "start" gives the PIN box its own visible window.
                    let child = Command::new("cmd")
                        .args(["/c", "start", "WinLock PIN", "/wait"])
                        .arg(&me)
                        .args(["prompt", app.as_str()])
                        .spawn()?;
                    prompts.insert(app.clone(), (child, path));
                }
            }
        }
        prompts.retain(|app, (child, path)| match child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                if status.success() {
                    unlocked.insert(app.clone(), store::now());
                    if let Some(path) = path {
                        // explorer.exe starts it without administrator rights.
                        let _ = Command::new("explorer.exe").arg(path).spawn();
                    }
                }
                false
            }
            Err(_) => false,
        });
        thread::sleep(Duration::from_millis(700));
    }
}
