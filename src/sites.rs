//! Websites are locked by the browser extension. This removes the
//! hosts file blocks made by the earlier version.
use std::{fs, io, process::Command};

const HOSTS: &str = r"C:\Windows\System32\drivers\etc\hosts";

pub fn clean_hosts() -> io::Result<()> {
    let old = fs::read_to_string(HOSTS)?;
    if !old.contains("# winlock") {
        return Ok(());
    }
    let new: String = old
        .lines()
        .filter(|line| !line.ends_with("# winlock"))
        .map(|line| format!("{line}\r\n"))
        .collect();
    fs::write(HOSTS, new)?;
    Command::new("ipconfig").arg("/flushdns").output()?;
    Ok(())
}
