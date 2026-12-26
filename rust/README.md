# HotCPU in Rust

HotCPU is moving from C# to Rust in stages. Until the switch, the C# program in the folder above
is the one that ships. PawnIO stays as the driver.

| Folder | What it is | License |
| --- | --- | --- |
| `sensors` | The process that reads the hardware. Ported from LibreHardwareMonitor 0.9.6 | MPL-2.0; `modules/` has PawnIO's signed modules, LGPL-2.1 |
| `trial` | Stage 0 trials: drawing a widget, reading settings as an updated package | MIT |
| `compare` | C# program that holds the Rust parts against today's app | MIT |

## Stage 0 trials

Run these from this folder on Windows. The first one needs PawnIO and a terminal that runs as
Administrator.

```powershell
cargo build --release
dotnet build compare -c Release
$compare = "compare\bin\Release\net10.0-windows10.0.19041.0\win-x64\HotCPU.RustCompare.exe"

# 1. CPU temperature and power, next to LibreHardwareMonitor's
& $compare sensors target\release\hotcpu-sensors.exe

# 2. The memory widget in 29 languages, by both programs, and a search for missing letters
& $compare widgets csharp.png
target\release\hotcpu-trial.exe widgets rust.png
target\release\hotcpu-trial.exe glyphs

# 3. An update from a C# package to a Rust package
.\trial-package.ps1
```
