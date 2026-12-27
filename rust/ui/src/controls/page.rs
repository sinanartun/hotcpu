//! A part of the window that holds controls and scrolls when they need more room.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use hotcpu_core::log::{self, Problem};
use hotcpu_core::theme::Color;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, LVN_ITEMCHANGING, MEASUREITEMSTRUCT, NM_CLICK, NMHDR, NMITEMACTIVATE, NMLISTVIEW, SetScrollInfo,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use super::limits::Track;
use super::list::List;
use super::slider::Slider;
use super::{
    BOLD, Control, DrawCard, DrawItem, DrawPicture, FONT, Kind, Look, Role, Tone, input, set_scroll_bar_theme,
};
use crate::canvas::{Canvas, Font, Paint, Rect};
use crate::menu::colorref;
use crate::window::{Handler, Window};

/// What is behind the controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    /// The background of the theme, which can run from one color to another.
    Page,
    Header,
    Navigation,
}

impl Backdrop {
    /// Draws the part that is behind this window.
    pub(super) fn paint(self, c: &Canvas, look: &Look, window: HWND) {
        let theme = look.theme();
        match self {
            Backdrop::Header => c.clear(theme.header),
            Backdrop::Navigation => c.clear(theme.navigation),
            Backdrop::Page => {
                let Some((start, end)) = theme.gradient else { return c.clear(theme.background) };
                let (mut here, mut all) = (RECT::default(), RECT::default());
                // SAFETY: plain questions.
                unsafe {
                    let is_page = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_CONTROLPARENT.0 != 0;
                    let page = if is_page { window } else { GetParent(window).unwrap_or(window) };
                    let _ = GetWindowRect(page, &mut all);
                    let _ = GetWindowRect(window, &mut here);
                }
                let scale = look.scale();
                let part = |pixels: i32| pixels as f32 / scale;
                let area = Rect::new(
                    part(all.left - here.left),
                    part(all.top - here.top),
                    part(all.right - all.left),
                    part(all.bottom - all.top),
                );
                c.fill(area, 0.0, Paint::Linear(area, 135.0, start, end));
            }
        }
    }
}

/// What happens to a control when the window gets wider or higher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stretch {
    None,
    /// Ends as far from the edge as it starts.
    Width,
    /// The height too.
    Both,
    /// Keeps its distance to the edge where lines end.
    End,
}

/// Cards of the same size, side by side.
struct Grid {
    cards: usize,
    min_width: f32,
    height: f32,
}

pub struct Page {
    window: Window,
    inside: Rc<Inside>,
}

struct Inside {
    look: Rc<Look>,
    backdrop: Backdrop,
    border: Border,
    /// Added to all places, on both sides.
    margin: (f32, f32),
    window: Cell<HWND>,
    controls: RefCell<Vec<Rc<Control>>>,
    galleries: RefCell<Vec<(Rc<Page>, Rect)>>,
    grid: OnceCell<RefCell<Grid>>,
    /// How much room the controls need, at 100% scaling.
    height: Cell<f32>,
    /// In pixels.
    scrolled: Cell<i32>,
    is_arranging: Cell<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    None,
    Top,
    /// Where lines end.
    End,
    Around,
}

impl Page {
    pub fn new(parent: HWND, look: &Rc<Look>, backdrop: Backdrop, border: Border) -> Result<Rc<Self>> {
        let inside = Rc::new(Inside {
            look: Rc::clone(look),
            backdrop,
            border,
            margin: if backdrop == Backdrop::Page { (12.0, 8.0) } else { (0.0, 0.0) },
            window: Cell::default(),
            controls: RefCell::default(),
            galleries: RefCell::default(),
            grid: OnceCell::new(),
            height: Cell::new(0.0),
            scrolled: Cell::new(0),
            is_arranging: Cell::new(false),
        });
        // Windows then counts the places of the controls from the right.
        let mirrored =
            if look.is_right_to_left() { WS_EX_LAYOUTRTL | WS_EX_NOINHERITLAYOUT } else { WINDOW_EX_STYLE(0) };
        let handler = Rc::clone(&inside) as Rc<dyn Handler>;
        let style = WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
        let window = Window::child(parent, w!("HotCPU.Page"), handler, style, WS_EX_CONTROLPARENT | mirrored)?;
        inside.window.set(window.handle());
        set_scroll_bar_theme(window.handle(), look.theme().is_dark);
        Ok(Rc::new(Self { window, inside }))
    }

