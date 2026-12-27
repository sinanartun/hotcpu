//! Menus in the colors of the theme. Windows runs them, so the keyboard and screen readers work as
//! everywhere; only the rows are drawn here.

use std::rc::Rc;

use hotcpu_core::layout::Point;
use hotcpu_core::text;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{Color, Theme};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::{MSAA_MENU_SIG, MSAAMENUINFO};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR, Result, w};

use crate::canvas::{Align, Canvas, Font, Pen, Rect};
use crate::painter::Painter;
use crate::screens;
use crate::window::{Handler, Window};

pub enum Entry<T> {
    Item(Item<T>),
    Separator,
    Menu(String, Vec<Entry<T>>),
}

pub struct Item<T> {
    pub text: String,
    /// The keys that do the same, only shown.
    pub shortcut: String,
    pub is_checked: bool,
    pub is_enabled: bool,
    pub action: T,
}

impl<T> Entry<T> {
    pub fn new(text: impl Into<String>, action: T) -> Self {
        Self::checked(text, false, action)
    }

    pub fn checked(text: impl Into<String>, is_checked: bool, action: T) -> Self {
        let shortcut = String::new();
        Entry::Item(Item { text: text.into(), shortcut, is_checked, is_enabled: true, action })
    }
}

/// Where a menu opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corner {
    /// The point is its top left corner, where there is room.
    TopLeft,
    TopRight,
    /// Above the taskbar.
    BottomLeft,
}

// Sizes at 96 DPI.
const FONT: Font = Font::regular(9.0);
const ROW: f32 = 24.0;
const SEPARATOR: f32 = 7.0;
/// For the check mark.
const LEFT: f32 = 32.0;
/// For the arrow of a further menu.
const RIGHT: f32 = 26.0;
const SHORTCUT_GAP: f32 = 22.0;

#[repr(C)]
struct Row {
    /// Screen readers look for this at the start of the data of a row that a program draws itself.
    msaa: MSAAMENUINFO,
    name: Vec<u16>,
    text: String,
    shortcut: String,
    is_checked: bool,
    is_enabled: bool,
    has_menu: bool,
    is_separator: bool,
}

/// The menu while it is open.
struct Open {
    painter: Rc<Painter>,
    theme: &'static Theme,
    language: &'static str,
    is_right_to_left: bool,
    scale: f32,
    // Boxed: Windows holds pointers to the rows.
    #[expect(clippy::vec_box)]
    rows: Vec<Box<Row>>,
}

struct Handle(HMENU);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: destroys the further menus in it too.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

/// Shows a menu and waits for the choice. Other windows go on meanwhile.
pub fn show<T>(
    entries: Vec<Entry<T>>,
    at: Point,
    corner: Corner,
    theme: &'static Theme,
    texts: &Texts,
    painter: &Rc<Painter>,
) -> Result<Option<T>> {
    let (mut rows, mut actions) = (Vec::new(), Vec::new());
    let menu = Handle(build(entries, &mut rows, &mut actions)?);

    // SAFETY: the menu and the brush live until the end. The rows live as long as the window.
    unsafe {
        let brush = CreateSolidBrush(colorref(theme.surface));
        let info = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
            hbrBack: brush,
            ..Default::default()
        };
        let _ = SetMenuInfo(menu.0, &info);

        let open = Open {
            painter: Rc::clone(painter),
            theme,
            language: texts.language,
            is_right_to_left: texts.is_right_to_left(),
            scale: screens::at(at).map_or(1.0, |area| area.scale),
            rows,
        };
        let owner = Window::new(w!("HotCPU.Menu"), Rc::new(open), WS_POPUP, WS_EX_TOOLWINDOW, (at.x, at.y, 0, 0))?;
        let before = GetForegroundWindow();
        // Otherwise a click elsewhere would not close the menu.
        let _ = SetForegroundWindow(owner.handle());

        let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        flags |= match corner {
            Corner::TopLeft => TPM_LEFTALIGN | TPM_TOPALIGN,
            Corner::TopRight => TPM_RIGHTALIGN | TPM_TOPALIGN,
            Corner::BottomLeft => TPM_LEFTALIGN | TPM_BOTTOMALIGN,
        };
        if texts.is_right_to_left() {
            flags |= TPM_LAYOUTRTL;
        }
        let command = TrackPopupMenuEx(menu.0, flags.0, at.x, at.y, owner.handle(), None);
        if GetForegroundWindow() == owner.handle() {
            let _ = SetForegroundWindow(before);
        }
        drop(menu);
        drop(owner);
        let _ = DeleteObject(brush.into());
        let chosen = (command.0 as usize).checked_sub(1);
        Ok(chosen.filter(|i| *i < actions.len()).map(|i| actions.swap_remove(i)))
    }
}

