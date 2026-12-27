//! Which widgets there are, what they look like, and what the cost is made of.

use std::cell::RefCell;
use std::rc::Rc;

use hotcpu_core::hotkey::{Hotkey, Problem};
use hotcpu_core::monitors::{self, Monitor};
use hotcpu_core::settings::{MonitorPower, Settings, WIDGET_SCALE};
use hotcpu_core::text;
use hotcpu_core::widgets::{DeviceMetrics, Slot, Style};
use windows::core::Result;

use super::general::draw_card_label;
use super::{Builder, RIGHT_EDGE, Shell};
use crate::canvas::{Canvas, Rect};
use crate::controls::{BOLD, CardState, Control, FONT, Page, Role, Tone};
use crate::hotkey::types_character;
use crate::widgets::{self, Content, Device, Look, MenuButton};

const X: f32 = 16.0;
/// In rows of three.
const SLOTS: [Slot; 6] = [Slot::Cpu, Slot::Gpu, Slot::Cost, Slot::Ram, Slot::Network, Slot::Disk];
const WATTS: (i32, i32) = (0, 300);

/// The sign that is saved, and what follows it in the list.
const CURRENCIES: [(&str, &str); 31] = [
    ("$", "USD"),
    ("€", "EUR"),
    ("₺", "TRY"),
    ("£", "GBP"),
    ("¥", "JPY / CNY"),
    ("₹", "INR"),
    ("₩", "KRW"),
    ("CHF", "Swiss"),
    ("C$", "CAD"),
    ("A$", "AUD"),
    ("R$", "BRL"),
    ("zł", "PLN"),
    ("kr", "SEK/NOK/DKK"),
    ("Kč", "CZK"),
    ("Ft", "HUF"),
    ("₽", "RUB"),
    ("₴", "UAH"),
    ("₪", "ILS"),
    ("฿", "THB"),
    ("₱", "PHP"),
    ("₫", "VND"),
    ("Rp", "IDR"),
    ("RM", "MYR"),
    ("MX$", "MXN"),
    ("S$", "SGD"),
    ("HK$", "HKD"),
    ("NT$", "TWD"),
    ("NZ$", "NZD"),
    ("R", "ZAR"),
    ("AED", "UAE"),
    ("SAR", "Saudi"),
];

const POWER_SUPPLIES: [(&str, i32); 5] = [
    ("80+ Bronze (85%)", 85),
    ("80+ Silver (88%)", 88),
    ("80+ Gold (89%)", 89),
    ("80+ Platinum (91%)", 91),
    ("80+ Titanium (93%)", 93),
];

pub(super) struct Widgets {
    page: Rc<Page>,
    slots: [Rc<Control>; 6],
    styles: Vec<(Style, Rc<Control>)>,
    opacity: (Rc<Control>, Rc<Control>),
    scale: (Rc<Control>, Rc<Control>),
    top_most: Rc<Control>,
    locked: Rc<Control>,
    animated: Rc<Control>,
    steps_aside: Rc<Control>,
    click_through: Rc<Control>,
    hotkey: Rc<Control>,
    hotkey_note: Rc<Control>,
    rate: Rc<Control>,
    currency: Rc<Control>,
    overhead: Rc<Control>,
    power_supply: Rc<Control>,
    monitors: RefCell<Vec<MonitorRow>>,
    /// Everything in the part with the monitors, which is built again when they change.
    monitor_controls: RefCell<Vec<Rc<Control>>>,
    monitors_top: f32,
}

struct MonitorRow {
    monitor: Monitor,
    is_counted: Rc<Control>,
    watts: Rc<Control>,
}

