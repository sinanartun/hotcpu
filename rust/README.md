# HotCPU in Rust

HotCPU is moving from C# to Rust in stages. Until the switch, the C# program in the folder above
is the one that ships. PawnIO stays as the driver.

| Folder | What it is | License |
| --- | --- | --- |
| `sensors` | The process that reads the hardware. Ported from LibreHardwareMonitor 0.9.6 and, for the memory modules, RAMSPDToolkit 1.4.2 and, for the disks, DiskInfoToolkit 1.1.2 | MPL-2.0; `modules/` has PawnIO's signed modules, LGPL-2.1 |
| `trial` | Stage 0 trials: drawing a widget, reading settings as an updated package | MIT |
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

## Stage 0 trials

Run these from this folder on Windows. The first one needs PawnIO and a terminal that runs as
Administrator.

```powershell
cargo build --release
dotnet build compare -c Release
$compare = "compare\bin\Release\net10.0-windows10.0.19041.0\win-x64\HotCPU.RustCompare.exe"

# 1. CPU temperature and power, next to LibreHardwareMonitor's (Administrator)
& $compare sensors target\release\hotcpu-sensors.exe cpu

# 2. The memory widget in 29 languages, by both programs, and a search for missing letters
& $compare widgets csharp.png
target\release\hotcpu-trial.exe widgets rust.png
target\release\hotcpu-trial.exe glyphs

# 3. An update from a C# package to a Rust package
.\trial-package.ps1
```
