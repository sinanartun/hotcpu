//! The colors of the windows and widgets.

use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::argb(255, r, g, b)
    }

    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Self {
        Self { a, r, g, b }
    }

    /// As the settings store it.
    pub const fn from_argb(value: i32) -> Self {
        let [a, r, g, b] = value.to_be_bytes();
        Self { a, r, g, b }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// The way from this color to another, 0 to 1. The result is opaque.
    pub fn blend(self, to: Self, part: f64) -> Self {
        let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * part).round_ties_even() as u8;
        Self::rgb(mix(self.r, to.r), mix(self.g, to.g), mix(self.b, to.b))
    }

    /// What this translucent color looks like on an opaque one.
    pub fn over(self, background: Self) -> Self {
        if self.a == 255 { self } else { background.blend(self, f64::from(self.a) / 255.0) }
    }

    /// Relative luminance of WCAG 2.1: 0 is black, 1 is white.
    pub fn luminance(self) -> f64 {
        let channel = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// Contrast of WCAG 2.1, from 1 to 21.
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// This color, made lighter or darker until it can be read on the background.
    pub fn readable_on(self, background: Self, min_contrast: f64) -> Self {
        let target = if background.luminance() < 0.45 { Self::WHITE } else { Self::rgb(16, 18, 24) };
        (0..=20)
            .map(|step| self.blend(target, f64::from(step) / 20.0))
            .find(|c| c.contrast(background) >= min_contrast)
            .unwrap_or(target)
    }
}

/// `name` is what the settings hold.
#[derive(Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub is_dark: bool,
    pub background: Color,
    pub surface: Color,
    pub header: Color,
    pub navigation: Color,
    pub text: Color,
    pub dim_text: Color,
    pub border: Color,
    pub selection: Color,
    pub accent: Color,
    pub warning: Color,
    pub chart_background: Color,
    pub chart_grid: Color,
    pub temperature: Color,
    pub load: Color,
    pub power: Color,
    pub clock: Color,
    pub other: Color,
    /// From the top right to the bottom left corner.
    pub gradient: Option<(Color, Color)>,
}

/// The colors of a small label on top of an accent color.
pub struct Badge {
    pub fill: Color,
    pub border: Color,
    pub text: Color,
}

/// The colors of a window's main button.
pub struct AccentButton {
    pub fill: Color,
    pub hover: Color,
    pub text: Color,
}

/// Follows the light or dark setting of Windows.
pub const AUTO: &str = "Auto";

/// The choices in Settings, in this order.
pub fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once(AUTO).chain(THEMES.iter().map(|t| t.name))
}

/// A readable label for a theme. Only three of them are translated.
pub fn label<'a>(name: &'a str, texts: &crate::texts::Texts) -> &'a str {
    match name {
        AUTO => texts.get("SettingsForm_General_Theme_Auto"),
        "Light" => texts.get("SettingsForm_General_Theme_Light"),
        "Dark" => texts.get("SettingsForm_General_Theme_Dark"),
        other => other,
    }
}

impl Theme {
    pub fn find(name: &str, windows_is_light: bool) -> &'static Self {
        let known = THEMES.iter().find(|t| text::same(t.name, name.trim()));
        known.unwrap_or(&THEMES[usize::from(!windows_is_light)])
    }

    /// A label in the accent color on a surface.
    pub fn badge(&self, accent: Color, surface: Color) -> Badge {
        let (fill, border) = if self.is_dark { (34, 120) } else { (26, 105) };
        let fill = accent.with_alpha(fill).over(surface);
        Badge { fill, border: accent.with_alpha(border).over(surface), text: accent.readable_on(fill, 5.0) }
    }

    /// The main button of a window. Bright accents get dark text. The others get white text, on a fill
    /// that is darkened until the text can be read.
    pub fn accent_button(&self) -> AccentButton {
        const BLACK: Color = Color::rgb(0, 0, 0);
        let accent = self.accent;
        if Color::WHITE.contrast(accent) < 3.0 {
            let hover = Color::WHITE.with_alpha(50).over(accent);
            return AccentButton { fill: accent, hover, text: Color::rgb(20, 20, 20) };
        }
        let fill = (0..=255)
            .step_by(5)
            .map(|alpha| BLACK.with_alpha(alpha).over(accent))
            .find(|fill| Color::WHITE.contrast(*fill) >= 4.5)
            .unwrap_or(BLACK);
        AccentButton { fill, hover: BLACK.with_alpha(30).over(fill), text: Color::WHITE }
    }

    /// The background of a widget: its top right and bottom left color.
    pub fn background_gradient(&self) -> (Color, Color) {
        let top = if self.is_dark { self.surface.blend(self.header, 0.55) } else { self.surface };
        self.gradient.unwrap_or((top, self.header))
    }
}

