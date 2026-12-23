using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;

namespace HotCPU
{
    /// <summary>
    /// Application settings with JSON persistence.
    /// </summary>
    internal class AppSettings
    {
        /// <summary>The settings file. Only tests change it.</summary>
        internal static string SettingsPath { get; set; } = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "HotCPU", "settings.json");

        private static readonly JsonSerializerOptions _jsonOptions = new() { WriteIndented = true };

        // Settings properties
        public int RefreshIntervalMs { get; set; } = 1000;
        /// <summary>Range of the threshold inputs in Settings (°C).</summary>
        public const int MinThreshold = 30;
        public const int MaxThreshold = 99;

        // CPU limits, also used for sensors that are neither CPU nor GPU. Always
        // in °C; fractions come from limits that were typed in °F.
        public double WarmThreshold { get; set; } = 55;
        public double HotThreshold { get; set; } = 65;
        public double CriticalThreshold { get; set; } = 78;

        // GPU limits. Null in files from versions that had one set for both;
        // Sanitize then copies the CPU values, so nothing changes on update.
        public double? GpuWarmThreshold { get; set; }
        public double? GpuHotThreshold { get; set; }
        public double? GpuCriticalThreshold { get; set; }

        internal TemperatureLimits CpuLimits
        {
            get => new(WarmThreshold, HotThreshold, CriticalThreshold);
            set => (WarmThreshold, HotThreshold, CriticalThreshold) = (value.Warm, value.Hot, value.Critical);
        }

        internal TemperatureLimits GpuLimits
        {
            get => new(GpuWarmThreshold ?? WarmThreshold, GpuHotThreshold ?? HotThreshold, GpuCriticalThreshold ?? CriticalThreshold);
            set => (GpuWarmThreshold, GpuHotThreshold, GpuCriticalThreshold) = (value.Warm, value.Hot, value.Critical);
        }

        /// <summary>Limits for a <see cref="HardwareTemps.Type"/> such as "Cpu" or "GpuNvidia".</summary>
        internal TemperatureLimits LimitsFor(string? hardwareType) =>
            hardwareType?.Contains("Gpu", StringComparison.OrdinalIgnoreCase) == true ? GpuLimits : CpuLimits;

        /// <summary>Settings for a first start. GPUs normally run hotter than CPUs.</summary>
        internal static AppSettings CreateDefault() => new()
        {
            GpuLimits = new(60, 75, 85),
            UseFahrenheit = TemperatureFormat.IsFahrenheitRegion(System.Globalization.RegionInfo.CurrentRegion),
        };

        /// <summary>Show temperatures in °F. Only the display: every stored temperature is in °C.</summary>
        public bool UseFahrenheit { get; set; } = false;

        // Notification when the CPU or a GPU stays critical
        public const int MinAlertSeconds = 5;
        public const int MaxAlertSeconds = 600;
        public bool TemperatureAlertEnabled { get; set; } = false;
        public int TemperatureAlertSeconds { get; set; } = 30;
        public bool TemperatureAlertSound { get; set; } = false;
        public bool StartWithWindows { get; set; } = false;
        public int FontSize { get; set; } = 14;
        public bool ShowTrayIconTemperature { get; set; } = true;
        public string TrayFontFamily { get; set; } = "Segoe UI"; // Default font
        public int TrayFontStyle { get; set; } = 0; // 0=Regular, 1=Bold, 2=Italic, etc.
        public string ThemeMode { get; set; } = "Auto"; // Auto, Light, Dark
        public int LightTextColor { get; set; } = unchecked((int)0xFF000000); // Black
        public int DarkTextColor { get; set; } = unchecked((int)0xFFFFFFFF); // White
        public List<string> TraySensorIds { get; set; } = new();
        public string? Language { get; set; }

        // Benchmark / leaderboard (Rust hotcpu-benchmark.exe)
        // Leave BenchmarkUploadUrl empty until the remote site is ready.
        public string BenchmarkUploadUrl { get; set; } = "";
        public string BenchmarkDisplayName { get; set; } = "";

