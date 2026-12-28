//! Texts of the window in the language HotCPU passes with `--lang`.
//!
//! egui draws characters in the order it gets them and does not join Arabic letters, so
//! Arabic-script letters are joined here. Hebrew and Arabic text are put in visual order.

use eframe::egui;
use std::sync::atomic::{AtomicUsize, Ordering};

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

const ENGLISH: &str = "en-US";
static ACTIVE: AtomicUsize = AtomicUsize::new(usize::MAX);

#[cfg(test)]
thread_local!(static TEST_LANGUAGE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });

/// Chooses the language. Stays in English when it is unknown or has no font on this PC.
pub fn set(lang: &str) {
    if let Some(i) = LANGUAGES.iter().position(|(l, _)| l.eq_ignore_ascii_case(lang)) {
        if fallback_font(LANGUAGES[i].0).map_or(true, |(file, _)| fonts_dir().join(file).is_file()) {
            ACTIVE.store(i, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
pub fn set_for_test(lang: &str) {
    TEST_LANGUAGE.set(LANGUAGES.iter().position(|(l, _)| *l == lang));
}

fn active() -> &'static (&'static str, &'static [(&'static str, &'static str)]) {
    #[cfg(test)]
    if let Some(i) = TEST_LANGUAGE.get() {
        return &LANGUAGES[i];
    }
    LANGUAGES
        .get(ACTIVE.load(Ordering::Relaxed))
        .unwrap_or_else(|| LANGUAGES.iter().find(|(l, _)| *l == ENGLISH).expect("English texts"))
}

pub fn language() -> &'static str {
    active().0
}

pub fn is_rtl() -> bool {
    matches!(&language()[..2], "ar" | "fa" | "ur" | "he")
}

pub fn fonts_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("Fonts")
}

/// The Windows font with the characters Segoe UI lacks, and its index in the file.
pub fn fallback_font(lang: &str) -> Option<(&'static str, u32)> {
    match lang {
        "zh-CN" => Some(("msyh.ttc", 0)),
        "zh-TW" => Some(("msjh.ttc", 0)),
        "ja-JP" => Some(("YuGothR.ttc", 0)),
        "th-TH" => Some(("tahoma.ttf", 0)),
        "ko-KR" => Some(("malgun.ttf", 0)),
        _ => None,
    }
}

/// The text for `key`, in reading order. Pass it through [`vis`] or [`wrapped`] to draw it.
pub fn t(key: &str) -> &'static str {
    let find = |texts: &'static [(&'static str, &'static str)]| texts.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    find(active().1)
        .or_else(|| LANGUAGES.iter().find(|(l, _)| *l == ENGLISH).and_then(|(_, texts)| find(texts)))
        .unwrap_or_else(|| {
            debug_assert!(false, "missing text {key}");
            ""
        })
}

/// [`t`] with `{0}`, `{1}`… filled in.
pub fn tf(key: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = t(key);
    while let Some(open) = rest.find('{') {
        let (before, from) = rest.split_at(open);
        out.push_str(before);
        let close = from.find('}').unwrap_or(from.len() - 1);
        match from[1..close].parse::<usize>().ok().and_then(|n| args.get(n)) {
            // In right-to-left text a value keeps its own direction: "12 GB", not "GB 12".
            Some(arg) if is_rtl() => {
                out.push(LRM);
                out.push_str(arg);
                out.push(LRM);
            }
            Some(arg) => out.push_str(arg),
            None => out.push_str(&from[..=close]),
        }
        rest = &from[close + 1..];
    }
    out + rest
}

/// [`t`] in capitals, as this language writes them.
pub fn upper(key: &str) -> String {
    let text = t(key);
    if language() == "tr-TR" {
        text.replace('i', "İ").to_uppercase()
    } else {
        text.to_uppercase()
    }
}

