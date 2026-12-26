//! Limits for temperatures, and how they are written. Everything is stored in °C; only the text on
//! screen is in the unit the user chose.

use crate::number::Culture;

pub const CELSIUS: &str = "°C";
/// Range of the limits in Settings (°C).
pub const MIN_LIMIT: f64 = 30.0;
pub const MAX_LIMIT: f64 = 99.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Cool,
    Warm,
    Hot,
    Critical,
}

/// The temperatures (°C) where a device counts as warm, hot and critical.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub warm: f64,
    pub hot: f64,
    pub critical: f64,
}

impl Limits {
    pub const fn new(warm: f64, hot: f64, critical: f64) -> Self {
        Self { warm, hot, critical }
    }

    pub fn level(&self, celsius: f64) -> Level {
        // Comparisons with NaN are false, so a bad reading ends up as Cool.
        if celsius >= self.critical {
            Level::Critical
        } else if celsius >= self.hot {
            Level::Hot
        } else if celsius >= self.warm {
            Level::Warm
        } else {
            Level::Cool
        }
    }

    /// Keeps the limits apart and in order (otherwise levels are skipped and the tray's colors
    /// flicker) and inside the range that Settings can show. Each one leaves room for those above.
    pub fn repaired(&self) -> Self {
        let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
        let warm = finite(self.warm).clamp(MIN_LIMIT, MAX_LIMIT - 2.0);
        let hot = finite(self.hot).clamp(warm + 1.0, MAX_LIMIT - 1.0);
        let critical = finite(self.critical).clamp(hot + 1.0, MAX_LIMIT);
        Self { warm, hot, critical }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Celsius,
    Fahrenheit,
}

impl Unit {
    pub fn sign(self) -> &'static str {
        match self {
            Unit::Celsius => CELSIUS,
            Unit::Fahrenheit => "°F",
        }
    }

    pub fn from_celsius(self, celsius: f64) -> f64 {
        match self {
            Unit::Celsius => celsius,
            Unit::Fahrenheit => celsius * 1.8 + 32.0,
        }
    }

    pub fn to_celsius(self, value: f64) -> f64 {
        match self {
            Unit::Celsius => value,
            Unit::Fahrenheit => (value - 32.0) / 1.8,
        }
    }

    /// Whole degrees without the unit: "65".
    pub fn number(self, celsius: f64, culture: &Culture) -> String {
        culture.custom(self.from_celsius(celsius).round_ties_even(), 0, 0)
    }

    /// Whole degrees with the unit: "65°C".
    pub fn text(self, celsius: f64, culture: &Culture) -> String {
        self.number(celsius, culture) + self.sign()
    }

    /// One decimal with the unit: "65.4°C".
    pub fn precise(self, celsius: f64, culture: &Culture) -> String {
        culture.custom(self.from_celsius(celsius), 1, 1) + self.sign()
    }

    /// The usual unit in a region such as "US", for the first start.
    pub fn for_region(region: &str) -> Self {
        match region {
            "US" | "BS" | "BZ" | "KY" | "PW" | "FM" | "MH" | "LR" | "PR" | "GU" | "VI" | "AS" | "MP" => {
                Unit::Fahrenheit
            }
            _ => Unit::Celsius,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_both_ways() {
        for (celsius, fahrenheit) in [(0.0, 32.0), (65.0, 149.0), (100.0, 212.0)] {
            assert!((Unit::Fahrenheit.from_celsius(celsius) - fahrenheit).abs() < 1e-6);
            assert!((Unit::Fahrenheit.to_celsius(fahrenheit) - celsius).abs() < 1e-6);
            assert_eq!(Unit::Celsius.from_celsius(celsius), celsius);
        }
    }

    #[test]
    fn every_fahrenheit_limit_survives_saving_in_celsius() {
        for f in 86..=210 {
            let f = f64::from(f);
            assert_eq!(Unit::Fahrenheit.from_celsius(Unit::Fahrenheit.to_celsius(f)).round(), f);
        }
    }

    #[test]
    fn first_start_follows_the_region() {
        assert_eq!(Unit::for_region("US"), Unit::Fahrenheit);
        assert_eq!(Unit::for_region("TR"), Unit::Celsius);
        assert_eq!(Unit::for_region("GB"), Unit::Celsius);
    }

    #[test]
    fn texts_are_in_the_chosen_unit() {
        let turkish = Culture::new("tr-TR");
        assert_eq!(Unit::Celsius.precise(65.44, &turkish), "65,4°C");
        assert_eq!(Unit::Fahrenheit.text(65.0, &turkish), "149°F");
    }

    #[test]
    fn limits_stay_apart_and_in_range() {
        for (warm, hot, critical) in
            [(98, 80, 90), (99, 99, 99), (55, 99, 90), (200, 300, 400), (-5, 0, 10), (90, 80, 70)]
        {
            let l = Limits::new(warm.into(), hot.into(), critical.into()).repaired();
            assert!(l.warm >= MIN_LIMIT && l.warm < l.hot && l.hot < l.critical && l.critical <= MAX_LIMIT, "{l:?}");
        }
        assert_eq!(Limits::new(f64::NAN, 60.0, 70.0).repaired(), Limits::new(30.0, 60.0, 70.0));
        assert_eq!(Limits::new(60.0, 75.0, 85.0).level(f64::NAN), Level::Cool);
        assert_eq!(Limits::new(60.0, 75.0, 85.0).level(80.0), Level::Hot);
    }
}
