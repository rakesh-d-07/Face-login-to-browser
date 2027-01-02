//! Backup PIN, stored only as a salted scrypt hash.
use std::{fs, path::PathBuf};

fn file() -> PathBuf {
    crate::data_dir().join("pin.txt")
}

fn hash(pin: &str, salt: &[u8]) -> Option<[u8; 32]> {
    let params = scrypt::Params::new(14, 8, 1, 32).ok()?;
    let mut out = [0u8; 32];
    scrypt::scrypt(pin.as_bytes(), salt, &params, &mut out).ok()?;
    Some(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || text.len() % 2 != 0 {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

pub fn valid(pin: &str) -> bool {
    (6..=12).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

pub fn set(pin: &str) -> Result<(), String> {
    if !valid(pin) {
        return Err("The PIN must be 6 to 12 digits.".into());
    }
    let mut salt = [0u8; 16];
    getrandom::getrandom(&mut salt).map_err(|e| e.to_string())?;
    let digest = hash(pin, &salt).ok_or("Could not hash the PIN")?;
    fs::create_dir_all(crate::data_dir()).map_err(|e| e.to_string())?;
    fs::write(file(), format!("{}:{}", hex(&salt), hex(&digest))).map_err(|e| e.to_string())
}

/// None means no PIN has been set (or the file is damaged).
pub fn check(pin: &str) -> Option<bool> {
    let text = fs::read_to_string(file()).ok()?;
    let (salt, expected) = text.trim().split_once(':')?;
    let (salt, expected) = (unhex(salt)?, unhex(expected)?);
    let actual = hash(pin, &salt)?;
    if expected.len() != actual.len() {
        return None;
    }
    // Compare every byte so timing does not leak how much matched.
    Some(expected.iter().zip(actual).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0)
}
