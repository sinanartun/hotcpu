//! A small animation above the list of the tray icons: a sensor is ticked, and its value flies next
//! to the clock and stays there. It has no words, so it needs no translation.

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
pub(super) const HEIGHT: f32 = 100.0;

/// When things happen, in milliseconds.
const TICKS: [f32; 2] = [900.0, 2900.0];
const FLIGHT: f32 = 900.0;
const FADE: f32 = 7900.0;
const END: f32 = 8400.0;
/// Both values are in the taskbar and nothing moves: the picture for users without animations.
const STILL: f32 = 7000.0;

/// The first two sensors are ticked. Their values change later, in the list and in the taskbar.
const VALUES: [&[(f32, &str)]; 3] = [
    &[(0.0, "64°"), (4900.0, "67°"), (5700.0, "71°"), (6500.0, "68°")],
    &[(0.0, "38%"), (5300.0, "42%"), (6100.0, "45%")],
    &[(0.0, "12%"), (1800.0, "9%"), (3900.0, "15%"), (5900.0, "11%")],
];

const LIST: Rect = Rect::new(8.0, 8.0, 186.0, 84.0);
const ROW: f32 = 26.0;
const SCREEN: Rect = Rect::new(268.0, 8.0, 224.0, 84.0);
const TASKBAR: f32 = 32.0;
const CLOCK: f32 = 46.0;
const SLOT: f32 = 30.0;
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

/// How much room the value has in the taskbar, 0 to 1. It opens before the value arrives.
fn slot(sensor: usize, time: f32) -> f32 {
    TICKS
        .get(sensor)
        .map_or(0.0, |tick| part(time, tick + FLIGHT * 0.35, FLIGHT * 0.5) * (1.0 - part(time, FADE, 400.0)))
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
        self.draw_list();
        for (sensor, tick) in TICKS.into_iter().enumerate() {
            let way = part(self.time, tick + 100.0, FLIGHT - 100.0);
            if way > 0.0 && way < 1.0 {
                self.draw_flight(sensor, way);
            }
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

    fn color(&self, sensor: usize) -> Color {
        let color = if sensor == 0 { self.theme.temperature } else { self.theme.text };
        color.readable_on(self.theme.header, 4.5)
    }

    fn is_ticked(&self, sensor: usize) -> bool {
        TICKS.get(sensor).is_some_and(|&tick| self.time >= tick && self.time < FADE)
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

    /// The first value is next to the clock, and the second one moves in before it.
    fn slot_place(&self, sensor: usize) -> Rect {
        let after: f32 = (0..sensor).map(|other| slot(other, self.time) * SLOT).sum();
        let right = SCREEN.right() - CLOCK - after;
        Rect::new(right - SLOT, SCREEN.bottom() - TASKBAR, SLOT, TASKBAR)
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

        let taken: f32 = (0..TICKS.len()).map(|sensor| slot(sensor, self.time) * SLOT).sum();
        // The arrow to the hidden icons.
        let (x, y) = (self.x(bar.right() - CLOCK - taken - 9.0), y - 1.0);
        c.line(&[(x - 4.0, y + 2.0), (x, y - 2.0), (x + 4.0, y + 2.0)], Pen::round(theme.text, 1.4));

        for (sensor, tick) in TICKS.into_iter().enumerate() {
            let landed = tick + FLIGHT;
            if self.time < landed || self.time >= FADE {
                continue;
            }
            let place = self.rect(self.slot_place(sensor));
            let glow = 1.0 - part(self.time, landed + 300.0, 700.0);
            if glow > 0.0 {
                let face = place.inset(1.0, 5.0);
                c.fill(face, 4.0, theme.accent.with_alpha((glow * 70.0) as u8));
                c.outline(face, 4.0, theme.accent.with_alpha((glow * 255.0) as u8), 1.6);
            }
            self.number(sensor, place);
        }
        self.frame(screen);
    }

    /// Without the unit, as the real icons.
    fn number(&self, sensor: usize, place: Rect) {
        let text = value(sensor, self.time).trim_end_matches(['°', '%']);
        self.c.text_in(text, NUMBER, self.color(sensor), place, Align::Center);
    }

    /// The value on its way, in a bow.
    fn draw_flight(&self, sensor: usize, way: f32) {
        let (c, theme) = (self.c, self.theme);
        let (from, to) = (Self::value_place(sensor).center(), self.slot_place(sensor).center());
        let at = |way: f32| {
            let bow = 4.0 * way * (1.0 - way) * 16.0;
            (self.x(mix(from.0, to.0, way)), mix(from.1, to.1, way) - bow)
        };
        for behind in 1..=4 {
            let (x, y) = at((way - 0.05 * behind as f32).max(0.0));
            c.ellipse(Rect::circle(x, y, 5.0 - behind as f32), theme.accent.with_alpha(130 - 25 * behind as u8));
        }
        let (x, y) = at(way);
        let chip = Rect::new(x - 15.0, y - 10.0, 30.0, 20.0);
        c.fill(chip, 5.0, theme.header);
        c.outline(chip, 5.0, theme.accent, 1.6);
        self.number(sensor, chip);
    }

    fn draw_pointer(&self) {
        let boxes = [0, 1].map(|sensor| {
            let row = Self::row(sensor);
            (row.x + 18.0, row.y + 14.0)
        });
        let start = (LIST.x + 120.0, LIST.bottom() + 6.0);
        let mut at = start;
        for (tick, to) in TICKS.into_iter().zip(boxes) {
            let way = part(self.time, tick - 750.0, 600.0);
            at = (mix(at.0, to.0, way), mix(at.1, to.1, way));
        }
        let shown = part(self.time, 0.0, 250.0) * (1.0 - part(self.time, TICKS[1] + 500.0, 400.0));
        if shown <= 0.0 {
            return;
        }
        let (x, y) = (self.x(at.0), at.1);
        for tick in TICKS {
            let way = (self.time - tick) / 400.0;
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
    fn values_have_room_before_they_land() {
        for (sensor, tick) in TICKS.into_iter().enumerate() {
            assert_eq!(slot(sensor, tick), 0.0);
            assert_eq!(slot(sensor, tick + FLIGHT), 1.0);
        }
        assert_eq!(slot(2, STILL), 0.0); // Never ticked.
    }

    #[test]
    fn the_end_leads_to_the_beginning() {
        for sensor in 0..TICKS.len() {
            assert_eq!(slot(sensor, END), slot(sensor, 0.0));
            assert_eq!(slot(sensor, STILL), 1.0);
        }
    }
}
