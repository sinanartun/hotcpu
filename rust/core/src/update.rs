//! Looks once a day whether the Microsoft Store has a newer HotCPU for this person, and says when to
//! show a window about it: once for each version, and not over a game or video. The user can also ask
//! at any time, from Settings.

use std::time::Duration;

use crate::log::{self, Problem};
use crate::settings::Settings;
use crate::time::Utc;

const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);
/// After a check that failed, for example without a network.
const RETRY_AFTER: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Update,
    None,
    NoAnswer,
}

/// What to do after a call. Everything can come together.
#[must_use]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Next {
    /// Ask the Store on another thread, then call [`UpdateReminder::answered`].
    pub ask_store: bool,
    pub save_settings: bool,
    pub show_window: bool,
    /// For the user who asked.
    pub tell: Option<Found>,
}

#[derive(Default)]
pub struct UpdateReminder {
    failed_at: Option<Utc>,
    /// A version that was found while a full-screen program was running.
    waiting: Option<String>,
    /// When the Store was asked, while there is no answer yet.
    asked_at: Option<Utc>,
    user_waits: bool,
}

impl UpdateReminder {
    /// Call every minute. `is_busy`: a game or video fills the screen.
    pub fn tick(&mut self, settings: &mut Settings, now: Utc, is_busy: bool) -> Next {
        if self.asked_at.is_some() {
            return Next::default();
        }
        if settings.check_for_updates && self.is_due(settings, now) {
            self.asked_at = Some(now);
            return Next { ask_store: true, ..Next::default() };
        }
        self.show_waiting(settings, is_busy)
    }

    /// The user asks. The answer comes with [`Self::answered`].
    pub fn check_now(&mut self, now: Utc) -> Next {
        self.user_waits = true;
        let ask_store = self.asked_at.is_none();
        self.asked_at.get_or_insert(now);
        Next { ask_store, ..Next::default() }
    }

    /// The Store's answer: something that identifies the newer version, or none.
    pub fn answered(
        &mut self,
        settings: &mut Settings,
        answer: Result<Option<String>, Problem>,
        is_busy: bool,
    ) -> Next {
        let asked_at = self.asked_at.take();
        let user_waits = std::mem::take(&mut self.user_waits);
        let version = match answer {
            Ok(version) => version,
            Err(problem) => {
                // Not as an error: a PC without a network is none.
                log::info("Update", &format!("The Store gave no answer: {}", problem.message));
                self.failed_at = asked_at;
                return Next { tell: user_waits.then_some(Found::NoAnswer), ..Next::default() };
            }
        };
        settings.last_update_check_utc = asked_at;
        if user_waits {
            // Shown even when the daily check is off, the user was told before or a program fills the
            // screen. Not saved: the open Settings window may be trying out values.
            self.waiting = None;
            let found = if version.is_some() { Found::Update } else { Found::None };
            if version.is_some() {
                settings.offered_update = version;
            }
            return Next { show_window: found == Found::Update, tell: Some(found), ..Next::default() };
        }
        self.waiting = version.filter(|v| settings.offered_update.as_ref() != Some(v));
        Next { save_settings: true, ..self.show_waiting(settings, is_busy) }
    }

    fn show_waiting(&mut self, settings: &mut Settings, is_busy: bool) -> Next {
        // Also when it was turned off during the check.
        if !settings.check_for_updates {
            self.waiting = None;
        }
        if self.waiting.is_none() || is_busy {
            return Next::default();
        }
        settings.offered_update = self.waiting.take();
        Next { save_settings: true, show_window: true, ..Next::default() }
    }

    fn is_due(&self, settings: &Settings, now: Utc) -> bool {
        // A time in the future means that the clock was wrong then.
        let recent = |time: Option<Utc>, wait| time.and_then(|t| now.since(t)).is_some_and(|passed| passed < wait);
        !recent(self.failed_at, RETRY_AFTER) && !recent(settings.last_update_check_utc, CHECK_EVERY)
    }
}

