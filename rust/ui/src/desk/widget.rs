//! The window of one widget. It never takes the focus, can let clicks through, and names the device
//! that it shows when the mouse stays on it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use hotcpu_core::disks;
use hotcpu_core::layout::{Point, Size};
use hotcpu_core::log::{self, Problem};
use hotcpu_core::metrics;
use hotcpu_core::settings::{Settings, Spot};
use hotcpu_core::text;
use hotcpu_core::theme;
use hotcpu_core::widgets::{Glide, Slot, Style};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, Result, w};

use super::{Desk, DeviceValues, Event};
use crate::canvas::{Canvas, Rect};
use crate::menu::{self, Corner, Entry};
use crate::screens;
use crate::widgets::{self, Content, Device, Look, MenuButton};
use crate::window::{Handler, Window, position};

const ANIMATION: usize = 1;
const RETRY: usize = 2;
/// Milliseconds.
const FRAME: u32 = 16;
const CORNER_RADIUS: f32 = 16.0;

#[derive(Clone, Debug)]
enum Action {
    Reset(Event),
    ChooseDisk(Option<String>),
    ChooseStyle(Style),
    ChooseTheme(&'static str),
    SwitchTopMost,
    SwitchLock,
    Hide,
}

/// The left button is held down.
#[derive(Clone, Copy)]
struct Press {
    mouse: POINT,
    window: Point,
    /// Not when the widgets are locked.
    moves: bool,
}

pub(super) struct Widget {
    desk: Weak<Desk>,
    pub(super) slot: Slot,
    window: Cell<HWND>,
    tip: Cell<HWND>,
    /// Windows reads it while the tip is shown.
    tip_text: RefCell<Vec<u16>>,
    press: Cell<Option<Press>>,
    is_on_button: Cell<bool>,
    bars: Cell<[Glide; 2]>,
    retry: Cell<DrawRetry>,
}

#[derive(Clone, Copy, Default)]
struct DrawRetry {
    delay_ms: u32,
    waiting: bool,
}

impl DrawRetry {
    fn failed(&mut self, schedule: impl FnOnce(u32) -> bool) {
        self.delay_ms = (self.delay_ms * 2).clamp(1000, 8000);
        // If Windows refuses a timer, allow the next ordinary paint to recover.
        self.waiting = schedule(self.delay_ms);
    }
}

impl Widget {
    pub(super) fn new(desk: &Rc<Desk>, slot: Slot) -> Self {
        Self {
            desk: Rc::downgrade(desk),
            slot,
            window: Cell::default(),
            tip: Cell::default(),
            tip_text: RefCell::default(),
            press: Cell::default(),
            is_on_button: Cell::default(),
            bars: Cell::default(),
            retry: Cell::default(),
        }
    }

    /// Creates the window, still hidden.
    pub(super) fn open(self: &Rc<Self>) -> Result<Window> {
        let ex_style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let handler = Rc::clone(self) as Rc<dyn Handler>;
        let window = Window::new(w!("HotCPU.Widget"), handler, WS_POPUP, ex_style, (0, 0, 1, 1))?;
        self.window.set(window.handle());
        self.add_tip();
        self.set_bars();
        self.finish_bars();

        let saved = self.desk.upgrade().and_then(|desk| desk.settings.borrow().spot(self.slot));
        self.apply_options();
        match saved {
            Some(spot) => self.place_at(spot.location()),
            None => self.fit(),
        }
        Ok(window)
    }

