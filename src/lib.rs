//! Shared parts of RustFace for Windows. Website privacy lock only, not Windows login.
pub mod engine;
pub mod pin;

use std::path::PathBuf;

pub const PORT: u16 = 47831;
/// Fixed by the "key" in extension/manifest.chromium.json.
pub const CHROMIUM_ORIGIN: &str = "chrome-extension://bkchfaffehpjgdgoihnebinjhjnfpbna";

/// Private data: face numbers, PIN hash, log.
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("RustFace")
}

/// Folder holding the running program; models sit beside it after install.
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}
