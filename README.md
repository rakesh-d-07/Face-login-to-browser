# WinLock (Windows 10/11)

1. Install Rust from https://rustup.rs (accept the Visual Studio C++ build tools).
2. Open PowerShell **as Administrator** in this folder.
3. Run `cargo run --release` to open the window. Or use the commands:

```
cargo run --release -- setup
cargo run --release -- add-app notepad.exe
cargo run --release -- add-site instagram.com
cargo run --release -- on
```

## Website PIN page (Chrome or Edge)
Open `chrome://extensions` or `edge://extensions`, turn on Developer mode, press
Load unpacked and choose the `extension` folder. Keep the lock started.

## Hidden mode
`on` (or Start lock) runs WinLock with no window, also after each sign-in.
`stop` turns it off. Run `stop` before building again or moving the folder.
For safety, keep the built `winlock.exe` in `C:\Program Files\WinLock`.

## Limits
- It stops casual access. Anyone with an Administrator account can bypass or remove it,
  so give other people a standard account.
- Opening a locked app closes it first, including apps with unsaved work when you run `start`.
- Website locking works only where the extension is on. Anyone can turn it off in the browser.
- Renaming an app's .exe gets around the app lock.
- Forgot the PIN: as Administrator, delete `C:\ProgramData\WinLock`.
