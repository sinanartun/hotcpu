//! How the controls look.

use hotcpu_core::log::{self, Problem};
use hotcpu_core::theme::{Color, Theme};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{BOLD, CardState, Control, FONT, Kind, Role, Tone, slider};
use crate::canvas::{Align, Canvas, Font, Pen, Rect};

/// Where the text of a check box starts.
pub(super) const CHECK_TEXT: f32 = 20.0;
/// The space that text has on both sides, as in a single line.
pub(super) const TEXT_INDENT: f32 = 2.0;
pub(super) const BOX: f32 = 14.0;
const NAVIGATION: Font = Font::regular(10.5);
const NAVIGATION_ACTIVE: Font = Font::semibold(10.5);

/// Black or white, whichever can be read on this color.
pub(crate) fn contrast_text(background: Color) -> Color {
    let part = |value: u8, weight: f64| f64::from(value) * weight;
    let brightness = part(background.r, 0.299) + part(background.g, 0.587) + part(background.b, 0.114);
    if brightness > 155.0 { Color::rgb(20, 20, 20) } else { Color::WHITE }
}

impl Control {
    pub(super) fn paint(&self) {
        let result = self.look.painter.paint(self.handle(), |c| {
            let area = self.start(c);
            self.backdrop.paint(c, &self.look, self.handle());
            self.draw(c, area);
        });
        if let Err(e) = result {
            log::error("Settings", "Drawing a control failed", &Problem::from(e));
        }
    }

    /// Sets the scale and the language. The answer is the size of the control.
    fn start(&self, c: &Canvas) -> Rect {
        let mut size = RECT::default();
        // SAFETY: a plain question.
        let _ = unsafe { GetClientRect(self.handle(), &mut size) };
        let scale = self.look.scale();
        c.move_to(0.0, 0.0, scale, 1.0);
        c.set_language(self.look.texts.language, self.look.is_right_to_left());
        Rect::new(0.0, 0.0, size.right as f32 / scale, size.bottom as f32 / scale)
    }

