//! The steps from "no CPU temperature" to a reading, without any window. To get by with a single
//! approval, HotCPU first starts itself again as Administrator and then installs the driver from
//! there. Nothing is downloaded before the user has chosen Install.
//!
//! The setup does nothing by itself: it says what to do next, and gets told what came of it.

use super::DriverState;
use super::install::{InstallResult, Outcome, REBOOT_REQUIRED};
use crate::log;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The driver is missing: explain it and offer to install it.
    Offer,
    /// The driver is there, but HotCPU has to run as Administrator to use it.
    NeedsAdministrator,
    WaitingForApproval,
    Downloading,
    Installing,
    /// Waiting for the first CPU temperature.
    Checking,
    Done,
    RebootNeeded,
    InstallFailed,
    /// The driver is ready, but there is still no CPU temperature.
    NoReading,
}

/// What came of asking Windows to start HotCPU again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relaunch {
    /// The new copy is running; this one is closing.
    Started,
    Refused,
    Failed,
}

/// How things are at the moment.
#[derive(Clone, Copy, Debug)]
pub struct Situation {
    pub driver: DriverState,
    pub is_administrator: bool,
    /// False when a driver that is installed now would only be found after a restart of HotCPU.
    pub can_find_new_driver: bool,
    pub cpu_temperature: Option<f32>,
}

/// What to do next.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    /// Start HotCPU again as Administrator, then call [`DriverSetup::relaunched`].
    Relaunch {
        reinstall: bool,
    },
    /// Install on another thread, then call [`DriverSetup::installed`].
    Install,
    /// Wait a few seconds for a CPU temperature, then call [`DriverSetup::checked`].
    Check,
}

#[derive(Debug)]
pub struct DriverSetup {
    pub step: Step,
    pub driver: DriverState,
    /// From 0 to 1.
    pub download_progress: f64,
    /// Why the last try to get Administrator rights did not work, if it did not.
    pub relaunch_problem: Option<Relaunch>,
    pub install_problem: Option<InstallResult>,
    before_approval: Step,
}

impl DriverSetup {
    /// Shows where things stand. Installs and restarts nothing.
    pub fn begin(now: &Situation) -> (Self, Do) {
        let mut setup = Self {
            step: Step::Offer,
            driver: now.driver,
            download_progress: 0.0,
            relaunch_problem: None,
            install_problem: None,
            before_approval: Step::Offer,
        };
        let next = setup.look(now);
        (setup, next)
    }

    /// Goes on after the restart that [`Self::proceed`] asked for.
    pub fn resume(reinstall: bool, now: &Situation) -> (Self, Do) {
        let (mut setup, next) = Self::begin(now);
        if can_install(now) && (reinstall || setup.step == Step::Offer) {
            let next = setup.install();
            return (setup, next);
        }
        (setup, next)
    }

    fn look(&mut self, now: &Situation) -> Do {
        if now.cpu_temperature.is_some() {
            self.go(Step::Done)
        } else if now.driver == DriverState::Ready {
            self.check()
        } else if now.driver == DriverState::AccessDenied && !now.is_administrator {
            self.go(Step::NeedsAdministrator)
        } else {
            self.go(Step::Offer)
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.step, Step::WaitingForApproval | Step::Downloading | Step::Installing | Step::Checking)
    }

    /// Call for each new reading: the temperature may also appear by itself.
    pub fn on_reading(&mut self, cpu_temperature: Option<f32>) {
        if !self.is_busy() && cpu_temperature.is_some() {
            let _ = self.go(Step::Done);
        }
    }

    /// The user pressed the main button: Install, Reopen as administrator or Try again.
    pub fn proceed(&mut self, now: &Situation) -> Do {
        if self.is_busy() || matches!(self.step, Step::Done | Step::RebootNeeded) {
            return Do::Nothing;
        }
        if can_install(now) {
            return self.install();
        }
        self.before_approval = self.step;
        self.relaunch_problem = None;
        let reinstall = self.step == Step::NoReading && now.is_administrator;
        let _ = self.go(Step::WaitingForApproval);
        Do::Relaunch { reinstall }
    }

    pub fn relaunched(&mut self, result: Relaunch) {
        if result != Relaunch::Started {
            self.relaunch_problem = Some(result);
            let _ = self.go(self.before_approval);
        }
    }

    /// Whether a download runs that may be stopped. An installation that has started is left to finish.
    pub fn can_cancel(&self) -> bool {
        self.step == Step::Downloading
    }

    /// From 0 to 1; at 1 the installation starts.
    pub fn downloaded(&mut self, progress: f64) {
        if self.step == Step::Downloading {
            self.download_progress = progress;
            if progress >= 1.0 {
                let _ = self.go(Step::Installing);
            }
        }
    }

    pub fn installed(&mut self, result: InstallResult, driver: DriverState) -> Do {
        self.driver = driver;
        match (result.outcome, result.exit_code) {
            (Outcome::Cancelled, _) => self.go(Step::Offer),
            (Outcome::Installed, Some(REBOOT_REQUIRED)) => self.go(Step::RebootNeeded),
            (Outcome::Installed, _) => self.check(),
            _ => {
                self.install_problem = Some(result);
                self.go(Step::InstallFailed)
            }
        }
    }

    pub fn checked(&mut self, cpu_temperature: Option<f32>) {
        let _ = self.go(if cpu_temperature.is_some() { Step::Done } else { Step::NoReading });
    }