/// Whether Windows shows apps light. Dark when it does not say.
#[cfg(windows)]
pub fn windows_is_light() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: value and size describe one u32, the only type asked for.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && value != 0
}

/// Light and Dark come first: "Auto" chooses between them.
pub static THEMES: [Theme; 11] = [
    Theme {
        name: "Light",
        is_dark: false,
        background: Color::rgb(243, 243, 243),
        surface: Color::rgb(255, 255, 255),
        header: Color::rgb(248, 248, 248),
        navigation: Color::rgb(235, 235, 235),
        text: Color::rgb(24, 24, 24),
        dim_text: Color::rgb(92, 92, 92),
        border: Color::rgb(208, 208, 208),
        selection: Color::rgb(210, 224, 242),
        accent: Color::rgb(205, 92, 0),
        warning: Color::rgb(180, 95, 0),
        chart_background: Color::rgb(236, 238, 242),
        chart_grid: Color::rgb(205, 210, 218),
        temperature: Color::rgb(215, 55, 20),
        load: Color::rgb(22, 155, 65),
        power: Color::rgb(196, 138, 0),
        clock: Color::rgb(0, 118, 212),
        other: Color::rgb(16, 137, 62),
        gradient: None,
    },
    Theme {
        name: "Dark",
        is_dark: true,
        background: Color::rgb(32, 32, 32),
        surface: Color::rgb(45, 45, 45),
        header: Color::rgb(20, 20, 20),
        navigation: Color::rgb(40, 40, 40),
        text: Color::rgb(255, 255, 255),
        dim_text: Color::rgb(211, 211, 211),
        border: Color::rgb(60, 60, 60),
        selection: Color::rgb(90, 90, 90),
        accent: Color::rgb(255, 165, 0),
        warning: Color::rgb(255, 165, 0),
        chart_background: Color::rgb(30, 30, 30),
        chart_grid: Color::rgb(60, 60, 60),
        temperature: Color::rgb(255, 69, 0),
        load: Color::rgb(0, 255, 0),
        power: Color::rgb(255, 215, 0),
        clock: Color::rgb(0, 191, 255),
        other: Color::rgb(0, 230, 118),
        gradient: None,
    },
    Theme {
        name: "Jade",
        is_dark: true,
        background: Color::rgb(16, 44, 32),
        surface: Color::rgb(25, 66, 48),
        header: Color::rgb(14, 38, 28),
        navigation: Color::rgb(20, 54, 40),
        text: Color::rgb(246, 252, 248),
        dim_text: Color::rgb(178, 214, 194),
        border: Color::rgb(52, 108, 82),
        selection: Color::rgb(46, 112, 82),
        accent: Color::rgb(246, 201, 69),
        warning: Color::rgb(246, 201, 69),
        chart_background: Color::argb(115, 8, 24, 17),
        chart_grid: Color::argb(90, 130, 195, 162),
        temperature: Color::rgb(255, 132, 92),
        load: Color::rgb(118, 238, 168),
        power: Color::rgb(246, 201, 69),
        clock: Color::rgb(116, 222, 232),
        other: Color::rgb(164, 240, 196),
        gradient: Some((Color::rgb(44, 108, 78), Color::rgb(11, 30, 22))),
    },
    Theme {
        name: "Aurora",
        is_dark: true,
        background: Color::rgb(15, 28, 48),
        surface: Color::rgb(24, 42, 70),
        header: Color::rgb(12, 22, 40),
        navigation: Color::rgb(18, 34, 58),
        text: Color::rgb(240, 247, 255),
        dim_text: Color::rgb(168, 196, 226),
        border: Color::rgb(54, 82, 122),
        selection: Color::rgb(46, 92, 138),
        accent: Color::rgb(92, 225, 230),
        warning: Color::rgb(255, 214, 102),
        chart_background: Color::argb(115, 8, 15, 30),
        chart_grid: Color::argb(85, 130, 175, 225),
        temperature: Color::rgb(255, 118, 148),
        load: Color::rgb(92, 225, 230),
        power: Color::rgb(255, 214, 102),
        clock: Color::rgb(162, 155, 254),
        other: Color::rgb(110, 240, 196),
        gradient: Some((Color::rgb(22, 72, 92), Color::rgb(28, 20, 56))),
    },
    Theme {
        name: "Sunset",
        is_dark: true,
        background: Color::rgb(38, 20, 32),
        surface: Color::rgb(58, 30, 46),
        header: Color::rgb(28, 15, 24),
        navigation: Color::rgb(46, 24, 38),
        text: Color::rgb(255, 244, 236),
        dim_text: Color::rgb(222, 184, 180),
        border: Color::rgb(104, 56, 74),
        selection: Color::rgb(124, 62, 82),
        accent: Color::rgb(255, 179, 107),
        warning: Color::rgb(255, 210, 112),
        chart_background: Color::argb(115, 18, 8, 15),
        chart_grid: Color::argb(85, 220, 150, 155),
        temperature: Color::rgb(255, 107, 107),
        load: Color::rgb(255, 179, 107),
        power: Color::rgb(255, 224, 115),
        clock: Color::rgb(228, 136, 255),
        other: Color::rgb(255, 154, 162),
        gradient: Some((Color::rgb(92, 38, 54), Color::rgb(22, 13, 24))),
    },
    Theme {
        name: "Ocean",
        is_dark: true,
        background: Color::rgb(11, 30, 48),
        surface: Color::rgb(19, 48, 74),
        header: Color::rgb(9, 24, 40),
        navigation: Color::rgb(15, 38, 60),
        text: Color::rgb(240, 248, 255),
        dim_text: Color::rgb(166, 200, 228),
        border: Color::rgb(42, 86, 122),
        selection: Color::rgb(36, 98, 146),
        accent: Color::rgb(255, 209, 102),
        warning: Color::rgb(255, 209, 102),
        chart_background: Color::argb(115, 5, 16, 28),
        chart_grid: Color::argb(85, 120, 178, 224),
        temperature: Color::rgb(255, 126, 95),
        load: Color::rgb(72, 219, 184),
        power: Color::rgb(255, 209, 102),
        clock: Color::rgb(96, 196, 255),
        other: Color::rgb(128, 232, 212),
        gradient: Some((Color::rgb(22, 74, 110), Color::rgb(8, 20, 36))),
    },
    Theme {
        name: "Nord",
        is_dark: true,
        background: Color::rgb(46, 52, 64),
        surface: Color::rgb(59, 66, 82),
        header: Color::rgb(36, 41, 51),
        navigation: Color::rgb(50, 57, 71),
        text: Color::rgb(236, 239, 244),
        dim_text: Color::rgb(184, 194, 210),
        border: Color::rgb(76, 86, 106),
        selection: Color::rgb(62, 88, 122),
        accent: Color::rgb(136, 192, 208),
        warning: Color::rgb(235, 203, 139),
        chart_background: Color::rgb(46, 52, 64),
        chart_grid: Color::rgb(72, 82, 101),
        temperature: Color::rgb(208, 135, 112),
        load: Color::rgb(163, 190, 140),
        power: Color::rgb(235, 203, 139),
        clock: Color::rgb(136, 192, 208),
        other: Color::rgb(129, 161, 193),
        gradient: None,
    },
    Theme {
        name: "Cyberpunk",
        is_dark: true,
        background: Color::rgb(15, 16, 30),
        surface: Color::rgb(24, 26, 48),
        header: Color::rgb(10, 11, 22),
        navigation: Color::rgb(20, 22, 42),
        text: Color::rgb(240, 244, 255),
        dim_text: Color::rgb(158, 168, 208),
        border: Color::rgb(62, 46, 98),
        selection: Color::rgb(95, 36, 112),
        accent: Color::rgb(255, 42, 133),
        warning: Color::rgb(255, 211, 0),
        chart_background: Color::rgb(18, 20, 38),
        chart_grid: Color::rgb(52, 42, 82),
        temperature: Color::rgb(255, 42, 133),
        load: Color::rgb(0, 240, 255),
        power: Color::rgb(255, 211, 0),
        clock: Color::rgb(177, 108, 255),
        other: Color::rgb(57, 255, 140),
        gradient: None,
    },
    Theme {
        name: "Dracula",
        is_dark: true,
        background: Color::rgb(40, 42, 54),
        surface: Color::rgb(52, 55, 70),
        header: Color::rgb(30, 31, 41),
        navigation: Color::rgb(45, 48, 62),
        text: Color::rgb(248, 248, 242),
        dim_text: Color::rgb(176, 184, 214),
        border: Color::rgb(68, 71, 90),
        selection: Color::rgb(74, 86, 128),
        accent: Color::rgb(189, 147, 249),
        warning: Color::rgb(255, 184, 108),
        chart_background: Color::rgb(40, 42, 54),
        chart_grid: Color::rgb(68, 71, 90),
        temperature: Color::rgb(255, 85, 85),
        load: Color::rgb(80, 250, 123),
        power: Color::rgb(241, 250, 140),
        clock: Color::rgb(139, 233, 253),
        other: Color::rgb(255, 121, 198),
        gradient: None,
    },
    Theme {
        name: "Emerald",
        is_dark: true,
        background: Color::rgb(14, 24, 19),
        surface: Color::rgb(22, 37, 29),
        header: Color::rgb(9, 17, 13),
        navigation: Color::rgb(18, 31, 24),
        text: Color::rgb(232, 250, 238),
        dim_text: Color::rgb(150, 190, 166),
        border: Color::rgb(42, 74, 56),
        selection: Color::rgb(38, 96, 65),
        accent: Color::rgb(0, 230, 118),
        warning: Color::rgb(255, 196, 0),
        chart_background: Color::rgb(14, 25, 19),
        chart_grid: Color::rgb(36, 64, 48),
        temperature: Color::rgb(255, 112, 67),
        load: Color::rgb(0, 230, 118),
        power: Color::rgb(255, 213, 79),
        clock: Color::rgb(38, 198, 218),
        other: Color::rgb(105, 240, 174),
        gradient: None,
    },
    Theme {
        name: "Catppuccin",
        is_dark: true,
        background: Color::rgb(30, 30, 46),
        surface: Color::rgb(42, 42, 60),
        header: Color::rgb(24, 24, 37),
        navigation: Color::rgb(36, 36, 54),
        text: Color::rgb(205, 214, 244),
        dim_text: Color::rgb(166, 173, 200),
        border: Color::rgb(69, 71, 90),
        selection: Color::rgb(88, 91, 112),
        accent: Color::rgb(250, 179, 135),
        warning: Color::rgb(249, 226, 175),
        chart_background: Color::rgb(30, 30, 46),
        chart_grid: Color::rgb(62, 64, 84),
        temperature: Color::rgb(243, 139, 168),
        load: Color::rgb(166, 227, 161),
        power: Color::rgb(249, 226, 175),
        clock: Color::rgb(137, 180, 250),
        other: Color::rgb(148, 226, 213),
        gradient: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_button_can_be_read_in_every_theme() {
        for theme in &THEMES {
            let button = theme.accent_button();
            assert!(button.text.contrast(button.fill) >= 4.5, "{}", theme.name);
            assert!(button.text.contrast(button.hover) >= 4.5, "{}", theme.name);
        }
    }

    #[test]
    fn auto_and_unknown_themes_follow_windows() {
        assert_eq!(Theme::find(" ocean ", true).name, "Ocean");
        assert_eq!(Theme::find("Auto", true).name, "Light");
        assert_eq!(Theme::find("Auto", false).name, "Dark");
        assert_eq!(Theme::find("Neon", false).name, "Dark");
        assert_eq!(names().take(3).collect::<Vec<_>>(), ["Auto", "Light", "Dark"]);
    }

    #[test]
    fn texts_can_be_read_in_every_theme() {
        for theme in &THEMES {
            for accent in [theme.accent, theme.temperature, theme.load, theme.power, theme.clock] {
                assert!(accent.readable_on(theme.surface, 4.5).contrast(theme.surface) >= 4.5, "{}", theme.name);
                let badge = theme.badge(accent, theme.surface);
                assert!(badge.text.contrast(badge.fill) >= 5.0, "{}", theme.name);
            }
            assert!(theme.text.contrast(theme.surface) >= 7.0, "{}", theme.name);
        }
    }

    #[test]
    fn mixes_colors() {
        assert_eq!(Color::rgb(0, 100, 255).blend(Color::rgb(255, 0, 255), 0.5), Color::rgb(128, 50, 255));
        assert_eq!(Color::argb(0, 9, 9, 9).over(Color::WHITE), Color::WHITE);
        assert!((Color::WHITE.contrast(Color::rgb(0, 0, 0)) - 21.0).abs() < 1e-9);
    }
}
