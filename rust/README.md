# HotCPU in Rust

HotCPU is moving from C# to Rust in stages. Until the switch, the C# program in the folder above
is the one that ships. PawnIO stays as the driver.

| Folder | What it is | License |
| --- | --- | --- |
| `sensors` | The process that reads the hardware. Ported from LibreHardwareMonitor 0.9.6 and, for the memory modules, RAMSPDToolkit 1.4.2 and, for the disks, DiskInfoToolkit 1.1.2 | MPL-2.0; `modules/` has PawnIO's signed modules, LGPL-2.1 |
| `core` | What HotCPU does behind its windows: settings, texts, alerts, logs, costs, error reports, driver setup, updates and the readings of the sensor processes | MIT |
| `trial` | Stage 0 trial: reading settings as an updated package | MIT |
| `ui` | Windows and widgets, drawn with Direct2D and DirectWrite | MIT |
| `app` | HotCPU.exe: the running program that puts the other parts together | MIT |
| `compare` | C# program that holds the Rust parts against today's app | MIT |

## Stage 1: graphics cards

HotCPU reads the graphics cards through `hotcpu-sensors.exe gpu` when that was built
(`..\build_sensors.ps1`, which the publish scripts run). Without it, HotCPU starts itself with
`--gpu-worker` as before. This compares the two for 15 seconds; Administrator is not needed:

```powershell
cargo build --release
dotnet build compare -c Release
$compare = "compare\bin\Release\net10.0-windows10.0.19041.0\win-x64\HotCPU.RustCompare.exe"
& $compare sensors target\release\hotcpu-sensors.exe gpu
```

On purpose different from LibreHardwareMonitor 0.9.6: fans are only read, never controlled; the
Intel Arc structures follow Intel's own header, so memory temperature, voltage and bandwidth
come from the right place; NVIDIA cards whose subsystem number starts with a zero also get
Windows' engine loads.

## Stage 2: processor, memory, disks, network, battery

The same comparison, with other parts. The processor and the memory modules (part of `memory`)
need PawnIO and Administrator, the disks (`storage`) only the latter:

```powershell
& $compare sensors target\release\hotcpu-sensors.exe cpu memory storage network battery
```

On purpose different from LibreHardwareMonitor 0.9.6: without PawnIO a processor has only its
load, not a list of zeros; a connection without a speed has a utilization of 0, not "not a
number"; a battery that was changed is found again;
a memory module that stops answering loses its temperature instead of keeping the last one; the
DDR4 tWTR times include their upper bits; a disk that stops answering loses its temperature; the
health of NVMe disks behind Intel's RST driver or an ASMedia USB adapter is really read, which
DiskInfoToolkit asks for and then throws away.

HotCPU starts `hotcpu-sensors.exe motherboard cpu memory controllers storage network psu battery` next to the one for the
graphics cards when it was built. When it keeps failing, HotCPU reads these parts with
LibreHardwareMonitor again until its next start.
This runs the app's own code with and without the process, ends the process, and looks whether
the CPU temperature comes back (Administrator, about three minutes, with HotCPU closed):

```powershell
& $compare service
```

Not taken over from DiskInfoToolkit, because none of it could be tried: disks inside a RAID
(CSMI, MegaRAID, JMicron and Realtek docks), Silicon Image controllers, two-disk ASM1352R
adapters, I-O DATA's own USB command, Samsung's NVMe driver from before Windows 10, and the SCSI
miniport way for old NVIDIA and Marvell controllers. Such a disk is missing or has no health data.

## Stage 3: motherboard, fan controllers, power supplies

`motherboard` reads the monitoring chips (Nuvoton, ITE, Fintek, Winbond), the embedded controllers
of ASUS and Framework, and the BMC of servers. It needs PawnIO and Administrator. `controllers` reads
fan controllers and liquid coolers on USB (Aqua Computer, AeroCool, Arctic, MSI, NZXT, Razer) and the
Heatmaster on a serial port. `psu` reads the power supplies of Corsair and MSI. Without such a device
the answer is an empty list.

```powershell
& $compare sensors target\release\hotcpu-sensors.exe motherboard controllers psu
```

What each input is called on which motherboard is in `sensors/src/motherboard/*.txt`. A new
motherboard only needs a new section there.

On purpose different from LibreHardwareMonitor 0.9.6:

- Fans are only read, never controlled. LibreHardwareMonitor sets an NZXT GRID+ V3 to 40% when it
  starts, and an Arctic controller to 30% when it ends.
- The T-Balancer is left out. Its code there does not run on .NET 10.
- The F71808E has no "Voltage #7", because there is no such input.
- A fan that a Framework laptop does not have is left out instead of showing -1 RPM.

## Stage 4: core

`core` is not used by the C# program. It reads and writes the same settings file, so both can be
used in turns. The tests run on Linux too, except for what asks Windows itself:

```powershell
cargo test -p hotcpu-core
```

This gives both programs the same 1,500 made-up settings files, numbers, languages and readings.
It reads no hardware and changes no settings. The numbers follow Windows; on Linux .NET has other
data, so a few rare regions such as km-KH differ there:

