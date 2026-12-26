//! What HotCPU does behind its windows. Everything here follows the C# program, whose settings
//! file and logs it shares until the switch.

pub mod alerts;
pub mod backup;
pub mod errors;
pub mod folders;
pub mod hotkey;
pub mod log;
pub mod number;
pub mod power;
pub mod reading;
pub mod sensor_log;
pub mod settings;
pub mod temperature;
#[cfg(test)]
mod testing;
pub mod text;
pub mod texts;
pub mod time;
pub mod widgets;
