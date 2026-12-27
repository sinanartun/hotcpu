//! A long list with a check box in each row.

use std::cell::{OnceCell, RefCell};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::paint::{BOX, draw_box};
use super::{Control, Kind, set_scroll_bar_theme};
use crate::canvas::Rect;
use crate::menu::colorref;

#[derive(Default)]
pub(crate) struct List {
    rows: RefCell<Vec<Row>>,
    /// Set when one row has to stay checked. Hears whether it just kept the last one from being unchecked.
    keeps_one: OnceCell<Box<dyn Fn(bool)>>,
}

struct Row {
    id: String,
    text: String,
}

pub(super) fn class() -> (PCWSTR, WINDOW_STYLE) {
    let style = LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL | LVS_SHOWSELALWAYS;
    (WC_LISTVIEWW, WINDOW_STYLE(style) | WS_TABSTOP | WS_BORDER)
}

impl Control {
    pub(super) fn prepare_list(&self) {
        let mut style = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT;
        // The buffer of a mirrored list can come out as a mirror image.
        if !self.look.is_right_to_left() {
            style |= LVS_EX_DOUBLEBUFFER;
        }
        self.send(LVM_SETEXTENDEDLISTVIEWSTYLE, style as usize, style as isize);
        let column = LVCOLUMNW { mask: LVCF_WIDTH, cx: 100, ..Default::default() };
        self.send(LVM_INSERTCOLUMNW, 0, &raw const column as isize);
    }

    pub(super) fn refresh_list(&self) {
        let theme = self.look.theme();
        set_scroll_bar_theme(self.handle(), theme.is_dark);
        let surface = colorref(theme.surface).0 as isize;
        self.send(LVM_SETBKCOLOR, 0, surface);
        self.send(LVM_SETTEXTBKCOLOR, 0, surface);
        self.send(LVM_SETTEXTCOLOR, 0, colorref(theme.text).0 as isize);
        // SAFETY: the list hands over the boxes that it had, which nothing uses any more.
        unsafe {
            if let Some(boxes) = self.draw_boxes() {
                let old = self.send(LVM_SETIMAGELIST, LVSIL_STATE as usize, boxes.0);
                let _ = ImageList_Destroy(Some(HIMAGELIST(old)));
            }
        }
        self.fit_column();
    }

