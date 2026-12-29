//! Points in time as .NET writes them into files.

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A point in time (UTC) in steps of 100 ns since the year 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Utc(i64);

/// Time between sensor readings. A change of refresh rate can take one more
/// reading to take effect. Allow for the time spent reading the hardware too.
#[derive(Default)]
pub(crate) struct SampleClock {
    last: Option<Utc>,
    interval: Duration,
}

impl SampleClock {
    pub fn tick(&mut self, now: Utc, interval_ms: i32) -> Option<Duration> {
        let interval = Duration::from_millis(interval_ms.clamp(250, 60_000) as u64);
        let expected = self.interval.max(interval);
        self.interval = interval;
        let elapsed = now.since(self.last.replace(now)?)?;
        let limit = (expected + expected / 2).max(Duration::from_secs(15));
        (elapsed <= limit).then_some(elapsed)
    }

    pub fn restart(&mut self, at: Option<Utc>) {
        self.last = at;
    }
}

const PER_SECOND: i64 = 10_000_000;
const PER_DAY: i64 = 86_400 * PER_SECOND;
/// Days from 0001-01-01 to 1970-01-01.
const EPOCH_DAYS: i64 = 719_162;

/// A date and time of day without a time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// In 100 ns.
    pub fraction: u32,
}

impl Utc {
    pub fn now() -> Self {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self(EPOCH_DAYS * PER_DAY + (since.as_nanos() / 100) as i64)
    }

    /// How long ago `earlier` was; nothing when it is in the future.
    pub fn since(self, earlier: Utc) -> Option<Duration> {
        let steps = u64::try_from(self.0 - earlier.0).ok()?;
        Some(Duration::from_nanos(steps.saturating_mul(100)))
    }

    pub fn from_parts(t: DateTime) -> Self {
        let clock = i64::from(t.hour * 3600 + t.minute * 60 + t.second) * PER_SECOND + i64::from(t.fraction);
        Self(days(t.year, t.month, t.day) * PER_DAY + clock)
    }

    pub fn parts(self) -> DateTime {
        let (day, clock) = (self.0.div_euclid(PER_DAY), self.0.rem_euclid(PER_DAY));
        let (year, month, day) = date(day);
        let seconds = (clock / PER_SECOND) as u32;
        DateTime {
            year,
            month,
            day,
            hour: seconds / 3600,
            minute: seconds / 60 % 60,
            second: seconds % 60,
            fraction: (clock % PER_SECOND) as u32,
        }
    }

    /// On the user's clock.
    #[cfg(windows)]
    pub fn local(self) -> DateTime {
        use windows::Win32::Foundation::SYSTEMTIME;
        use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

        let t = self.parts();
        let utc = SYSTEMTIME {
            wYear: t.year as u16,
            wMonth: t.month as u16,
            wDayOfWeek: 0,
            wDay: t.day as u16,
            wHour: t.hour as u16,
            wMinute: t.minute as u16,
            wSecond: t.second as u16,
            wMilliseconds: 0,
        };
        let mut local = SYSTEMTIME::default();
        // SAFETY: both times live for the length of the call.
        match unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) } {
            Ok(()) => DateTime {
                year: local.wYear.into(),
                month: local.wMonth.into(),
                day: local.wDay.into(),
                hour: local.wHour.into(),
                minute: local.wMinute.into(),
                ..t
            },
            Err(_) => t,
        }
    }

    /// Reads "2026-12-25T10:11:12.1234567Z". An offset such as "+03:00" is taken off; a time without
    /// one counts as UTC.
    pub fn parse(text: &str) -> Option<Self> {
        let (date, clock) = text.split_once('T').unwrap_or((text, "00:00"));
        let mut date = date.splitn(3, '-');
        let mut date = |digits| number(date.next()?, digits);
        let (year, month, day) = (date(4)?, date(2)?, date(2)?);

        let zone = clock.find(['Z', '+', '-']).unwrap_or(clock.len());
        let (clock, zone) = clock.split_at(zone);
        let (clock, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
        let mut clock = clock.splitn(3, ':');
        let (hour, minute) = (number(clock.next()?, 2)?, number(clock.next()?, 2)?);
        let second = clock.next().map_or(Some(0), |s| number(s, 2))?;
        if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let fraction = format!("{fraction:0<7}")[..7].parse().ok()?;
        if !(1..=12).contains(&month)
            || day == 0
            || day > days_in(year.into(), month)
            || hour > 23
            || minute > 59
            || second > 59
            || year == 0
        {
            return None;
        }
        let offset = match zone {
            "" | "Z" => 0,
            _ => {
                let (hours, minutes) = zone[1..].split_once(':')?;
                let minutes = i64::from(number(hours, 2)? * 60 + number(minutes, 2)?);
                if zone.starts_with('-') { -minutes } else { minutes }
            }
        };
        let utc = Self::from_parts(DateTime { year: year.into(), month, day, hour, minute, second, fraction });
        Some(utc - offset * 60 * PER_SECOND)
    }
}

