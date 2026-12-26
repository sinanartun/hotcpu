//! Numbers and capitals the way .NET writes them for the user's language and region.

use crate::text;

const TABLE: &str = include_str!("cultures.txt");

/// A language with a region, such as "de-AT".
#[derive(Clone, Debug, PartialEq)]
pub struct Culture {
    pub name: String,
    decimal: String,
    group: String,
    negative: String,
    /// Digits in the group before the decimal sign and in the ones before that.
    groups: (usize, usize),
}

impl Culture {
    /// Like .NET's invariant culture: for files.
    pub fn invariant() -> Self {
        Self { name: String::new(), decimal: ".".into(), group: ",".into(), negative: "-".into(), groups: (3, 3) }
    }

    pub fn new(name: &str) -> Self {
        let mut known = Some(name);
        while let Some(candidate) = known {
            for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
                let (signs, names) = line.split_once(" | ").expect("a line of the table");
                if !names.split(' ').any(|n| n.eq_ignore_ascii_case(candidate)) {
                    continue;
                }
                let mut signs = signs.split(' ').map(unescape);
                let mut next = || signs.next().expect("four columns");
                let (decimal, group, negative, sizes) = (next(), next(), next(), next());
                let mut sizes = sizes.split(',').map(|s| s.parse().expect("a group size"));
                let first = sizes.next().expect("a group size");
                let groups = (first, sizes.next().unwrap_or(first));
                return Self { name: name.into(), decimal, group, negative, groups };
            }
            known = candidate.rsplit_once('-').map(|(parent, _)| parent);
        }
        Self { name: name.into(), ..Self::invariant() }
    }

    /// "de" of "de-AT".
    pub fn language(&self) -> &str {
        self.name.split('-').next().unwrap_or_default()
    }

    /// Always this many decimals: .NET's "F1".
    pub fn fixed(&self, value: impl Into<f64>, decimals: usize) -> String {
        self.signed(value.into(), |v| format!("{v:.decimals$}"))
    }

    /// Between `min` and `max` decimals: .NET's "0.0" (1, 1) and "0.#" (0, 1).
    pub fn custom(&self, value: impl Digits, min: usize, max: usize) -> String {
        let digits = value.digits();
        self.signed(value.into(), |v| {
            let mut text = round_decimal(v, digits, max);
            while text.contains('.') && text.ends_with('0') && text.len() - text.find('.').unwrap_or(0) - 1 > min {
                text.pop();
            }
            text.trim_end_matches('.').into()
        })
    }

    /// Whole number with thousands signs: .NET's "N0".
    pub fn grouped(&self, value: i64) -> String {
        let mut rest = value.unsigned_abs().to_string();
        let mut parts = Vec::new();
        let mut size = self.groups.0;
        while rest.len() > size {
            parts.push(rest.split_off(rest.len() - size));
            size = self.groups.1;
        }
        parts.push(rest);
        parts.reverse();
        let text = parts.join(&self.group);
        if value < 0 { format!("{}{text}", self.negative) } else { text }
    }

    fn signed(&self, value: f64, write: impl Fn(f64) -> String) -> String {
        if value.is_nan() {
            return "NaN".into();
        }
        let text = if value.is_infinite() { "∞".into() } else { write(value.abs()).replace('.', &self.decimal) };
        let text = if self.name.is_empty() && value.is_infinite() { "Infinity".into() } else { text };
        if value.is_sign_negative() { format!("{}{text}", self.negative) } else { text }
    }

    pub fn upper(&self, text: &str) -> String {
        let dotted = self.has_dotted_i();
        text.chars().map(|c| if dotted && c == 'i' { 'İ' } else { text::capital(c) }).collect()
    }

    pub fn lower(&self, text: &str) -> String {
        let dotted = self.has_dotted_i();
        let lower = |c: char| match c {
            'I' if dotted => 'ı',
            'İ' => {
                if dotted {
                    'i'
                } else {
                    'İ'
                }
            }
            _ => c.to_lowercase().next().unwrap_or(c),
        };
        text.chars().map(lower).collect()
    }

    fn has_dotted_i(&self) -> bool {
        matches!(self.language(), "tr" | "az")
    }
}

