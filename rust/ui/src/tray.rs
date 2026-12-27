//! HotCPU's icons next to the clock, and the messages that come from there.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use hotcpu_core::layout::Point;
use hotcpu_core::log::{self, Problem};
use hotcpu_core::settings::Settings;
use hotcpu_core::text;
use hotcpu_core::tray::{Face, TrayIcon};
use windows::Win32::Foundation::*;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::screens;
use crate::tray_icon::{self, Icon};
use crate::window::{Handler, Window};

const MESSAGE: u32 = WM_APP + 1;
/// Missing in the `windows` crate.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

/// What the user did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A click with the left button, or the Enter key.
    Open,
    /// The menu belongs above this point.
    Menu(Point),
    /// A click on the message of `Tray::notify`.
    MessageClicked,
}

/// Belongs to the main thread.
pub struct Tray {
    window: Window,
    inner: Rc<Inner>,
}

struct Inner {
    icons: RefCell<Vec<Shown>>,
    last_number: Cell<u32>,
    /// Sent to every window when the taskbar starts anew, which has forgotten all icons then.
    taskbar_started: u32,
    on_event: Box<dyn Fn(Event)>,
}

struct Shown {
    id: String,
    /// What Windows knows the icon by.
    number: u32,
    look: Look,
    icon: Icon,
    hover_text: String,
    is_added: bool,
}

/// Everything that an icon depends on. It is only drawn again when something of it changed.
#[derive(Clone, PartialEq)]
struct Look {
    face: Face,
    size: usize,
    font: (String, i32, i32),
}

impl Tray {
    pub fn new(on_event: impl Fn(Event) + 'static) -> Result<Self> {
        // SAFETY: no preconditions.
        let taskbar_started = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let inner = Rc::new(Inner {
            icons: RefCell::default(),
            last_number: Cell::default(),
            taskbar_started,
            on_event: Box::new(on_event),
        });
        let handler = Rc::clone(&inner) as Rc<dyn Handler>;
        // Not a message-only window: those do not hear of a new taskbar.
        let window = Window::new(w!("HotCPU.Tray"), handler, WS_POPUP, WS_EX_TOOLWINDOW, (0, 0, 0, 0))?;
        // When HotCPU runs as Administrator the taskbar may still say that it has started.
        // SAFETY: no preconditions.
        let _ = unsafe { ChangeWindowMessageFilterEx(window.handle(), taskbar_started, MSGFLT_ALLOW, None) };
        Ok(Self { window, inner })
    }

    /// Shows exactly these icons.
    pub fn show(&self, wanted: Vec<TrayIcon>, settings: &Settings) {
        let window = self.window.handle();
        let size = icon_size();
        let mut icons = self.inner.icons.borrow_mut();
        icons.retain(|icon| {
            let is_wanted = wanted.iter().any(|w| w.id == icon.id);
            if !is_wanted {
                icon.remove(window);
            }
            is_wanted
        });
        for TrayIcon { id, hover_text, face } in wanted {
            let font = (settings.tray_font_family.clone(), settings.tray_font_style, settings.font_size);
            let look = Look { face, size, font };
            let known = icons.iter().position(|icon| icon.id == id);
            if known.is_some_and(|i| icons[i].look == look && icons[i].hover_text == hover_text && icons[i].is_added) {
                continue;
            }
            let picture = match known {
                Some(i) if icons[i].look == look => None,
                _ => match tray_icon::draw(&look.face, size, settings).and_then(|pixels| Icon::new(&pixels)) {
                    Ok(icon) => Some(icon),
                    Err(e) => {
                        log::error("Tray", "Drawing the tray icon failed", &Problem::from(e));
                        continue;
                    }
                },
            };
            match (known, picture) {
                (Some(i), picture) => {
                    let icon = &mut icons[i];
                    icon.hover_text = hover_text;
                    // The old picture may only go when the new one is shown.
                    let old = picture.map(|new| (std::mem::replace(&mut icon.icon, new), icon.look = look));
                    icon.update(window);
                    drop(old);
                }
                (None, Some(icon)) => {
                    let number = self.inner.last_number.get() + 1;
                    self.inner.last_number.set(number);
                    let mut new = Shown { id, number, look, icon, hover_text, is_added: false };
                    new.update(window);
                    icons.push(new);
                }
                (None, None) => {}
            }
        }
    }

    /// A message from the first icon. Windows decides whether to show it, for example not during a
    /// game.
    pub fn notify(&self, title: &str, text: &str, is_silent: bool) {
        let icons = self.inner.icons.borrow();
        let Some(icon) = icons.iter().find(|icon| icon.is_added) else { return };
        let mut data = icon.data(self.window.handle());
        data.uFlags = NIF_INFO;
        fill(&mut data.szInfoTitle, title);
        fill(&mut data.szInfo, text);
        data.dwInfoFlags = NIIF_WARNING;
        if is_silent {
            data.dwInfoFlags |= NIIF_NOSOUND;
        }
        // SAFETY: the data lives for the length of the call.
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            log::warn("Tray", "Windows did not take the message");
        }
    }

    /// The window for the menu and the shortcut.
    pub fn window(&self) -> HWND {
        self.window.handle()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        for icon in self.inner.icons.borrow().iter() {
            icon.remove(self.window.handle());
        }
    }
}

impl Shown {
    fn data(&self, window: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: self.number,
            ..Default::default()
        }
    }

    /// Adds the icon when Windows does not have it yet. At sign-in the taskbar may not be ready; then
    /// the next call tries again.
    fn update(&mut self, window: HWND) {
        let mut data = self.data(window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = MESSAGE;
        data.hIcon = self.icon.handle();
        fill(&mut data.szTip, &self.hover_text);
        // SAFETY: the data lives for the length of the calls.
        unsafe {
            if self.is_added && Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
                return;
            }
            self.is_added = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
            if self.is_added {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
    }

    fn remove(&self, window: HWND) {
        // SAFETY: the data lives for the length of the call.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data(window)) };
    }
}

impl Handler for Inner {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        if message == self.taskbar_started && message != 0 {
            for icon in self.icons.borrow_mut().iter_mut() {
                icon.is_added = false;
                icon.update(window);
            }
            return Some(LRESULT(0));
        }
        if message != MESSAGE {
            return None;
        }
        let (x, y) = crate::window::position(LPARAM(w.0 as isize));
        match (l.0 & 0xFFFF) as u32 {
            NIN_SELECT | NIN_KEYSELECT => (self.on_event)(Event::Open),
            WM_CONTEXTMENU => (self.on_event)(Event::Menu(Point { x, y })),
            NIN_BALLOONUSERCLICK => (self.on_event)(Event::MessageClicked),
            _ => {}
        }
        Some(LRESULT(0))
    }
}

/// Small icons on the main monitor, where the taskbar is.
fn icon_size() -> usize {
    let scale = screens::all().first().map_or(1.0, |area| area.scale);
    // SAFETY: no preconditions.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, (scale * 96.0).round() as u32) };
    if size > 0 { size.min(64) as usize } else { 16 }
}

/// With "…" when the text is too long.
fn fill<const N: usize>(field: &mut [u16; N], value: &str) {
    let max = N - 1;
    let short;
    let value = if value.encode_utf16().count() <= max {
        value
    } else {
        short = format!("{}…", text::cut(value, max - 1));
        &short
    };
    field.iter_mut().zip(value.encode_utf16()).for_each(|(to, from)| *to = from);
}
