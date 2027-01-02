fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    // Only a Windows .exe can carry an icon.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.compile().expect("could not add the icon");
    }
}