    fn draw(&self, c: &Canvas, area: Rect) {
        let theme = self.look.theme();
        let is_rtl = self.look.is_right_to_left();
        let start = if is_rtl { Align::Right } else { Align::Left };
        let is_hot = self.is_hot.get() && self.is_enabled();
        let is_pressed = || self.send(BM_GETSTATE, 0, 0) as u32 & BST_PUSHED != 0;
        // Distances from the side where reading starts.
        let from_start = |x: f32, w: f32| Rect::new(if is_rtl { area.w - x - w } else { x }, 0.0, w, area.h);

        match &self.kind {
            Kind::Label { font, tone, wraps } => {
                let color = match tone.get() {
                    Tone::Normal => theme.text,
                    Tone::Dim => theme.dim_text,
                    Tone::Accent => theme.accent,
                    Tone::Warning => theme.warning.readable_on(theme.background, 4.5),
                    Tone::Good if theme.is_dark => Color::rgb(110, 231, 183),
                    Tone::Good => Color::rgb(16, 124, 65),
                    Tone::Bad => Color::rgb(255, 69, 0).readable_on(theme.background, 4.5),
                };
                if *wraps {
                    c.paragraph(&self.text(), *font, color, area.inset(TEXT_INDENT, 0.0));
                } else {
                    c.text_in(&self.text(), *font, color, area, start);
                }
            }
            Kind::Link => {
                let color = if is_hot { theme.text } else { theme.accent };
                let text = self.text();
                c.text_in(&text, FONT, color, area, start);
                let width = c.measure(&text, FONT).0.min(area.w) - 4.0;
                let line = from_start(2.0, width);
                let y = area.h / 2.0 + 7.0;
                c.line(&[(line.x, y), (line.right(), y)], Pen::new(color, c.hairline()));
                self.draw_focus(c, area);
            }
            Kind::Check => self.draw_check(c, area, theme, is_hot, &from_start, start),
            Kind::Button(role) => {
                let main = theme.accent_button();
                let (mut face, mut text, border) = match role {
                    Role::Main => (main.fill, main.text, main.fill),
                    Role::Normal => (theme.surface, theme.text, theme.border),
                };
                if !self.is_enabled() {
                    text = face.blend(text, 0.4);
                } else if is_pressed() {
                    face = face.blend(text, 0.2);
                } else if is_hot {
                    face = if *role == Role::Main { main.hover } else { theme.selection };
                }
                let half = c.pixel() / 2.0;
                c.fill(area, 0.0, face);
                c.outline(area.inset(half, half), 0.0, border, c.hairline());
                let font = if *role == Role::Main { BOLD } else { FONT };
                c.text_in(&self.text(), font, text, area, Align::Center);
                if self.shows_focus() {
                    c.outline(area.inset(3.0, 3.0), 0.0, text, c.hairline());
                }
            }
            Kind::Navigation { sign, is_active } => {
                let is_active = is_active.get();
                if is_active || is_hot {
                    c.fill(area, 0.0, if is_active { theme.selection } else { theme.surface });
                }
                if is_active {
                    let bar = from_start(2.0, 3.0);
                    c.fill(Rect::new(bar.x, 8.0, 3.0, area.h - 16.0), 0.0, theme.accent);
                }
                let (font, color) =
                    if is_active { (NAVIGATION_ACTIVE, theme.text) } else { (NAVIGATION, theme.dim_text) };
                c.text_in(sign, font, color, from_start(10.0, 26.0), Align::Center);
                c.text_in(&self.text(), font, color, from_start(40.0, area.w - 44.0), start);
                self.draw_focus(c, area);
            }
            Kind::Color(color) => {
                let half = c.pixel() / 2.0;
                c.fill(area, 0.0, color.get());
                c.outline(area.inset(half, half), 0.0, theme.border, c.hairline());
                if self.shows_focus() {
                    c.outline(area.inset(3.0, 3.0), 0.0, contrast_text(color.get()), c.hairline());
                }
            }
            Kind::Card(draw) => {
                let state = CardState { is_selected: self.is_checked(), is_hot, scale: self.look.scale() };
                draw(c, area, &state);
                self.start(c);
                self.draw_focus(c, area.inset(2.0, 2.0));
            }
            Kind::Picture(draw) => draw(c, area),
            Kind::Slider(slider) => self.draw_slider(c, area, theme, slider, is_hot),
            Kind::Combo { .. } => {
                let half = c.pixel() / 2.0;
                let is_open = self.send(CB_GETDROPPEDSTATE, 0, 0) != 0;
                let is_active = is_open || self.has_focus();
                c.fill(area, 0.0, theme.surface);
                let border = if is_active { theme.accent } else { theme.border };
                c.outline(area.inset(half, half), 0.0, border, c.hairline());
                let arrow = from_start(area.w - 20.0, 14.0).center();
                let points = [(arrow.0 - 4.0, arrow.1 - 2.0), (arrow.0, arrow.1 + 2.0), (arrow.0 + 4.0, arrow.1 - 2.0)];
                let color = if is_hot || is_active { theme.text } else { theme.dim_text };
                c.line(&points, Pen::round(color, 1.4));
                if let Some(choice) = self.choice() {
                    let text = self.choice_text(choice);
                    c.text_in(&text, FONT, theme.text, from_start(5.0, area.w - 28.0), start);
                }
            }
            Kind::Limits(track) => self.draw_limits(c, track, area),
            Kind::Text | Kind::Number(_) | Kind::Hotkey(_) | Kind::List(_) => {}
        }
    }

    /// Around the control that has the keyboard.
    fn draw_focus(&self, c: &Canvas, area: Rect) {
        if self.shows_focus() {
            let half = c.pixel() / 2.0;
            c.outline(area.inset(half, half), 0.0, self.look.theme().text, c.hairline());
        }
    }

    fn draw_check(
        &self,
        c: &Canvas,
        area: Rect,
        theme: &Theme,
        is_hot: bool,
        from_start: &dyn Fn(f32, f32) -> Rect,
        start: Align,
    ) {
        let column = from_start(1.0, BOX);
        let square = Rect::new(column.x, (area.h - BOX) / 2.0, BOX, BOX);
        let is_enabled = self.is_enabled();
        draw_box(c, square, theme, self.is_checked(), is_hot, is_enabled);
        let text_color = if is_enabled { theme.text } else { theme.background.blend(theme.text, 0.4) };
        let room = from_start(CHECK_TEXT - 2.0, area.w - CHECK_TEXT + 2.0);
        c.text_in(&self.text(), FONT, text_color, room, start);
        self.draw_focus(c, room);
    }