    pub fn handle(&self) -> HWND {
        self.window.handle()
    }

    fn add(&self, kind: Kind, text: &str, place: Rect, stretch: Stretch) -> Result<Rc<Control>> {
        let mut control = Control::new(self.handle(), &self.inside.look, self.inside.backdrop, kind, text)?;
        control.place.set(place);
        control = control.with_stretch(stretch);
        self.inside.controls.borrow_mut().push(Rc::clone(&control));
        self.inside.height.set(self.inside.height.get().max(place.bottom()));
        self.inside.place(&control);
        Ok(control)
    }

    pub fn label(&self, text: &str, x: f32, y: f32) -> Result<Rc<Control>> {
        self.line(text, FONT, Tone::Normal, x, y)
    }

    pub fn heading(&self, text: &str, x: f32, y: f32) -> Result<Rc<Control>> {
        self.line(text, BOLD, Tone::Normal, x, y)
    }

    /// One line, as wide as the text.
    pub fn line(&self, text: &str, font: Font, tone: Tone, x: f32, y: f32) -> Result<Rc<Control>> {
        let look = &self.inside.look;
        let width = look.text_width(text, font) + 2.0;
        // Letters that the font lacks come from fonts with higher lines.
        let height = look.text_height(text, font, 10_000.0);
        let more = (height - look.text_height("X", font, 10_000.0)).max(0.0);
        let place = Rect::new(x, y - (more / 2.0).round(), width, height);
        self.add(Kind::Label { font, tone: Cell::new(tone), wraps: false }, text, place, Stretch::None)
    }

