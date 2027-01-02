//! Runs the lock hidden, and starts it again at every Windows sign-in.
use std::{io, process::{self, Command}};

const ON: &str = r#"$ErrorActionPreference = 'Stop'
$exe = $env:WINLOCK_EXE.Replace("'", "''")
$run = "-NoProfile -WindowStyle Hidden -Command `"Start-Process -WindowStyle Hidden -FilePath '$exe' -ArgumentList start`""
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $run
$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
$who = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest
$set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName WinLock -Action $action -Trigger $trigger -Principal $who -Settings $set -Force | Out-Null
Start-ScheduledTask -TaskName WinLock"#;

fn powershell(script: &str) -> io::Result<()> {
    let done = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("WINLOCK_EXE", std::env::current_exe()?)
        .output()?;
    if done.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&done.stderr).into_owned()))
    }
}

pub fn on() -> io::Result<()> {
    powershell(ON)
}

pub fn off() -> io::Result<()> {
    powershell("Unregister-ScheduledTask -TaskName WinLock -Confirm:$false -ErrorAction SilentlyContinue")?;
    // Stop every other copy of WinLock, but not this one.
    let not_me = format!("PID ne {}", process::id());
    Command::new("taskkill").args(["/f", "/im", "winlock.exe", "/fi", &not_me]).output()?;
    Ok(())
}