impl Widgets {
    pub fn build(builder: &Builder, page: &Rc<Page>) -> Result<Self> {
        let look = builder.look;
        let text = |key| look.text(key);
        let mut y = 12.0;

        let title = text("Widget_Desktop");
        page.heading(title, X, y)?;
        let names = ["Widget_Cpu", "Widget_Gpu", "Widget_SessionCost", "Widget_Ram", "Widget_Network", "Widget_Disk"];
        let names = names.map(text);
        let width = |column: usize| look.check_width(names[column]).max(look.check_width(names[column + 3]));
        let mut columns = [(X + look.text_width(title, BOLD) + 12.0).max(165.0), 0.0, 0.0];
        columns[1] = (columns[0] + width(0) + 8.0).max(275.0);
        columns[2] = (columns[1] + width(1) + 8.0).max(385.0);
        if columns[2] + width(2) > RIGHT_EDGE {
            // Longer names: the heading gets a line of its own.
            y += 24.0;
            columns[0] = X;
            columns[1] = (X + width(0) + 8.0).max(180.0);
            columns[2] = (columns[1] + width(1) + 8.0).max(345.0);
        }
        let slot = |i: usize| page.check(names[i], columns[i % 3], y - 3.0 + 24.0 * (i / 3) as f32);
        let slots = [slot(0)?, slot(1)?, slot(2)?, slot(3)?, slot(4)?, slot(5)?];
        y += 50.0;

        page.label(text("SettingsForm_Widgets_ChooseStyle"), X, y)?;
        y += 20.0;
        let styles = build_styles(builder, page, y)?;
        y += 202.0;

        let (opacity, scale) = (text("SettingsForm_Widgets_Opacity"), text("SettingsForm_Widgets_Scale"));
        let left = (X + builder.width(opacity).max(builder.width(scale)) + 4.0).max(84.0);
        let slider = |name: &str, y: f32| {
            page.label(name, X, y + 4.0)?;
            let slider = page.slider(name, Rect::new(left, y - 2.0, 276.0 - left, 28.0))?;
            let value = page.paragraph("", FONT, Tone::Normal, Rect::new(284.0, y + 4.0, 60.0, 20.0))?;
            Ok::<_, windows::core::Error>((slider, value))
        };
        let opacity = slider(opacity, y)?;
        builder.on_change(&opacity.0, |shell, parts| {
            shell.settings.borrow_mut().widget_opacity = f64::from(parts.widgets.opacity.0.stop()) / 100.0;
            parts.widgets.show_percents();
            shell.host.changed();
        });
        let reset = text("SettingsForm_Widgets_ResetPositions");
        let reset_width = (builder.width(reset) + 20.0).clamp(134.0, 190.0);
        let reset = page.button_in(
            reset,
            Role::Normal,
            Rect::new((RIGHT_EDGE - reset_width).min(372.0), y - 2.0, reset_width, 28.0),
        )?;
        builder.on_change(&reset, |shell, _| {
            shell.settings.borrow_mut().reset_spots();
            shell.host.save();
            shell.host.changed();
        });
        y += 30.0;
        let scale = slider(scale, y)?;
        builder.on_change(&scale.0, |shell, parts| {
            shell.settings.borrow_mut().widget_scale_percent = parts.widgets.scale.0.stop();
            parts.widgets.show_percents();
            shell.host.changed();
        });
        y += 34.0;

        // Two columns when they fit.
        let names = [
            "Widget_AlwaysOnTop",
            "SettingsForm_Widgets_Lock",
            "SettingsForm_Widgets_Animations",
            "SettingsForm_Widgets_AutoHide",
        ];
        let names = names.map(text);
        let widest = |a: usize, b: usize| look.check_width(names[a]).max(look.check_width(names[b]));
        let second = (X + widest(0, 2) + 8.0).max(250.0);
        let has_columns = second + widest(1, 3) <= RIGHT_EDGE;
        let check = |i: usize| {
            let (column, row) = if has_columns { (i % 2, i / 2) } else { (0, i) };
            page.check(names[i], if column == 1 { second } else { X }, y + 24.0 * row as f32)
        };
        let (top_most, locked, animated, steps_aside) = (check(0)?, check(1)?, check(2)?, check(3)?);
        y += if has_columns { 48.0 } else { 96.0 };
        let click_through = page.check(text("Widget_ClickThrough"), X, y)?;
        y += 24.0;
        // As high as the longest of its texts.
        let note = |shown: &str, longest: &str, y: f32| {
            let height = look.text_height(longest, FONT, RIGHT_EDGE - X);
            page.paragraph(shown, FONT, Tone::Dim, Rect::new(X, y, RIGHT_EDGE - X, height)).map(|note| (note, height))
        };
        let hint = text("SettingsForm_Widgets_ClickThroughHint");
        y += note(hint, hint, y)?.1 + 10.0;

        const HOTKEY_WIDTH: f32 = 150.0;
        let (name, clear) = (text("SettingsForm_Widgets_Hotkey"), text("SettingsForm_Widgets_HotkeyClear"));
        let clear_width = (builder.width(clear) + 20.0).max(70.0);
        let mut left = X + builder.width(name) + 8.0;
        if left + HOTKEY_WIDTH + 8.0 + clear_width > RIGHT_EDGE {
            page.label(name, X, y)?;
            y += 22.0;
            left = X;
        } else {
            page.label(name, X, y + 6.0)?;
        }
        let hotkey = page.hotkey(left, y, HOTKEY_WIDTH)?;
        builder.on_change(&hotkey, |shell, parts| parts.widgets.take_hotkey(shell));
        let clear = page.button(clear, Role::Normal, left + HOTKEY_WIDTH + 8.0, y, 70.0)?;
        builder.on_change(&clear, |shell, parts| parts.widgets.show_hotkey(shell, None, None));
        y += 34.0;
        let (hotkey_note, height) = note("", text("Hotkey_NotAllowed"), y)?;
        y += height + 10.0;

        page.heading(text("SettingsForm_Widgets_CostSettings"), X, y)?;
        y += 24.0;
        let row = |key| (text(key), builder.width(text(key)));
        let (rate_name, rate_width) = row("SettingsForm_Widgets_Rate");
        let (currency_name, currency_width) = row("SettingsForm_Widgets_Currency");
        let (overhead_name, overhead_width) = row("SettingsForm_Widgets_Overhead");
        let (supply_name, supply_width) = row("SettingsForm_Widgets_Psu");
        let rate_left = X + (rate_width + 2.0).max(80.0);
        let currency_left = rate_left + 70.0 + (currency_width + 2.0).max(62.0);
        let supply_left = X + (supply_width + 4.0).max(102.0);
        // In the first row, the second one or a row of its own, wherever there is room.
        let first = currency_left + 108.0;
        let next = supply_left + 208.0;
        let places = [
            (y, first, first + (overhead_width + 2.0).max(96.0)),
            (y + 34.0, next, next + overhead_width + 2.0),
            (y + 68.0, X, X + (overhead_width + 4.0).max(supply_left - X)),
        ];
        let (overhead_y, overhead_label, overhead_left) =
            places.into_iter().find(|(_, _, left)| left + 66.0 <= RIGHT_EDGE).unwrap_or(places[2]);

        page.label(rate_name, X, y + 6.0)?;
        let rate = page.input(rate_left, y, 60.0)?;
        page.label(currency_name, rate_left + 70.0, y + 6.0)?;
        let currency = page.combo(currency_left, y, 96.0, None)?;
        currency.set_open_width(148.0);
        let entries = CURRENCIES.map(|(sign, name)| format!("{sign}  {name}"));
        currency.add_choices(entries.iter().map(String::as_str));
        page.label(supply_name, X, y + 40.0)?;
        let power_supply = page.combo(supply_left, y + 34.0, 196.0, None)?;
        power_supply.add_choices(POWER_SUPPLIES.iter().map(|(name, _)| *name));
        page.label(overhead_name, overhead_label, overhead_y + 6.0)?;
        let overhead = page.number((overhead_left, overhead_y, 66.0), WATTS, 5)?;
        y = (y + 34.0).max(overhead_y) + 34.0;

        // Monitors have a plug of their own, so they count on top of the power supply.
        let name = text("SettingsForm_Widgets_Monitors");
        page.label(name, X, y + 6.0)?;
        let left = X + (builder.width(name) + 4.0).max(102.0);
        let refresh = page.button(text("SettingsForm_Widgets_Refresh"), Role::Normal, left, y, 104.0)?;
        builder.on_change(&refresh, |shell, parts| {
            if let Err(e) = parts.widgets.show_monitors(shell, true) {
                super::report("Showing the monitors failed", e);
            }
        });
        y += 34.0;

        Ok(Self {
            page: Rc::clone(page),
            slots,
            styles,
            opacity,
            scale,
            top_most,
            locked,
            animated,
            steps_aside,
            click_through,
            hotkey,
            hotkey_note,
            rate,
            currency,
            overhead,
            power_supply,
            monitors: RefCell::default(),
            monitor_controls: RefCell::default(),
            monitors_top: y,
        })
    }

