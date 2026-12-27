//! A small animation above the list of the tray icons. A sensor is ticked, and its value goes where
//! Windows puts new icons: into the pop-up behind the arrow. From there it is dragged down next to the
//! clock, where it is always visible. It has no words, so it needs no translation.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use hotcpu_core::theme::{Color, Theme};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Result};

use crate::canvas::{Align, Canvas, Font, Pen, Rect};
use crate::controls::{Control, Look, Page, Stretch, draw_box};

/// The timer of the window that calls [`TrayScene::tick`].
pub(super) const TIMER: usize = 3;
const FRAME_MS: u32 = 33;

/// What is drawn, smaller when the page has less room.
const WIDTH: f32 = 500.0;
pub(super) const HEIGHT: f32 = 128.0;

/// When things happen, in milliseconds.
const TICK: f32 = 900.0;
/// The value reaches the arrow.
const HIDDEN: f32 = 1900.0;
/// The arrow is clicked.
const OPEN: f32 = 2900.0;
const GRAB: f32 = 4100.0;
const DROP: f32 = 5700.0;
const CLOSE: f32 = 6500.0;
const FADE: f32 = 9600.0;
const END: f32 = 10_100.0;
/// On its way down from the open pop-up: the picture for users without animations.
const STILL: f32 = 5000.0;

/// They change at these times. Only the first sensor is ticked.
const VALUES: [&[(f32, &str)]; 3] = [
    &[(0.0, "64°"), (7000.0, "67°"), (7800.0, "71°"), (8600.0, "68°")],
    &[(0.0, "38%"), (2400.0, "42%"), (7400.0, "45%")],
    &[(0.0, "12%"), (1700.0, "9%"), (3500.0, "15%"), (8200.0, "11%")],
];

const LIST: Rect = Rect::new(8.0, 22.0, 186.0, 84.0);
const ROW: f32 = 26.0;
const SCREEN: Rect = Rect::new(268.0, 8.0, 224.0, 112.0);
const TASKBAR: f32 = 32.0;
const CLOCK: f32 = 46.0;
const SLOT: f32 = 30.0;
/// The hidden icons, in two rows of four.
const POPUP: Rect = Rect::new(374.0, 22.0, 112.0, 60.0);
const CELL: f32 = 26.0;
const NUMBER: Font = Font::bold(10.0);

pub(super) struct TrayScene {
    picture: Rc<Control>,
    started: Rc<Cell<Option<Instant>>>,
}

impl TrayScene {
    pub fn build(look: &Rc<Look>, page: &Page, place: Rect) -> Result<Self> {
        let started = Rc::new(Cell::new(None::<Instant>));
        let (time, look) = (Rc::clone(&started), Rc::clone(look));
        let draw = move |c: &Canvas, area: Rect| {
            let time = time.get().map_or(STILL, |start| (start.elapsed().as_millis() % END as u128) as f32);
            let zoom = (area.w / WIDTH).min(1.0);
            // In the middle, on whole pixels.
            let left = ((area.w - WIDTH * zoom) / 2.0 * look.scale()).round();
            c.move_to(left, 0.0, look.scale(), zoom);
            Scene { c, theme: look.theme(), is_mirrored: look.is_right_to_left(), time }.draw();
        };
        Ok(Self { picture: page.picture("", Box::new(draw), place, Stretch::Width)?, started })
    }

    /// Starts from the beginning when the page is opened, and costs nothing while it is not.
    pub fn set_running(&self, window: HWND, is_running: bool) {
        let is_running = is_running && animations_are_on();
        self.started.set(is_running.then(Instant::now));
        // SAFETY: a timer of our own window.
        unsafe {
            if is_running {
                SetTimer(Some(window), TIMER, FRAME_MS, None);
            } else {
                let _ = KillTimer(Some(window), TIMER);
            }
        }
        self.picture.redraw();
    }

    pub fn tick(&self, window: HWND) {
        // SAFETY: a plain question.
        if !unsafe { IsIconic(window) }.as_bool() {
            self.picture.redraw();
        }
    }
}

/// "Animation effects" in the settings of Windows.
fn animations_are_on() -> bool {
    let mut is_on = BOOL::from(true);
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    // SAFETY: Windows writes one BOOL.
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut is_on).cast()), flags) };
    is_on.as_bool()
}

