//! The widgets on the desktop: which ones are shown, where, and with what values.

mod widget;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use hotcpu_core::disks::Disk;
use hotcpu_core::layout::{Area, LayoutManager, Shown};
use hotcpu_core::metrics::{Memory, Session};
use hotcpu_core::power::Snapshot;
use hotcpu_core::settings::Settings;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{self, Theme};
use hotcpu_core::widgets::{DeviceMetrics, GpuScale, Slot};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::painter::Painter;
use crate::screens;
use crate::window::{Handler, Window};
use widget::Widget;

/// What the widgets show.
pub struct Values {
    pub cpu: DeviceValues,
    pub gpu: DeviceValues,
    pub gpu_scale: GpuScale,
    /// The CPU temperature is missing because PawnIO is not installed or only lets administrators in.
    pub needs_driver: bool,
    pub power: Snapshot,
    /// The devices whose power is added up, one per line.
    pub power_devices: String,
    pub memory: Memory,
    pub memory_history: Vec<f32>,
    pub session: Session,
    pub disks: Vec<Disk>,
}

#[derive(Default)]
pub struct DeviceValues {
    /// Nothing until the first reading.
    pub metrics: Option<DeviceMetrics>,
    pub load_history: Vec<f32>,
}

/// What the rest of the program has to do after something on a widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The settings were changed.
    Save,
    /// The user chose another theme. The settings are saved already.
    ThemeChanged,
    /// Count the energy from now on.
    ResetPower,
    /// Count the traffic from now on.
    ResetTraffic,
    /// The CPU widget without a temperature was clicked.
    SetUpDriver,
}

/// After monitors come and go Windows moves the windows itself, so wait until that has settled.
const SETTLE: u32 = 750;
const SETTLE_TIMER: usize = 1;

struct Entry {
    widget: Rc<Widget>,
    /// Closes with the entry.
    _window: Window,
}

/// Lives on the main thread. Calls into Windows can send messages to the widgets before they return,
/// so nothing stays borrowed during them.
pub struct Desk {
    settings: Rc<RefCell<Settings>>,
    texts: RefCell<Rc<Texts>>,
    theme: Cell<&'static Theme>,
    painter: Rc<Painter>,
    values: RefCell<Values>,
    on_event: Box<dyn Fn(Event)>,
    entries: RefCell<Vec<Entry>>,
    layout: RefCell<LayoutManager>,
    /// Hidden by the shortcut or the menu, until shown again.
    is_hidden: Cell<bool>,
    are_monitors_changed: Cell<bool>,
    listener: RefCell<Option<Window>>,
}

/// A window that is never shown and hears of changed monitors.
struct Listener(Weak<Desk>);