#[expect(clippy::vec_box)]
fn build<T>(entries: Vec<Entry<T>>, rows: &mut Vec<Box<Row>>, actions: &mut Vec<T>) -> Result<HMENU> {
    // SAFETY: no preconditions.
    let menu = Handle(unsafe { CreatePopupMenu()? });
    for entry in entries {
        let mut row = Row {
            msaa: MSAAMENUINFO::default(),
            name: Vec::new(),
            text: String::new(),
            shortcut: String::new(),
            is_checked: false,
            is_enabled: true,
            has_menu: false,
            is_separator: false,
        };
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_DATA,
            fType: MFT_OWNERDRAW,
            ..Default::default()
        };
        match entry {
            Entry::Separator => {
                row.is_separator = true;
                info.fType |= MFT_SEPARATOR;
            }
            Entry::Item(item) => {
                actions.push(item.action);
                (row.text, row.shortcut) = (item.text, item.shortcut);
                (row.is_checked, row.is_enabled) = (item.is_checked, item.is_enabled);
                info.fMask |= MIIM_ID;
                info.wID = actions.len() as u32;
                if item.is_checked {
                    info.fState |= MFS_CHECKED;
                }
                if !item.is_enabled {
                    info.fState |= MFS_DISABLED;
                }
            }
            Entry::Menu(text, entries) => {
                (row.text, row.has_menu) = (text, true);
                info.fMask |= MIIM_SUBMENU;
                info.hSubMenu = build(entries, rows, actions)?;
            }
        }
        row.name = row.text.encode_utf16().chain([0]).collect();
        row.msaa = MSAAMENUINFO {
            dwMSAASignature: MSAA_MENU_SIG as u32,
            cchWText: row.name.len() as u32 - 1,
            pszWText: PWSTR(row.name.as_mut_ptr()),
        };
        let row = Box::new(row);
        info.dwItemData = &raw const *row as usize;
        rows.push(row);
        // SAFETY: the description is copied; the row lives as long as the menu is shown.
        unsafe { InsertMenuItemW(menu.0, u32::MAX, true, &info)? };
    }
    let handle = menu.0;
    std::mem::forget(menu);
    Ok(handle)
}

pub(crate) fn colorref(c: Color) -> COLORREF {
    COLORREF(u32::from(c.r) | u32::from(c.g) << 8 | u32::from(c.b) << 16)
}

impl Open {
    fn row(&self, data: usize) -> Option<&Row> {
        self.rows.iter().map(|row| &**row).find(|row| &raw const **row as usize == data)
    }

    fn measure(&self, info: &mut MEASUREITEMSTRUCT) {
        let Some(row) = self.row(info.itemData) else { return };
        let width = |text: &str| {
            let measure = |c: &Canvas| {
                c.set_language(self.language, self.is_right_to_left);
                c.measure(text, FONT).0
            };
            self.painter.measure(measure).unwrap_or(0.0)
        };
        let shortcut = if row.shortcut.is_empty() { 0.0 } else { SHORTCUT_GAP + width(&row.shortcut) };
        let height = if row.is_separator { SEPARATOR } else { ROW };
        // Windows adds this itself.
        // SAFETY: no preconditions.
        let check = unsafe { GetSystemMetrics(SM_CXMENUCHECK) } as f32;
        let total = (LEFT + width(&row.text) + shortcut + RIGHT) * self.scale;
        info.itemWidth = (total - check).max(1.0).ceil() as u32;
        info.itemHeight = (height * self.scale).round() as u32;
    }

    fn draw(&self, info: &DRAWITEMSTRUCT) {
        let Some(row) = self.row(info.itemData) else { return };
        // SAFETY: the device context is valid during the message.
        unsafe {
            self.color_border(info.hDC);
            // Otherwise the letters would be mirrored too.
            if self.is_right_to_left {
                SetLayout(info.hDC, DC_LAYOUT(LAYOUT_RTL.0 | LAYOUT_BITMAPORIENTATIONPRESERVED.0));
            }
            let is_selected = info.itemState.0 & ODS_SELECTED.0 != 0;
            let _ = self.painter.draw(info.hDC, info.rcItem, |c| self.draw_row(c, row, info.rcItem, is_selected));
            // Windows would draw its own arrow over the row.
            ExcludeClipRect(info.hDC, info.rcItem.left, info.rcItem.top, info.rcItem.right, info.rcItem.bottom);
        }
    }

