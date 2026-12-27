# Tech Stack

## Main Application
- Language: Rust (edition 2024), in `rust/`
- Windows API: the `windows` crate; drawing with Direct2D and DirectWrite, controls of Windows
- Sensors: ported from LibreHardwareMonitor; PawnIO driver for the CPU, memory modules and motherboard

## Benchmark Tool
- Language: Rust (edition 2021)
- GUI: egui/eframe 0.26.2
- Located in `benchmark/`, produces `hotcpu-benchmark.exe`

## Website
- Static site in `website/` using Vite 7.x
- Plain HTML/JS (no framework)

## Common Commands

```
cargo test                                          # in rust/
cargo build --release -p hotcpu -p hotcpu-sensors   # in rust/
cargo build --release                               # in benchmark/
.\rust\package.ps1                                  # Store package in rust\target\package
npm run dev                                         # in website/
```
