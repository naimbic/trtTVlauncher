// Gives the Windows program its icon and details.
fn main() {
    println!("cargo:rerun-if-changed=packaging/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/icon.ico");
        res.set("ProductName", "TRT Home");
        res.set("FileDescription", "TRT Home: prayer times, adhan and Quran");
        res.set("CompanyName", "trtdigital.ma");
        if std::env::var("HOST").map(|h| !h.contains("windows")).unwrap_or(false) {
            res.set_toolkit_path("/opt/homebrew/bin");
            res.set_windres_path("x86_64-w64-mingw32-windres");
            res.set_ar_path("x86_64-w64-mingw32-ar");
        }
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon for the Windows program: {e}");
        }
    }
}
