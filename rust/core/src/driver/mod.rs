//! PawnIO, the driver that reads the CPU temperature: what state it is in, and setting it up.

pub mod install;
pub mod setup;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{is_administrator, needs_other_account, state};

use crate::reading::CpuStatus;
use crate::settings::Settings;

pub const RELEASES_PAGE: &str = "https://github.com/namazso/PawnIO.Setup/releases";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverState {
    NotInstalled,
    /// There is a service or an installation, but the driver is stopped.
    NotRunning,
    /// It runs, but only lets administrators in.
    AccessDenied,
    /// It is installed, runs, and HotCPU can use it.
    Ready,
}

impl DriverState {
    /// `open_error` is what Windows said when the driver was opened; 0 when that worked.
    pub fn classify(is_installed: bool, has_service_or_file: bool, open_error: u32) -> Self {
        const ACCESS_DENIED: u32 = 5;
        match open_error {
            ACCESS_DENIED => Self::AccessDenied,
            0 if is_installed => Self::Ready,
            0 => Self::NotInstalled,
            _ if is_installed || has_service_or_file => Self::NotRunning,
            _ => Self::NotInstalled,
        }
    }
}

/// How HotCPU was started, from its command line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// Do not ask for Administrator rights, so that it does not ask forever.
    pub no_elevate: bool,
    /// Go on with the setup after the restart as Administrator: the user has already chosen Install.
    pub setup_driver: bool,
    /// The same, also when the driver seems to be ready.
    pub reinstall_driver: bool,
}

pub const NO_ELEVATE: &str = "--no-elevate";
pub const SETUP_DRIVER: &str = "--setup-driver";
pub const REINSTALL_DRIVER: &str = "--reinstall-driver";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupMode {
    /// The window opens by itself only when the driver is missing, and only once.
    WhenNeeded,
    Continue,
    Reinstall,
}

impl Start {
    pub fn from_args(args: &[String]) -> Self {
        let has = |name: &str| args.iter().any(|a| a == name);
        Self { no_elevate: has(NO_ELEVATE), setup_driver: has(SETUP_DRIVER), reinstall_driver: has(REINSTALL_DRIVER) }
    }

    /// The arguments count only with Administrator rights: without them nothing can be installed.
    pub fn setup_mode(self, is_administrator: bool) -> SetupMode {
        match (is_administrator, self.reinstall_driver, self.setup_driver) {
            (true, true, _) => SetupMode::Reinstall,
            (true, _, true) => SetupMode::Continue,
            _ => SetupMode::WhenNeeded,
        }
    }

    /// Never at sign-in, and not again after the user declined.
    pub fn should_elevate(
        self,
        settings: &Settings,
        is_administrator: bool,
        driver: DriverState,
        at_sign_in: bool,
    ) -> bool {
        !is_administrator
            && driver == DriverState::AccessDenied
            && !self.no_elevate
            && settings.auto_elevate_at_startup
            && !at_sign_in
    }
}

/// The setup window opens by itself once.
pub fn should_offer_setup(settings: &Settings, cpu: CpuStatus, driver: DriverState, at_sign_in: bool) -> bool {
    !settings.driver_setup_offered
        && !at_sign_in
        && cpu == CpuStatus::DriverMissing
        && matches!(driver, DriverState::NotInstalled | DriverState::NotRunning)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_told_apart() {
        for (installed, service, error, expected) in [
            (false, false, 2, DriverState::NotInstalled),
            (false, true, 2, DriverState::NotRunning),
            (true, true, 2, DriverState::NotRunning),
            (true, true, 5, DriverState::AccessDenied),
            (false, true, 5, DriverState::AccessDenied),
            (false, true, 0, DriverState::NotInstalled),
            (true, true, 0, DriverState::Ready),
        ] {
            assert_eq!(DriverState::classify(installed, service, error), expected);
        }
    }

    #[test]
    fn setup_arguments_count_only_with_administrator_rights() {
        let start = |args: &[&str]| Start::from_args(&args.iter().map(|a| (*a).into()).collect::<Vec<_>>());
        let go = start(&["--restarted", NO_ELEVATE, SETUP_DRIVER]);
        assert_eq!((go.setup_mode(true), go.setup_mode(false)), (SetupMode::Continue, SetupMode::WhenNeeded));
        assert_eq!(start(&[REINSTALL_DRIVER]).setup_mode(true), SetupMode::Reinstall);
        assert_eq!(start(&[]).setup_mode(true), SetupMode::WhenNeeded);
    }

    #[test]
    fn administrator_rights_are_asked_for_only_when_they_help() {
        use DriverState::*;
        let yes = Settings::default();
        let declined = Settings { auto_elevate_at_startup: false, ..Settings::default() };
        let start = Start::default();
        assert!(start.should_elevate(&yes, false, AccessDenied, false));
        assert!(!start.should_elevate(&yes, true, AccessDenied, false));
        assert!(!start.should_elevate(&yes, false, AccessDenied, true));
        assert!(!start.should_elevate(&declined, false, AccessDenied, false));
        assert!(!Start { no_elevate: true, ..start }.should_elevate(&yes, false, AccessDenied, false));
        for state in [NotInstalled, NotRunning, Ready] {
            assert!(!start.should_elevate(&yes, false, state, false));
        }
    }

    #[test]
    fn the_window_opens_by_itself_once_and_not_at_sign_in() {
        use DriverState::*;
        let mut settings = Settings::default();
        assert!(should_offer_setup(&settings, CpuStatus::DriverMissing, NotInstalled, false));
        assert!(should_offer_setup(&settings, CpuStatus::DriverMissing, NotRunning, false));
        assert!(!should_offer_setup(&settings, CpuStatus::DriverMissing, NotInstalled, true));
        assert!(!should_offer_setup(&settings, CpuStatus::DriverMissing, Ready, false));
        assert!(!should_offer_setup(&settings, CpuStatus::ElevationRequired, AccessDenied, false));
        assert!(!should_offer_setup(&settings, CpuStatus::Available, NotInstalled, false));
        settings.driver_setup_offered = true;
        assert!(!should_offer_setup(&settings, CpuStatus::DriverMissing, NotInstalled, false));
    }
}
