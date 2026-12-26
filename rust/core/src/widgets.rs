//! The desktop widgets and their looks, by the names that the settings use.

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