/// The documentation leaves open whether the Store names the new or the installed version. With the
/// installed one, the window comes once for each version that is installed.
#[cfg_attr(not(windows), allow(dead_code))]
fn describe(reported: [u16; 4], installed: [u16; 4]) -> String {
    let text = |v: [u16; 4]| v.map(|n| n.to_string()).join(".");
    if reported > installed { text(reported) } else { format!("after {}", text(installed)) }
}

#[cfg(windows)]
pub use store::{PRODUCT_PAGE, PackageUpdate, find};

#[cfg(windows)]
mod store {
    use std::sync::mpsc;
    use std::time::Duration;

    use windows::ApplicationModel::{Package, PackageVersion};
    use windows::Services::Store::StoreContext;
    pub use windows::Services::Store::StorePackageUpdate as PackageUpdate;

    use super::{Problem, describe};

    /// Opens the Store on the page of HotCPU, with its Update button.
    pub const PRODUCT_PAGE: &str = "ms-windows-store://pdp/?ProductId=9N4RGS8PMT7S";
    const TIMEOUT: Duration = Duration::from_secs(120);

    /// What Windows would install now. Takes up to two minutes; an error when the Store does not
    /// answer, or for a copy without a package, which the Store knows nothing about.
    pub fn find() -> Result<Option<(String, PackageUpdate)>, Problem> {
        let (send, answer) = mpsc::channel();
        std::thread::spawn(move || send.send(ask()));
        let answer =
            answer.recv_timeout(TIMEOUT).map_err(|_| Problem::expected("Store", "No answer in two minutes"))?;
        Ok(answer?)
    }

