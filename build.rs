fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // Windows: embed the icon in the .exe (Explorer, taskbar, Alt+Tab).
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Chit");
        res.set("FileDescription", "Chit");
        res.set("LegalCopyright", "© 2026 Antoine Rossi");
        res.compile().expect("Windows resources");
    }
}
