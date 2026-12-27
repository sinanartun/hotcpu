//! The icon, the version and the manifest of HotCPU.exe.

use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=resources");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let value = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("cargo sets {name}"));
    let version = value("CARGO_PKG_VERSION") + ".0";
    let folder = Path::new(&value("CARGO_MANIFEST_DIR")).join("resources");
    let script = std::fs::read_to_string(folder.join("hotcpu.rc")).expect("hotcpu.rc");
    let script = script
        .replace("{folder}", &folder.to_string_lossy().replace('\\', "/"))
        .replace("{version_text}", &version)
        .replace("{version}", &version.replace('.', ","));
    let filled = Path::new(&value("OUT_DIR")).join("hotcpu.rc");
    std::fs::write(&filled, script).expect("a writable folder");
    embed_resource::compile(&filled, embed_resource::NONE).manifest_required().expect("the resources of HotCPU.exe");
}
