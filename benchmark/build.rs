//! Gives hotcpu-benchmark.exe the HotCPU icon in Explorer and packs the window's texts,
//! which come from the same resource files as HotCPU's own.

use std::fmt::Write;
use std::path::Path;

const RESOURCES: &str = "../Resources";

fn main() {
    const ICON: &str = "../Images/AppIcon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed={RESOURCES}");
    println!("cargo:rerun-if-changed=build.rs");

    write_strings();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Cosmetic: without the Windows SDK's resource compiler the build still succeeds.
        if let Err(e) = winresource::WindowsResource::new().set_icon(ICON).compile() {
            println!("cargo:warning=exe icon not embedded: {e}");
        }
    }
}

/// Keys this window uses besides its own `BenchWin_*`.
const SHARED: [&str; 23] = [
    "Bench_AlwaysSent",
    "Bench_Apollo",
    "Bench_Duration",
    "Bench_Graphics",
    "Bench_HardwareNote",
    "Bench_Keyboard",
    "Bench_Monitor",
    "Bench_Motherboard",
    "Bench_Mouse",
    "Bench_Publish",
    "Bench_PublishButton",
    "Bench_ShareHardware",
    "Bench_Title",
    "Bench_Tier1",
    "Bench_Tier2",
    "Bench_Tier3",
    "Bench_Tier4",
    "Bench_Tier5",
    "Bench_Tier6",
    "Bench_UploadFailed",
    "Common_Cancel",
    "Widget_DiskShort",
    "Widget_Memory",
];

fn write_strings() {
    let mut files: Vec<_> = std::fs::read_dir(RESOURCES)
        .expect("Resources folder")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("Strings.") && n.ends_with(".resx"))
        .collect();
    files.sort();

    let mut code = String::from("pub static LANGUAGES: &[(&str, &[(&str, &str)])] = &[\n");
    for name in files {
        let path = Path::new(RESOURCES).join(&name);
        println!("cargo:rerun-if-changed={}", path.display());
        let lang = match name.trim_start_matches("Strings.").trim_end_matches("resx").trim_end_matches('.') {
            "" => "en-US",
            other => other,
        };
        let text = std::fs::read_to_string(&path).expect("resource file");
        let entries = parse(&text);
        // Languages this window cannot draw have no texts of its own: it stays in English.
        if !entries.iter().any(|(k, _)| k.starts_with("BenchWin_")) {
            continue;
        }
        writeln!(code, "({lang:?}, &[").unwrap();
        for (key, value) in entries {
            writeln!(code, "({key:?}, {value:?}),").unwrap();
        }
        code.push_str("]),\n");
    }
    code.push_str("];\n");
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(Path::new(&out).join("strings.rs"), code).unwrap();
}

fn parse(resx: &str) -> Vec<(&str, String)> {
    resx.split("<data name=\"")
        .skip(1)
        .filter_map(|part| {
            let (key, rest) = part.split_once('"')?;
            let value = rest.split_once("<value>")?.1.split_once("</value>")?.0;
            (key.starts_with("BenchWin_") || SHARED.contains(&key)).then(|| (key, unescape(value)))
        })
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}
