//! The currencies for the costs, each with what a normal household pays for electricity.

use crate::settings::{Settings, region};
use crate::text::same;

/// What every currency started with until 1.15.
const OLD_DEFAULT_RATE: f64 = 0.15;

pub struct Currency {
    /// Shown with the amounts. Some countries share one.
    pub sign: &'static str,
    pub code: &'static str,
    /// What follows the sign in the list.
    pub name: &'static str,
    /// The usual price of one kWh for a household, with taxes and grid fees.
    pub rate: f64,
}

const fn currency(sign: &'static str, code: &'static str, rate: f64) -> Currency {
    Currency { sign, code, name: code, rate }
}

const fn named(sign: &'static str, name: &'static str, rate: f64) -> Currency {
    Currency { sign, code: sign, name, rate }
}

/// Looked up in December 2026. Without another note a price is the one that globalpetrolprices.com
/// gives for households in March 2026. "Eurostat" is table nrg_pc_204, first half of 2026, for
/// 2,500 to 5,000 kWh a year.
pub const ALL: [Currency; 34] = [
    currency("$", "USD", 0.18), // EIA, January to October 2026
    currency("€", "EUR", 0.29), // Eurostat, euro area
    currency("₺", "TRY", 3.24), // EPDK since April 2026, up to 8 kWh a day
    currency("£", "GBP", 0.33), // Ofgem's price cap from January 2027
    currency("¥", "JPY", 32.8),
    currency("¥", "CNY", 0.53),
    currency("₹", "INR", 6.86),
    currency("₩", "KRW", 171.0),
    named("CHF", "Swiss", 0.27), // ElCom, median for 2027
    currency("C$", "CAD", 0.17),
    currency("A$", "AUD", 0.39),
    currency("R$", "BRL", 0.94),
    currency("zł", "PLN", 1.27), // Eurostat
    currency("kr", "SEK", 3.3),  // Eurostat
    currency("kr", "NOK", 2.23), // Eurostat
    currency("kr", "DKK", 1.77), // Eurostat
    currency("Kč", "CZK", 7.01), // Eurostat
    currency("Ft", "HUF", 42.4), // Eurostat
    currency("₽", "RUB", 6.63),  // average of the regions, October 2026
    currency("₴", "UAH", 4.32),  // the fixed price, also from January 2027
    currency("₪", "ILS", 0.67),
    currency("฿", "THB", 3.97),
    currency("₱", "PHP", 12.95),
    currency("₫", "VND", 2260.0), // EVN since November 2026, 200 kWh a month with 8% tax
    currency("Rp", "IDR", 1445.0),
    currency("RM", "MYR", 0.25), // TNB, 300 to 400 kWh a month
    currency("MX$", "MXN", 2.1),
    currency("S$", "SGD", 0.29),
    currency("HK$", "HKD", 1.38),
    currency("NT$", "TWD", 3.23),
    currency("NZ$", "NZD", 0.41),
    currency("R", "ZAR", 4.52),
    named("AED", "UAE", 0.29),
    named("SAR", "Saudi", 0.2),
];

/// The place of the user's currency in the list. Versions until 1.15 saved only the sign; when
/// several currencies have it, the price tells which one is meant, or the user's region when the
/// price was never changed.
pub fn chosen(settings: &Settings) -> Option<usize> {
    chosen_in(settings, region)
}

fn chosen_in(settings: &Settings, region: impl Fn() -> String) -> Option<usize> {
    let with_sign = || ALL.iter().enumerate().filter(|(_, c)| same(c.sign, &settings.currency_symbol));
    let by_code = with_sign().find(|(_, c)| settings.currency_code.as_deref().is_some_and(|code| same(c.code, code)));
    let distance = |c: &Currency| (c.rate / settings.electricity_rate_per_kwh).ln().abs();
    // The code of a currency starts with that of its country.
    let by_region = || {
        let region =
            Some(region()).filter(|r| r.len() == 2 && settings.electricity_rate_per_kwh == OLD_DEFAULT_RATE)?;
        with_sign().find(|(_, c)| same(&c.code[..2], &region))
    };
    let by_price = || with_sign().min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)));
    by_code.or_else(by_region).or_else(by_price).map(|(at, _)| at)
}

/// The price to offer when the user picks this currency: the usual one there, or the user's own
/// again after a look at other currencies.
pub fn rate_for(at: usize, saved: &Settings) -> f64 {
    let rate = saved.electricity_rate_per_kwh;
    if chosen(saved) == Some(at) && rate != OLD_DEFAULT_RATE { rate } else { ALL[at].rate }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::RATE;

    fn saved(sign: &str, code: Option<&str>, rate: f64) -> Settings {
        Settings {
            currency_symbol: sign.into(),
            currency_code: code.map(Into::into),
            electricity_rate_per_kwh: rate,
            ..Settings::default()
        }
    }

    fn at(code: &str) -> usize {
        ALL.iter().position(|c| c.code == code).unwrap()
    }

    #[test]
    fn every_currency_is_there_once_and_its_price_can_be_saved() {
        for (i, c) in ALL.iter().enumerate() {
            assert_eq!(at(c.code), i, "{}", c.code);
            let mut settings = saved(c.sign, Some(c.code), c.rate);
            settings.repair();
            assert_eq!((chosen(&settings), settings.electricity_rate_per_kwh), (Some(i), c.rate), "{}", c.code);
            assert!((RATE.0..=RATE.1).contains(&c.rate));
        }
    }

    #[test]
    fn a_shared_sign_from_an_older_version_is_told_by_the_price() {
        assert_eq!(chosen(&saved("¥", None, 0.6)), Some(at("CNY")));
        assert_eq!(chosen(&saved("¥", None, 30.0)), Some(at("JPY")));
        assert_eq!(chosen(&saved("KR", None, 1.8)), Some(at("DKK")));
        // The code of another currency, as when settings of an older version are imported.
        assert_eq!(chosen(&saved("₺", Some("USD"), 3.0)), Some(at("TRY")));
        assert_eq!(chosen(&saved("BTC", None, 3.0)), None);
    }

    #[test]
    fn a_shared_sign_with_the_old_price_is_told_by_the_region() {
        let told = |sign, rate, region: &str| chosen_in(&saved(sign, None, rate), || region.into());
        assert_eq!(told("kr", 0.15, "SE"), Some(at("SEK")));
        assert_eq!(told("kr", 0.15, "NO"), Some(at("NOK")));
        assert_eq!(told("¥", 0.15, "JP"), Some(at("JPY")));
        assert_eq!(told("kr", 0.15, "TR"), Some(at("DKK")));
        assert_eq!(told("kr", 3.4, "DK"), Some(at("SEK")));
        assert_eq!(told("€", 0.15, "ES"), Some(at("EUR")));
    }

    #[test]
    fn picking_a_currency_offers_its_price_but_keeps_the_users_own() {
        let own = saved("₺", Some("TRY"), 4.1);
        assert_eq!(rate_for(at("EUR"), &own), 0.29);
        assert_eq!(rate_for(at("TRY"), &own), 4.1);
        // Never typed by the user.
        assert_eq!(rate_for(at("TRY"), &saved("₺", None, 0.15)), 3.24);
    }
}