    fn draw_row(&self, c: &Canvas, row: &Row, area: RECT, is_selected: bool) {
        let t = self.theme;
        c.move_to(0.0, 0.0, self.scale, 1.0);
        c.set_language(self.language, self.is_right_to_left);
        c.clear(t.surface);
        let (width, height) =
            ((area.right - area.left) as f32 / self.scale, (area.bottom - area.top) as f32 / self.scale);
        let middle = height / 2.0;
        if row.is_separator {
            return c.line(&[(8.0, middle), (width - 8.0, middle)], Pen::new(t.border, c.hairline()));
        }
        let is_active = is_selected && row.is_enabled;
        if is_active {
            c.fill(Rect::new(4.0, 1.0, width - 8.0, height - 2.0), 5.0, t.selection);
        }
        let mirrored = |x: f32| if self.is_right_to_left { width - x } else { x };
        let (start, end) =
            if self.is_right_to_left { (Align::Right, Align::Left) } else { (Align::Left, Align::Right) };

        if row.is_checked {
            let x = mirrored(17.0);
            c.fill(Rect::new(x - 8.0, middle - 8.0, 16.0, 16.0), 4.0, t.accent.with_alpha(45));
            let mark = [(x - 4.0, middle), (x - 1.0, middle + 3.0), (x + 4.5, middle - 3.5)];
            c.line(&mark, Pen::round(t.accent, 2.0));
        }
        let color = if row.is_enabled { t.text } else { t.dim_text };
        let left = if self.is_right_to_left { RIGHT } else { LEFT };
        // A little wider, so that rounding never cuts the text.
        let texts = Rect::new(left - 1.0, 0.0, width - LEFT - RIGHT + 2.0, height);
        c.text_in(&row.text, FONT, color, texts, start);
        c.text_in(&row.shortcut, FONT, t.dim_text, texts, end);
        if row.has_menu {
            let (tip, back) = (mirrored(width - 10.0), mirrored(width - 14.0));
            let arrow = [(back, middle - 4.0), (tip, middle), (back, middle + 4.0)];
            c.line(&arrow, Pen::round(if is_active { t.accent } else { t.dim_text }, 1.4));
        }
    }

    /// Each further menu has a window of its own.
    fn color_border(&self, dc: HDC) {
        let border = colorref(self.theme.border);
        let corners = DWMWCP_ROUND;
        // SAFETY: a wrong window is refused, and Windows 10 refuses both attributes.
        unsafe {
            let window = WindowFromDC(dc);
            if window.is_invalid() {
                return;
            }
            let size = size_of::<u32>() as u32;
            let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corners).cast(), size);
            let _ = DwmSetWindowAttribute(window, DWMWA_BORDER_COLOR, (&raw const border).cast(), size);
        }
    }

    /// The next row that starts with a letter: Windows does not know the texts.
    fn find(&self, menu: HMENU, letter: char) -> LRESULT {
        // SAFETY: the menu is open.
        let count = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
        let info = |position: u32| {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_STATE | MIIM_DATA,
                ..Default::default()
            };
            // SAFETY: only the asked fields are written.
            unsafe { GetMenuItemInfoW(menu, position, true, &mut info) }.ok().map(|()| info)
        };
        let is_highlighted = |position: &u32| info(*position).is_some_and(|i| i.fState.0 & MFS_HILITE.0 != 0);
        let from = (0..count).find(is_highlighted).map_or(0, |position| position + 1);
        let starts_right = |position: &u32| {
            let row = info(*position).and_then(|i| self.row(i.dwItemData));
            let first = row.and_then(|row| row.text.chars().next());
            first.is_some_and(|c| text::same(c.encode_utf8(&mut [0; 4]), letter.encode_utf8(&mut [0; 4])))
        };
        let found = (0..count).map(|i| (from + i) % count).find(starts_right);
        LRESULT(found.map_or(0, |position| (MNC_SELECT << 16 | position) as isize))
    }
}

impl Handler for Open {
    fn message(&self, _: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        // SAFETY: Windows passes these structures with these messages.
        unsafe {
            match message {
                WM_MEASUREITEM => self.measure(&mut *(l.0 as *mut MEASUREITEMSTRUCT)),
                WM_DRAWITEM => self.draw(&*(l.0 as *const DRAWITEMSTRUCT)),
                WM_MENUCHAR => {
                    let letter = char::from_u32((w.0 & 0xFFFF) as u32)?;
                    return Some(self.find(HMENU(l.0 as *mut _), letter));
                }
                _ => return None,
            }
        }
        Some(LRESULT(BOOL::from(true).0 as isize))
    }
}