/// A whole number with this language's thousands separator, e.g. `178,110`.
/// Keep in step with `BenchmarkResult.FormatScore` in HotCPU, which shows the same scores.
pub fn whole_number(n: u64) -> String {
    let separator = match &language()[..2] {
        "de" | "es" | "id" | "it" | "nl" | "pt" | "tr" | "vi" | "da" | "el" | "ro" | "sr" | "hr" | "sl" => '.',
        "cs" | "fr" | "pl" | "ru" | "sv" | "uk" | "af" | "be" | "bg" | "hu" | "kk" | "lv" | "sk" | "fi" | "lt" | "nb" => '\u{A0}',
        _ => ',',
    };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// Left-to-right mark: invisible, keeps the text next to it in left-to-right order.
pub const LRM: char = '\u{200E}';

/// One line of text, ready for egui to draw.
pub fn vis(text: &str) -> String {
    if is_rtl() && text.chars().any(is_rtl_script) {
        visual_order(&shape(text))
    } else {
        text.replace(LRM, "")
    }
}

/// Text that may need several lines. Right-to-left text is broken here, because egui would
/// break the reordered text and so put its beginning on the last line.
pub fn wrapped(ui: &egui::Ui, text: &str, size: f32) -> String {
    if !is_rtl() || !text.chars().any(is_rtl_script) {
        return text.replace(LRM, "");
    }
    let max = ui.available_width() - 2.0;
    let font = egui::FontId::proportional(size);
    let width = |line: &str| {
        ui.painter().layout_no_wrap(vis(line), font.clone(), egui::Color32::WHITE).size().x
    };
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && width(&longer) > max {
            lines.push(vis(&line));
            line = word.to_owned();
        } else {
            line = longer;
        }
    }
    lines.push(vis(&line));
    lines.join("\n")
}

/// A row that starts where reading starts: left, or right in right-to-left languages.
pub fn row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if is_rtl() {
        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), add).inner
    } else {
        ui.horizontal(add).inner
    }
}

/// The rest of a [`row`], filled from the opposite side.
pub fn row_end() -> egui::Layout {
    if is_rtl() {
        egui::Layout::left_to_right(egui::Align::Center)
    } else {
        egui::Layout::right_to_left(egui::Align::Center)
    }
}

/// A column of texts aligned to the side where reading starts.
pub fn column<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let align = if is_rtl() { egui::Align::Max } else { egui::Align::Min };
    ui.with_layout(egui::Layout::top_down(align), add).inner
}