    pub fn load(&self, shell: &Shell, settings: &Settings) -> Result<()> {
        for (slot, check) in SLOTS.iter().zip(&self.slots) {
            check.set_checked(settings.is_shown(*slot));
        }
        self.show_style(settings.style());
        self.opacity.0.set_stops(50..=100, (settings.widget_opacity.clamp(0.5, 1.0) * 100.0).round() as i32);
        let (min, max) = WIDGET_SCALE;
        self.scale.0.set_stops((min..=max).step_by(5), settings.widget_scale_percent);
        self.show_percents();
        self.top_most.set_checked(settings.widget_top_most);
        self.locked.set_checked(settings.widget_locked);
        self.animated.set_checked(settings.enable_widget_animations);
        self.steps_aside.set_checked(settings.pause_widgets_in_fullscreen);
        self.click_through.set_checked(settings.widget_click_through);

        let hotkey = Hotkey::parse(&settings.widget_hotkey);
        let taken = hotkey.filter(|hotkey| !shell.host.is_hotkey_free(*hotkey));
        self.show_hotkey(shell, hotkey, taken.map(|hotkey| in_use(shell, hotkey)));

        let rate = hotcpu_core::number::Culture::invariant().custom(settings.electricity_rate_per_kwh, 0, 4);
        self.rate.set_text(&rate);
        let sign = settings.currency_symbol.as_str();
        self.currency.choose(CURRENCIES.iter().position(|(s, _)| text::same(s, sign)).unwrap_or(0));
        self.overhead.set_number(settings.base_system_overhead_watts);
        let distance = |i: &usize| (POWER_SUPPLIES[*i].1 - settings.psu_efficiency_percent).abs();
        self.power_supply.choose((0..POWER_SUPPLIES.len()).min_by_key(distance).unwrap_or(3));
        self.show_monitors(shell, false)
    }