    /// An empty box and a checked one, side by side.
    fn draw_boxes(&self) -> Option<HIMAGELIST> {
        let (theme, scale, size) = (self.look.theme(), self.look.scale(), self.look.px(18.0));
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 2 * size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        // SAFETY: everything that is created here is released here, but for the list of pictures.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut pixels = std::ptr::null_mut();
            let picture = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0).ok();
            let boxes = picture.and_then(|picture| {
                let before = SelectObject(dc, picture.into());
                let area = RECT { left: 0, top: 0, right: 2 * size, bottom: size };
                let drawn = self.look.painter.draw(dc, area, |c| {
                    c.move_to(0.0, 0.0, scale, 1.0);
                    c.clear(theme.surface);
                    for (at, is_checked) in [(0.0, false), (18.0, true)] {
                        draw_box(c, Rect::new(at + 3.0, 2.0, BOX, BOX), theme, is_checked, false, true);
                    }
                });
                SelectObject(dc, before);
                let _ = GdiFlush();
                if self.look.is_right_to_left() {
                    // Windows mirrors the pictures in such a list, but a check mark is the same everywhere.
                    let count = 2 * (size * size) as usize;
                    let pixels = std::slice::from_raw_parts_mut(pixels.cast::<u32>(), count);
                    pixels.chunks_exact_mut(size as usize).for_each(<[u32]>::reverse);
                }
                let boxes = drawn.ok().map(|()| ImageList_Create(size, size, ILC_COLOR24, 2, 0));
                if let Some(boxes) = boxes {
                    ImageList_Add(boxes, picture, None);
                }
                let _ = DeleteObject(picture.into());
                boxes
            });
            let _ = DeleteDC(dc);
            boxes
        }
    }

    /// Windows draws the scroll bar and a frame of its own color, which this one covers.
    pub(super) fn paint_list_frame(&self) {
        let theme = self.look.theme();
        let color = if self.has_focus() { theme.accent } else { theme.border };
        let mut place = RECT::default();
        // SAFETY: everything that is created here is released here.
        unsafe {
            let _ = GetWindowRect(self.handle(), &mut place);
            let all = RECT { left: 0, top: 0, right: place.right - place.left, bottom: place.bottom - place.top };
            let dc = GetWindowDC(Some(self.handle()));
            SetLayout(dc, DC_LAYOUT(0));
            let brush = CreateSolidBrush(colorref(color));
            FrameRect(dc, &all, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(self.handle()), dc);
        }
    }

    /// The only column is as wide as the list.
    pub(super) fn fit_column(&self) {
        let mut area = RECT::default();
        // SAFETY: a plain question.
        let _ = unsafe { GetClientRect(self.handle(), &mut area) };
        self.send(LVM_SETCOLUMNWIDTH, 0, area.right as isize);
    }

    /// The rows read from left to right in every language, but stand on the side where lines start.
    fn in_reading_order(&self, text: &str) -> HSTRING {
        const EMBED: char = '\u{202A}';
        const END: char = '\u{202C}';
        if self.look.is_right_to_left() { format!("{EMBED}{text}{END}").into() } else { text.into() }
    }

    /// Rows with a key, a text and whether they are checked.
    pub fn set_rows(&self, rows: impl IntoIterator<Item = (String, String, bool)>) {
        let Kind::List(list) = &self.kind else { return };
        self.send(WM_SETREDRAW, 0, 0);
        self.send(LVM_DELETEALLITEMS, 0, 0);
        list.rows.borrow_mut().clear();
        for (at, (id, text, is_checked)) in rows.into_iter().enumerate() {
            let wide = self.in_reading_order(&text);
            let item = LVITEMW {
                mask: LVIF_TEXT,
                iItem: at as i32,
                pszText: PWSTR(wide.as_ptr().cast_mut()),
                ..Default::default()
            };
            self.send(LVM_INSERTITEMW, 0, &raw const item as isize);
            list.rows.borrow_mut().push(Row { id, text });
            self.check_row(at, is_checked);
        }
        self.send(WM_SETREDRAW, 1, 0);
        self.fit_column();
        self.redraw();
    }

    /// New texts for rows that are still there.
    pub fn update_rows(&self, text_of: impl Fn(&str) -> Option<String>) {
        let Kind::List(list) = &self.kind else { return };
        let count = list.rows.borrow().len();
        for at in 0..count {
            let new = {
                let mut rows = list.rows.borrow_mut();
                let row = &mut rows[at];
                let Some(new) = text_of(&row.id).filter(|new| *new != row.text) else { continue };
                row.text.clone_from(&new);
                new
            };
            let wide = self.in_reading_order(&new);
            let item = LVITEMW { pszText: PWSTR(wide.as_ptr().cast_mut()), ..Default::default() };
            self.send(LVM_SETITEMTEXTW, at, &raw const item as isize);
        }
    }

    fn check_row(&self, at: usize, is_checked: bool) {
        // The state pictures: 1 is an empty box and 2 a checked one.
        let state = LIST_VIEW_ITEM_STATE_FLAGS(if is_checked { 2 } else { 1 } << 12);
        let item = LVITEMW { stateMask: LVIS_STATEIMAGEMASK, state, ..Default::default() };
        self.send(LVM_SETITEMSTATE, at, &raw const item as isize);
    }

    pub fn check_all(&self, is_checked: bool) {
        let Kind::List(list) = &self.kind else { return };
        let count = list.rows.borrow().len();
        (0..count).for_each(|at| self.check_row(at, is_checked));
    }

    /// From now on the last checked row cannot be unchecked. `tell` hears of every box that the user
    /// clicks, and whether it had to stay checked.
    pub fn keep_one_checked(&self, tell: impl Fn(bool) + 'static) {
        if let Kind::List(list) = &self.kind {
            let _ = list.keeps_one.set(Box::new(tell));
        }
    }

    /// Whether the list has to leave a row as it is, asked before every change of one.
    pub(super) fn refuses(&self, change: &NMLISTVIEW) -> bool {
        let Kind::List(list) = &self.kind else { return false };
        let Some(tell) = list.keeps_one.get() else { return false };
        let is_checked = |state: u32| (state & LVIS_STATEIMAGEMASK.0) >> 12 == 2;
        // Without a box the change is about something else, such as the selection.
        if change.uChanged.0 & LVIF_STATE.0 == 0 || change.uNewState & LVIS_STATEIMAGEMASK.0 == 0 {
            return false;
        }
        let was_checked = is_checked(change.uOldState);
        let refuses = was_checked && !is_checked(change.uNewState) && self.checked_rows().len() == 1;
        tell(refuses);
        refuses
    }

    /// The keys of all rows.
    pub fn rows(&self) -> Vec<String> {
        let Kind::List(list) = &self.kind else { return Vec::new() };
        list.rows.borrow().iter().map(|row| row.id.clone()).collect()
    }

    /// The keys of the checked rows, in the order of the list.
    pub fn checked_rows(&self) -> Vec<String> {
        let Kind::List(list) = &self.kind else { return Vec::new() };
        let is_checked = |at: usize| self.send(LVM_GETITEMSTATE, at, LVIS_STATEIMAGEMASK.0 as isize) >> 12 == 2;
        let checked: Vec<usize> = (0..list.rows.borrow().len()).filter(|&at| is_checked(at)).collect();
        let rows = list.rows.borrow();
        checked.into_iter().map(|at| rows[at].id.clone()).collect()
    }

    /// A click anywhere in a row changes its box; Windows does that only for the box itself.
    pub(super) fn list_clicked(&self, at: i32, point: POINT) {
        let Ok(row) = usize::try_from(at) else { return };
        let mut hit = LVHITTESTINFO { pt: point, ..Default::default() };
        self.send(LVM_HITTEST, 0, &raw mut hit as isize);
        if hit.flags.0 & LVHT_ONITEMSTATEICON.0 == 0 {
            let is_checked = self.send(LVM_GETITEMSTATE, row, LVIS_STATEIMAGEMASK.0 as isize) >> 12 == 2;
            self.check_row(row, !is_checked);
        }
    }
}