fn is_rtl_script(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{06FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')
}

/// Letter, its isolated form, and how many forms follow it: 1 (never joins), 2 (joins the
/// letter before: isolated, final) or 4 (isolated, final, initial, medial).
const FORMS: [(char, u32, u8); 51] = [
    ('ء', 0xFE80, 1), ('آ', 0xFE81, 2), ('أ', 0xFE83, 2), ('ؤ', 0xFE85, 2), ('إ', 0xFE87, 2),
    ('ئ', 0xFE89, 4), ('ا', 0xFE8D, 2), ('ب', 0xFE8F, 4), ('ة', 0xFE93, 2), ('ت', 0xFE95, 4),
    ('ث', 0xFE99, 4), ('ج', 0xFE9D, 4), ('ح', 0xFEA1, 4), ('خ', 0xFEA5, 4), ('د', 0xFEA9, 2),
    ('ذ', 0xFEAB, 2), ('ر', 0xFEAD, 2), ('ز', 0xFEAF, 2), ('س', 0xFEB1, 4), ('ش', 0xFEB5, 4),
    ('ص', 0xFEB9, 4), ('ض', 0xFEBD, 4), ('ط', 0xFEC1, 4), ('ظ', 0xFEC5, 4), ('ع', 0xFEC9, 4),
    ('غ', 0xFECD, 4), ('ف', 0xFED1, 4), ('ق', 0xFED5, 4), ('ك', 0xFED9, 4), ('ل', 0xFEDD, 4),
    ('م', 0xFEE1, 4), ('ن', 0xFEE5, 4), ('ه', 0xFEE9, 4), ('و', 0xFEED, 2), ('ى', 0xFEEF, 2),
    ('ي', 0xFEF1, 4), ('ٹ', 0xFB66, 4), ('پ', 0xFB56, 4), ('چ', 0xFB7A, 4), ('ڈ', 0xFB88, 2),
    ('ڑ', 0xFB8C, 2), ('ژ', 0xFB8A, 2), ('ک', 0xFB8E, 4), ('گ', 0xFB92, 4), ('ں', 0xFB9E, 2),
    ('ۀ', 0xFBA4, 2), ('ہ', 0xFBA6, 4), ('ھ', 0xFBAA, 4), ('ے', 0xFBAE, 2), ('ۓ', 0xFBB0, 2),
    ('ی', 0xFBFC, 4),
];

fn form(c: char) -> Option<(u32, u8)> {
    FORMS.iter().find(|f| f.0 == c).map(|f| (f.1, f.2))
}

/// Replaces Arabic letters with their joined forms. Vowel marks are left out: egui has no way
/// to place them, and everyday text is written without them.
fn shape(text: &str) -> Vec<char> {
    let chars: Vec<char> = text
        .chars()
        .filter(|c| !matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}'))
        .collect();
    let joins_next = |i: usize| form(chars[i]).is_some_and(|f| f.1 == 4) || chars[i] == 'ـ';
    let joins_prev = |i: usize| form(chars[i]).is_some_and(|f| f.1 >= 2) || chars[i] == 'ـ';

    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let before = i > 0 && joins_next(i - 1);
        if c == 'ل' {
            let ligature = match chars.get(i + 1) {
                Some('آ') => 0xFEF5,
                Some('أ') => 0xFEF7,
                Some('إ') => 0xFEF9,
                Some('ا') => 0xFEFB,
                _ => 0,
            };
            if ligature != 0 {
                let joined = before && joins_prev(i);
                out.extend(char::from_u32(ligature + joined as u32));
                i += 2;
                continue;
            }
        }
        match form(c) {
            Some((isolated, count)) => {
                let prev = before && count >= 2;
                let next = count == 4 && i + 1 < chars.len() && joins_prev(i + 1);
                let offset = prev as u32 + 2 * next as u32;
                out.extend(char::from_u32(isolated + offset));
            }
            None if c == '\u{200C}' => {} // only there to stop joining
            None => out.push(c),
        }
        i += 1;
    }
    out
}