        // Logging settings
        public bool LogEnabled { get; set; } = false;
        public string LogPath { get; set; } = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "hotcpu", "HotCPU_Log.csv");
        public int LogIntervalSeconds { get; set; } = 5;
        public string LogFormat { get; set; } = "CSV"; // CSV, JSON, TXT
        public List<string> LogSensorIds { get; set; } = new();
        public bool LogAverage { get; set; } = false;
        public bool LogMin { get; set; } = false;
        public bool LogMax { get; set; } = false;

        // Color settings (stored as ARGB integers for JSON serialization)
        public int CoolColor { get; set; } = unchecked((int)0xFF00FFFF);  // Cyan
        public int WarmColor { get; set; } = unchecked((int)0xFF00FF00);  // Green
        public int HotColor { get; set; } = unchecked((int)0xFFFFA500);   // Orange
        public int CriticalColor { get; set; } = unchecked((int)0xFFFF0000); // Red

        public bool UseGradientColors { get; set; } = true;  // Default to gradients enabled

        // Graph Scaling Settings
        public int CpuTdp { get; set; } = 125; // Watts
        public int CpuBaseClock { get; set; } = 3500; // MHz
        public int CpuBoostClock { get; set; } = 5500; // MHz

        // Desktop Gadget / Widget Settings
        public bool ShowCpuWidget { get; set; } = false;
        // Widget positions are null until the user drags a widget. Negative
        // values are valid (monitors left of / above the primary display).
        public int? CpuWidgetX { get; set; }
        public int? CpuWidgetY { get; set; }
        public bool ShowGpuWidget { get; set; } = false;
        public int? GpuWidgetX { get; set; }
        public int? GpuWidgetY { get; set; }
        public bool ShowCostWidget { get; set; } = false;
        public int? CostWidgetX { get; set; }
        public int? CostWidgetY { get; set; }
        public bool ShowRamWidget { get; set; } = false;
        public int? RamWidgetX { get; set; }
        public int? RamWidgetY { get; set; }
        public bool ShowNetworkWidget { get; set; } = false;
        public int? NetworkWidgetX { get; set; }
        public int? NetworkWidgetY { get; set; }
        public bool ShowDiskWidget { get; set; } = false;
        public int? DiskWidgetX { get; set; }
        public int? DiskWidgetY { get; set; }
        /// <summary><see cref="DiskSnapshot.Id"/> of the disk to show; null for the Windows disk.</summary>
        public string? DiskWidgetDiskId { get; set; }
        public double ElectricityRatePerKwh { get; set; } = 0.15;
        public string CurrencySymbol { get; set; } = "$";
        public int PsuEfficiencyPercent { get; set; } = 91;
        public int BaseSystemOverheadWatts { get; set; } = 40;
        /// <summary>
        /// Per-monitor draw, keyed by <see cref="Helpers.ConnectedMonitor.Id"/>.
        /// Entries for monitors that are not connected are kept but not counted.
        /// </summary>
        public List<MonitorPowerEntry> Monitors { get; set; } = new();
        public bool WidgetTopMost { get; set; } = false;
        public bool WidgetLocked { get; set; } = false;
        /// <summary>Widgets ignore the mouse; clicks reach the window behind.</summary>
        public bool WidgetClickThrough { get; set; } = false;
        /// <summary>Shortcut that hides or shows all widgets, such as "Ctrl+Alt+H". Empty when off.</summary>
        public string WidgetHotkey { get; set; } = "";
        public double WidgetOpacity { get; set; } = 0.94;
        /// <summary>Range of the widget size in Settings (percent).</summary>
        public const int MinWidgetScale = 75;
        public const int MaxWidgetScale = 200;

        /// <summary>Size of all desktop widgets, on top of the Windows display scaling.</summary>
        public int WidgetScalePercent { get; set; } = 100;
        internal float WidgetScale => WidgetScalePercent / 100f;
        public string WidgetStyle { get; set; } = "Bento"; // Bento, Compact, Gauge, Minimal, Terminal, Editorial
        public bool EnableWidgetAnimations { get; set; } = true;
        public bool PauseWidgetsInFullscreen { get; set; } = true;

        /// <summary>
        /// Ask for Administrator rights at startup when PawnIO is in restricted
        /// mode. Turned off when the user declines the UAC prompt, so it isn't
        /// shown on every launch; "Restart as Administrator" turns it back on.
        /// </summary>
        public bool AutoElevateAtStartup { get; set; } = true;

        /// <summary>The setup window for the CPU temperature opened by itself once; it does not do that again.</summary>
        public bool DriverSetupOffered { get; set; } = false;

        /// <summary>Look once a day for a newer version in the Microsoft Store (see <see cref="UpdateReminder"/>).</summary>
        public bool CheckForUpdates { get; set; } = true;
        /// <summary>The last check that the Store answered.</summary>
        public DateTime? LastUpdateCheckUtc { get; set; }
        /// <summary>The newer version that the user was told about; the window does not come again for it.</summary>
        public string? OfferedUpdate { get; set; }

        public System.Drawing.Color GetCoolColorValue() => System.Drawing.Color.FromArgb(CoolColor);
        public System.Drawing.Color GetWarmColorValue() => System.Drawing.Color.FromArgb(WarmColor);
        public System.Drawing.Color GetHotColorValue() => System.Drawing.Color.FromArgb(HotColor);
        public System.Drawing.Color GetCriticalColorValue() => System.Drawing.Color.FromArgb(CriticalColor);
        public System.Drawing.Color GetLightTextColorValue() => System.Drawing.Color.FromArgb(LightTextColor);
        public System.Drawing.Color GetDarkTextColorValue() => System.Drawing.Color.FromArgb(DarkTextColor);

        public void SetCoolColor(System.Drawing.Color c) => CoolColor = c.ToArgb();
        public void SetWarmColor(System.Drawing.Color c) => WarmColor = c.ToArgb();
        public void SetHotColor(System.Drawing.Color c) => HotColor = c.ToArgb();
        public void SetCriticalColor(System.Drawing.Color c) => CriticalColor = c.ToArgb();
        public void SetLightTextColor(System.Drawing.Color c) => LightTextColor = c.ToArgb();
        public void SetDarkTextColor(System.Drawing.Color c) => DarkTextColor = c.ToArgb();

        public static AppSettings Load() => Load(SettingsPath);

        /// <summary>
        /// Load settings from the specified path. Exposed for testing and for future
        /// multi-profile scenarios. Invalid or corrupt files yield default settings.
        /// </summary>
        internal static AppSettings Load(string path)
        {
            AppSettings settings = CreateDefault();
            try
            {
                if (File.Exists(path))
                {
                    var json = File.ReadAllText(path);
                    if (!string.IsNullOrWhiteSpace(json))
                    {
                        var loaded = JsonSerializer.Deserialize<AppSettings>(json);
                        if (loaded != null) settings = loaded;
                    }
                }
            }
            catch (Exception ex)
            {
                // Fall through to defaults — never throw on settings load.
                DebugLog.Error("Settings", $"Loading settings from {path} failed; using defaults", ex);
                settings = CreateDefault();
            }

            settings.Sanitize();
            return settings;
        }

        public void Save() => Save(SettingsPath);

        /// <summary>
        /// Atomic save: write to a temp file, then replace the destination.
        /// Prevents corruption when the process is terminated mid-write.
        /// </summary>
        internal void Save(string path)
        {
            try
            {
                Sanitize();

                var dir = Path.GetDirectoryName(path);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    Directory.CreateDirectory(dir);

                var json = JsonSerializer.Serialize(this, _jsonOptions);

                // Write to sibling temp file first, then atomically replace.
                var tempPath = path + ".tmp";
                File.WriteAllText(tempPath, json);

                if (File.Exists(path))
                {
                    // File.Replace is atomic on NTFS; falls back to copy+delete otherwise.
                    try
                    {
                        File.Replace(tempPath, path, destinationBackupFileName: null);
                    }
                    catch
                    {
                        File.Copy(tempPath, path, overwrite: true);
                        try { File.Delete(tempPath); } catch { }
                    }
                }
                else
                {
                    File.Move(tempPath, path);
                }
            }
            catch (Exception ex)
            {
                // Saving settings must never crash the app, but leave a trace.
                DebugLog.Error("Settings", $"Saving settings to {path} failed", ex);
            }
        }

        /// <summary>
        /// Repair invalid or out-of-range values and replace any nullified
        /// collections that came from external (possibly hand-edited) JSON.
        /// </summary>
        internal void Sanitize()
        {
            // Null collections can appear when JSON explicitly stores "null" or when
            // a future migration drops a property. Default to empty so callers can
            // safely iterate/mutate.
            TraySensorIds ??= new List<string>();
            LogSensorIds ??= new List<string>();

            // Strings that feed into formatting / platform APIs must not be null.
            if (string.IsNullOrWhiteSpace(TrayFontFamily)) TrayFontFamily = "Segoe UI";
            if (string.IsNullOrWhiteSpace(ThemeMode)) ThemeMode = "Auto";
            BenchmarkUploadUrl ??= "";
            BenchmarkDisplayName ??= "";
            // Soft cap so a corrupted settings file can't build a huge CLI string.
            if (BenchmarkDisplayName.Length > 64)
                BenchmarkDisplayName = BenchmarkDisplayName.Substring(0, 64);
            if (BenchmarkUploadUrl.Length > 2048)
                BenchmarkUploadUrl = BenchmarkUploadUrl.Substring(0, 2048);

            if (string.IsNullOrWhiteSpace(LogFormat))
            {
                LogFormat = "CSV";
            }
            else
            {
                var trimmed = LogFormat.Trim().ToUpperInvariant();
                LogFormat = (trimmed == "CSV" || trimmed == "JSON" || trimmed == "TXT") ? trimmed : "CSV";
            }

            if (string.IsNullOrWhiteSpace(LogPath))
            {
                LogPath = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),
                    "hotcpu", "HotCPU_Log.csv");
            }

            // Clamp numeric settings. A tampered file should never cause a
            // divide-by-zero, a 0ms timer, or a disabled UI.
            if (RefreshIntervalMs < 250) RefreshIntervalMs = 250;
            if (RefreshIntervalMs > 60_000) RefreshIntervalMs = 60_000;

            if (LogIntervalSeconds < 1) LogIntervalSeconds = 1;
            if (LogIntervalSeconds > 86_400) LogIntervalSeconds = 86_400;

            if (FontSize < 6) FontSize = 6;
            if (FontSize > 72) FontSize = 72;

            // Older builds stored (-1, -1) for "no saved position".
            if (CpuWidgetX == -1 && CpuWidgetY == -1) { CpuWidgetX = null; CpuWidgetY = null; }
            if (GpuWidgetX == -1 && GpuWidgetY == -1) { GpuWidgetX = null; GpuWidgetY = null; }
            if (CostWidgetX == -1 && CostWidgetY == -1) { CostWidgetX = null; CostWidgetY = null; }

            if (double.IsNaN(WidgetOpacity) || double.IsInfinity(WidgetOpacity))
                WidgetOpacity = 0.94;
            WidgetOpacity = Math.Clamp(WidgetOpacity, 0.5, 1.0);
            WidgetHotkey = HotkeyCombo.Parse(WidgetHotkey)?.ToString() ?? "";
            WidgetScalePercent = Math.Clamp(WidgetScalePercent, MinWidgetScale, MaxWidgetScale);
            if (string.IsNullOrWhiteSpace(WidgetStyle)) WidgetStyle = "Bento";

            if (double.IsNaN(ElectricityRatePerKwh) || double.IsInfinity(ElectricityRatePerKwh) || ElectricityRatePerKwh <= 0)
                ElectricityRatePerKwh = 0.15;
            ElectricityRatePerKwh = Math.Clamp(ElectricityRatePerKwh, 0.0001, 1000.0);

            if (string.IsNullOrWhiteSpace(CurrencySymbol))
                CurrencySymbol = "$";
            else
            {
                CurrencySymbol = CurrencySymbol.Trim();
                if (CurrencySymbol.Length > 4)
                    CurrencySymbol = CurrencySymbol.Substring(0, 4);
            }

            PsuEfficiencyPercent = Math.Clamp(PsuEfficiencyPercent, 60, 100);
            BaseSystemOverheadWatts = Math.Clamp(BaseSystemOverheadWatts, 0, 300);
            Monitors = SanitizeMonitors(Monitors);

            TemperatureAlertSeconds = Math.Clamp(TemperatureAlertSeconds, MinAlertSeconds, MaxAlertSeconds);
            GpuLimits = GpuLimits.Clamp(MinThreshold);
            CpuLimits = CpuLimits.Clamp(MinThreshold);
        }

        private static List<MonitorPowerEntry> SanitizeMonitors(List<MonitorPowerEntry>? monitors)
        {
            var result = new List<MonitorPowerEntry>();
            if (monitors == null) return result;

            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var m in monitors)
            {
                if (m == null || string.IsNullOrWhiteSpace(m.Id)) continue;
                string id = m.Id.Trim();
                if (!seen.Add(id)) continue;
                result.Add(new MonitorPowerEntry
                {
                    Id = id,
                    Name = (m.Name ?? string.Empty).Trim(),
                    Enabled = m.Enabled,
                    Watts = Math.Clamp(m.Watts, 0, 300),
                });
            }
            return result;
        }
    }

    /// <summary>User setting for one monitor's power draw (see <see cref="AppSettings.Monitors"/>).</summary>
    internal sealed class MonitorPowerEntry
    {
        public string Id { get; set; } = string.Empty;
        public string Name { get; set; } = string.Empty;
        public bool Enabled { get; set; } = true;
        public int Watts { get; set; }
    }
}