    fn ask() -> windows::core::Result<Option<(String, PackageUpdate)>> {
        let numbers = |v: PackageVersion| [v.Major, v.Minor, v.Build, v.Revision];
        let installed = Package::Current()?.Id()?;
        let family = installed.FamilyName()?;
        for update in StoreContext::GetDefault()?.GetAppAndOptionalStorePackageUpdatesAsync()?.join()? {
            let new = update.Package()?.Id()?;
            if new.FamilyName()? == family {
                return Ok(Some((describe(numbers(new.Version()?), numbers(installed.Version()?)), update)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lab {
        settings: Settings,
        reminder: UpdateReminder,
        in_store: Option<&'static str>,
        fails: bool,
        is_busy: bool,
        checks: u32,
        shown: u32,
    }

    impl Lab {
        fn new(in_store: Option<&'static str>) -> Self {
            let (settings, reminder) = Default::default();
            Self { settings, reminder, in_store, fails: false, is_busy: false, checks: 0, shown: 0 }
        }

        fn restart(&mut self) {
            self.reminder = UpdateReminder::default();
        }

        fn follow(&mut self, mut next: Next) -> Option<Found> {
            if next.ask_store {
                self.checks += 1;
                let version = self.in_store.map(String::from);
                let answer = if self.fails { Err(Problem::expected("Store", "offline")) } else { Ok(version) };
                next = self.reminder.answered(&mut self.settings, answer, self.is_busy);
            }
            self.shown += u32::from(next.show_window);
            next.tell
        }

        fn tick(&mut self, minutes: u64) -> (u32, u32) {
            let next = self.reminder.tick(&mut self.settings, at(minutes), self.is_busy);
            assert_eq!(self.follow(next), None);
            (self.checks, self.shown)
        }

        fn check_now(&mut self, minutes: u64) -> Option<Found> {
            let next = self.reminder.check_now(at(minutes));
            self.follow(next)
        }
    }

    const DAY: u64 = 24 * 60;

    fn at(minutes: u64) -> Utc {
        Utc::parse("2026-12-24T08:00:00Z").unwrap() + Duration::from_secs(minutes * 60)
    }

    #[test]
    fn checks_once_a_day_also_after_a_restart() {
        let mut lab = Lab::new(None);
        lab.tick(0);
        lab.restart();
        for minute in (1..DAY).step_by(7) {
            assert_eq!(lab.tick(minute), (1, 0));
        }
        assert_eq!(lab.tick(DAY), (2, 0));
    }

    #[test]
    fn shows_each_version_once_also_after_a_restart() {
        let mut lab = Lab::new(Some("1.14.0.0"));
        assert_eq!(lab.tick(0), (1, 1));
        lab.restart();
        assert_eq!(lab.tick(DAY), (2, 1));
        lab.in_store = Some("1.15.0.0");
        assert_eq!(lab.tick(2 * DAY), (3, 2));
    }

    #[test]
    fn waits_for_a_fullscreen_program() {
        let mut lab = Lab::new(Some("1.14.0.0"));
        lab.is_busy = true;
        assert_eq!(lab.tick(0), (1, 0));
        assert_eq!(lab.settings.offered_update, None);
        lab.is_busy = false;
        assert_eq!(lab.tick(1), (1, 1));
        assert_eq!(lab.tick(2), (1, 1));
    }

    #[test]
    fn a_failed_check_is_silent_and_tried_again_after_an_hour() {
        let mut lab = Lab::new(Some("1.14.0.0"));
        lab.fails = true;
        lab.tick(0);
        assert_eq!(lab.tick(59), (1, 0));
        assert_eq!(lab.settings.last_update_check_utc, None);
        lab.fails = false;
        assert_eq!(lab.tick(60), (2, 1));
    }

    #[test]
    fn turned_off_it_never_asks_the_store() {
        let mut lab = Lab::new(Some("1.14.0.0"));
        lab.settings.check_for_updates = false;
        assert_eq!(lab.tick(0), (0, 0));
    }

    #[test]
    fn a_time_in_the_future_does_not_stop_the_checks() {
        let mut lab = Lab::new(None);
        lab.settings.last_update_check_utc = Some(at(5 * 365 * DAY));
        assert_eq!(lab.tick(0), (1, 0));
    }

    #[test]
    fn the_user_sees_a_version_again_also_when_turned_off_or_fullscreen() {
        let mut lab = Lab::new(Some("1.15.0.0"));
        lab.settings.offered_update = Some("1.15.0.0".into());
        lab.settings.check_for_updates = false;
        lab.is_busy = true;
        assert_eq!(lab.check_now(0), Some(Found::Update));
        assert_eq!((lab.checks, lab.shown), (1, 1));
    }

    #[test]
    fn asking_counts_as_the_daily_check() {
        let mut lab = Lab::new(Some("1.15.0.0"));
        lab.check_now(0);
        assert_eq!(lab.tick(60), (1, 1));
        assert_eq!(lab.tick(DAY), (2, 1)); // and its version is not offered again
    }

    #[test]
    fn no_update_is_not_the_same_as_no_answer() {
        let mut lab = Lab::new(None);
        assert_eq!(lab.check_now(0), Some(Found::None));
        lab.fails = true;
        assert_eq!(lab.check_now(0), Some(Found::NoAnswer));
        lab.fails = false;
        assert_eq!(lab.check_now(0), Some(Found::None));
    }

    #[test]
    fn asking_during_the_daily_check_asks_the_store_once() {
        let mut lab = Lab::new(None);
        assert!(lab.reminder.tick(&mut lab.settings, at(0), false).ask_store);
        assert!(!lab.reminder.check_now(at(0)).ask_store);
        let next = lab.reminder.answered(&mut lab.settings, Ok(None), false);
        assert_eq!(next.tell, Some(Found::None));
    }

    #[test]
    fn the_installed_version_is_used_when_the_store_names_no_newer_one() {
        assert_eq!(describe([1, 14, 0, 0], [1, 13, 0, 0]), "1.14.0.0");
        assert_eq!(describe([1, 13, 0, 0], [1, 13, 0, 0]), "after 1.13.0.0");
    }
}
