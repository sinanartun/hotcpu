//! Windows that hand their messages to a Rust object.

use std::rc::Rc;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

pub trait Handler {
    /// Nothing leaves the message to Windows. Calls into Windows can send further messages before
    /// they return, so nothing may be borrowed during them.
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT>;
}

/// Destroyed when dropped.
pub struct Window(HWND);

impl Window {
    /// `class` is the name of the window class; every handler can have its own.
    pub fn new(
        class: PCWSTR,
        handler: Rc<dyn Handler>,
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
        bounds: (i32, i32, i32, i32),
    ) -> Result<Self> {
        Self::create(class, handler, style, ex_style, bounds, None)
    }

    /// A part of another window, which has to be destroyed later than this one.
    pub fn child(
        parent: HWND,
        class: PCWSTR,
        handler: Rc<dyn Handler>,
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
    ) -> Result<Self> {
        Self::create(class, handler, WS_CHILD | style, ex_style, (0, 0, 0, 0), Some(parent))
    }

    /// Stays in front of its owner and goes with it.
    pub fn owned(
        owner: HWND,
        class: PCWSTR,
        handler: Rc<dyn Handler>,
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
        bounds: (i32, i32, i32, i32),
    ) -> Result<Self> {
        Self::create(class, handler, style, ex_style, bounds, Some(owner))
    }

    fn create(
        class: PCWSTR,
        handler: Rc<dyn Handler>,
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
        bounds: (i32, i32, i32, i32),
        parent: Option<HWND>,
    ) -> Result<Self> {
        let (x, y, width, height) = bounds;
        // SAFETY: the handler is handed over as a pointer that `procedure` frees together with the
        // window. When the window is not even started to be created, it is freed nowhere, which only
        // costs a few bytes.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let description = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            };
            // Fails when the class is there already.
            RegisterClassExW(&description);
            let handler = Box::into_raw(Box::new(handler));
            let name = windows::core::w!("HotCPU");
            CreateWindowExW(
                ex_style,
                class,
                name,
                style,
                x,
                y,
                width,
                height,
                parent,
                None,
                Some(instance),
                Some(handler.cast()),
            )
            .map(Self)
        }
    }

    pub fn handle(&self) -> HWND {
        self.0
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: a window that Windows has destroyed already is refused.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the user data is empty, or the handler that Window::new left there. The clone keeps it
    // alive when the window is destroyed meanwhile.
    unsafe {
        if message == WM_NCCREATE {
            let start = l.0 as *const CREATESTRUCTW;
            SetWindowLongPtrW(window, GWLP_USERDATA, (*start).lpCreateParams as isize);
        }
        let handler = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Rc<dyn Handler>;
        if handler.is_null() {
            return DefWindowProcW(window, message, w, l);
        }
        let result = Rc::clone(&*handler).message(window, message, w, l);
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(handler));
        }
        result.unwrap_or_else(|| DefWindowProcW(window, message, w, l))
    }
}

/// The part of a message parameter with the mouse position.
pub fn position(l: LPARAM) -> (i32, i32) {
    (i32::from(l.0 as u16 as i16), i32::from((l.0 >> 16) as u16 as i16))
}