/// The parts of the Unicode bidirectional algorithm that one line in a right-to-left
/// paragraph with embedded Latin words and numbers needs.
fn visual_order(chars: &[char]) -> String {
    #[derive(Clone, Copy, PartialEq)]
    enum Dir {
        Rtl,
        Ltr,
        Number,
        Neutral,
    }
    let n = chars.len();
    let mut dirs: Vec<Dir> = Vec::with_capacity(n);
    let mut after_latin = false;
    for &c in chars {
        dirs.push(if c.is_ascii_digit() || matches!(c, '۰'..='۹' | '٠'..='٩') {
            if after_latin { Dir::Ltr } else { Dir::Number }
        } else if is_rtl_script(c) && c.is_alphabetic() {
            after_latin = false;
            Dir::Rtl
        } else if c.is_alphabetic() || c == LRM {
            after_latin = true;
            Dir::Ltr
        } else {
            Dir::Neutral
        });
    }
    // Signs that belong to a number: 1,000  3/4  30%  #2
    let number = |d: Option<&Dir>| matches!(d, Some(Dir::Number));
    for i in 0..n {
        let (prev, next) = (i.checked_sub(1).and_then(|p| dirs.get(p)), dirs.get(i + 1));
        let between = matches!(chars[i], '.' | ',' | ':' | '/' | '-') && number(prev) && number(next);
        let beside = matches!(chars[i], '%' | '#' | '$' | '°') && (number(prev) || number(next));
        if dirs[i] == Dir::Neutral && (between || beside) {
            dirs[i] = Dir::Number;
        }
    }
    // Everything else between two left-to-right parts stays with them.
    let mut i = 0;
    while i < n {
        if dirs[i] != Dir::Neutral {
            i += 1;
            continue;
        }
        let end = (i..n).find(|&k| dirs[k] != Dir::Neutral).unwrap_or(n);
        let inside = i > 0 && dirs[i - 1] == Dir::Ltr && end < n && dirs[end] == Dir::Ltr;
        dirs[i..end].fill(if inside { Dir::Ltr } else { Dir::Rtl });
        i = end;
    }

    let mut out = String::new();
    let mut end = n;
    while end > 0 {
        let rtl = dirs[end - 1] == Dir::Rtl;
        let start = (0..end).rev().find(|&k| (dirs[k] == Dir::Rtl) != rtl).map_or(0, |k| k + 1);
        if rtl {
            out.extend(chars[start..end].iter().rev().map(|&c| match c {
                '(' => ')',
                ')' => '(',
                '[' => ']',
                ']' => '[',
                '«' => '»',
                '»' => '«',
                other => other,
            }));
        } else {
            out.extend(chars[start..end].iter().filter(|&&c| c != LRM));
        }
        end = start;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_text() {
        let english = LANGUAGES.iter().find(|(l, _)| *l == ENGLISH).unwrap().1;
        assert!(english.len() > 50);
        assert!(LANGUAGES.len() > 20);
        for (lang, texts) in LANGUAGES {
            for (key, value) in english {
                let own = texts.iter().find(|(k, _)| k == key).map(|(_, v)| *v);
                let own = own.unwrap_or_else(|| panic!("{lang} lacks {key}"));
                for n in 0..4 {
                    let hole = format!("{{{n}}}");
                    assert_eq!(value.contains(&hole), own.contains(&hole), "{lang} {key} {hole}");
                }
            }
        }
    }

    #[test]
    fn unknown_languages_stay_in_english() {
        assert_eq!(language(), ENGLISH);
        set("xx-XX");
        assert_eq!(language(), ENGLISH);
    }

    #[test]
    fn hebrew_keeps_numbers_and_acronyms_in_reading_order() {
        set_for_test("he-IL");
        assert_eq!(vis("בדיקה CPU 30"), "CPU 30 הקידב");
    }

    #[test]
    fn arabic_is_joined_and_reordered() {
        set_for_test("ar-SA");
        // seen + lam-alef + meem: initial, ligature (joined), isolated; last letter first.
        assert_eq!(vis("سلام"), "\u{FEE1}\u{FEFC}\u{FEB3}");
        // Numbers and Latin words keep their own order inside the sentence.
        assert_eq!(vis("ب \u{200E}1,000 GB\u{200E} ب"), "\u{FE8F} 1,000 GB \u{FE8F}");
        assert_eq!(vis("ب (AGC) ب"), "\u{FE8F} (AGC) \u{FE8F}");
        assert_eq!(vis("ب 30/45"), "30/45 \u{FE8F}");
        assert_eq!(vis("AMD Ryzen"), "AMD Ryzen");
    }

    /// Draws every text of every language with the fonts the window uses.
    #[test]
    #[cfg(windows)]
    fn fonts_cover_every_language() {
        for (lang, texts) in LANGUAGES {
            if let Some((file, _)) = fallback_font(lang) {
                if !fonts_dir().join(file).is_file() {
                    continue;
                }
            }
            set_for_test(lang);
            let ctx = egui::Context::default();
            crate::ui::configure_theme(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            for (key, value) in *texts {
                for c in vis(value).chars().filter(|c| !c.is_whitespace()) {
                    let ok = ctx.fonts(|f| f.has_glyph(&egui::FontId::proportional(14.0), c));
                    assert!(ok, "{lang} {key}: no glyph for {c:?} (U+{:04X})", c as u32);
                }
            }
        }
    }
}
