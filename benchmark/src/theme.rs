//! Window colors. HotCPU passes the palette of the theme selected in its settings
//! with `--theme`, so the colors themselves are only defined in HotCPU.

use eframe::egui::Color32;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// Main area.
    pub background: Color32,
    /// Header bar.
    pub header: Color32,
    /// Results sidebar.
    pub panel: Color32,
    pub card: Color32,
    /// Bar tracks, the text field and the empty 3D stage.
    pub track: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// Start of the progress gradient, which ends in `accent`.
    pub hot: Color32,
    pub info: Color32,
    pub good: Color32,
    pub warning: Color32,
}

/// Used when the benchmark is started on its own, without HotCPU.
pub const DEFAULT: Theme = Theme {
    dark: true,
    background: Color32::from_rgb(12, 15, 22),
    header: Color32::from_rgb(17, 21, 30),
    panel: Color32::from_rgb(17, 21, 30),
    card: Color32::from_rgb(23, 29, 41),
    track: Color32::from_rgb(10, 13, 20),
    border: Color32::from_rgb(44, 54, 74),
    text: Color32::from_rgb(241, 245, 249),
    muted: Color32::from_rgb(148, 163, 184),
    accent: Color32::from_rgb(255, 184, 77),
    hot: Color32::from_rgb(255, 107, 74),
    info: Color32::from_rgb(56, 189, 248),
    good: Color32::from_rgb(74, 222, 128),
    warning: Color32::from_rgb(255, 184, 77),
};

static ACTIVE: OnceLock<Theme> = OnceLock::new();

/// Sets the theme for the lifetime of the process. Only the first call counts.
pub fn set(theme: Theme) {
    let _ = ACTIVE.set(theme);
}

pub fn theme() -> &'static Theme {
    ACTIVE.get().unwrap_or(&DEFAULT)
}

impl Theme {
    /// Parses `dark=1,background=202020,…`. Unknown keys and bad values are ignored, so
    /// HotCPU and the benchmark can be updated separately.
    pub fn parse(spec: &str) -> Self {
        let mut t = DEFAULT;
        for (key, value) in spec.split(',').filter_map(|p| p.split_once('=')) {
            if key == "dark" {
                t.dark = value != "0";
                continue;
            }
            let slot = match key {
                "background" => &mut t.background,
                "header" => &mut t.header,
                "panel" => &mut t.panel,
                "card" => &mut t.card,
                "track" => &mut t.track,
                "border" => &mut t.border,
                "text" => &mut t.text,
                "muted" => &mut t.muted,
                "accent" => &mut t.accent,
                "hot" => &mut t.hot,
                "info" => &mut t.info,
                "good" => &mut t.good,
                "warning" => &mut t.warning,
                _ => continue,
            };
            if value.len() == 6 {
                if let Ok(rgb) = u32::from_str_radix(value, 16) {
                    *slot = Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
                }
            }
        }
        t
    }

    /// Text drawn on top of `accent`: black or white, whichever contrasts more.
    pub fn on_accent(&self) -> Color32 {
        let lin = |c: u8| (c as f32 / 255.0).powf(2.2);
        let a = self.accent;
        let l = 0.2126 * lin(a.r()) + 0.7152 * lin(a.g()) + 0.0722 * lin(a.b());
        if (l + 0.05) / 0.05 >= 1.05 / (l + 0.05) {
            Color32::from_rgb(18, 20, 26)
        } else {
            Color32::WHITE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_keys_and_ignores_the_rest() {
        let t = Theme::parse("dark=0,background=F3F3F3,accent=CD5C00,future=123456,text=oops,card=é12345");
        assert!(!t.dark);
        assert_eq!(t.background, Color32::from_rgb(0xF3, 0xF3, 0xF3));
        assert_eq!(t.accent, Color32::from_rgb(0xCD, 0x5C, 0x00));
        assert_eq!((t.text, t.card), (DEFAULT.text, DEFAULT.card));
        assert_eq!(Theme::parse(""), DEFAULT);
    }

    #[test]
    fn accent_text_contrasts() {
        assert_eq!(Theme::parse("accent=000080").on_accent(), Color32::WHITE);
        assert_ne!(DEFAULT.on_accent(), Color32::WHITE);
    }
}
