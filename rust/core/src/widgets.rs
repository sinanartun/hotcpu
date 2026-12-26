//! The desktop widgets and their looks, by the names that the settings use.

use crate::layout::Size;

macro_rules! names {
    ($(#[$doc:meta])* $kind:ident { $($name:ident),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum $kind { $($name),+ }

        impl $kind {
            pub const ALL: &[$kind] = &[$($kind::$name),+];

            pub fn name(self) -> &'static str {
                match self { $($kind::$name => stringify!($name)),+ }
            }
        }
    };
}

names! {
    /// What a widget shows.
    Slot { Cpu, Gpu, Cost, Ram, Network, Disk }
}

names! {
    Style {
        Bento, Compact, Gauge, Minimal, Terminal, Editorial, Nothing, IStat, Cockpit, Pillar, SciFi, AnalogVu,
        Histogram, WideBanner, RingMatrix,
    }
}

impl Style {
    /// The size of a widget at 96 DPI and a widget scale of 100%.
    pub fn base_size(self, slot: Slot) -> Size {
        let (width, height) = match self {
            Style::Compact => (288, 102),
            Style::Gauge => (242, 266),
            Style::Minimal => (194, 74),
            Style::Terminal => (276, 232),
            Style::Editorial => (286, 224),
            Style::Nothing => (262, 236),
            Style::IStat => (276, 226),
            Style::Cockpit => (308, 184),
            Style::Pillar => (118, 294),
            Style::SciFi => (292, 218),
            Style::AnalogVu => (296, 198),
            Style::Histogram => (298, 210),
            Style::WideBanner => (408, 92),
            Style::RingMatrix => (264, 246),
            Style::Bento => match slot {
                Slot::Cpu | Slot::Gpu => (272, 326),
                Slot::Cost => (276, 268),
                Slot::Ram => (276, 236),
                Slot::Network => (276, 248),
                Slot::Disk => (276, 262),
            },
        };
        Size::new(width, height)
    }

    pub fn parse(name: &str) -> Self {
        let name = name.trim();
        Self::ALL.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name)).unwrap_or(Style::Bento)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_styles_become_the_default() {
        assert_eq!(Style::parse(" ringMATRIX "), Style::RingMatrix);
        assert_eq!(Style::parse("IStat"), Style::IStat);
        assert_eq!(Style::parse(""), Style::Bento);
        assert_eq!(Style::parse("Neon"), Style::Bento);
        assert_eq!(Style::ALL.len(), 15);
    }
}