    pub fn paragraph(&self, text: &str, font: Font, tone: Tone, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Label { font, tone: Cell::new(tone), wraps: true }, text, place, Stretch::None)
    }

    pub fn link(&self, text: &str, x: f32, y: f32) -> Result<Rc<Control>> {
        let width = self.inside.look.text_width(text, FONT) + 4.0;
        self.add(Kind::Link, text, Rect::new(x, y, width, 20.0), Stretch::None)
    }

    pub fn check(&self, text: &str, x: f32, y: f32) -> Result<Rc<Control>> {
        let width = self.inside.look.check_width(text);
        self.add(Kind::Check, text, Rect::new(x, y, width, 22.0), Stretch::None)
    }

    /// The name is for screen readers.
    pub fn picture(&self, name: &str, draw: DrawPicture, place: Rect, stretch: Stretch) -> Result<Rc<Control>> {
        self.add(Kind::Picture(draw), name, place, stretch)
    }

    /// Cut off when it does not fit.
    pub fn check_in(&self, text: &str, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Check, text, place, Stretch::None)
    }

    pub fn button_in(&self, text: &str, role: Role, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Button(role), text, place, Stretch::None)
    }

    /// At least `width` wide.
    pub fn button(&self, text: &str, role: Role, x: f32, y: f32, width: f32) -> Result<Rc<Control>> {
        let width = width.max(self.inside.look.text_width(text, FONT) + 20.0);
        self.add(Kind::Button(role), text, Rect::new(x, y, width, 28.0), Stretch::None)
    }

    pub fn end_button(&self, text: &str, role: Role, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Button(role), text, place, Stretch::End)
    }

    pub fn navigation(&self, text: &str, sign: &'static str, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Navigation { sign, is_active: Cell::new(false) }, text, place, Stretch::None)
    }

    /// The name is for screen readers.
    pub fn color(&self, name: &str, x: f32, y: f32) -> Result<Rc<Control>> {
        self.add(Kind::Color(Cell::new(Color::WHITE)), name, Rect::new(x, y, 80.0, 26.0), Stretch::None)
    }

    pub fn slider(&self, name: &str, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Slider(Slider::new()), name, place, Stretch::None)
    }

    pub fn limits(&self, name: &str, place: Rect) -> Result<Rc<Control>> {
        self.add(Kind::Limits(Track::new()), name, place, Stretch::None)
    }

    pub fn combo(&self, x: f32, y: f32, width: f32, draw_item: Option<DrawItem>) -> Result<Rc<Control>> {
        self.add(Kind::Combo { draw_item }, "", Rect::new(x, y, width, 28.0), Stretch::None)
    }

    pub fn input(&self, x: f32, y: f32, width: f32) -> Result<Rc<Control>> {
        self.add(Kind::Text, "", Rect::new(x, y, width, 28.0), Stretch::None)
    }

    pub fn number(&self, place: (f32, f32, f32), (min, max): (i32, i32), step: i32) -> Result<Rc<Control>> {
        let (x, y, width) = place;
        self.add(Kind::Number(input::Number::new(min, max, step)), "", Rect::new(x, y, width, 28.0), Stretch::None)
    }

    pub fn hotkey(&self, x: f32, y: f32, width: f32) -> Result<Rc<Control>> {
        let input = input::HotkeyInput { hotkey: Cell::new(None), pressed: Cell::new(None) };
        self.add(Kind::Hotkey(input), "", Rect::new(x, y, width, 28.0), Stretch::None)
    }

    pub fn list(&self, place: Rect, stretch: Stretch) -> Result<Rc<Control>> {
        self.add(Kind::List(List::default()), "", place, stretch)
    }

    /// A frame with cards that scrolls by itself. Add the cards with [`Page::card`].
    pub fn gallery(&self, place: Rect, min_width: f32, card_height: f32) -> Result<Rc<Page>> {
        let gallery = Page::new(self.handle(), &self.inside.look, Backdrop::Header, Border::Around)?;
        let grid = Grid { cards: 0, min_width, height: card_height };
        let _ = gallery.inside.grid.set(RefCell::new(grid));
        self.inside.galleries.borrow_mut().push((Rc::clone(&gallery), place));
        self.inside.height.set(self.inside.height.get().max(place.bottom()));
        // SAFETY: our own window.
        let _ = unsafe { ShowWindow(gallery.handle(), SW_SHOWNA) };
        Ok(gallery)
    }

    pub fn card(&self, name: &str, draw: DrawCard) -> Result<Rc<Control>> {
        let card = self.add(Kind::Card(draw), name, Rect::new(0.0, 0.0, 10.0, 10.0), Stretch::None)?;
        if let Some(grid) = self.inside.grid.get() {
            grid.borrow_mut().cards += 1;
        }
        card.set_checked(false);
        Ok(card)
    }

    /// Puts a control of this page somewhere else.
    pub fn put(&self, control: &Control, place: Rect) {
        control.place.set(place);
        self.inside.place(control);
        control.redraw();
    }

    /// Destroys controls that are no longer needed.
    pub fn remove(&self, controls: impl IntoIterator<Item = Rc<Control>>) {
        for control in controls {
            self.inside.controls.borrow_mut().retain(|other| !Rc::ptr_eq(other, &control));
            // SAFETY: our own window.
            let _ = unsafe { DestroyWindow(control.handle()) };
        }
    }

    /// The width between two equal distances from the sides. A scroll bar makes it smaller.
    pub fn width_between(&self, distance: f32) -> f32 {
        self.inside.size().0 as f32 / self.inside.look.scale() - 2.0 * (distance + self.inside.margin.0)
    }

    /// Where the page ends.
    pub fn set_height(&self, height: f32) {
        self.inside.height.set(height);
        self.inside.arrange();
    }

    pub fn move_to(&self, place: RECT) {
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
        // SAFETY: our own window.
        let _ = unsafe { SetWindowPos(self.handle(), None, place.left, place.top, width, height, flags) };
        self.inside.arrange();
    }

    pub fn set_visible(&self, is_visible: bool) {
        // SAFETY: our own window.
        let _ = unsafe { ShowWindow(self.handle(), if is_visible { SW_SHOWNA } else { SW_HIDE }) };
    }

    /// Takes over a new theme or scaling.
    pub fn refresh(&self) {
        set_scroll_bar_theme(self.handle(), self.inside.look.theme().is_dark);
        let controls = self.inside.controls.borrow().clone();
        controls.iter().for_each(|control| control.refresh());
        let galleries = self.inside.galleries.borrow().clone();
        galleries.iter().for_each(|(gallery, _)| gallery.refresh());
        self.inside.arrange();
        self.redraw();
    }

    pub fn redraw(&self) {
        // SAFETY: our own window.
        let _ = unsafe { RedrawWindow(Some(self.handle()), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME) };
    }
}