fn number(text: &str, digits: usize) -> Option<u32> {
    (text.len() == digits && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok())?
}

impl std::ops::Sub<i64> for Utc {
    type Output = Utc;
    fn sub(self, steps: i64) -> Utc {
        Utc(self.0 - steps)
    }
}

impl std::ops::Add<Duration> for Utc {
    type Output = Utc;
    fn add(self, time: Duration) -> Utc {
        Utc(self.0 + (time.as_nanos() / 100) as i64)
    }
}

impl fmt::Display for Utc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self.parts();
        write!(f, "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)?;
        if t.fraction > 0 {
            write!(f, ".{}", format!("{:07}", t.fraction).trim_end_matches('0'))?;
        }
        f.write_str("Z")
    }
}

impl Serialize for Utc {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Utc {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Utc::parse(&text).ok_or_else(|| serde::de::Error::custom("not a point in time"))
    }
}

impl DateTime {
    /// The time on the user's clock.
    #[cfg(windows)]
    pub fn local() -> Self {
        // SAFETY: the call has no conditions.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        Self {
            year: t.wYear.into(),
            month: t.wMonth.into(),
            day: t.wDay.into(),
            hour: t.wHour.into(),
            minute: t.wMinute.into(),
            second: t.wSecond.into(),
            fraction: u32::from(t.wMilliseconds) * 10_000,
        }
    }

    #[cfg(not(windows))]
    pub fn local() -> Self {
        Utc::now().parts()
    }
}

/// "2026-12-25 10:11:12"
impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self;
        write!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
    }
}

/// Days since 0001-01-01. Counts years from March, so that the leap day is the last one.
fn days(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let from_march = i64::from((month + 9) % 12);
    365 * year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (153 * from_march + 2) / 5
        + i64::from(day)
        - 307
}

fn date(days: i64) -> (i64, u32, u32) {
    let days = days + 306;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * from_march + 2) / 5 + 1) as u32;
    let month = if from_march < 10 { from_march + 3 } else { from_march - 9 } as u32;
    (year + era * 400 + i64::from(month <= 2), month, day)
}

fn days_in(year: i64, month: u32) -> u32 {
    let (next_year, next) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    (days(next_year, next, 1) - days(year, month, 1)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_round_trip() {
        for text in
            ["2026-12-25T10:11:12.1234567Z", "2024-02-29T00:00:00Z", "0001-01-01T00:00:00Z", "9999-12-31T23:59:59.5Z"]
        {
            assert_eq!(Utc::parse(text).unwrap().to_string(), text);
        }
        assert_eq!(Utc::parse("0001-01-01").unwrap(), Utc(0));
        assert_eq!(Utc::parse("1970-01-01").unwrap(), Utc(EPOCH_DAYS * PER_DAY));
        assert_eq!(Utc::parse("2026-12-25T10:00:00+03:00").unwrap().to_string(), "2026-12-25T07:00:00Z");
        for text in
            ["", "yesterday", "2026-02-29", "2026-13-01T00:00:00", "2026-01-01T25:00:00Z", "2026-01-01T10:00:00+3"]
        {
            assert_eq!(Utc::parse(text), None, "{text}");
        }
    }

    #[test]
    fn every_day_has_its_date() {
        for day in (0..3_652_059).step_by(97) {
            let (y, m, d) = date(day);
            assert_eq!(days(y, m, d), day);
        }
        let start = Utc::parse("2026-01-01").unwrap();
        assert_eq!((start + Duration::from_secs(60)).since(start), Some(Duration::from_secs(60)));
        assert_eq!(start.since(start + Duration::from_secs(1)), None);
    }
}
