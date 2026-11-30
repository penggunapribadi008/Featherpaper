// Menanam ikon dan info versi ke featherpaper.exe dan featherpaper-ui.exe.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/featherpaper.ico");
        res.set("ProductName", "Featherpaper");
        res.set("FileDescription", "Featherpaper live wallpaper");
        if let Err(e) = res.compile() {
            // Jangan gagalkan build hanya karena ikon.
            println!("cargo:warning=gagal menanam ikon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/featherpaper.ico");
}
