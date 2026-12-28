//! HotCPU's texts in 50 languages. They stay in the .resx files of the C# program; the build packs
//! them in.

use crate::number::Culture;

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

/// In the order of the list in Settings.
#[rustfmt::skip]
pub const LANGUAGES_IN_ORDER: [&str; 50] = [
    "en-US", "zh-CN", "zh-TW", "es-ES", "hi-IN", "ar-SA", "bn-BD", "pt-BR", "ru-RU", "ja-JP", "pa-IN", "de-DE",
    "fr-FR", "ur-PK", "id-ID", "vi-VN", "ko-KR", "it-IT", "tr-TR", "ta-IN", "te-IN", "mr-IN", "fa-IR", "sw-KE",
    "nl-NL", "pl-PL", "uk-UA", "cs-CZ", "sv-SE",
    "hu-HU", "fil-PH", "ro-RO", "af-ZA", "ms-MY", "el-GR", "fi-FI", "sk-SK", "hr-HR", "th-TH", "he-IL",
    "bg-BG", "da-DK", "be-BY", "nb-NO", "sr-Latn-RS", "si-LK", "lt-LT", "sl-SI", "kk-KZ", "lv-LV",
];

const LEFT_TO_RIGHT: char = '\u{200E}';

/// The texts for one user. Numbers and capitals follow the user's region, such as "de-AT", and the
/// texts are the nearest translation, such as "de-DE".
#[derive(Clone, Debug)]
pub struct Texts {
    pub culture: Culture,
    pub language: &'static str,
    entries: &'static [(&'static str, &'static str)],
}

impl Texts {
    pub fn new(culture: &str) -> Self {
        let language = nearest(culture);
        Self { culture: Culture::new(culture), language, entries: entries(language) }
    }

    /// For the language in the settings, or the one of Windows when there is none.
    pub fn for_setting(language: Option<&str>, windows: &str) -> Self {
        Self::new(language.filter(|l| !l.trim().is_empty()).unwrap_or(windows))
    }

    pub fn all() -> impl Iterator<Item = Texts> {
        LANGUAGES_IN_ORDER.iter().map(|l| Self::new(l))
    }

    /// In English when the translation lacks the text.
    pub fn get<'a>(&self, key: &'a str) -> &'a str {
        let find = |entries: &'static [(&str, &'static str)]| {
            entries.binary_search_by_key(&key, |(k, _)| k).ok().map(|at| entries[at].1)
        };
        find(self.entries).or_else(|| find(entries("en-US"))).unwrap_or(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.entries.iter().copied()
    }

    /// The text in capitals, for headings and gauge labels.
    pub fn upper(&self, key: &str) -> String {
        self.culture.upper(self.get(key))
    }

    /// Puts values into a text such as "{0} of {1}".
    pub fn format(&self, key: &str, values: &[&str]) -> String {
        let mut out = String::new();
        let mut rest = self.get(key);
        while let Some((before, after)) = rest.split_once('{') {
            out += before;
            let place = after.split_once('}').and_then(|(n, after)| Some((n.parse::<usize>().ok()?, after)));
            let Some((place, after)) = place else {
                out.push('{');
                rest = after;
                continue;
            };
            out += &self.keep_together(values.get(place).copied().unwrap_or_default());
            rest = after;
        }
        out + rest
    }

    /// Marks a value such as "12 GB" so that right-to-left text around it does not pull the number
    /// and its unit apart. Unchanged in left-to-right languages.
    pub fn keep_together(&self, value: &str) -> String {
        if self.is_right_to_left() && value.chars().next().is_some_and(|c| !c.is_alphabetic()) {
            format!("{LEFT_TO_RIGHT}{value}{LEFT_TO_RIGHT}")
        } else {
            value.into()
        }
    }

    pub fn is_right_to_left(&self) -> bool {
        matches!(self.language, "ar-SA" | "fa-IR" | "ur-PK" | "he-IL")
    }
}

fn entries(language: &str) -> &'static [(&'static str, &'static str)] {
    TRANSLATIONS.iter().find(|(l, _)| *l == language).map_or(&[], |(_, entries)| entries)
}

