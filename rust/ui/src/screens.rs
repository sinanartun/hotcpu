//! The monitors, and whether a fullscreen program covers one.

use hotcpu_core::layout::{Area, Point};
use hotcpu_core::settings::Spot as Rect;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

pub fn rect(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top }
}

/// The main monitor first.
pub fn all() -> Vec<Area> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: the pointer is the one passed below, used only during that call.
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut monitors: Vec<HMONITOR> = Vec::new();
    // SAFETY: the list outlives the call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut monitors as isize)) };
    let mut areas: Vec<(bool, Area)> = monitors.into_iter().filter_map(describe).collect();
    areas.sort_by_key(|(is_main, _)| !is_main);
    areas.into_iter().map(|(_, area)| area).collect()
}

fn describe(monitor: HMONITOR) -> Option<(bool, Area)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the size says how much may be written.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let is_main = info.dwFlags & MONITORINFOF_PRIMARY != 0;
    Some((is_main, Area { bounds: rect(info.rcMonitor), working: rect(info.rcWork), scale: scale(monitor) }))
}

/// 1 = 96 DPI.
fn scale(monitor: HMONITOR) -> f32 {
    let (mut x, mut y) = (0, 0);
    // SAFETY: only writes to the two numbers.
    let result = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    if result.is_ok() && x > 0 { x as f32 / 96.0 } else { 1.0 }
}

/// The monitor with this point, or the nearest one.
pub fn at(point: Point) -> Option<Area> {
    // SAFETY: no preconditions.
    describe(unsafe { MonitorFromPoint(POINT { x: point.x, y: point.y }, MONITOR_DEFAULTTONEAREST) }).map(|(_, a)| a)
}

/// Whether a game, a video or a presentation fills a screen, so that the widgets step aside.
pub fn is_fullscreen_program_active() -> bool {
    // SAFETY: no preconditions.
    if let Ok(state) = unsafe { SHQueryUserNotificationState() }
        && matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE | QUNS_BUSY)
    {
        return true;
    }
    // Borderless games, and videos in a browser.
    is_foreground_window_fullscreen()
}

fn is_foreground_window_fullscreen() -> bool {
    // SAFETY: Windows checks the handle in every call; the window may be gone meanwhile.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || window == GetDesktopWindow() || window == GetShellWindow() {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        if process == std::process::id() {
            return false;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        if matches!(&*class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        // A maximized window keeps its title bar style. With a taskbar that hides itself it covers
        // the whole screen too, so it must not count.
        if GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
            return false;
        }
        let mut bounds = RECT::default();
        if GetWindowRect(window, &mut bounds).is_err() || bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            return false;
        }
        describe(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST))
            .is_some_and(|(_, area)| rect(bounds).contains(&area.bounds))
    }
}
