//! Starting together with Windows. The Store version has a startup task, which the user can also turn
//! off in the Task Manager; a copy without a package uses the registry.

use std::sync::OnceLock;

use windows::ApplicationModel::Activation::ActivationKind;
use windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, Result, h, w};

/// Must be the same as in HotCPU.Package/Package.appxmanifest.
const TASK: &HSTRING = h!("HotCPUStartup");
const RUN_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("HotCPU");

/// What came of the wish. Windows can refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Done,
    /// Only the user can turn it on again, in the Task Manager.
    DisabledByUser,
    DisabledByPolicy,
    Failed,
}

/// Whether this is the Store version (or another package).
pub fn is_package() -> bool {
    static IS_PACKAGE: OnceLock<bool> = OnceLock::new();
    *IS_PACKAGE.get_or_init(|| {
        let mut length = 0;
        // SAFETY: without a buffer only the error matters.
        unsafe { GetCurrentPackageFullName(&mut length, None) != APPMODEL_ERROR_NO_PACKAGE }
    })
}

/// Can take a moment: not for the thread of the windows. The same goes for [`set_enabled`].
pub fn is_enabled() -> bool {
    if is_package() {
        let state = task().and_then(|t| t.State());
        matches!(state, Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy))
    } else {
        // SAFETY: only asks whether the value is there.
        unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, NAME, RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
    }
}

/// Whether Windows started the Store version by itself, at sign-in.
pub fn is_started_by_windows() -> bool {
    let kind = || AppInstance::GetActivatedEventArgs()?.Kind();
    is_package() && kind().is_ok_and(|kind| kind == ActivationKind::StartupTask)
}

pub fn set_enabled(enable: bool) -> Change {
    let changed = if is_package() { set_task(enable) } else { set_registry(enable) };
    changed.unwrap_or(Change::Failed)
}

fn task() -> Result<StartupTask> {
    StartupTask::GetAsync(TASK)?.join()
}

fn set_task(enable: bool) -> Result<Change> {
    let task = task()?;
    let state = task.State()?;
    if !enable {
        if matches!(state, StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy) {
            task.Disable()?;
        }
        return Ok(Change::Done);
    }
    let state = if state == StartupTaskState::Disabled { task.RequestEnableAsync()?.join()? } else { state };
    Ok(match state {
        StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy => Change::Done,
        StartupTaskState::DisabledByUser => Change::DisabledByUser,
        StartupTaskState::DisabledByPolicy => Change::DisabledByPolicy,
        _ => Change::Failed,
    })
}

fn set_registry(enable: bool) -> Result<Change> {
    let result = if enable {
        // In quotes, since the path may contain spaces.
        let program = format!("\"{}\"", std::env::current_exe()?.display());
        let text: Vec<u16> = program.encode_utf16().chain([0]).collect();
        let bytes = size_of_val(text.as_slice()) as u32;
        // SAFETY: the text ends with a zero and is as long as said.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, NAME, REG_SZ.0, Some(text.as_ptr().cast()), bytes) }
    } else {
        // SAFETY: the names are constants.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, NAME) }
    };
    let is_gone = !enable && result == ERROR_FILE_NOT_FOUND;
    Ok(if result == ERROR_SUCCESS || is_gone { Change::Done } else { Change::Failed })
}
