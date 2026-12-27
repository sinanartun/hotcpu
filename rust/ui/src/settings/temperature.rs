//! The unit, the limits and their colors, and the alert.

use std::cell::Cell;
use std::rc::Rc;

use hotcpu_core::settings::{ALERT_SECONDS, Settings};
use hotcpu_core::temperature::{Limits, MAX_LIMIT, MIN_LIMIT, Unit};
use hotcpu_core::theme::Color;
use windows::core::Result;

use super::Builder;
use crate::canvas::Rect;
use crate::controls::{Control, FONT, Page, Role, Tone};

const X: f32 = 20.0;

pub(super) struct Temperature {
    unit: Rc<Control>,
    cpu: Rc<LimitEditor>,
    gpu: Rc<LimitEditor>,
    /// Cool, warm, hot and critical.
    colors: [Rc<Control>; 4],
    uses_gradients: Rc<Control>,
    alert: Rc<Control>,
    seconds: Rc<Control>,
    sound: Rc<Control>,
    test: Rc<Control>,
}

impl Temperature {
    pub fn build(builder: &Builder, page: &Page) -> Result<Self> {
        let look = builder.look;
        let text = |key| look.text(key);
        let mut y = 20.0;
        if builder.shell.options.offers_setup {
            page.heading(text("Tray_Balloon_SensorTitle"), X, y)?;
            let name = format!("{}...", text("Setup_Title"));
            let setup = page.button(&name, Role::Normal, X, y + 26.0, 130.0)?;
            builder.on_change(&setup, |shell, _| shell.host.set_up_driver());
            y += 70.0;
        }

        let name = text("SettingsForm_Temp_Unit");
        page.label(name, X, y)?;
        let unit = page.combo((X + builder.width(name) + 8.0).max(170.0), y - 6.0, 150.0, None)?;
        unit.add_choices(["Celsius (°C)", "Fahrenheit (°F)"]);
        builder.on_change(&unit, |shell, parts| {
            shell.settings.borrow_mut().use_fahrenheit = parts.temperature.unit.choice() == Some(1);
            parts.temperature.show_unit();
            shell.show_sensors();
            parts.widgets.redraw_styles();
            parts.benchmark.redraw();
            shell.host.changed();
        });
        y += 42.0;

        let cpu = LimitEditor::build(builder, page, text("SettingsForm_Temp_CpuLimits"), y)?;
        y += LimitEditor::HEIGHT + 14.0;
        let gpu = LimitEditor::build(builder, page, text("SettingsForm_Temp_GpuLimits"), y)?;
        y += LimitEditor::HEIGHT + 18.0;

        page.heading(text("SettingsForm_Tab_Colors"), X, y)?;
        y += 26.0;
        let color = |key, column: f32| {
            let left = X + column * 140.0;
            page.label(text(key), left, y)?;
            let button = page.color(text(key), left, y + 20.0)?;
            choose_on_click(builder, &button);
            Ok::<_, windows::core::Error>(button)
        };
        let colors = [
            color("SettingsForm_Colors_Cool", 0.0)?,
            color("SettingsForm_Colors_Warm", 1.0)?,
            color("SettingsForm_Colors_Hot", 2.0)?,
            color("SettingsForm_Colors_Critical", 3.0)?,
        ];
        y += 58.0;
        // Without gradients the dot of the icon still uses the colors, so they stay enabled.
        let uses_gradients = page.check(text("SettingsForm_Colors_UseGradients"), X, y)?;
        y += 38.0;

        page.heading(text("SettingsForm_Temp_Alert"), X, y)?;
        y += 26.0;
        let alert = page.check(text("SettingsForm_Temp_AlertEnable"), X, y)?;
        builder.on_change(&alert, |_, parts| parts.temperature.enable_alert_inputs());
        y += 28.0;
        let name = text("SettingsForm_Temp_AlertSeconds");
        page.label(name, X, y + 6.0)?;
        let seconds = page.number((X + builder.width(name) + 8.0, y, 80.0), ALERT_SECONDS, 5)?;
        y += 36.0;
        let sound = page.check(text("SettingsForm_Temp_AlertSound"), X, y)?;
        y += 28.0;
        let test = page.button(text("SettingsForm_Temp_AlertTest"), Role::Normal, X, y + 2.0, 130.0)?;
        builder.on_change(&test, |shell, parts| {
            shell.host.show_test_alert(parts.temperature.sound.is_checked());
        });
        page.set_height(y + 44.0);
        Ok(Self { unit, cpu, gpu, colors, uses_gradients, alert, seconds, sound, test })
    }

    pub fn load(&self, settings: &Settings) {
        self.unit.choose(usize::from(settings.use_fahrenheit));
        self.cpu.show(settings.cpu_limits(), settings.unit());
        self.gpu.show(settings.gpu_limits(), settings.unit());
        let colors = [settings.cool_color, settings.warm_color, settings.hot_color, settings.critical_color];
        self.colors.iter().zip(colors).for_each(|(button, color)| button.set_color(Color::from_argb(color)));
        self.show_colors();
        self.uses_gradients.set_checked(settings.use_gradient_colors);
        self.alert.set_checked(settings.temperature_alert_enabled);
        self.seconds.set_number(settings.temperature_alert_seconds);
        self.sound.set_checked(settings.temperature_alert_sound);
        self.enable_alert_inputs();
    }