/// The two sizes of numbers. .NET looks at fewer digits of the small one.
pub trait Digits: Into<f64> + Copy {
    fn digits(self) -> usize;
}

impl Digits for f32 {
    fn digits(self) -> usize {
        7
    }
}

impl Digits for f64 {
    fn digits(self) -> usize {
        15
    }
}

/// Rounds to `digits` digits first and then half up to `decimals`, as .NET's own formats do.
fn round_decimal(value: f64, digits: usize, decimals: usize) -> String {
    let written = format!("{value:.*e}", digits - 1);
    let (mantissa, exponent) = written.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("a number");
    // The number is 0.DIGITS times ten to the power of `point`.
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let point = exponent + 1;

    let kept = point + decimals as i32;
    let mut out: Vec<u8> = (0..kept.max(0) as usize).map(|i| digits.get(i).copied().unwrap_or(0)).collect();
    let mut carry = kept >= 0 && digits.get(kept as usize).is_some_and(|d| *d >= 5);
    for digit in out.iter_mut().rev() {
        if !carry {
            break;
        }
        carry = *digit == 9;
        *digit = if carry { 0 } else { *digit + 1 };
    }
    let mut point = point.max(-(decimals as i32));
    if carry {
        out.insert(0, 1);
        point += 1;
    }
    let mut text: String = out.iter().map(|d| char::from(b'0' + d)).collect();
    if point <= 0 {
        text.insert_str(0, &"0".repeat(1 + -point as usize));
        point = 1;
    }
    text.insert(point as usize, '.');
    text
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("\\u{") {
        let (code, after) = after.split_once('}').expect("an escape");
        out += before;
        out.extend(u32::from_str_radix(code, 16).ok().and_then(char::from_u32));
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_region() {
        assert_eq!(Culture::new("tr-TR").fixed(1234.56, 1), "1234,6");
        assert_eq!(Culture::new("de-CH").fixed(-0.5, 1), "-0.5");
        assert_eq!(Culture::new("de-LU").grouped(-1_234_567), "-1.234.567");
        assert_eq!(Culture::new("hi-IN").grouped(12_345_678), "1,23,45,678");
        assert_eq!(Culture::new("sv-FI").custom(-2.0, 1, 1), "−2,0");
        assert_eq!(Culture::new("ar-SA").custom(2.5, 1, 1), "2٫5");
        assert_eq!(Culture::new("xx-YY").custom(2.5, 1, 1), "2.5");
    }

    /// The expected texts are .NET's.
    #[test]
    fn rounding_is_the_one_of_dotnet() {
        let c = Culture::invariant();
        for (value, fixed, custom) in [
            (0.25, "0.2", "0.3"),
            (0.35, "0.3", "0.4"),
            (-0.04, "-0.0", "-0.0"),
            (43.25, "43.2", "43.3"),
            (99.95, "100.0", "100.0"),
            (1234567.85, "1234567.9", "1234567.9"),
            (0.0, "0.0", "0.0"),
            (0.05, "0.1", "0.1"),
        ] {
            assert_eq!((c.fixed(value, 1).as_str(), c.custom(value, 1, 1).as_str()), (fixed, custom), "{value}");
        }
        assert_eq!(c.custom(99.95f32, 1, 1), "100.0");
        assert_eq!(c.custom(1_234_567.9f32, 1, 1), "1234568.0");
        assert_eq!(
            (c.custom(3.0, 0, 1), c.custom(3.25, 0, 3), c.custom(120.0, 0, 0)),
            ("3".into(), "3.25".into(), "120".into())
        );
    }
}