    pub fn store(&self, settings: &mut Settings) {
        for (slot, check) in SLOTS.iter().zip(&self.slots) {
            settings.set_shown(*slot, check.is_checked());
        }
        settings.widget_top_most = self.top_most.is_checked();
        settings.widget_locked = self.locked.is_checked();
        settings.enable_widget_animations = self.animated.is_checked();
        settings.pause_widgets_in_fullscreen = self.steps_aside.is_checked();
        settings.widget_click_through = self.click_through.is_checked();
        settings.widget_hotkey = self.hotkey.hotkey().map(|hotkey| hotkey.to_string()).unwrap_or_default();

        let rate = self.rate.text().trim().replace(',', ".").parse::<f64>().ok();
        if let Some(rate) = rate.filter(|rate| rate.is_finite() && *rate > 0.0) {
            settings.electricity_rate_per_kwh = rate.clamp(0.0001, 1000.0);
        }
        if let Some((sign, _)) = self.currency.choice().and_then(|at| CURRENCIES.get(at)) {
            settings.currency_symbol = (*sign).into();
        }
        if let Some((_, percent)) = self.power_supply.choice().and_then(|at| POWER_SUPPLIES.get(at)) {
            settings.psu_efficiency_percent = *percent;
        }
        settings.base_system_overhead_watts = self.overhead.number();
        // Monitors that are not connected keep their entries.
        for row in &*self.monitors.borrow() {
            let entry = MonitorPower {
                id: row.monitor.id.clone(),
                name: row.monitor.name.clone(),
                enabled: row.is_counted.is_checked(),
                watts: row.watts.number(),
            };
            match settings.monitors.iter_mut().find(|other| text::same(&other.id, &entry.id)) {
                Some(other) => *other = entry,
                None => settings.monitors.push(entry),
            }
        }
    }

    pub fn redraw_styles(&self) {
        self.styles.iter().for_each(|(_, card)| card.redraw());
    }

    pub fn show_click_through(&self, is_on: bool) {
        self.click_through.set_checked(is_on);
    }

    fn show_style(&self, style: Style) {
        self.styles.iter().for_each(|(other, card)| card.set_checked(*other == style));
    }