    fn install(&mut self) -> Do {
        self.relaunch_problem = None;
        self.install_problem = None;
        self.download_progress = 0.0;
        let _ = self.go(Step::Downloading);
        Do::Install
    }

    fn check(&mut self) -> Do {
        let _ = self.go(Step::Checking);
        Do::Check
    }

    fn go(&mut self, step: Step) -> Do {
        if step != self.step {
            log::info("Setup", &format!("{:?} -> {step:?} (driver={:?})", self.step, self.driver));
        }
        self.step = step;
        Do::Nothing
    }
}

fn can_install(now: &Situation) -> bool {
    now.is_administrator && now.can_find_new_driver
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(driver: DriverState, is_administrator: bool) -> Situation {
        Situation { driver, is_administrator, can_find_new_driver: is_administrator, cpu_temperature: None }
    }

    const MISSING: DriverState = DriverState::NotInstalled;
    const READY: DriverState = DriverState::Ready;

    fn result(outcome: Outcome, exit_code: Option<u32>) -> InstallResult {
        InstallResult { outcome, exit_code, detail: None }
    }

    #[test]
    fn opening_never_installs_or_restarts() {
        use DriverState::*;
        for driver in [NotInstalled, NotRunning, AccessDenied, Ready] {
            for administrator in [false, true] {
                let (_, next) = DriverSetup::begin(&now(driver, administrator));
                assert_eq!(next, if driver == Ready { Do::Check } else { Do::Nothing });
            }
        }
    }

    #[test]
    fn without_rights_it_only_restarts_and_the_new_copy_installs_and_reads() {
        let (mut first, _) = DriverSetup::begin(&now(MISSING, false));
        assert_eq!(first.step, Step::Offer);
        assert_eq!(first.proceed(&now(MISSING, false)), Do::Relaunch { reinstall: false });
        first.relaunched(Relaunch::Started);
        assert_eq!(first.step, Step::WaitingForApproval);

        let (mut second, next) = DriverSetup::resume(false, &now(MISSING, true));
        assert_eq!((second.step, next), (Step::Downloading, Do::Install));
        second.downloaded(0.5);
        assert!(second.can_cancel() && second.download_progress == 0.5);
        second.downloaded(1.0);
        assert!(second.step == Step::Installing && !second.can_cancel());
        assert_eq!(second.installed(result(Outcome::Installed, Some(0)), READY), Do::Check);
        second.checked(Some(52.0));
        assert_eq!(second.step, Step::Done);
    }

    #[test]
    fn refusing_goes_back_and_can_be_tried_again() {
        for problem in [Relaunch::Refused, Relaunch::Failed] {
            let (mut setup, _) = DriverSetup::begin(&now(DriverState::AccessDenied, false));
            assert_eq!(setup.step, Step::NeedsAdministrator);
            for _ in 0..2 {
                assert_eq!(setup.proceed(&now(DriverState::AccessDenied, false)), Do::Relaunch { reinstall: false });
                assert_eq!(setup.proceed(&now(DriverState::AccessDenied, false)), Do::Nothing);
                setup.relaunched(problem);
                assert_eq!((setup.step, setup.relaunch_problem), (Step::NeedsAdministrator, Some(problem)));
            }
        }
    }

    #[test]
    fn going_on_without_rights_installs_nothing() {
        for reinstall in [false, true] {
            let (setup, next) = DriverSetup::resume(reinstall, &now(MISSING, false));
            assert_eq!((setup.step, next), (Step::Offer, Do::Nothing));
        }
        assert_eq!(DriverSetup::resume(false, &now(READY, true)).1, Do::Check);
        assert_eq!(DriverSetup::resume(true, &now(READY, true)).1, Do::Install);
    }

    #[test]
    fn a_failed_download_is_tried_again_without_another_approval() {
        let (mut setup, _) = DriverSetup::resume(false, &now(MISSING, true));
        assert_eq!(setup.installed(result(Outcome::DownloadFailed, None), MISSING), Do::Nothing);
        assert!(setup.step == Step::InstallFailed && setup.install_problem.is_some());
        assert_eq!(setup.proceed(&now(MISSING, true)), Do::Install);
        assert!(setup.install_problem.is_none());
        let _ = setup.installed(result(Outcome::Cancelled, None), MISSING);
        assert_eq!(setup.step, Step::Offer);
        assert_eq!(setup.proceed(&now(MISSING, true)), Do::Install);
        assert_eq!(setup.installed(result(Outcome::Installed, Some(REBOOT_REQUIRED)), MISSING), Do::Nothing);
        assert_eq!(setup.step, Step::RebootNeeded);
    }

    #[test]
    fn installed_but_no_reading_reinstalls_in_a_new_copy() {
        let (mut setup, _) = DriverSetup::begin(&now(READY, true));
        setup.checked(None);
        assert_eq!(setup.step, Step::NoReading);
        let used = Situation { can_find_new_driver: false, ..now(READY, true) };
        assert_eq!(setup.proceed(&used), Do::Relaunch { reinstall: true });
    }

    #[test]
    fn a_temperature_that_appears_by_itself_finishes_the_setup() {
        let (mut setup, _) = DriverSetup::begin(&now(MISSING, false));
        setup.on_reading(None);
        assert_eq!(setup.step, Step::Offer);
        setup.on_reading(Some(48.0));
        assert_eq!(setup.step, Step::Done);
    }
}