impl Control {
    fn with_stretch(self: Rc<Self>, stretch: Stretch) -> Rc<Self> {
        self.stretch.set(stretch);
        self
    }
}

impl Inside {
    /// How high the page is when nothing is cut off, in pixels.
    fn needed(&self) -> i32 {
        self.look.px(self.height.get() + 2.0 * self.margin.1)
    }

    fn size(&self) -> (i32, i32) {
        let mut area = RECT::default();
        // SAFETY: a plain question.
        let _ = unsafe { GetClientRect(self.window.get(), &mut area) };
        (area.right, area.bottom)
    }

    /// The place in pixels, without the scrolling.
    fn pixels(&self, place: Rect, stretch: Stretch) -> RECT {
        let look = &self.look;
        let (width, height) = self.size();
        let (left, top) = (look.px(place.x + self.margin.0), look.px(place.y + self.margin.1));
        let mut area = RECT { left, top, right: left + look.px(place.w), bottom: top + look.px(place.h) };
        match stretch {
            Stretch::None => {}
            Stretch::Width | Stretch::Both => {
                area.right = (width - left).max(left + look.px(200.0));
                if stretch == Stretch::Both {
                    area.bottom = area.bottom.max(height - left);
                }
            }
            Stretch::End => {
                area.left = width - left - look.px(place.w);
                area.right = width - left;
            }
        }
        area
    }

    fn place(&self, control: &Control) {
        let area = self.pixels(control.place.get(), control.stretch.get());
        self.put(control.handle(), area);
        match control.kind {
            Kind::List(_) => control.fit_column(),
            Kind::Number(_) => control.check_number_frame(),
            _ => {}
        }
    }

    fn put(&self, window: HWND, area: RECT) {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
        // SAFETY: a window on this page.
        let _ = unsafe { SetWindowPos(window, None, area.left, area.top - self.scrolled.get(), width, height, flags) };
    }

    fn arrange(&self) {
        // Showing or hiding the scroll bar changes the size, which arranges everything again.
        if self.is_arranging.replace(true) {
            return;
        }
        for _ in 0..2 {
            let before = self.size();
            self.arrange_cards();
            self.update_scroll_bar();
            if self.size() == before {
                break;
            }
        }
        let controls = self.controls.borrow().clone();
        controls.iter().for_each(|control| self.place(control));
        let galleries = self.galleries.borrow().clone();
        for (gallery, place) in &galleries {
            self.put(gallery.handle(), self.pixels(*place, Stretch::Width));
            gallery.inside.arrange();
        }
        self.is_arranging.set(false);
    }