    fn show_percents(&self) {
        for (slider, value) in [&self.opacity, &self.scale] {
            value.set_text(&format!("{}%", slider.stop()));
        }
    }

    /// A combination that is refused leaves the one that was set.
    fn take_hotkey(&self, shell: &Shell) {
        let Some(hotkey) = self.hotkey.pressed_hotkey() else { return self.show_hotkey(shell, None, None) };
        let texts = &shell.look.texts;
        let problem = match hotkey.check(types_character) {
            Err(Problem::NotAllowed) => Some(texts.get("Hotkey_NotAllowed").into()),
            Err(Problem::TypesCharacter) => Some(texts.format("Hotkey_TypesCharacter", &[&hotkey.to_string()])),
            Ok(()) => (!shell.host.is_hotkey_free(hotkey)).then(|| in_use(shell, hotkey)),
        };
        let shown = if problem.is_none() { Some(hotkey) } else { self.hotkey.hotkey() };
        self.show_hotkey(shell, shown, problem);
    }

    fn show_hotkey(&self, shell: &Shell, hotkey: Option<Hotkey>, problem: Option<String>) {
        self.hotkey.set_hotkey(hotkey);
        self.hotkey_note.set_tone(if problem.is_some() { Tone::Warning } else { Tone::Dim });
        let prompt = shell.look.text("SettingsForm_Widgets_HotkeyPrompt");
        self.hotkey_note.set_text(problem.as_deref().unwrap_or(prompt));
    }

    /// One row for each connected monitor. `keeps_edits` leaves what the user typed as it is.
    fn show_monitors(&self, shell: &Shell, keeps_edits: bool) -> Result<()> {
        let saved = shell.settings.borrow().monitors.clone();
        let edited: Vec<MonitorPower> = if keeps_edits {
            let row = |row: &MonitorRow| MonitorPower {
                id: row.monitor.id.clone(),
                name: String::new(),
                enabled: row.is_counted.is_checked(),
                watts: row.watts.number(),
            };
            self.monitors.borrow().iter().map(row).collect()
        } else {
            Vec::new()
        };
        self.monitors.borrow_mut().clear();
        self.page.remove(self.monitor_controls.take());

        let page = &self.page;
        let mut y = self.monitors_top;
        let mut controls = Vec::new();
        let mut rows = Vec::new();
        for monitor in monitors::connected() {
            let entry = edited.iter().chain(&saved).find(|entry| text::same(&entry.id, &monitor.id));
            let is_on = entry.is_none_or(|entry| entry.enabled);
            let watts = entry.map_or_else(|| monitor.default_watts(), |entry| entry.watts);
            let name = if monitor.width > 0 && monitor.height > 0 {
                format!("{} ({}×{})", monitor.name, monitor.width, monitor.height)
            } else {
                monitor.name.clone()
            };
            let is_counted = page.check_in(&name, Rect::new(X, y + 3.0, 292.0, 22.0))?;
            is_counted.set_checked(is_on);
            let number = page.number((X + 300.0, y, 68.0), WATTS, 5)?;
            number.set_number(watts);
            number.set_enabled(is_on);
            let sign = page.label("W", X + 374.0, y + 6.0)?;
            let (check, input) = (Rc::downgrade(&is_counted), Rc::clone(&number));
            is_counted.on_change(crate::controls::with(&check, move |check: &Rc<Control>| {
                input.set_enabled(check.is_checked());
            }));
            controls.extend([Rc::clone(&is_counted), Rc::clone(&number), sign]);
            rows.push(MonitorRow { monitor, is_counted, watts: number });
            y += 34.0;
        }
        if rows.is_empty() {
            controls.push(page.line(
                shell.look.text("SettingsForm_Widgets_NoMonitors"),
                FONT,
                Tone::Dim,
                X,
                y + 4.0,
            )?);
            y += 28.0;
        }
        let hint = shell.look.text("SettingsForm_Widgets_MonitorHint");
        let height = shell.look.text_height(hint, FONT, RIGHT_EDGE - X);
        controls.push(page.paragraph(hint, FONT, Tone::Dim, Rect::new(X, y, RIGHT_EDGE - X, height))?);
        *self.monitors.borrow_mut() = rows;
        *self.monitor_controls.borrow_mut() = controls;
        page.set_height(y + height + 12.0);
        Ok(())
    }
}

