//! Small text helpers that behave like .NET's.

/// For comparing without regard to case, like .NET's `OrdinalIgnoreCase`: letter by letter,
/// so "ß" stays different from "SS".
pub fn fold(text: &str) -> String {
    text.chars().map(upper).collect()
}

pub fn same(a: &str, b: &str) -> bool {
    a.chars().map(upper).eq(b.chars().map(upper))
}

/// `part` in any case.
pub fn contains(text: &str, part: &str) -> bool {
    fold(text).contains(&fold(part))
}

pub fn starts_with(text: &str, start: &str) -> bool {
    let mut text = text.chars().map(upper);
    start.chars().map(upper).all(|c| text.next() == Some(c))
}

/// One letter in capitals for comparing. "ı" and the long s are letters of their own then.
pub fn upper(c: char) -> char {
    if matches!(c, 'ı' | 'ſ') { c } else { capital(c) }
}

/// One letter in capitals; letters that would become several stay as they are.
pub fn capital(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// The first `max` UTF-16 units, which is what .NET counts. Never half a character.
pub fn cut(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &text[..at];
        }
    }
    text
}

pub fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_is_ignored_letter_by_letter() {
        assert!(same("Ağrı", "AĞRı"));
        assert!(!same("straße", "STRASSE") && !same("ı", "I"));
        assert!(starts_with("Core #1", "core") && !starts_with("Co", "core"));
        assert!(contains("NVIDIA GeForce", "geforce"));
    }

    #[test]
    fn cutting_counts_like_dotnet() {
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("ab😀d", 3), "ab");
        assert_eq!(cut("ab😀d", 4), "ab😀");
    }
}