    pub fn store(&self, settings: &mut Settings) {
        settings.use_fahrenheit = self.unit.choice() == Some(1);
        settings.set_cpu_limits(self.cpu.limits());
        settings.set_gpu_limits(self.gpu.limits());
        let [cool, warm, hot, critical] = [0, 1, 2, 3].map(|i: usize| to_argb(self.colors[i].color()));
        (settings.cool_color, settings.warm_color) = (cool, warm);
        (settings.hot_color, settings.critical_color) = (hot, critical);
        settings.use_gradient_colors = self.uses_gradients.is_checked();
        settings.temperature_alert_enabled = self.alert.is_checked();
        settings.temperature_alert_seconds = self.seconds.number();
        settings.temperature_alert_sound = self.sound.is_checked();
    }

    fn show_unit(&self) {
        let unit = if self.unit.choice() == Some(1) { Unit::Fahrenheit } else { Unit::Celsius };
        self.cpu.show(self.cpu.limits(), unit);
        self.gpu.show(self.gpu.limits(), unit);
    }

    /// The sliders of the limits have the same colors as the buttons.
    fn show_colors(&self) {
        let colors = [0, 1, 2, 3].map(|i: usize| self.colors[i].color());
        self.cpu.slider.set_colors(colors);
        self.gpu.slider.set_colors(colors);
    }

    fn enable_alert_inputs(&self) {
        let is_on = self.alert.is_checked();
        [&self.seconds, &self.sound, &self.test].into_iter().for_each(|control| control.set_enabled(is_on));
    }
}

/// The button then lets the user choose a color.
pub(super) fn choose_on_click(builder: &Builder, button: &Rc<Control>) {
    let this = Rc::downgrade(button);
    builder.on_change(button, move |shell, parts| {
        if let Some(button) = this.upgrade()
            && let Some(color) = shell.choose_color(button.color())
        {
            button.set_color(color);
            parts.temperature.show_colors();
        }
    });
}

pub(super) fn to_argb(color: Color) -> i32 {
    i32::from_be_bytes([255, color.r, color.g, color.b])
}

/// One slider and three numbers for the limits of a device. The slider holds them in °C, and the
/// numbers show them in the chosen unit.
struct LimitEditor {
    slider: Rc<Control>,
    names: [String; 3],
    labels: [Rc<Control>; 3],
    numbers: [Rc<Control>; 3],
    unit: Cell<Unit>,
}

impl LimitEditor {
    const HEIGHT: f32 = 128.0;

    fn build(builder: &Builder, page: &Page, title: &str, y: f32) -> Result<Rc<Self>> {
        page.heading(title, X, y)?;
        let slider = page.limits(title, Rect::new(X, y + 22.0, 500.0, 36.0))?;
        let names = ["SettingsForm_Colors_WarmAt", "SettingsForm_Colors_HotAt", "SettingsForm_Colors_CriticalAt"];
        let names = names.map(|key| builder.text(key));
        let label = |i: usize| {
            let place = Rect::new(X + i as f32 * 170.0, y + 66.0, 168.0, 18.0);
            page.paragraph(&names[i], FONT, Tone::Normal, place)
        };
        let number = |i: usize| page.number((X + i as f32 * 170.0, y + 88.0, 90.0), (0, 999), 1);
        let labels = [label(0)?, label(1)?, label(2)?];
        let numbers = [number(0)?, number(1)?, number(2)?];
        let this = Rc::new(Self { slider, names, labels, numbers, unit: Cell::new(Unit::Celsius) });
        let owner = Rc::downgrade(&this);
        this.slider.on_change(crate::controls::with(&owner, |this: &Rc<Self>| this.show_numbers()));
        for (i, number) in this.numbers.iter().enumerate() {
            number.on_change(crate::controls::with(&owner, move |this: &Rc<Self>| this.number_changed(i)));
        }
        Ok(this)
    }

    fn limits(&self) -> Limits {
        self.slider.limits()
    }

    fn show(&self, limits: Limits, unit: Unit) {
        self.unit.set(unit);
        self.slider.show_limits(limits);
        self.show_numbers();
    }

    fn show_numbers(&self) {
        let limits = self.limits();
        let unit = self.unit.get();
        let shown = |celsius: f64| unit.from_celsius(celsius).round_ties_even() as i32;
        for (i, celsius) in [limits.warm, limits.hot, limits.critical].into_iter().enumerate() {
            self.numbers[i].set_limits(shown(MIN_LIMIT), shown(MAX_LIMIT));
            self.numbers[i].set_number(shown(celsius));
            self.labels[i].set_text(&format!("{} ({})", self.names[i], unit.sign()));
        }
    }

    fn number_changed(&self, i: usize) {
        let celsius = self.unit.get().to_celsius(self.numbers[i].number().into());
        let mut limits = self.limits();
        *[&mut limits.warm, &mut limits.hot, &mut limits.critical][i] = celsius;
        self.slider.show_limits(limits);
        // One limit can push the others.
        self.show_numbers();
    }
}