/// How far something is that starts at `from` and takes `length`: 0 to 1, slower at both ends.
fn part(time: f32, from: f32, length: f32) -> f32 {
    let x = ((time - from) / length).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(from: f32, to: f32, part: f32) -> f32 {
    from + (to - from) * part
}

fn value(sensor: usize, time: f32) -> &'static str {
    let values = VALUES[sensor];
    values.iter().rev().find(|(from, _)| time >= *from).unwrap_or(&values[0]).1
}

/// How much room the value has in the taskbar, 0 to 1. It opens when the drag starts.
fn slot(time: f32) -> f32 {
    part(time, GRAB, 400.0) * (1.0 - part(time, FADE, 400.0))
}

/// How far the pop-up is open, 0 to 1.
fn popup(time: f32) -> f32 {
    part(time, OPEN, 250.0) * (1.0 - part(time, CLOSE, 250.0))
}

/// Where the mouse is.
fn pointer(time: f32) -> (f32, f32) {
    let near = |(x, y): (f32, f32)| (x + 3.0, y + 4.0);
    let row = Scene::row(0);
    let ways = [
        (TICK - 700.0, 550.0, (row.x + 18.0, row.y + 14.0)),
        (HIDDEN + 100.0, 750.0, near(arrow(0.0))),
        (OPEN + 400.0, 600.0, near(cell(0).center())),
        (GRAB + 200.0, DROP - GRAB - 350.0, near(slot_place().center())),
        (DROP + 300.0, 600.0, (SCREEN.x + 60.0, SCREEN.y + 60.0)),
    ];
    ways.into_iter().fold((LIST.x + 120.0, LIST.bottom() + 6.0), |at, (from, length, to)| {
        let way = part(time, from, length);
        (mix(at.0, to.0, way), mix(at.1, to.1, way))
    })
}

/// The place in the taskbar next to the clock.
fn slot_place() -> Rect {
    Rect::new(SCREEN.right() - CLOCK - SLOT, SCREEN.bottom() - TASKBAR, SLOT, TASKBAR)
}

/// The arrow to the hidden icons. It makes room for the value.
fn arrow(slot: f32) -> (f32, f32) {
    (SCREEN.right() - CLOCK - slot * SLOT - 11.0, SCREEN.bottom() - TASKBAR / 2.0)
}

/// An icon in the pop-up.
fn cell(at: usize) -> Rect {
    let (column, row) = ((at % 4) as f32, (at / 4) as f32);
    Rect::new(POPUP.x + 4.0 + CELL * column, POPUP.y + 4.0 + CELL * row, CELL, CELL)
}

struct Scene<'a> {
    c: &'a Canvas,
    theme: &'static Theme,
    /// In languages that start on the right the clock is on the left, as in Windows.
    is_mirrored: bool,
    time: f32,
}