    /// As many cards in a row as fit, up to four.
    fn arrange_cards(&self) {
        const GAP: f32 = 8.0;
        let Some(grid) = self.grid.get() else { return };
        let grid = grid.borrow();
        let room = self.size().0 as f32 / self.look.scale() - 2.0 * GAP;
        let columns = (((room + GAP) / (grid.min_width + GAP)).floor() as usize).clamp(1, 4);
        let width = ((room - GAP * (columns - 1) as f32) / columns as f32).max(40.0);
        for (at, card) in self.controls.borrow().iter().enumerate() {
            let x = GAP + (at % columns) as f32 * (width + GAP);
            let y = GAP + (at / columns) as f32 * (grid.height + GAP);
            card.place.set(Rect::new(x, y, width, grid.height));
        }
        self.height.set(GAP + grid.cards.div_ceil(columns) as f32 * (grid.height + GAP));
    }

    fn update_scroll_bar(&self) {
        let (needed, room) = (self.needed(), self.size().1);
        // The page before the first size, and parts that never scroll.
        if room == 0 || self.border == Border::Top || self.border == Border::End {
            return;
        }
        self.scrolled.set(self.scrolled.get().clamp(0, (needed - room).max(0)));
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (needed - 1).max(0),
            nPage: room as u32,
            nPos: self.scrolled.get(),
            nTrackPos: 0,
        };
        // SAFETY: the description lives for the length of the call.
        unsafe { SetScrollInfo(self.window.get(), SB_VERT, &info, true) };
    }

    fn scroll_to(&self, to: i32) {
        let to = to.clamp(0, (self.needed() - self.size().1).max(0));
        let by = self.scrolled.replace(to) - to;
        if by == 0 {
            return;
        }
        // SAFETY: our own window.
        unsafe {
            let flags = SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE;
            ScrollWindowEx(self.window.get(), 0, by, None, None, None, None, flags);
            if self.look.theme().gradient.is_some() && self.backdrop == Backdrop::Page {
                let _ = RedrawWindow(Some(self.window.get()), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
            }
            self.update_scroll_bar();
            let _ = UpdateWindow(self.window.get());
        }
    }

    fn scroll(&self, w: WPARAM) {
        let (line, room) = (self.look.px(40.0), self.size().1);
        let now = self.scrolled.get();
        let to = match SCROLLBAR_COMMAND(i32::from(w.0 as u16)) {
            SB_LINEUP => now - line,
            SB_LINEDOWN => now + line,
            SB_PAGEUP => now - room,
            SB_PAGEDOWN => now + room,
            SB_THUMBTRACK | SB_THUMBPOSITION => {
                let size = size_of::<SCROLLINFO>() as u32;
                let mut info = SCROLLINFO { cbSize: size, fMask: SIF_TRACKPOS, ..Default::default() };
                // SAFETY: the size says how much may be written.
                let _ = unsafe { GetScrollInfo(self.window.get(), SB_VERT, &mut info) };
                info.nTrackPos
            }
            SB_TOP => 0,
            SB_BOTTOM => i32::MAX,
            _ => return,
        };
        self.scroll_to(to);
    }

    /// Scrolls to the control that got the keyboard.
    fn show_focus(&self) {
        let mut area = RECT::default();
        let mut own = RECT::default();
        // SAFETY: plain questions.
        unsafe {
            let focus = GetFocus();
            if !IsChild(self.window.get(), focus).as_bool() {
                return;
            }
            let _ = GetWindowRect(focus, &mut area);
            let _ = GetWindowRect(self.window.get(), &mut own);
        }
        let space = self.look.px(12.0);
        if area.top < own.top {
            self.scroll_to(self.scrolled.get() - (own.top - area.top) - space);
        } else if area.bottom > own.bottom && area.bottom - area.top < own.bottom - own.top {
            self.scroll_to(self.scrolled.get() + area.bottom - own.bottom + space);
        }
    }

    fn control(&self, window: HWND) -> Option<Rc<Control>> {
        self.controls.borrow().iter().find(|control| control.handle() == window).cloned()
    }

    fn paint(&self) {
        let look = &self.look;
        let result = look.painter.paint(self.window.get(), |c| {
            c.move_to(0.0, 0.0, look.scale(), 1.0);
            self.backdrop.paint(c, look, self.window.get());
            let (width, height) = self.size();
            let (w, h) = (width as f32 / look.scale(), height as f32 / look.scale());
            let (pixel, border) = (c.pixel(), look.theme().border);
            let line = match self.border {
                Border::None => return,
                Border::Top => Rect::new(0.0, 0.0, w, pixel),
                Border::End if look.is_right_to_left() => Rect::new(0.0, 0.0, pixel, h),
                Border::End => Rect::new(w - pixel, 0.0, pixel, h),
                Border::Around => {
                    let half = pixel / 2.0;
                    return c.outline(Rect::new(0.0, 0.0, w, h).inset(half, half), 0.0, border, c.hairline());
                }
            };
            c.fill(line, 0.0, border);
        });
        if let Err(e) = result {
            log::error("Settings", "Drawing a page failed", &Problem::from(e));
        }
    }
}

