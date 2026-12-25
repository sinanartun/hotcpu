# HotCPU

<p align="center">
  <img src="Images/AppIcon.png" alt="HotCPU and CPU Temperature Monitor" width="128" height="128" />
</p>

**HotCPU** is a lightweight, system-tray-based utility designed to monitor and display real-time temperature data for your computer's hardware. Built with .NET 10 and Windows Forms, it provides a non-intrusive way to keep track of your system's thermal performance.

## 🚀 Features

*   **System Tray Integration**: Runs quietly in the background, accessible via the system tray.
*   **Comprehensive Monitoring**: Tracks temperatures for:
    *   **CPU** (Package, Cores, CCDs)
    *   **GPU** (NVIDIA via NvAPI & others via LibreHardwareMonitor)
    *   **Motherboard** & VRMs
    *   **Storage** (NVMe, SSD, HDD)
    *   **Network**, **Memory**, **PSU**, and **Batteries**
*   **Real-time Alerts**: Tray icon color changes based on customizable temperature thresholds (Cool, Warm, Hot, Critical).
*   **Temperature Alert**: Optional notification and sound when the CPU or GPU stays at its critical limit.
*   **Desktop Widgets**: CPU, GPU, session cost, RAM, network and disk, in 15 styles. They can let clicks through, and a shortcut hides or shows them all.
*   **Settings Backup**: Save your settings to a file and load them on another PC.
*   **Detailed Insights**: Hover over or click the tray icon for a detailed summary of all sensors.
*   **Modern Tech Stack**: Utilizes [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) and [NvAPIWrapper](https://github.com/falahati/NvAPIWrapper) for accurate hardware readings.

## 🛠️ Getting Started

### Prerequisites

*   Windows 10/11
*   .NET 10 Runtime (if running the portable version)

### Installation

1.  **Clone the repository:**
    ```bash
    git clone https://github.com/sinanartun/hotcpu.git
    cd hotcpu
    ```

2.  **Build the project:**
    You can use Visual Studio 2022 or the .NET CLI:
    ```bash
    dotnet build -c Release
    ```

3.  **Run:**
    Locate the executable in `bin/Release/net10.0-windows10.0.19041.0/win-x64/` and run `hotcpu.exe`.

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

*   **Language**: C# 12
*   **Framework**: .NET 10.0 (Windows Forms)
*   **Hardware Access**:
    *   `LibreHardwareMonitorLib`
    *   PawnIO driver (optional, for AMD Ryzen / Intel CPU temperature)

## 📄 License

HotCPU's source code is licensed under the [MIT License](LICENSE). Third-party music for Microsoft Store trailers has [separate licensing terms](store/trailer/licenses/README.md).

---

<p align="center">
  Made with ❤️ by Sinan Artun
</p>