/// The translation for a region such as "de-AT", or English.
fn nearest(culture: &str) -> &'static str {
    let find = |matches: &dyn Fn(&str) -> bool| LANGUAGES_IN_ORDER.iter().copied().find(|l| matches(l));
    if let Some(same) = find(&|l| l.eq_ignore_ascii_case(culture)) {
        return same;
    }
    let culture = culture.to_ascii_lowercase();
    let language = culture.split('-').next().unwrap_or_default();
    match language {
        "no" | "nn" => return "nb-NO",
        "tl" => return "fil-PH",
        "iw" => return "he-IL",
        _ => {}
    }
    if language == "zh" {
        let traditional = culture.contains("hant") || culture.ends_with("-hk") || culture.ends_with("-mo");
        return if traditional { "zh-TW" } else { "zh-CN" };
    }
    find(&|l| l.split('-').next() == Some(language)).unwrap_or("en-US")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_text() {
        // The benchmark window is not translated into the languages it cannot draw.
        let english_window = ["hi-IN", "bn-BD", "pa-IN", "ta-IN", "te-IN", "mr-IN", "si-LK"];
        let english = Texts::new("en-US");
        assert_eq!(TRANSLATIONS.len(), LANGUAGES_IN_ORDER.len());
        for texts in Texts::all().filter(|t| t.language != "en-US") {
            let language = texts.language;
            let has_window = !english_window.contains(&language);
            let expected: Vec<_> =
                english.iter().map(|(k, _)| k).filter(|k| has_window || !k.starts_with("BenchWin_")).collect();
            assert_eq!(texts.iter().map(|(k, _)| k).collect::<Vec<_>>(), expected, "{language}");
            assert!(texts.iter().all(|(_, text)| !text.trim().is_empty()), "{language}");
            assert_ne!(texts.get("Common_Save"), english.get("Common_Save"), "{language}");
            assert_eq!(texts.get("SensorItem_Format"), "{0} ({1}°C)");

            // Windows wants pairs of a name and a pattern.
            let filter: Vec<_> = texts.get("SettingsForm_Logging_BrowseFilter").split('|').collect();
            assert_eq!((filter.len(), filter[1], filter[3], filter[5]), (6, "*.csv", "*.json", "*.txt"));
        }
    }

    #[test]
    fn translations_preserve_format_arguments() {
        fn arguments(text: &str) -> Vec<usize> {
            let mut indices: Vec<_> = text
                .split('{')
                .skip(1)
                .filter_map(|s| s.split_once('}')?.0.parse().ok())
                .collect();
            indices.sort_unstable();
            indices
        }

        let english = Texts::new("en-US");
        for texts in Texts::all() {
            for (key, value) in texts.iter() {
                assert_eq!(arguments(value), arguments(english.get(key)), "{} {key}", texts.language);
            }
        }
    }

    #[test]
    fn regions_get_the_nearest_translation() {
        for (culture, expected) in [
            ("de-AT", "de-DE"),
            ("es-MX", "es-ES"),
            ("pt-PT", "pt-BR"),
            ("nl-BE", "nl-NL"),
            ("zh-HK", "zh-TW"),
            ("zh-Hant", "zh-TW"),
            ("zh-SG", "zh-CN"),
            ("sv-SE", "sv-SE"),
            ("fi-FI", "fi-FI"),
            ("el-CY", "el-GR"),
            ("tl-PH", "fil-PH"),
            ("no-NO", "nb-NO"),
            ("nn-NO", "nb-NO"),
            ("sr-Cyrl-RS", "sr-Latn-RS"),
            ("iw-IL", "he-IL"),
            ("et-EE", "en-US"),
        ] {
            assert_eq!(nearest(culture), expected, "{culture}");
        }
        assert!(Texts::new("he").is_right_to_left());
        assert_eq!(Texts::for_setting(Some(" "), "de-AT").culture.name, "de-AT");
        assert_eq!(Texts::for_setting(Some("tr-TR"), "de-AT").language, "tr-TR");
    }

    #[test]
    fn values_go_into_the_text() {
        let english = Texts::new("en-GB");
        assert_eq!(english.format("SensorItem_Format", &["Core", "65"]), "Core (65°C)");
        assert_eq!(english.format("No such text", &[]), "No such text");
        assert_eq!(Texts::new("ar-EG").format("SensorItem_Format", &["Core", "65"]), "Core (\u{200E}65\u{200E}°C)");
    }

    #[test]
    fn capitals_follow_the_language() {
        assert_eq!(Culture::new("tr-TR").upper("disk ışık"), "DİSK IŞIK");
        assert_eq!(Culture::new("tr-TR").lower("DİSK IŞIK"), "disk ışık");
        assert_eq!(Culture::new("de-DE").upper("Größe"), "GRÖßE");
    }
}