    fn add_tip(&self) {
        let window = self.window.get();
        let info = TTTOOLINFOW {
            // Without the last field, which old versions of the control do not know.
            cbSize: (size_of::<TTTOOLINFOW>() - size_of::<*const u8>()) as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: window,
            uId: window.0 as usize,
            // Asked for every time.
            lpszText: PWSTR(-1isize as *mut u16),
            ..Default::default()
        };
        // SAFETY: the window owns the tip, so both end together. The description is copied.
        unsafe {
            let controls =
                INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
            let _ = InitCommonControlsEx(&controls);
            // TTS_ALWAYSTIP: the widgets are never the active window.
            let style = WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX);
            let created = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                None,
                style,
                0,
                0,
                0,
                0,
                Some(window),
                None,
                None,
                None,
            );
            let Ok(tip) = created else { return };
            let send = |message, w: usize, l: isize| SendMessageW(tip, message, Some(WPARAM(w)), Some(LPARAM(l)));
            send(TTM_ADDTOOLW, 0, &raw const info as isize);
            send(TTM_SETDELAYTIME, TTDT_INITIAL as usize, 500);
            send(TTM_SETDELAYTIME, TTDT_AUTOPOP as usize, 12_000);
            // Only with a width does the tip break lines.
            send(TTM_SETMAXTIPWIDTH, 0, 800);
            self.tip.set(tip);
        }
    }

    /// At 96 DPI, with the user's own scale.
    pub(super) fn base_size(&self, settings: &Settings) -> Size {
        settings.style().base_size(self.slot).scaled(settings.widget_scale())
    }

    pub(super) fn bounds(&self) -> Spot {
        let mut bounds = RECT::default();
        // SAFETY: a closed window is refused.
        let _ = unsafe { GetWindowRect(self.window.get(), &mut bounds) };
        screens::rect(bounds)
    }

    pub(super) fn is_dragged(&self) -> bool {
        self.press.get().is_some_and(|press| press.moves)
    }

    pub(super) fn is_visible(&self) -> bool {
        // SAFETY: no preconditions.
        unsafe { IsWindowVisible(self.window.get()) }.as_bool()
    }

    pub(super) fn set_visible(&self, is_visible: bool) {
        if is_visible == self.is_visible() {
            return;
        }
        if is_visible {
            self.set_bars();
        }
        self.finish_bars();
        // SAFETY: no preconditions.
        unsafe {
            let _ = KillTimer(Some(self.window.get()), ANIMATION);
            let _ = ShowWindow(self.window.get(), if is_visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        self.repaint();
    }

    pub(super) fn repaint(&self) {
        // SAFETY: no preconditions.
        let _ = unsafe { InvalidateRect(Some(self.window.get()), None, false) };
    }

    /// 1 = 96 DPI.
    fn dpi_scale(&self) -> f32 {
        // SAFETY: no preconditions; 0 for a closed window.
        match unsafe { GetDpiForWindow(self.window.get()) } {
            0 => 1.0,
            dpi => dpi as f32 / 96.0,
        }
    }

    pub(super) fn place_at(&self, point: Point) {
        self.move_to(point);
        // The size depends on the scale of the monitor, which is only known once the window is
        // there.
        self.fit();
        self.move_to(point);
    }

    fn move_to(&self, point: Point) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: no preconditions.
        let _ = unsafe { SetWindowPos(self.window.get(), None, point.x, point.y, 0, 0, flags) };
    }

    /// Gives the window the size of the style.
    fn fit(&self) {
        let Some(desk) = self.desk.upgrade() else { return };
        let size = self.base_size(&desk.settings.borrow()).scaled(self.dpi_scale());
        let bounds = self.bounds();
        if bounds.size() != size {
            let target = Spot::at(bounds.location(), size);
            let target = if self.is_dragged() { target } else { keep_on_screen(target) };
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY: no preconditions.
            let _ = unsafe {
                SetWindowPos(self.window.get(), None, target.x, target.y, target.width, target.height, flags)
            };
            self.round_corners(size);
        }
        self.repaint();
    }

    fn round_corners(&self, size: Size) {
        let window = self.window.get();
        let round = DWMWCP_ROUND;
        // SAFETY: the size is that of the value. A region belongs to Windows once it is set.
        unsafe {
            let length = size_of_val(&round) as u32;
            let result =
                DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), length);
            if result.is_ok() {
                return;
            }
            // Windows 10.
            let zoom = self.desk.upgrade().map_or(1.0, |desk| desk.settings.borrow().widget_scale());
            let around = (2.0 * CORNER_RADIUS * self.dpi_scale() * zoom) as i32;
            let region = CreateRoundRectRgn(0, 0, size.width + 1, size.height + 1, around, around);
            SetWindowRgn(window, Some(region), true);
        }
    }

    pub(super) fn apply_options(&self) {
        let Some(desk) = self.desk.upgrade() else { return };
        let (opacity, lets_through, is_top_most) = {
            let s = desk.settings.borrow();
            (s.widget_opacity, s.widget_click_through, s.widget_top_most)
        };
        let window = self.window.get();
        let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // Windows only passes clicks through layered windows.
        if lets_through {
            ex_style |= WS_EX_TRANSPARENT;
        }
        if lets_through || opacity < 1.0 {
            ex_style |= WS_EX_LAYERED;
        }
        // SAFETY: no preconditions.
        unsafe {
            let top_most = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0;
            SetWindowLongPtrW(window, GWL_EXSTYLE, (ex_style.0 | top_most) as isize);
            if ex_style.contains(WS_EX_LAYERED) {
                let alpha = (opacity * 255.0).round_ties_even() as u8;
                let _ = SetLayeredWindowAttributes(window, COLORREF(0), alpha, LWA_ALPHA);
            }
            if is_top_most != (top_most != 0) {
                let after = if is_top_most { HWND_TOPMOST } else { HWND_NOTOPMOST };
                let _ = SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        self.fit();
    }

    /// Lets the bars start on their way to the latest values.
    pub(super) fn follow_values(&self) {
        self.set_bars();
        if self.retry.get().waiting || !self.is_visible() {
            return self.finish_bars();
        }
        let is_smooth = self.desk.upgrade().is_some_and(|desk| desk.settings.borrow().enable_widget_animations);
        if is_smooth {
            // SAFETY: the timer ends with the window.
            unsafe { SetTimer(Some(self.window.get()), ANIMATION, FRAME, None) };
        } else {
            self.finish_bars();
        }
        self.repaint();
    }

    fn set_bars(&self) {
        let Some(desk) = self.desk.upgrade() else { return };
        let values = desk.values.borrow();
        let device = |d: &DeviceValues| d.metrics.as_ref().map_or([None, None], |m| [m.celsius, m.load]);
        let targets = match self.slot {
            Slot::Cpu => device(&values.cpu),
            Slot::Gpu => device(&values.gpu),
            Slot::Cost => [(values.power.now.wall > 0.0).then_some(values.power.now.wall as f32), None],
            Slot::Ram => [(values.memory.total_gb > 0.0).then_some(values.memory.percent as f32), None],
            Slot::Network | Slot::Disk => return,
        };
        let mut bars = self.bars.get();
        bars.iter_mut().zip(targets).for_each(|(bar, target)| bar.set(target));
        self.bars.set(bars);
    }

    fn finish_bars(&self) {
        let mut bars = self.bars.get();
        bars.iter_mut().for_each(Glide::finish);
        self.bars.set(bars);
    }

    fn animate(&self) {
        // Degrees, percent or watts.
        let close = match self.slot {
            Slot::Cost => [0.4, 0.0],
            Slot::Ram => [0.15, 0.0],
            _ => [0.08, 0.15],
        };
        let mut bars = self.bars.get();
        let mut is_moving = false;
        for (bar, close) in bars.iter_mut().zip(close) {
            is_moving |= bar.step(close);
        }
        self.bars.set(bars);
        if !is_moving {
            // SAFETY: a timer of this window.
            let _ = unsafe { KillTimer(Some(self.window.get()), ANIMATION) };
        }
        self.repaint();
    }

    fn paint(&self) {
        let mut retry = self.retry.get();
        if retry.waiting {
            // Acknowledge WM_PAINT without recreating Direct2D resources on every frame.
            // SAFETY: the retry timer invalidates this entire window again.
            let _ = unsafe { ValidateRect(Some(self.window.get()), None) };
            return;
        }
        let Some(desk) = self.desk.upgrade() else { return };
        let zoom = desk.settings.borrow().widget_scale();
        let scale = self.dpi_scale();
        let result = desk.painter.paint(self.window.get(), |c| {
            c.move_to(0.0, 0.0, scale, zoom);
            self.draw(c, &desk);
        });
        match result {
            Ok(()) => {
                if retry.delay_ms != 0 {
                    self.retry.set(DrawRetry::default());
                    log::info("Widget", &format!("{:?} is drawn again", self.slot));
                }
            }
            Err(e) => {
                // Animations draw 60 times a second: log the first failure only.
                if retry.delay_ms == 0 {
                    let message = format!("Drawing the {:?} widget failed; trying again", self.slot);
                    log::error("Widget", &message, &Problem::from(e));
                }
                self.finish_bars();
                // SAFETY: both timers belong to this window and end with it.
                unsafe {
                    let _ = KillTimer(Some(self.window.get()), ANIMATION);
                    retry.failed(|ms| SetTimer(Some(self.window.get()), RETRY, ms, None) != 0);
                }
                self.retry.set(retry);
            }
        }
    }

    fn draw(&self, c: &Canvas, desk: &Desk) {
        let (settings, texts, values) = (desk.settings.borrow(), desk.texts.borrow(), desk.values.borrow());
        let look = Look { style: settings.style(), theme: desk.theme.get(), texts: &texts, unit: settings.unit() };
        let [first, second] = self.bars.get().map(|bar| bar.shown());
        let content = match self.slot {
            Slot::Cpu | Slot::Gpu => self.device(&settings, &values, first, second),
            Slot::Cost => {
                Content::Cost { snapshot: &values.power, bar_watts: first.unwrap_or(values.power.now.wall as f32) }
            }
            Slot::Ram => Content::Memory {
                memory: &values.memory,
                history: &values.memory_history,
                bar_percent: first.unwrap_or(values.memory.percent as f32),
            },
            Slot::Network => Content::Network(&values.session),
            Slot::Disk => Content::Disk(disks::select(&values.disks, settings.disk_widget_disk_id.as_deref())),
        };
        let button = if self.is_on_button.get() { MenuButton::Hovered } else { MenuButton::Normal };
        widgets::draw(c, &look, &content, button);
    }

    fn device<'a>(
        &self,
        settings: &Settings,
        values: &'a super::Values,
        bar_celsius: Option<f32>,
        bar_load: Option<f32>,
    ) -> Content<'a> {
        let known = |value: i32, otherwise: f32| if value > 0 { value as f32 } else { otherwise };
        let (values, max_megahertz, max_watts, power_percent) = if self.slot == Slot::Gpu {
            let scale = values.gpu_scale;
            (&values.gpu, scale.peak_mhz.max(1.0), scale.peak_watts.max(1.0), scale.board_percent)
        } else {
            (&values.cpu, known(settings.cpu_boost_clock, 5500.0), known(settings.cpu_tdp, 125.0) * 1.4, None)
        };
        Content::Device(Device {
            slot: self.slot,
            metrics: values.metrics.as_ref(),
            history: &values.load_history,
            bar_celsius,
            bar_load,
            max_megahertz,
            max_watts,
            power_percent,
        })
    }

    /// The CPU widget helps with the driver when it has no temperature.
    fn needs_driver(&self) -> bool {
        self.slot == Slot::Cpu && self.desk.upgrade().is_some_and(|desk| desk.values.borrow().needs_driver)
    }

    fn hover_text(&self) -> String {
        let Some(desk) = self.desk.upgrade() else { return String::new() };
        let (values, texts) = (desk.values.borrow(), desk.texts.borrow());
        let device = |d: &DeviceValues| {
            let model = d.metrics.as_ref().map_or(texts.get("Widget_Loading"), |m| &m.model);
            if self.slot == Slot::Cpu && values.needs_driver {
                format!("{model}\n{}", texts.get("Setup_WidgetHint"))
            } else {
                model.into()
            }
        };
        match self.slot {
            Slot::Cpu => device(&values.cpu),
            Slot::Gpu if matches!(desk.settings.borrow().style(), Style::IStat | Style::RingMatrix) => {
                let mut label = device(&values.gpu);
                let scale = values.gpu_scale;
                let mut peaks = Vec::new();
                if scale.peak_mhz > 0.0 {
                    peaks.push(format!("{:.0} MHz", scale.peak_mhz));
                }
                if scale.board_percent.is_none() && scale.peak_watts > 0.0 {
                    peaks.push(format!("{:.0} W", scale.peak_watts));
                }
                if !peaks.is_empty() {
                    label.push('\n');
                    label.push_str(&texts.format("Widget_Peak", &[&peaks.join(" · ")]));
                }
                label
            }
            Slot::Gpu => device(&values.gpu),
            Slot::Cost => values.power_devices.clone(),
            Slot::Ram if values.memory.total_gb <= 0.0 => texts.get("Widget_Reading").into(),
            Slot::Ram => {
                format!("{}: {}", texts.get("Widget_Memory"), metrics::format_data(values.memory.total_gb * 1e9))
            }
            Slot::Network => match &*values.session.now.adapter {
                "Network" => texts.get("Widget_NetworkShort").into(),
                adapter => adapter.into(),
            },
            Slot::Disk => match disks::select(&values.disks, desk.settings.borrow().disk_widget_disk_id.as_deref()) {
                None => texts.get("Widget_Reading").into(),
                Some(disk) if disk.sample.celsius.is_none() => {
                    format!("{}\n{}", disk.label(), texts.get("Widget_DiskNoTemp"))
                }
                Some(disk) => disk.label(),
            },
        }
    }

    /// In window pixels.
    fn is_over_button(&self, (x, y): (i32, i32)) -> bool {
        let button = self.button();
        let (x, y) = (x as f32, y as f32);
        x >= button.x && x < button.right() && y >= button.y && y < button.bottom()
    }

    /// The menu button in window pixels.
    fn button(&self) -> Rect {
        let Some(desk) = self.desk.upgrade() else { return Rect::new(0.0, 0.0, 0.0, 0.0) };
        let settings = desk.settings.borrow();
        let size = settings.style().base_size(self.slot);
        let button = widgets::menu_button(Rect::new(0.0, 0.0, size.width as f32, size.height as f32));
        let scale = settings.widget_scale() * self.dpi_scale();
        Rect::new(button.x * scale, button.y * scale, button.w * scale, button.h * scale)
    }

    fn mouse_down(&self, at: (i32, i32)) {
        if self.is_over_button(at) {
            let (button, bounds) = (self.button(), self.bounds());
            let corner = Point { x: bounds.x + button.right() as i32, y: bounds.y + button.bottom() as i32 };
            return self.show_menu(corner, Corner::TopRight);
        }
        let is_locked = self.desk.upgrade().is_none_or(|desk| desk.settings.borrow().widget_locked);
        self.press.set(Some(Press { mouse: cursor(), window: self.bounds().location(), moves: !is_locked }));
        // SAFETY: no preconditions.
        unsafe {
            SetCapture(self.window.get());
            if !is_locked {
                show_cursor(IDC_SIZEALL);
            }
        }
    }

    fn mouse_moved(&self, at: (i32, i32)) {
        if let Some(press) = self.press.get()
            && press.moves
        {
            let mouse = cursor();
            let x = press.window.x + mouse.x - press.mouse.x;
            return self.move_to(Point { x, y: press.window.y + mouse.y - press.mouse.y });
        }
        let is_on_button = self.is_over_button(at);
        if is_on_button != self.is_on_button.replace(is_on_button) {
            self.repaint();
        }
        let mut leaving = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.window.get(),
            dwHoverTime: 0,
        };
        // SAFETY: the description is copied.
        let _ = unsafe { TrackMouseEvent(&mut leaving) };
        show_cursor(if is_on_button || self.needs_driver() { IDC_HAND } else { IDC_ARROW });
    }

    /// The button was released, or something took the mouse away.
    fn mouse_up(&self, is_released: bool) {
        let Some(press) = self.press.take() else { return };
        // SAFETY: no preconditions.
        let _ = unsafe { ReleaseCapture() };
        let Some(desk) = self.desk.upgrade() else { return };
        let bounds = self.bounds();
        if bounds.location() != press.window {
            let target = keep_on_screen(bounds);
            self.move_to(target.location());
            return desk.dropped(self.slot);
        }
        // SAFETY: no preconditions.
        let (reach_x, reach_y) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
        let mouse = cursor();
        let is_near = (mouse.x - press.mouse.x).abs() <= reach_x && (mouse.y - press.mouse.y).abs() <= reach_y;
        if is_released && is_near && self.needs_driver() {
            (desk.on_event)(Event::SetUpDriver);
        }
    }

    fn show_menu(&self, at: Point, corner: Corner) {
        let Some(desk) = self.desk.upgrade() else { return };
        let entries = self.menu(&desk);
        let texts = Rc::clone(&desk.texts.borrow());
        self.allow_tip(false);
        let choice = menu::show(entries, at, corner, desk.theme.get(), &texts, &desk.painter);
        self.allow_tip(true);
        match choice {
            Ok(Some(action)) => self.act(&desk, action),
            Ok(None) => {}
            Err(e) => log::error("Widget", "Showing the menu failed", &Problem::from(e)),
        }
    }

    /// Not over an open menu.
    fn allow_tip(&self, is_allowed: bool) {
        // SAFETY: no preconditions.
        unsafe { SendMessageW(self.tip.get(), TTM_ACTIVATE, Some(WPARAM(is_allowed.into())), None) };
    }

    fn menu(&self, desk: &Desk) -> Vec<Entry<Action>> {
        let (settings, texts) = (desk.settings.borrow(), desk.texts.borrow());
        let mut entries = Vec::new();
        match self.slot {
            Slot::Cost => {
                entries.push(Entry::new(texts.get("Widget_ResetSession"), Action::Reset(Event::ResetPower)));
                entries.push(Entry::Separator);
            }
            Slot::Network => {
                entries.push(Entry::new(texts.get("Widget_ResetTraffic"), Action::Reset(Event::ResetTraffic)));
                entries.push(Entry::Separator);
            }
            Slot::Disk => {
                let chosen = &settings.disk_widget_disk_id;
                let mut choices =
                    vec![Entry::checked(texts.get("Widget_DiskAuto"), chosen.is_none(), Action::ChooseDisk(None))];
                choices.extend(desk.values.borrow().disks.iter().map(|disk| {
                    let id = Some(disk.sample.id.clone());
                    Entry::checked(disk.label(), *chosen == id, Action::ChooseDisk(id))
                }));
                entries.push(Entry::Menu(texts.get("Widget_DiskChoice").into(), choices));
                entries.push(Entry::Separator);
            }
            Slot::Cpu | Slot::Gpu | Slot::Ram => {}
        }
        let style = |style: Style| {
            let text = texts.get(&format!("Widget_Style_{}", style.name())).to_owned();
            Entry::checked(text, style == settings.style(), Action::ChooseStyle(style))
        };
        let current = settings.theme_mode.trim();
        let theme = |name: &'static str| {
            Entry::checked(theme::label(name, &texts), text::same(name, current), Action::ChooseTheme(name))
        };
        let (top_most, is_locked) = (settings.widget_top_most, settings.widget_locked);
        entries.extend([
            Entry::Menu(texts.get("Widget_Style").into(), Style::CATALOG.into_iter().map(style).collect()),
            Entry::Menu(texts.get("Widget_Theme").into(), theme::names().map(theme).collect()),
            Entry::Separator,
            Entry::checked(texts.get("Widget_AlwaysOnTop"), top_most, Action::SwitchTopMost),
            Entry::checked(texts.get("Widget_LockPosition"), is_locked, Action::SwitchLock),
            Entry::Separator,
            Entry::new(texts.get("Widget_Hide"), Action::Hide),
        ]);
        entries
    }

    fn act(&self, desk: &Rc<Desk>, action: Action) {
        if let Action::Reset(event) = action {
            return (desk.on_event)(event);
        }
        let is_theme = matches!(action, Action::ChooseTheme(_));
        {
            let s = &mut *desk.settings.borrow_mut();
            match action {
                Action::Reset(_) => {}
                Action::ChooseDisk(id) => s.disk_widget_disk_id = id,
                Action::ChooseStyle(style) => s.widget_style = style.name().into(),
                Action::ChooseTheme(name) => s.theme_mode = name.into(),
                Action::SwitchTopMost => s.widget_top_most = !s.widget_top_most,
                Action::SwitchLock => s.widget_locked = !s.widget_locked,
                Action::Hide => s.set_shown(self.slot, false),
            }
        }
        (desk.on_event)(Event::Save);
        if let Err(e) = desk.apply_settings() {
            log::error("Widget", "Applying a choice failed", &Problem::from(e));
        }
        if is_theme {
            (desk.on_event)(Event::ThemeChanged);
        }
    }

    /// The tip asks for its text.
    fn answer_tip(&self, info: &mut NMTTDISPINFOW) {
        let mut text = self.tip_text.borrow_mut();
        *text = self.hover_text().encode_utf16().chain([0]).collect();
        info.lpszText = PWSTR(text.as_mut_ptr());
        info.hinst = HINSTANCE::default();
        if self.desk.upgrade().is_some_and(|desk| desk.texts.borrow().is_right_to_left()) {
            info.uFlags |= TTF_RTLREADING;
        }
    }
}

