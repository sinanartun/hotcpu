//! Hands work from other threads to the main thread, which owns all windows.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::app::App;

/// Says that there is work.
pub const MESSAGE: u32 = WM_APP + 2;

type Work = Box<dyn FnOnce(&Rc<App>) + Send>;

#[derive(Clone)]
pub struct Inbox {
    window: isize,
    work: Arc<Mutex<VecDeque<Work>>>,
}

impl Inbox {
    pub fn new(window: HWND) -> Self {
        Self { window: window.0 as isize, work: Arc::default() }
    }

    /// Runs the work on the main thread, unless HotCPU closes before.
    pub fn send(&self, work: impl FnOnce(&Rc<App>) + Send + 'static) {
        self.work.lock().unwrap_or_else(PoisonError::into_inner).push_back(Box::new(work));
        // SAFETY: a closed window is refused.
        let _ = unsafe { PostMessageW(Some(HWND(self.window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0)) };
    }

    pub fn next(&self) -> Option<Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
    }
}
