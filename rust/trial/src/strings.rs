//! HotCPU's texts in the 29 languages.
#![cfg_attr(not(windows), allow(dead_code))]

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

pub struct Texts {
    pub language: &'static str,
    entries: &'static [(&'static str, &'static str)],
}

impl Texts {
    pub fn all() -> impl Iterator<Item = Texts> {
        LANGUAGES.iter().map(|&(language, entries)| Texts { language, entries })
    }

    /// In English when the language lacks the text, like in HotCPU.
    pub fn get(&self, key: &str) -> &'static str {
        let find = |entries: &'static [(&str, &'static str)]| entries.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let english = || find(LANGUAGES.iter().find(|(l, _)| *l == "en-US")?.1);
        find(self.entries).or_else(english).unwrap_or_else(|| panic!("no text {key}"))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.entries.iter().copied()
    }

    pub fn is_rtl(&self) -> bool {
        matches!(self.language, "ar-SA" | "fa-IR" | "ur-PK")
    }

    /// In capitals like .NET's ToUpper: letter by letter, with the dotted Turkish İ.
    pub fn upper(&self, key: &str) -> String {
        let turkish = self.language == "tr-TR";
        self.get(key)
            .chars()
            .map(|c| {
                if turkish && c == 'i' {
                    return 'İ';
                }
                let mut upper = c.to_uppercase();
                match (upper.next(), upper.next()) {
                    (Some(u), None) => u,
                    _ => c, // ß stays ß
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_same_texts() {
        // The benchmark window is not translated into the languages egui cannot draw.
        let optional = |key: &str| key.starts_with("BenchWin_");
        let english: Vec<_> = Texts::all().find(|t| t.language == "en-US").unwrap().iter().map(|(k, _)| k).collect();
        assert_eq!(Texts::all().count(), 29);
        for texts in Texts::all() {
            for key in english.iter().filter(|k| !optional(k)) {
                assert!(texts.entries.iter().any(|(k, _)| k == key), "{key} is missing in {}", texts.language);
            }
        }
    }

    #[test]
    fn capitals_follow_the_language() {
        static ENTRIES: &[(&str, &str)] = &[("a", "disk ışık"), ("b", "Größe")];
        assert_eq!(Texts { language: "tr-TR", entries: ENTRIES }.upper("a"), "DİSK IŞIK");
        assert_eq!(Texts { language: "de-DE", entries: ENTRIES }.upper("b"), "GRÖßE");
    }
}