```powershell
cargo build --release -p hotcpu-core --examples
& $compare core target\release\examples\same_as_csharp.exe
```

What both say about this computer (driver, disks, monitors, thermal zones), to
hold side by side. The first also shows a whole reading, with `target\release\hotcpu-sensors.exe`:

```powershell
cargo test -p hotcpu-core of_this_computer -- --ignored --nocapture --test-threads 1
& $compare windows
```

This downloads PawnIO's installer and checks its signature, but does not run it:

```powershell
cargo test -p hotcpu-core the_published_installer_is_accepted -- --ignored
```

On purpose different from the C# program:

- The sensors are only read by `hotcpu-sensors.exe`. When the process for everything but the
  graphics cards fails five times in ten minutes, it is tried again after ten minutes; there is no
  LibreHardwareMonitor to take over. For the same reason there is no list of libraries that crashed
  HotCPU itself (`HardwareCrashGuard`).
- Until a processor was read its name is "CPU", not the one from Windows' list of devices.
- Empty entries in the lists of the settings are dropped. An unreadable `LastUpdateCheckUtc` only
  loses its own value, not the whole file.
- The JSON log has "°" as it is and `null` for a value that is not a number.
- Error reports say "Rust" as the runtime, and the file and line instead of a stack.

## Stage 5: ui

`core/src/layout.rs` and `core/src/theme.rs` are compared together with the rest of the core. The
widgets are compared by eye: both programs draw all of them in all styles with the same values, in
the same places of one large picture.

```powershell
dotnet build compare -c Release
cargo build --release -p hotcpu-ui --examples
$compare = "compare\bin\Release\net10.0-windows10.0.19041.0\win-x64\HotCPU.RustCompare.exe"

# Theme, language and size in percent. The first one prints the DPI to give to the second one.
& $compare widgets csharp.png Dark tr-TR 150
target\release\examples\widget_sheet.exe rust.png Dark tr-TR 150 96
```

Both also run on Linux with Wine 9 (`dotnet publish -r win-x64 --self-contained true`), with other
fonts. Wine draws colors that fade out much too bright; Windows does not.

The widgets as real windows, with made-up values that change every second. Settings that are changed
on them go to the file, never to HotCPU's own:

```powershell
target\release\examples\desk.exe $env:TEMP\desk.json tr-TR
```

The icons of the notification area, in all sizes:

```powershell
& $compare icons csharp-icons.png
target\release\examples\icon_sheet.exe rust-icons.png
```

The program itself. `--trial` keeps settings and logs in that folder and lets it run next to the
installed HotCPU, and leaves the start with Windows as it is. It looks for the benchmark in the folder
`benchmark` beside it, or where a build of `..\benchmark` leaves it.

```powershell
cargo build --release -p hotcpu -p hotcpu-sensors
target\release\HotCPU.exe --trial $env:TEMP\hotcpu-trial
```

On purpose different from the C# program:

- One kind of window for all six widgets, and menus that Windows runs, so the arrow keys, the first
  letters and screen readers work in them.
- HotCPU starts while the opening animation runs, not after it.
- The color of a dial starts and ends at its edge. GDI+ starts it again there, so a thin line in the
  wrong color showed on the outside.
- All widgets have the same menu button and the same background in dark themes.
- Values that are missing look the same in every style: "--%", "-- GHz", "-- W".
- Text that is too long ends with "…" everywhere, and before the menu button.
- Settings consists of controls of Windows, so the keyboard and screen readers work in all of it: Tab
  also reaches the pages, the themes and the widget styles. The list of fonts jumps to the first
  letters that are typed instead of getting shorter.
- Sensors that are chosen for the icons or the log stay chosen when they are missing at the moment
  that Settings is saved.
- Benchmark: what a button does and how an upload went is a line below the buttons, not a hint that
  only shows under the mouse. "Clear" also deletes the last result, which came back at the next start.
  Saving the name on the leaderboard does not save a theme that is only being tried.
- Texts are about 3% narrower: GDI+ adds a little space between all letters.

## Stage 6: package

`package.ps1` builds everything and packs it for the Store, without Visual Studio and .NET. With
`-Trial` it registers the same files as an app of its own, "HotCPU (Rust trial)", with its own
settings. The version is the one in `app/Cargo.toml`. Sensor reports as text, which
`HotCPU.exe --report-sensors` wrote, come from `hotcpu-sensors.exe`.

## Stage 0 trials

Run these from this folder on Windows. The first one needs PawnIO and a terminal that runs as
Administrator.

```powershell
cargo build --release
dotnet build compare -c Release
$compare = "compare\bin\Release\net10.0-windows10.0.19041.0\win-x64\HotCPU.RustCompare.exe"

# 1. CPU temperature and power, next to LibreHardwareMonitor's (Administrator)
& $compare sensors target\release\hotcpu-sensors.exe cpu

# 2. An update from a C# package to a Rust package
.\trial-package.ps1
```