impl Scene<'_> {
    fn draw(&self) {
        self.draw_screen();
        self.draw_popup();
        self.draw_list();
        let way = part(self.time, TICK + 100.0, HIDDEN - TICK - 100.0);
        if way > 0.0 && way < 1.0 {
            self.draw_flight(way);
        }
        if (GRAB..DROP).contains(&self.time) {
            self.draw_drag();
        }
        self.draw_pointer();
    }

    fn rect(&self, rect: Rect) -> Rect {
        if self.is_mirrored { Rect { x: WIDTH - rect.right(), ..rect } } else { rect }
    }

    fn x(&self, x: f32) -> f32 {
        if self.is_mirrored { WIDTH - x } else { x }
    }

    fn row(sensor: usize) -> Rect {
        Rect::new(LIST.x, LIST.y + 3.0 + ROW * sensor as f32, LIST.w, ROW)
    }

    fn is_ticked(&self, sensor: usize) -> bool {
        sensor == 0 && (TICK..FADE).contains(&self.time)
    }

    fn frame(&self, rect: Rect) {
        let half = self.c.pixel() / 2.0;
        self.c.outline(rect.inset(half, half), 0.0, self.theme.border, self.c.hairline());
    }

    fn draw_list(&self) {
        let (c, theme) = (self.c, self.theme);
        let list = self.rect(LIST);
        c.fill(list, 0.0, theme.surface);
        for (sensor, name) in [78.0, 60.0, 70.0].into_iter().enumerate() {
            let row = Self::row(sensor);
            let is_ticked = self.is_ticked(sensor);
            if is_ticked {
                c.fill(self.rect(row.inset(1.0, 0.0)), 0.0, theme.selection);
            }
            let square = Rect::new(row.x + 10.0, row.y + 6.0, 14.0, 14.0);
            draw_box(c, self.rect(square), theme, is_ticked, false, true);
            // Stands for the name of the sensor.
            let face = if is_ticked { theme.selection } else { theme.surface };
            let line = Rect::new(row.x + 34.0, row.y + 10.5, name, 5.0);
            c.fill(self.rect(line), 2.5, face.blend(theme.text, 0.35));
            let place = self.rect(Self::value_place(sensor));
            c.text_in(value(sensor, self.time), NUMBER, theme.text, place, Align::Center);
        }
        self.frame(list);
    }

    fn value_place(sensor: usize) -> Rect {
        let row = Self::row(sensor);
        Rect::new(row.right() - 52.0, row.y, 44.0, ROW)
    }

    /// The corner of a screen with the clock.
    fn draw_screen(&self) {
        let (c, theme) = (self.c, self.theme);
        let screen = self.rect(SCREEN);
        c.fill(screen, 0.0, theme.surface.blend(theme.accent, 0.22));
        // A window that goes on outside.
        let window = Rect::new(SCREEN.x + 14.0, SCREEN.y + 10.0, 92.0, 34.0);
        c.fill(self.rect(window), 3.0, theme.surface.blend(theme.accent, 0.10));
        c.fill(self.rect(Rect { h: 8.0, ..window }), 3.0, theme.surface.blend(theme.accent, 0.35));

        let bar = Rect::new(SCREEN.x, SCREEN.bottom() - TASKBAR, SCREEN.w, TASKBAR);
        c.fill(self.rect(bar), 0.0, theme.header);
        let quiet = theme.header.blend(theme.text, 0.35);
        for at in 0..3 {
            let app = Rect::new(bar.x + 12.0 + 20.0 * at as f32, bar.y + 10.0, 12.0, 12.0);
            c.fill(self.rect(app), 3.0, if at == 0 { theme.accent } else { quiet });
        }

        let (x, y) = (bar.right() - CLOCK / 2.0, bar.y + TASKBAR / 2.0);
        let clock = Rect::circle(self.x(x), y, 8.5);
        c.ring(clock, theme.text, 1.6);
        let (middle, _) = clock.center();
        c.line(&[(middle, y - 5.0), (middle, y), (middle + 3.5, y + 2.0)], Pen::round(theme.text, 1.6));

        // The arrow to the hidden icons lights up when a value goes in, and points down while they show.
        let (x, y) = arrow(slot(self.time));
        let (x, open) = (self.x(x), popup(self.time));
        let glow = part(self.time, HIDDEN - 150.0, 150.0) * (1.0 - part(self.time, HIDDEN + 300.0, 700.0));
        self.glow(Rect::new(x - 10.0, y - 11.0, 20.0, 22.0), glow.max(open * 0.4));
        let tip = mix(-2.0, 2.0, open);
        c.line(&[(x - 4.0, y - tip), (x, y + tip), (x + 4.0, y - tip)], Pen::round(theme.text, 1.4));

        let place = self.rect(slot_place());
        if (GRAB..DROP).contains(&self.time) {
            // Where it can be dropped.
            self.glow(place.inset(1.0, 5.0), 0.6 * slot(self.time));
        } else if (DROP..FADE).contains(&self.time) {
            self.glow(place.inset(1.0, 5.0), 1.0 - part(self.time, DROP + 500.0, 700.0));
            self.number(place, theme.header);
        }
        self.frame(screen);
    }

    fn glow(&self, place: Rect, strength: f32) {
        if strength > 0.0 {
            let color = |alpha: f32| self.theme.accent.with_alpha((strength * alpha) as u8);
            self.c.fill(place, 4.0, color(70.0));
            self.c.outline(place, 4.0, color(255.0), 1.6);
        }
    }

    /// The hidden icons. They rise from behind the taskbar.
    fn draw_popup(&self) {
        let (c, theme, open) = (self.c, self.theme, popup(self.time));
        if open <= 0.0 {
            return;
        }
        let above = Rect::new(SCREEN.x, SCREEN.y, SCREEN.w, SCREEN.h - TASKBAR);
        let down = (1.0 - open) * (above.bottom() - POPUP.y);
        let moved = |rect: Rect| self.rect(Rect { y: rect.y + down, ..rect });
        c.within(self.rect(above), |c| {
            c.fill(moved(POPUP), 6.0, theme.surface);
            c.outline(moved(POPUP), 6.0, theme.surface.blend(theme.text, 0.3), 1.0);
            let quiet = theme.surface.blend(theme.text, 0.35);
            for at in 1..7 {
                let icon = moved(cell(at)).inset(7.0, 7.0);
                c.fill(icon, if at % 3 == 1 { 6.0 } else { 3.0 }, quiet);
            }
            if self.time < GRAB {
                let place = moved(cell(0));
                self.glow(place.inset(1.0, 2.0), part(self.time, OPEN + 300.0, 300.0) * 0.6);
                self.number(place, theme.surface);
            }
        });
    }

    /// The value of the ticked sensor without its unit, as in the real icon.
    fn number(&self, place: Rect, background: Color) {
        let text = value(0, self.time).trim_end_matches('°');
        let color = self.theme.temperature.readable_on(background, 4.5);
        self.c.text_in(text, NUMBER, color, place, Align::Center);
    }

    /// The value while it moves.
    fn chip(&self, x: f32, y: f32) {
        let chip = Rect::new(x - 15.0, y - 10.0, 30.0, 20.0);
        self.c.fill(chip, 5.0, self.theme.header);
        self.c.outline(chip, 5.0, self.theme.accent, 1.6);
        self.number(chip, self.theme.header);
    }

    /// From the list to the arrow, in a bow.
    fn draw_flight(&self, way: f32) {
        let (from, to) = (Self::value_place(0).center(), arrow(0.0));
        let at = |way: f32| {
            let bow = 4.0 * way * (1.0 - way) * 16.0;
            (self.x(mix(from.0, to.0, way)), mix(from.1, to.1, way) - bow)
        };
        for behind in 1..=4 {
            let (x, y) = at((way - 0.05 * behind as f32).max(0.0));
            let color = self.theme.accent.with_alpha(130 - 25 * behind as u8);
            self.c.ellipse(Rect::circle(x, y, 5.0 - behind as f32), color);
        }
        let (x, y) = at(way);
        self.chip(x, y);
    }

    /// From the pop-up down to the taskbar, with the mouse. Dots show the way.
    fn draw_drag(&self) {
        let (from, to) = (cell(0).center(), slot_place().center());
        for dot in 0..=6 {
            let way = dot as f32 / 6.0;
            let place = Rect::circle(self.x(mix(from.0, to.0, way)), mix(from.1, to.1, way), 1.7);
            self.c.ellipse(place, self.theme.accent);
        }
        let (x, y) = pointer(self.time);
        self.chip(self.x(x - 3.0), y - 4.0);
    }

    fn draw_pointer(&self) {
        let shown = part(self.time, 0.0, 250.0) * (1.0 - part(self.time, DROP + 500.0, 400.0));
        if shown <= 0.0 {
            return;
        }
        let (x, y) = pointer(self.time);
        let x = self.x(x);
        for click in [TICK, OPEN, GRAB] {
            let way = (self.time - click) / 400.0;
            if (0.0..1.0).contains(&way) {
                let color = self.theme.accent.with_alpha(((1.0 - way) * 220.0) as u8);
                self.c.ring(Rect::circle(x, y, 5.0 + 11.0 * way), color, 1.6);
            }
        }
        let arrow = [(0.0, 0.0), (0.0, 14.0), (3.3, 11.0), (5.6, 16.0), (7.9, 15.0), (5.7, 10.1), (10.0, 9.8)];
        let arrow = arrow.map(|(right, down)| (x + right, y + down));
        let alpha = (shown * 255.0) as u8;
        self.c.polygon(&arrow, Color::WHITE.with_alpha(alpha));
        let [first, ..] = arrow;
        let edge: Vec<_> = arrow.into_iter().chain([first]).collect();
        self.c.line(&edge, Pen::round(Color::argb(alpha, 20, 20, 20), 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mouse_is_where_it_clicks() {
        let is_in = |(x, y): (f32, f32), place: Rect| {
            (place.x..place.right()).contains(&x) && (place.y..place.bottom()).contains(&y)
        };
        let row = Scene::row(0);
        assert!(is_in(pointer(TICK), Rect::new(row.x + 10.0, row.y + 6.0, 14.0, 14.0)));
        let (x, y) = arrow(0.0);
        assert!(is_in(pointer(OPEN), Rect::circle(x, y, 8.0)));
        assert!(is_in(pointer(GRAB), cell(0)));
        assert!(is_in(pointer(DROP), slot_place()));
    }

    #[test]
    fn the_value_has_room_before_it_is_dropped() {
        assert_eq!((slot(GRAB), slot(DROP)), (0.0, 1.0));
        assert_eq!((popup(GRAB), popup(DROP)), (1.0, 1.0));
    }

    #[test]
    fn the_end_leads_to_the_beginning() {
        assert_eq!((slot(END), popup(END)), (slot(0.0), popup(0.0)));
    }
}
