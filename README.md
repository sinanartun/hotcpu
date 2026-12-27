# HotCPU

<p align="center">
  <img src="Images/AppIcon.png" alt="HotCPU and CPU Temperature Monitor" width="128" height="128" />
</p>

**HotCPU** is a lightweight, system-tray-based utility designed to monitor and display real-time temperature data for your computer's hardware. Written in Rust, it provides a non-intrusive way to keep track of your system's thermal performance.

## 🚀 Features

*   **System Tray Integration**: Runs quietly in the background, accessible via the system tray.
*   **Comprehensive Monitoring**: Tracks temperatures for:
    *   **CPU** (Package, Cores, CCDs)
    *   **GPU** (NVIDIA, AMD and Intel)
    *   **Motherboard** & VRMs
    *   **Storage** (NVMe, SSD, HDD)
    *   **Network**, **Memory**, **PSU**, and **Batteries**
*   **Real-time Alerts**: Tray icon color changes based on customizable temperature thresholds (Cool, Warm, Hot, Critical).
*   **Temperature Alert**: Optional notification and sound when the CPU or GPU stays at its critical limit.
*   **Desktop Widgets**: CPU, GPU, session cost, RAM, network and disk, in 15 styles. They can let clicks through, and a shortcut hides or shows them all.
*   **Settings Backup**: Save your settings to a file and load them on another PC.
*   **Detailed Insights**: Hover over or click the tray icon for a detailed summary of all sensors.
*   **Small and light**: A few MB of native code, without a runtime to install. The sensor code is ported from [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor).

## 🛠️ Getting Started

### Prerequisites

*   Windows 10/11
*   To build it: [Rust](https://rustup.rs) with the Visual C++ build tools

### Installation

1.  **Clone the repository:**
    ```bash
    git clone https://github.com/sinanartun/hotcpu.git
    cd hotcpu
    ```

2.  **Build the project:**
    ```bash
    cd rust
    cargo build --release -p hotcpu -p hotcpu-sensors
    ```

3.  **Run:**
    Run `rust/target/release/HotCPU.exe`. For the benchmark, also run `cargo build --release` in the folder `benchmark`. More is in [rust/README.md](rust/README.md).

> **Note:** Administrator privileges may be required to access certain hardware sensors.

## ⚙️ Configuration

HotCPU allows you to customize temperature thresholds and refresh intervals. These settings are managed via the settings dialog (accessible from the tray context menu).

## 🌡️ CPU temperature on AMD Ryzen (PawnIO driver)

Reading Ryzen (and some Intel) CPU temperatures needs the free
[PawnIO](https://github.com/namazso/PawnIO.Setup) kernel driver. When it is missing, HotCPU
opens a setup window once and offers to install it. You can open the window again from the tray
menu, from Settings > Temperature, or by clicking the CPU widget while it shows `--`.

Nothing is downloaded until you choose **Install**. HotCPU then reopens as Administrator, which
needs one approval in Windows, downloads the installer, checks its SHA-256 against the GitHub
release and its digital signature, installs the driver and shows the CPU temperature.

HotCPU installs PawnIO in its default (restricted) mode, where only Administrator processes
can use the driver. When PawnIO is restricted and HotCPU runs without admin rights, HotCPU
asks once at startup to restart as Administrator. It never asks at Windows sign-in, and if you
decline it stops asking; you can still use **Restart as Administrator** from the tray menu or the setup window.

## 🧩 Technologies Used

*   **Language**: Rust
*   **Windows and widgets**: Win32, Direct2D and DirectWrite
*   **Hardware Access**:
    *   Sensor code ported from LibreHardwareMonitor, in a process of its own
    *   PawnIO driver (optional, for AMD Ryzen / Intel CPU temperature)

## 📄 License

HotCPU's source code is licensed under the [MIT License](LICENSE). The sensor process in `rust/sensors` is under the [Mozilla Public License 2.0](rust/sensors/LICENSE). Third-party music for Microsoft Store trailers has [separate licensing terms](store/trailer/licenses/README.md).

---

<p align="center">
  Made with ❤️ by Sinan Artun
</p>
