# HotCPU in Rust

HotCPU was written in C# until 1.15. This is the program from 1.16 on; the benchmark is in
`../benchmark`. PawnIO is the driver. The last C# code is in git before the commit that removed it.

| Folder | What it is | License |
| --- | --- | --- |
| `sensors` | `hotcpu-sensors.exe`, the process that reads the hardware. Ported from LibreHardwareMonitor 0.9.6 and, for the memory modules, RAMSPDToolkit 1.4.2 and, for the disks, DiskInfoToolkit 1.1.2 | MPL-2.0; `modules/` has PawnIO's signed modules, LGPL-2.1 |
| `core` | What HotCPU does behind its windows: settings, texts, alerts, logs, costs, error reports, driver setup, updates and the readings of the sensor processes | MIT |
| `ui` | Windows and widgets, drawn with Direct2D and DirectWrite | MIT |
| `app` | HotCPU.exe: the running program that puts the other parts together | MIT |

The texts of the 50 languages are in `../Resources` and become part of the program when it is built.

## Build and test

```powershell
cargo test
cargo build --release -p hotcpu -p hotcpu-sensors
target\release\HotCPU.exe --trial $env:TEMP\hotcpu-trial
```

`--trial` keeps settings and logs in that folder and lets it run next to the installed HotCPU, and
leaves the start with Windows as it is. It looks for the benchmark in the folder `benchmark` beside it,
or where a build of `..\benchmark` leaves it.

The tests of `core` and `sensors` run on Linux too, except for what asks Windows itself. These need
Windows, a network connection, or a look at what they print:

```powershell
# What HotCPU finds on this computer: driver, disks, monitors, thermal zones, a whole reading
cargo test -p hotcpu-core of_this_computer -- --ignored --nocapture --test-threads 1

# Downloads PawnIO's installer and checks its signature, but does not run it
cargo test -p hotcpu-core the_published_installer_is_accepted -- --ignored
```

To look at the drawing without starting HotCPU:

```powershell
cargo build --release -p hotcpu-ui --examples

# All widgets in all styles in one picture: theme, language, size in percent, DPI
target\release\examples\widget_sheet.exe widgets.png Dark tr-TR 150 96
# The icons of the notification area in all sizes
target\release\examples\icon_sheet.exe icons.png
# The widgets as real windows, with made-up values. Their settings go to the file, never to HotCPU's own.
target\release\examples\desk.exe $env:TEMP\desk.json tr-TR
```

It also runs under Wine 9 on Linux, with other fonts. Wine draws colors that fade out much too bright.

## Package

`package.ps1` builds everything and packs it for the Store. It needs Rust and the Windows SDK. With
`-Trial` it registers the same files as an app of its own, "HotCPU (Rust trial)", with its own
settings; Windows runs it from `target\package\trial`, so keep that folder. The version is the one in
`app/Cargo.toml`; give `../benchmark/Cargo.toml` the same.

## Sensors

HotCPU starts `hotcpu-sensors.exe` twice, once for the graphics cards and once for the rest, so that
a crash inside a driver library does not close HotCPU. When HotCPU itself crashes after more than a
minute, for example because Windows ran out of memory, they start it again. The process answers
every line on its input with one line of JSON, with the parts that its arguments name, for example
`"" | hotcpu-sensors.exe gpu network`:

| Part | Needs |
| --- | --- |
| `gpu`, `network`, `battery`, `controllers`, `psu` | nothing |
| `storage` | Administrator |
| `cpu`, `memory` (temperatures and timings of the modules), `motherboard` | PawnIO and Administrator |

What each input is called on which motherboard is in `sensors/src/motherboard/*.txt`. A new
motherboard only needs a new section there.

The identifiers of the sensors are the ones of LibreHardwareMonitor and must stay: the settings of the
users name their sensors by them.

On purpose different from LibreHardwareMonitor 0.9.6:

- Fans are only read, never controlled. LibreHardwareMonitor sets an NZXT GRID+ V3 to 40% when it
  starts, and an Arctic controller to 30% when it ends.
- The Intel Arc structures follow Intel's own header, so memory temperature, voltage and bandwidth
  come from the right place. NVIDIA cards whose subsystem number starts with a zero also get Windows'
  engine loads.
- Without PawnIO a processor has only its load, not a list of zeros.
- A connection without a speed has a utilization of 0, not "not a number".
- A battery that was changed is found again.
- A memory module or a disk that stops answering loses its temperature instead of keeping the last
  one. The DDR4 tWTR times include their upper bits.
- The health of NVMe disks behind Intel's RST driver or an ASMedia USB adapter is really read, which
  DiskInfoToolkit asks for and then throws away.
- The T-Balancer is left out.
- The F71808E has no "Voltage #7", because there is no such input.
- A fan that a Framework laptop does not have is left out instead of showing -1 RPM.

Not taken over from DiskInfoToolkit, because none of it could be tried: disks inside a RAID
(CSMI, MegaRAID, JMicron and Realtek docks), Silicon Image controllers, two-disk ASM1352R
adapters, I-O DATA's own USB command, Samsung's NVMe driver from before Windows 10, and the SCSI
miniport way for old NVIDIA and Marvell controllers. Such a disk is missing or has no health data.

## Different from 1.15 and older

- When the process for everything but the graphics cards fails five times in ten minutes, it is tried
  again after ten minutes. There is no list of libraries that crashed HotCPU itself, because none runs
  inside it.
- With a graphics card and graphics inside the processor, the widget and the hint of the tray icon show
  the card, not whichever comes first.
- Until a processor was read its name is "CPU", not the one from Windows' list of devices.
- Settings and a benchmark history that another program is using at the moment are tried again for a
  short time and, when they still cannot be read, not written over (`core/src/files.rs`).
- Empty entries in the lists of the settings are dropped. An unreadable `LastUpdateCheckUtc` only
  loses its own value, not the whole file.
- The JSON log has "°" as it is and `null` for a value that is not a number.
- Error reports say "Rust" as the runtime, and the file and line instead of a stack.
- Sensor reports, which `HotCPU.exe --report-sensors` wrote, now come from `hotcpu-sensors.exe`, as JSON.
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
- The list of the tray icons starts with the CPU temperature, checked as long as nothing was chosen,
  which was shown without being in the list. Another sensor now adds an icon instead of taking its
  place, and the last checked row cannot be unchecked.
- The page of the tray icons shows with a small animation what it is for, and how to drag an icon out
  of the hidden ones. It stands still when animations are off in Windows.
- Picking a currency fills in what a household normally pays there for one kWh; the list with its
  sources is in `core/src/currency.rs`. A saved price is only changed when another currency is picked.
  Yen and yuan, and the three crowns, are entries of their own. A price may be up to 100,000, not 1,000.
- Benchmark: what a button does and how an upload went is a line below the buttons, not a hint that
  only shows under the mouse. "Clear" also deletes the last result, which came back at the next start.
  Saving the name on the leaderboard does not save a theme that is only being tried.
- Texts are about 3% narrower: GDI+ adds a little space between all letters.