    fn draw_slider(&self, c: &Canvas, area: Rect, theme: &Theme, state: &slider::Slider, is_hot: bool) {
        const HEIGHT: f32 = 5.0;
        let (width, y) = ((area.w - 2.0 * slider::PAD).max(1.0), area.h / 2.0);
        let x = slider::PAD + self.slider_part() * width;
        let empty = if theme.is_dark { Color::argb(65, 255, 255, 255) } else { Color::argb(45, 0, 0, 0) };
        let bar = Rect::new(slider::PAD, y - HEIGHT / 2.0, width, HEIGHT);
        c.fill(bar, HEIGHT, empty);
        c.fill(Rect { w: (x - slider::PAD).clamp(HEIGHT, width), ..bar }, HEIGHT, theme.accent);
        let is_active = state.is_dragged() || is_hot || self.has_focus();
        let radius = if is_active { 8.0 } else { 7.0 };
        c.ellipse(Rect::circle(x, y, radius), theme.accent);
        if self.shows_focus() {
            c.ring(Rect::circle(x, y, radius), theme.text, 1.5);
        }
        let inside = if theme.is_dark { Color::WHITE } else { theme.surface };
        c.ellipse(Rect::circle(x, y, radius * 0.48), inside);
    }

    /// An entry of an open list.
    pub(super) fn draw_entry(&self, item: &DRAWITEMSTRUCT) {
        let Kind::Combo { draw_item } = &self.kind else { return };
        // The closed list is drawn as a whole.
        if item.itemState.0 & ODS_COMBOBOXEDIT.0 != 0 || item.itemID == u32::MAX {
            return self.redraw();
        }
        let theme = self.look.theme();
        let text = self.choice_text(item.itemID as usize);
        let is_selected = item.itemState.0 & ODS_SELECTED.0 != 0;
        let scale = self.look.scale();
        let size = (item.rcItem.right - item.rcItem.left, item.rcItem.bottom - item.rcItem.top);
        let area = Rect::new(0.0, 0.0, size.0 as f32 / scale, size.1 as f32 / scale);
        let align = if self.look.is_right_to_left() { Align::Right } else { Align::Left };
        let _ = self.look.painter.draw(item.hDC, item.rcItem, |c| {
            c.move_to(0.0, 0.0, scale, 1.0);
            c.set_language(self.look.texts.language, self.look.is_right_to_left());
            c.clear(if is_selected { theme.selection } else { theme.surface });
            let room = area.inset(4.0, 0.0);
            let Some(draw) = draw_item else { return c.text_in(&text, FONT, theme.text, room, align) };
            let sample = 44.0;
            let (left, right) = (Rect { w: sample, ..room }, Rect::new(room.right() - sample, room.y, sample, room.h));
            let name = Rect { w: room.w - sample, ..room };
            let (name, sample) =
                if align == Align::Right { (Rect { x: left.right(), ..name }, left) } else { (name, right) };
            c.text_in(&text, FONT, theme.text, name, align);
            draw(c, &text, sample);
        });
    }
}

/// The box of a check box, also in the rows of a list.
pub(super) fn draw_box(c: &Canvas, place: Rect, theme: &Theme, is_checked: bool, is_hot: bool, is_enabled: bool) {
    let square = place.inset(0.5, 0.5);
    let paler = |color: Color| if is_enabled { color } else { theme.background.blend(color, 0.4) };
    if is_checked {
        let face = paler(theme.accent);
        c.fill(square, 3.0, face);
        let at = |x: f32, y: f32| (square.x + x, square.y + y);
        c.line(&[at(3.0, 6.7), at(5.5, 9.2), at(10.2, 4.0)], Pen::round(contrast_text(face), 1.6));
    } else {
        c.fill(square, 3.0, theme.surface);
        c.outline(square, 3.0, paler(if is_hot { theme.accent } else { theme.dim_text }), 1.0);
    }
}
