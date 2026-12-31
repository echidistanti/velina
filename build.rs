// Puts the icon, and the name that Explorer shows in Properties, in the Windows program. It takes `rc.exe`, which comes
// with the SDK of Windows; without it the program is built all the same, with no icon.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // This runs on the machine that builds: the system it builds for is in the environment.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico")
        .set("ProductName", "Velina")
        .set("FileDescription", "Velina")
        .set("OriginalFilename", "velina.exe");
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon in the program: {e}");
    }
}