/// Of the messages about controls: which of them got the keyboard.
const FOCUS_CODES: [u32; 3] = [BN_SETFOCUS, EN_SETFOCUS, CBN_SETFOCUS];

impl Handler for Inside {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => {
                let code = (w.0 >> 16) as u32 & 0xffff;
                let control = self.control(HWND(l.0 as *mut _))?;
                if FOCUS_CODES.contains(&code) {
                    self.show_focus();
                }
                control.notified(code);
            }
            WM_NOTIFY => {
                // SAFETY: Windows points at the description for the length of this message.
                let header = unsafe { &*(l.0 as *const NMHDR) };
                let control = self.control(header.hwndFrom)?;
                if header.code == NM_CLICK && matches!(control.kind, Kind::List(_)) {
                    // SAFETY: lists send this longer description with a click.
                    let click = unsafe { &*(l.0 as *const NMITEMACTIVATE) };
                    control.list_clicked(click.iItem, click.ptAction);
                }
                if header.code == LVN_ITEMCHANGING && matches!(control.kind, Kind::List(_)) {
                    // SAFETY: lists send this longer description before a change.
                    let change = unsafe { &*(l.0 as *const NMLISTVIEW) };
                    return Some(LRESULT(control.refuses(change).into()));
                }
                return None;
            }
            WM_DRAWITEM => {
                // SAFETY: as above.
                let item = unsafe { &*(l.0 as *const DRAWITEMSTRUCT) };
                self.control(item.hwndItem)?.draw_entry(item);
                return Some(LRESULT(1));
            }
            WM_MEASUREITEM => {
                // SAFETY: as above.
                unsafe { (*(l.0 as *mut MEASUREITEMSTRUCT)).itemHeight = self.look.px(22.0) as u32 };
                return Some(LRESULT(1));
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => {
                let theme = self.look.theme();
                let dc = HDC(w.0 as *mut _);
                let is_enabled = self.control(HWND(l.0 as *mut _)).is_none_or(|control| control.is_enabled());
                let text = if is_enabled { theme.text } else { theme.surface.blend(theme.text, 0.4) };
                // SAFETY: Windows gave the device context for this message.
                unsafe {
                    SetTextColor(dc, colorref(text));
                    SetBkColor(dc, colorref(theme.surface));
                }
                return Some(LRESULT(self.look.tools.borrow().surface.0 as isize));
            }
            WM_VSCROLL if l.0 == 0 => self.scroll(w),
            WM_MOUSEWHEEL => {
                let is_needed = self.needed() > self.size().1;
                if !is_needed || self.border == Border::Top || self.border == Border::End {
                    // SAFETY: our own window; a gallery hands it on to its page.
                    unsafe {
                        let parent = GetParent(window).unwrap_or_default();
                        if parent != GetAncestor(window, GA_ROOT) {
                            return Some(SendMessageW(parent, message, Some(w), Some(l)));
                        }
                    }
                    return Some(LRESULT(0));
                }
                let turned = f32::from((w.0 >> 16) as u16 as i16) / WHEEL_DELTA as f32;
                self.scroll_to(self.scrolled.get() - (turned * 100.0 * self.look.scale()) as i32);
            }
            WM_SIZE => self.arrange(),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => self.paint(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
