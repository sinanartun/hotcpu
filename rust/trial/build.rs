//! Packs HotCPU's translations, which stay in the .resx files.

use std::fmt::Write;
use std::path::Path;

const RESOURCES: &str = "../../Resources";

fn main() {
    println!("cargo:rerun-if-changed={RESOURCES}");
    println!("cargo:rerun-if-changed=build.rs");

    let mut files: Vec<(String, String)> = std::fs::read_dir(RESOURCES)
        .expect("Resources folder")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| {
            let language = n.strip_prefix("Strings.")?.strip_suffix("resx")?.trim_end_matches('.');
            Some((if language.is_empty() { "en-US" } else { language }.to_string(), n))
        })
        .collect();
    files.sort();

    let mut code = String::from("pub static LANGUAGES: &[(&str, &[(&str, &str)])] = &[\n");
    for (language, name) in files {
        let path = Path::new(RESOURCES).join(&name);
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(code, "({language:?}, &[").unwrap();
        let text = std::fs::read_to_string(&path).expect("resource file");
        for (key, value) in parse(&text) {
            writeln!(code, "({key:?}, {value:?}),").unwrap();
        }
        code.push_str("]),\n");
    }
    code.push_str("];\n");
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("strings.rs"), code).unwrap();
}

fn parse(resx: &str) -> Vec<(&str, String)> {
    resx.split("<data name=\"")
        .skip(1)
        .filter_map(|part| {
            let (key, rest) = part.split_once('"')?;
            let value = rest.split_once("<value>")?.1.split_once("</value>")?.0;
            Some((key, unescape(value)))
        })
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}
