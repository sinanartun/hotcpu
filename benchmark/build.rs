//! Gives hotcpu-benchmark.exe the HotCPU icon in Explorer.

fn main() {
    const ICON: &str = "../Images/AppIcon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Cosmetic: without the Windows SDK's resource compiler the build still succeeds.
        if let Err(e) = winresource::WindowsResource::new().set_icon(ICON).compile() {
            println!("cargo:warning=exe icon not embedded: {e}");
        }
    }
}
