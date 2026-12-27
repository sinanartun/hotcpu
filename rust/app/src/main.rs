//! HotCPU: temperatures next to the clock and on the desktop.
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod inbox;
#[cfg(windows)]
mod process;
#[cfg(windows)]
mod settings;
mod setup;
mod start;

#[cfg(windows)]
fn main() {
    start::run();
}

#[cfg(not(windows))]
fn main() {}
