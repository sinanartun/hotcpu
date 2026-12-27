//! What HotCPU does behind its windows. Everything here follows the C# program, whose settings
//! file and logs it shares until the switch.

pub mod alerts;
pub mod backup;
// The parts that ask Windows are what uses most of it.
#[cfg_attr(not(windows), allow(dead_code, unused_imports))]
pub mod benchmark;
pub mod currency;
pub mod disks;
pub mod driver;
pub mod errors;
pub mod files;
pub mod folders;
pub mod hotkey;
#[cfg(windows)]
pub mod http;
pub mod layout;
pub mod log;
pub mod metrics;
pub mod monitor;
pub mod monitors;
pub mod number;
pub mod power;
pub mod reading;
pub mod sensor_log;
pub mod settings;
#[cfg(windows)]
pub mod startup;
pub mod temperature;
#[cfg(test)]
mod testing;
pub mod text;
pub mod texts;
pub mod theme;
pub mod time;
pub mod tray;
pub mod update;
pub mod widgets;
pub mod worker;
#[cfg(windows)]
pub mod zones;
