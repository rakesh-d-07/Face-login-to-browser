//! The WinLock window: HTML screens, with Rust doing the work.
use crate::{background, sites, store, NEVER};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io, process::Command};
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, window::WindowBuilder};
use wry::{http::Request, WebViewBuilder};

/// Reads Start Menu shortcuts: one "name|path to exe" per line.
const LIST_APPS: &str = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing
$s = New-Object -ComObject WScript.Shell
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu","$env:APPDATA\Microsoft\Windows\Start Menu" -Recurse -Filter *.lnk |
ForEach-Object { $t = $s.CreateShortcut($_.FullName).TargetPath; if ($t -like '*.exe') { $i = ''
try { $m = New-Object IO.MemoryStream; [Drawing.Icon]::ExtractAssociatedIcon($t).ToBitmap().Save($m, [Drawing.Imaging.ImageFormat]::Png); $i = [Convert]::ToBase64String($m.ToArray()) } catch {}
"$($_.BaseName)|$t|$i" } }"#;

fn installed_apps(locked: &[String]) -> io::Result<Vec<Value>> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", LIST_APPS])
        .output()?;
    let mut found = BTreeMap::new(); // exe -> name
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.trim().split('|');
        let (Some(name), Some(path)) = (parts.next(), parts.next()) else { continue };
        let icon = parts.next().filter(|i| !i.is_empty()).map(|i| format!("data:image/png;base64,{i}"));
        let exe = path.rsplit('\\').next().unwrap_or_default().to_ascii_lowercase();
        if !NEVER.contains(&exe.as_str()) && !exe.starts_with("unins") {
            found.entry(exe).or_insert_with(|| (name.to_string(), icon.unwrap_or_default()));
        }
    }
    // Keep locked apps visible even without a shortcut.
    for exe in locked {
        found.entry(exe.clone()).or_insert_with(|| (exe.clone(), String::new()));
    }
    let mut apps: Vec<_> = found.into_iter().collect();
    apps.sort_by_key(|(_, (name, _))| name.to_lowercase());
    Ok(apps.into_iter().map(|(exe, (name, icon))| json!({ "exe": exe, "name": name, "icon": icon })).collect())
}

fn home(config: &store::Config, message: &str) -> io::Result<Value> {
    let locked: Vec<String> = config.apps.iter().cloned().collect();
    Ok(json!({ "screen": "home", "apps": installed_apps(&locked)?, "locked": locked,
        "sites": config.sites, "message": message }))
}

fn list(value: &Value) -> impl Iterator<Item = String> + '_ {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_ascii_lowercase)
}

fn handle(request: &Value, signed_in: &mut bool) -> io::Result<Value> {
    match request["cmd"].as_str().unwrap_or_default() {
        "ready" => Ok(json!({ "screen": "pin", "setup": !store::exists() })),
        "pin" => {
            let pin = request["pin"].as_str().unwrap_or_default();
            if !store::exists() {
                store::create_pin(pin)?;
            }
            let config = store::verify(pin)?;
            *signed_in = true;
            home(&config, "")
        }
        // Everything below needs the PIN first.
        _ if !*signed_in => Err(io::Error::other("enter your PIN first")),
        "save" => {
            let mut config = store::verify(request["pin"].as_str().unwrap_or_default())?;
            config.apps = list(&request["apps"])
                .filter(|a| a.ends_with(".exe") && !NEVER.contains(&a.as_str()))
                .collect();
            config.sites = list(&request["sites"])
                .filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
                .collect();
            store::save(&config)?;
            sites::clean_hosts()?;
            Ok(json!({ "message": "Saved." }))
        }
        "start" => {
            background::on()?;
            Ok(json!({ "message": "Lock is on, hidden. You can close this window." }))
        }
        _ => Err(io::Error::other("unknown request")),
    }
}

pub fn open() -> io::Result<()> {
    let html = include_str!("../ui/index.html").replace(
        r#"<link rel="stylesheet" href="style.css">"#,
        &format!("<style>{}</style>", include_str!("../ui/style.css")),
    );
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("WinLock")
        .with_inner_size(LogicalSize::new(820.0, 640.0))
        .build(&event_loop)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let view = WebViewBuilder::new()
        .with_html(html)
        .with_ipc_handler(move |r: Request<String>| {
            let _ = proxy.send_event(r.into_body());
        })
        .build(&window)
        .map_err(|e| io::Error::other(e.to_string()))?;
    let mut signed_in = false;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(body) => {
                let request: Value = serde_json::from_str(&body).unwrap_or_default();
                let reply = handle(&request, &mut signed_in)
                    .unwrap_or_else(|e| json!({ "message": e.to_string() }));
                let _ = view.evaluate_script(&format!("receive({reply})"));
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    })
}