fn in_use(shell: &Shell, hotkey: Hotkey) -> String {
    shell.look.texts.format("Hotkey_InUse", &[&hotkey.to_string()])
}

/// The processor's widget in every style, with the values that it has now.
fn build_styles(builder: &Builder, page: &Page, y: f32) -> Result<Vec<(Style, Rc<Control>)>> {
    let look = builder.look;
    let reading = builder.shell.host.reading().filter(|reading| !reading.devices.is_empty());
    let found = reading.map(|reading| DeviceMetrics::cpu(&reading));
    let model = found.as_ref().map_or("AMD Ryzen 9 9950X3D".into(), |metrics| metrics.model.clone());
    let found = found.unwrap_or_default();
    let metrics = Rc::new(DeviceMetrics {
        model,
        celsius: found.celsius.or(Some(68.0)),
        load: found.load.or(Some(38.6)),
        megahertz: found.megahertz.or(Some(5420.0)),
        watts: found.watts.or(Some(118.4)),
        load_identifier: None,
    });

    let gallery = page.gallery(Rect::new(X, y, 520.0, 192.0), 104.0, 100.0)?;
    let mut styles = Vec::new();
    for style in Style::CATALOG {
        let label = builder.text(&format!("Widget_Style_{}", style.name()));
        let (look, metrics) = (Rc::clone(look), Rc::clone(&metrics));
        let settings = Rc::clone(&builder.shell.settings);
        let name = label.clone();
        let draw = move |c: &Canvas, area: Rect, state: &CardState| {
            let label_place = Rect::new(4.0, area.h - 22.0, area.w - 8.0, 18.0);
            let face = area.inset(1.0, 1.0);
            draw_card_label(c, face, face, label_place, state, &label, look.theme());
            let settings = settings.borrow();
            draw_style(c, area, state.scale, style, &look, &metrics, &settings);
        };
        let card = gallery.card(&name, Box::new(draw))?;
        builder.on_change(&card, move |shell, parts| {
            if shell.settings.borrow().style() != style {
                shell.settings.borrow_mut().widget_style = style.name().into();
                parts.widgets.show_style(style);
                shell.host.changed();
            }
        });
        styles.push((style, card));
    }
    Ok(styles)
}

/// The widget in small, in the middle above the name.
fn draw_style(
    c: &Canvas,
    area: Rect,
    scale: f32,
    style: Style,
    look: &crate::controls::Look,
    metrics: &DeviceMetrics,
    settings: &Settings,
) {
    const HISTORY: [f32; 16] =
        [22.0, 28.0, 35.0, 31.0, 42.0, 48.0, 39.0, 44.0, 52.0, 46.0, 38.0, 36.0, 41.0, 45.0, 39.0, 37.0];
    let size = style.base_size(Slot::Cpu);
    let (width, height) = (size.width as f32, size.height as f32);
    let (room_width, room_height) = (area.w - 16.0, area.h - 30.0);
    let zoom = (room_width / width).min(room_height / height);
    let place = Rect::new(
        (area.w - width * zoom) / 2.0,
        6.0 + (room_height - height * zoom) / 2.0,
        width * zoom,
        height * zoom,
    );
    let known = |value: i32, otherwise: f32| if value > 0 { value as f32 } else { otherwise };
    let content = Content::Device(Device {
        slot: Slot::Cpu,
        metrics: Some(metrics),
        history: &HISTORY,
        bar_celsius: metrics.celsius,
        bar_load: metrics.load,
        max_megahertz: known(settings.cpu_boost_clock, 5500.0),
        max_watts: known(settings.cpu_tdp, 125.0) * 1.4,
    });
    let look = Look { style, theme: look.theme(), texts: &look.texts, unit: settings.unit() };
    c.within(place, |c| {
        c.move_to((place.x * scale).round(), (place.y * scale).round(), scale, zoom);
        widgets::draw(c, &look, &content, MenuButton::Hidden);
        c.move_to(0.0, 0.0, scale, 1.0);
    });
}
