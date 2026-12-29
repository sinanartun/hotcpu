//! What the desktop widgets look like: six widgets in fifteen styles.

mod bento;
mod device;
mod metric;
mod parts;

use hotcpu_core::disks::Disk;
use hotcpu_core::metrics::{Memory, Session};
use hotcpu_core::power::Snapshot;
use hotcpu_core::temperature::Unit;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::Theme;
use hotcpu_core::widgets::{DeviceMetrics, Slot, Style};

use crate::canvas::{Canvas, Rect};

/// The same for all widgets.
pub struct Look<'a> {
    pub style: Style,
    pub theme: &'a Theme,
    pub texts: &'a Texts,
    pub unit: Unit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuButton {
    /// In the preview in Settings.
    Hidden,
    Normal,
    Hovered,
}

/// The bars and dials move smoothly to a new value, so for a moment they show another one than the
/// numbers do.
pub enum Content<'a> {
    Device(Device<'a>),
    Cost {
        snapshot: &'a Snapshot,
        bar_watts: f32,
    },
    Memory {
        memory: &'a Memory,
        history: &'a [f32],
        bar_percent: f32,
    },
    Network(&'a Session),
    /// Nothing until the first look at the disks.
    Disk(Option<&'a Disk>),
}

/// A processor or graphics card.
pub struct Device<'a> {
    pub slot: Slot,
    /// Nothing until the first reading.
    pub metrics: Option<&'a DeviceMetrics>,
    pub history: &'a [f32],
    pub bar_celsius: Option<f32>,
    pub bar_load: Option<f32>,
    /// Full scale of the bars for clock and power.
    pub max_megahertz: f32,
    pub max_watts: f32,
    pub power_percent: Option<f32>,
}

impl Content<'_> {
    pub fn slot(&self) -> Slot {
        match self {
            Content::Device(device) => device.slot,
            Content::Cost { .. } => Slot::Cost,
            Content::Memory { .. } => Slot::Ram,
            Content::Network(_) => Slot::Network,
            Content::Disk(_) => Slot::Disk,
        }
    }
}

/// In widget coordinates.
pub fn menu_button(size: Rect) -> Rect {
    Rect::new(size.w - 26.0, 6.0, 20.0, 20.0)
}

pub fn draw(c: &Canvas, look: &Look, content: &Content, menu: MenuButton) {
    let size = look.style.base_size(content.slot());
    let area = Rect::new(0.0, 0.0, size.width as f32, size.height as f32);
    c.set_language(look.texts.language, false);
    parts::background(c, look.theme, area);
    parts::frame(c, look.theme, area);
    match (content, look.style) {
        (Content::Device(device), _) => device::draw(c, look, device, area),
        (Content::Cost { snapshot, bar_watts }, Style::Bento) => bento::cost(c, look, snapshot, *bar_watts, area),
        (Content::Memory { memory, history, bar_percent }, Style::Bento) => {
            bento::memory(c, look, memory, history, *bar_percent, area);
        }
        (Content::Network(session), Style::Bento) => bento::network(c, look, session, area),
        (Content::Disk(disk), Style::Bento) => bento::disk(c, look, *disk, area),
        _ => metric::draw(c, look, &metric::Values::of(content, look), area),
    }
    if menu != MenuButton::Hidden {
        parts::menu_button(c, look.theme, menu_button(area), menu == MenuButton::Hovered);
    }
}