impl Handler for Widget {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            WM_PAINT => self.paint(),
            // Everything is painted over.
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_TIMER if w.0 == ANIMATION => self.animate(),
            WM_TIMER if w.0 == RETRY => {
                // SAFETY: a timer of this window.
                let _ = unsafe { KillTimer(Some(window), RETRY) };
                self.retry.set(DrawRetry { waiting: false, ..self.retry.get() });
                self.repaint();
            }
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_SETCURSOR if (l.0 & 0xFFFF) as u32 == HTCLIENT => return Some(LRESULT(1)),
            WM_LBUTTONDOWN => self.mouse_down(position(l)),
            WM_MOUSEMOVE => self.mouse_moved(position(l)),
            WM_LBUTTONUP => self.mouse_up(true),
            WM_CAPTURECHANGED => self.mouse_up(false),
            WM_MOUSELEAVE => {
                if self.is_on_button.replace(false) {
                    self.repaint();
                }
            }
            WM_CONTEXTMENU => {
                let (x, y) = position(l);
                self.show_menu(Point { x, y }, Corner::TopLeft);
            }
            WM_DPICHANGED => {
                self.fit();
                if let Some(desk) = self.desk.upgrade() {
                    desk.settle();
                }
            }
            WM_NOTIFY => {
                // SAFETY: every WM_NOTIFY starts with this header, and this code says what follows.
                unsafe {
                    let header = &*(l.0 as *const NMHDR);
                    if header.hwndFrom != self.tip.get() || header.code != TTN_GETDISPINFOW {
                        return None;
                    }
                    self.answer_tip(&mut *(l.0 as *mut NMTTDISPINFOW));
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    // SAFETY: only writes the point.
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

fn show_cursor(name: PCWSTR) {
    // SAFETY: only for the cursors of Windows, which always exist.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, name) {
            SetCursor(Some(cursor));
        }
    }
}

fn keep_on_screen(bounds: Spot) -> Spot {
    screens::at(bounds.location()).map_or(bounds, |area| bounds.clamped(&area.working))
}

#[cfg(test)]
mod tests {
    use super::DrawRetry;

    #[test]
    fn drawing_retries_back_off_but_a_missing_timer_cannot_freeze_the_widget() {
        let mut retry = DrawRetry::default();
        for expected in [1000, 2000, 4000, 8000, 8000] {
            retry.failed(|ms| {
                assert_eq!(ms, expected);
                true
            });
            assert!(retry.waiting);
            retry.waiting = false;
        }
        retry.failed(|_| false);
        assert!(!retry.waiting);
    }
}
