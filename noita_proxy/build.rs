fn main() {
    #[cfg(target_os = "linux")]
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");

    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Noita Entangled Worlds Proxy");
        res.set(
            "FileDescription",
            "Noita Entangled Worlds Multiplayer Proxy",
        );
        res.set("CompanyName", "Noita Entangled Worlds Contributors");
        res.set("OriginalFilename", "noita_proxy.exe");
        res.set("InternalName", "noita_proxy");
        res.set("LegalCopyright", "MIT OR Apache-2.0");

        res.compile().unwrap();
    }
}
