//! Settings and PIN hash, kept in a hidden folder only administrators can open.
use argon2::password_hash::{rand_core::OsRng, SaltString};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::{fs, io, path::PathBuf, process::Command, time::{SystemTime, UNIX_EPOCH}};

#[derive(Serialize, Deserialize, Default)]
pub struct Config {
    pin_hash: String,
    pub apps: BTreeSet<String>,
    pub sites: BTreeSet<String>,
    wrong: u32,
    blocked_until: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into()))
        .join("WinLock")
}

pub fn load() -> io::Result<Config> {
    let bytes = fs::read(folder().join("config.dat"))?;
    serde_json::from_slice(&bytes).map_err(io::Error::from)
}

pub fn save(config: &Config) -> io::Result<()> {
    let temp = folder().join("config.tmp");
    fs::write(&temp, serde_json::to_vec(config)?)?;
    fs::rename(temp, folder().join("config.dat"))
}

/// Creates the folder, limits it to Administrators and SYSTEM, then hides it.
fn protect() -> io::Result<()> {
    fs::create_dir_all(folder())?;
    let acl = Command::new("icacls")
        .arg(folder())
        .args(["/inheritance:r", "/grant:r", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F"])
        .output()?;
    if !acl.status.success() {
        return Err(io::Error::other("could not protect the folder; run as Administrator"));
    }
    Command::new("attrib").args(["+h", "+s"]).arg(folder()).status()?;
    Ok(())
}

pub fn exists() -> bool {
    folder().join("config.dat").exists()
}

pub fn create_pin(pin: &str) -> io::Result<()> {
    if exists() {
        return Err(io::Error::other("already set up"));
    }
    if pin.chars().count() < 6 {
        return Err(io::Error::other("use at least 6 characters"));
    }
    protect()?;
    let salt = SaltString::generate(&mut OsRng);
    let pin_hash = Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|e| io::Error::other(e.to_string()))?
        .to_string();
    save(&Config { pin_hash, ..Config::default() })
}

pub fn setup() -> io::Result<()> {
    let pin = rpassword::prompt_password("New PIN or password (6 or more characters): ")?;
    if rpassword::prompt_password("Repeat PIN: ")? != pin {
        return Err(io::Error::other("the PINs do not match"));
    }
    create_pin(&pin)
}

/// Asks for the PIN in the console.
pub fn check_pin() -> io::Result<Config> {
    verify(&rpassword::prompt_password("PIN: ")?)
}

/// Five wrong tries block further tries for 60 seconds.
pub fn verify(pin: &str) -> io::Result<Config> {
    let mut config = load()?;
    if config.blocked_until > now() {
        let wait = config.blocked_until - now();
        return Err(io::Error::other(format!("too many tries, wait {wait} seconds")));
    }
    // Count the try before checking, so closing the window does not reset it.
    config.wrong += 1;
    if config.wrong >= 5 {
        config.wrong = 0;
        config.blocked_until = now() + 60;
    }
    save(&config)?;
    let hash = PasswordHash::new(&config.pin_hash).map_err(|e| io::Error::other(e.to_string()))?;
    if Argon2::default().verify_password(pin.as_bytes(), &hash).is_err() {
        return Err(io::Error::other("wrong PIN"));
    }
    config.wrong = 0;
    config.blocked_until = 0;
    save(&config)?;
    Ok(config)
}
