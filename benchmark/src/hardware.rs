//! Hardware details the user can publish with a score. HotCPU reads them and writes them to a
//! file, see `BenchmarkHardware.cs`; this window shows them and sends exactly what it shows.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Field in the file and in the upload, and the text key of its label, in display order.
const FIELDS: [(&str, &str); 7] = [
    ("motherboard", "Bench_Motherboard"),
    ("memory", "Widget_Memory"),
    ("disks", "Widget_DiskShort"),
    ("gpu", "Bench_Graphics"),
    ("monitors", "Bench_Monitor"),
    ("mouse", "Bench_Mouse"),
    ("keyboard", "Bench_Keyboard"),
];

#[derive(Debug, Clone)]
pub struct Hardware(Vec<(&'static str, &'static str, String)>);

impl Hardware {
    /// `None` when HotCPU found nothing or did not start this window.
    pub fn load(path: &Path) -> Option<Self> {
        Self::parse(&serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?)
    }

    pub fn parse(json: &Value) -> Option<Self> {
        let found: Vec<_> = FIELDS
            .into_iter()
            .filter_map(|(field, label)| {
                let text = json.get(field)?.as_str()?.trim();
                (!text.is_empty()).then(|| (field, label, text.to_owned()))
            })
            .collect();
        (!found.is_empty()).then_some(Self(found))
    }

    /// Label key and text of each detail.
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.0.iter().map(|(_, label, text)| (*label, text.as_str()))
    }

    pub fn to_json(&self) -> Value {
        Value::Object(self.0.iter().map(|(field, _, text)| (field.to_string(), text.as_str().into())).collect::<Map<_, _>>())
    }
}

/// An empty file next to the results that means "don't publish my hardware". HotCPU uses the same one.
fn opt_out_path(results: &Path) -> PathBuf {
    results.with_file_name("benchmark-hardware-private")
}

pub fn load_choice(results: &Path) -> bool {
    !opt_out_path(results).exists()
}

/// Best effort: failing only means the box has to be changed again next time.
pub fn save_choice(results: &Path, share: bool) {
    let path = opt_out_path(results);
    let _ = if share { std::fs::remove_file(path) } else { std::fs::write(path, "") };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_is_remembered_next_to_the_results() {
        let dir = std::env::temp_dir().join(format!("hotcpu-choice-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let results = dir.join("result.json");
        assert!(load_choice(&results));
        save_choice(&results, false);
        assert!(!load_choice(&results));
        save_choice(&results, true);
        assert!(load_choice(&results));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