impl Handler for Listener {
    fn message(&self, window: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        let desk = self.0.upgrade()?;
        match message {
            WM_DISPLAYCHANGE => {
                desk.are_monitors_changed.set(true);
                desk.settle();
            }
            WM_TIMER => {
                // SAFETY: a timer of this window.
                let _ = unsafe { KillTimer(Some(window), SETTLE_TIMER) };
                desk.arrange(desk.are_monitors_changed.replace(false));
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

impl Desk {
    /// Shows the widgets that are turned on in the settings.
    pub fn new(
        settings: Rc<RefCell<Settings>>,
        texts: Rc<Texts>,
        painter: Rc<Painter>,
        values: Values,
        on_event: impl Fn(Event) + 'static,
    ) -> Result<Rc<Self>> {
        let theme = Theme::find(&settings.borrow().theme_mode, theme::windows_is_light());
        let desk = Rc::new(Self {
            settings,
            texts: RefCell::new(texts),
            theme: Cell::new(theme),
            painter,
            values: RefCell::new(values),
            on_event: Box::new(on_event),
            entries: RefCell::default(),
            layout: RefCell::default(),
            is_hidden: Cell::new(false),
            are_monitors_changed: Cell::new(false),
            listener: RefCell::default(),
        });
        let listener = Rc::new(Listener(Rc::downgrade(&desk)));
        let listener = Window::new(w!("HotCPU.Desk"), listener, WS_POPUP, WS_EX_TOOLWINDOW, (0, 0, 0, 0))?;
        *desk.listener.borrow_mut() = Some(listener);
        desk.apply_settings()?;
        Ok(desk)
    }

    /// After the settings were changed elsewhere.
    pub fn apply_settings(self: &Rc<Self>) -> Result<()> {
        self.find_theme();
        for &slot in Slot::ALL {
            let is_on = self.settings.borrow().is_shown(slot);
            if is_on && self.widget(slot).is_none() {
                let widget = Rc::new(Widget::new(self, slot));
                let window = widget.open()?;
                self.entries.borrow_mut().push(Entry { widget, _window: window });
            }
        }
        for widget in self.widgets() {
            widget.apply_options();
        }
        // First everything goes to its place, so that nothing jumps.
        self.arrange(false);
        self.refresh_visibility();
        Ok(())
    }

    /// The language changes without a restart.
    pub fn set_texts(&self, texts: Rc<Texts>) {
        *self.texts.borrow_mut() = texts;
        self.widgets().iter().for_each(|w| w.repaint());
    }

    /// Turns a widget on or off.
    pub fn set_shown(self: &Rc<Self>, slot: Slot, is_shown: bool) -> Result<()> {
        self.settings.borrow_mut().set_shown(slot, is_shown);
        (self.on_event)(Event::Save);
        // Turning a widget on means wanting to see it.
        if is_shown {
            self.is_hidden.set(false);
        }
        self.apply_settings()
    }

    /// New values, with a smooth way there.
    pub fn update(&self, change: impl FnOnce(&mut Values)) {
        change(&mut self.values.borrow_mut());
        self.find_theme();
        self.refresh_visibility();
        self.widgets().iter().for_each(|w| w.follow_values());
    }

    /// Whether anyone sees this widget now. Otherwise its values need not be collected.
    pub fn is_visible(&self, slot: Slot) -> bool {
        self.widget(slot).is_some_and(|w| w.is_visible())
    }

    pub fn is_hidden(&self) -> bool {
        self.is_hidden.get()
    }

    /// Hides all widgets for a while without turning them off, or shows them again.
    pub fn set_hidden(&self, is_hidden: bool) {
        self.is_hidden.set(is_hidden);
        self.refresh_visibility();
    }

    fn refresh_visibility(&self) {
        let step_aside = self.settings.borrow().pause_widgets_in_fullscreen && screens::is_fullscreen_program_active();
        let may_show = !self.is_hidden.get() && !step_aside;
        for widget in self.widgets() {
            let is_on = self.settings.borrow().is_shown(widget.slot);
            widget.set_visible(is_on && may_show);
        }
    }

    fn find_theme(&self) {
        self.theme.set(Theme::find(&self.settings.borrow().theme_mode, theme::windows_is_light()));
    }

    fn widget(&self, slot: Slot) -> Option<Rc<Widget>> {
        self.entries.borrow().iter().map(|e| &e.widget).find(|w| w.slot == slot).cloned()
    }

    fn widgets(&self) -> Vec<Rc<Widget>> {
        self.entries.borrow().iter().map(|e| Rc::clone(&e.widget)).collect()
    }

    /// The ones that take up room, also while they are hidden for a moment.
    fn placed(&self) -> Vec<(Rc<Widget>, Shown)> {
        let settings = self.settings.borrow();
        let widgets = self.widgets().into_iter().filter(|w| settings.is_shown(w.slot));
        let describe = |w: Rc<Widget>| {
            let shown = Shown { slot: w.slot, base_size: w.base_size(&settings), bounds: w.bounds() };
            (w, shown)
        };
        widgets.map(describe).collect()
    }

    /// Arranges again in a moment.
    fn settle(&self) {
        if let Some(listener) = &*self.listener.borrow() {
            // SAFETY: starts the timer, or starts it anew.
            unsafe { SetTimer(Some(listener.handle()), SETTLE_TIMER, SETTLE, None) };
        }
    }

    fn arrange(&self, force: bool) {
        self.place(|layout, shown, settings, areas| layout.update(shown, settings, areas, force));
    }

    fn dropped(&self, slot: Slot) {
        self.place(|layout, shown, settings, areas| {
            layout.dropped(slot, shown, settings, areas);
            true
        });
    }

    /// `work` moves the widgets on paper and says whether the settings have to be saved.
    fn place(&self, work: impl FnOnce(&mut LayoutManager, &mut [Shown], &mut Settings, &[Area]) -> bool) {
        let (widgets, mut shown): (Vec<_>, Vec<_>) = self.placed().into_iter().unzip();
        if widgets.iter().any(|w| w.is_dragged()) {
            return;
        }
        let areas = screens::all();
        let before: Vec<Shown> = shown.clone();
        let is_changed = work(&mut self.layout.borrow_mut(), &mut shown, &mut self.settings.borrow_mut(), &areas);
        for ((widget, before), after) in widgets.iter().zip(before).zip(shown) {
            if before.bounds != after.bounds {
                widget.place_at(after.bounds.location());
            }
        }
        if is_changed {
            (self.on_event)(Event::Save);
        }
    }
}
