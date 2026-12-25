using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows.Forms;
using Xunit;

namespace HotCPU.Tests
{
    public class WidgetHotkeyTests
    {
        private static HotkeyProblem Check(string text, bool typesCharacter = false) =>
            HotkeyCombo.Parse(text)!.Value.Check(_ => typesCharacter);

        [Theory]
        [InlineData("Ctrl+Alt+H")]
        [InlineData("Ctrl+Alt+Shift+7")]
        [InlineData("Alt+Shift+W")]
        [InlineData("Ctrl+F9")]
        [InlineData("Ctrl+Alt+PageDown")]
        [InlineData("ScrollLock")]
        [InlineData("F13")]
        public void AllowedShortcuts_RoundTripAsText(string text)
        {
            Assert.Equal(text, HotkeyCombo.Parse(text)!.Value.ToString());
            Assert.Equal(HotkeyProblem.None, Check(text));
        }

        [Theory]
        [InlineData("H")]
        [InlineData("Ctrl+C")]
        [InlineData("Ctrl+Shift+T")]
        [InlineData("Alt+Left")]
        [InlineData("F5")]
        [InlineData("Shift+F10")]
        [InlineData("Alt+F4")]
        [InlineData("Ctrl+F4")]
        public void CommonShortcuts_AreRefused(string text) => Assert.Equal(HotkeyProblem.NotAllowed, Check(text));

        [Fact]
        public void AltGrCharacters_AreRefused_OnlyWithCtrlAlt()
        {
            Assert.Equal(HotkeyProblem.TypesCharacter, Check("Ctrl+Alt+Q", typesCharacter: true));
            Assert.Equal(HotkeyProblem.None, Check("Alt+Shift+Q", typesCharacter: true));
        }

        [Theory]
        [InlineData(null)]
        [InlineData("")]
        [InlineData("+")]
        [InlineData("Ctrl")]
        [InlineData("Win+H")]
        [InlineData("Ctrl+Alt+Banana")]
        public void UnreadableText_MeansOff(string? text)
        {
            var settings = new AppSettings { WidgetHotkey = text! };
            settings.Sanitize();
            Assert.Equal("", settings.WidgetHotkey);
        }

        [Fact]
        public void KeyData_IsSplitIntoKeyAndModifiers() =>
            Assert.Equal("Ctrl+Alt+H", HotkeyCombo.From(Keys.Control | Keys.Alt | Keys.H).ToString());
    }

    public class WidgetDiskTests
    {
        private static readonly DateTime T0 = new(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc);

        private static DiskSample Sample(string id, long read = 0, long written = 0, bool system = false) =>
            new(id, id, "C:", system, 40, 600, 1000, read, written);

        [Fact]
        public void Speed_IsTheChangeOverTheElapsedTime()
        {
            var tracker = new DiskTracker();
            Assert.Equal(0, tracker.Record(new[] { Sample("a", 5_000_000) }, T0)[0].ReadSpeed);
            var disk = tracker.Record(new[] { Sample("a", 9_000_000, 1_000_000) }, T0.AddSeconds(2))[0];
            Assert.Equal(2_000_000, disk.ReadSpeed);
            Assert.Equal(500_000, disk.WriteSpeed);
            Assert.Equal(2_500_000, disk.PeakSpeed);
            Assert.Equal(new[] { 2_000_000f }, disk.ReadHistory);
        }

        [Fact]
        public void Speed_IsZero_AfterALongPauseOrACounterReset()
        {
            var tracker = new DiskTracker();
            tracker.Record(new[] { Sample("a", 100) }, T0);
            Assert.Equal(0, tracker.Record(new[] { Sample("a", 9_000_000_000) }, T0.AddHours(1))[0].ReadSpeed);
            Assert.Equal(0, tracker.Record(new[] { Sample("a", 5) }, T0.AddHours(1).AddSeconds(1))[0].ReadSpeed);
        }

        [Fact]
        public void Select_PrefersTheChosenDisk_ThenTheWindowsDisk()
        {
            var disks = new DiskTracker().Record(new[] { Sample("a"), Sample("b", system: true) }, T0);
            Assert.Equal("a", DiskTracker.Select(disks, "a")!.Id);
            Assert.Equal("b", DiskTracker.Select(disks, null)!.Id);
            Assert.Equal("b", DiskTracker.Select(disks, "unplugged")!.Id);
            Assert.Null(DiskTracker.Select(Array.Empty<DiskSnapshot>(), null));
        }

        [Fact]
        public void Temperature_IsReadFromTheFirstSensor_OrMissing()
        {
            var data = new byte[1024];
            data[12] = 1;
            data[26] = 43;
            Assert.Equal(43, DiskMonitor.ParseTemperature(data));
            data[26] = 0; data[27] = 0x80; // STORAGE_TEMPERATURE_VALUE_NOT_REPORTED
            Assert.Null(DiskMonitor.ParseTemperature(data));
            Assert.Null(DiskMonitor.ParseTemperature(new byte[1024]));
        }

        [Fact]
        public void Temperature_FromLibreHardwareMonitor_OnlyWhenTheModelIsUnique()
        {
            HardwareTemps Disk(float t)
            {
                var h = new HardwareTemps("WDC WD40", "", "Storage");
                h.Sensors.Add(new SensorTemp("Temperature", t, "Temperature", "°C", Array.Empty<float>(), "/" + t));
                return h;
            }
            TemperatureReading Reading(params HardwareTemps[] disks) => new(50, "CPU", new AppSettings(), disks.ToList());

            Assert.Equal(36, DiskMonitor.FindTemperature(Reading(Disk(36)), "wdc wd40"));
            Assert.Null(DiskMonitor.FindTemperature(Reading(Disk(36), Disk(50)), "WDC WD40"));
            Assert.Null(DiskMonitor.FindTemperature(null, "WDC WD40"));
        }
    }

    public class TrayHoverTextTests
    {
        private static HardwareTemps Hardware(string name, string type, string sensor, float value, string unit = "°C")
        {
            var h = new HardwareTemps(name, "", type);
            h.Sensors.Add(new SensorTemp(sensor, value, unit == "°C" ? "Temperature" : "Load", unit, Array.Empty<float>(), name));
            return h;
        }

        [Fact]
        public void MainIcon_NamesTheCpuAndEveryGraphicsCard()
        {
            var reading = new TemperatureReading(61, "AMD Ryzen 9 9950X3D", new AppSettings(), new List<HardwareTemps>
            {
                Hardware("NVIDIA GeForce RTX 4080", "GpuNvidia", "Core", 71),
                Hardware("AMD Radeon(TM) Graphics", "GpuAmd", "Core", 48),
            });
            Assert.Equal("AMD Ryzen 9 9950X3D: 61°C\nNVIDIA GeForce RTX 4080: 71°C\nAMD Radeon(TM) Graphics: 48°C", TrayHoverText.ForMain(reading));
        }

        [Fact]
        public void SensorIcon_NamesDeviceAndSensor()
        {
            var gpu = Hardware("NVIDIA GeForce RTX 4080", "GpuNvidia", "Hot Spot", 83);
            Assert.Equal("NVIDIA GeForce RTX 4080\nHot Spot: 83°C", TrayHoverText.ForSensor(gpu.Name, gpu.Sensors[0], false));
        }

        [Fact]
        public void LongNames_AreShortened_ButNotTheValue()
        {
            string name = new('x', 200);
            var gpu = Hardware(name, "GpuNvidia", name, 83);
            string text = TrayHoverText.ForSensor(name, gpu.Sensors[0], false);
            Assert.EndsWith(": 83°C", text);
            Assert.True(text.Length <= TrayHoverText.MaxLength);
            using var icon = new NotifyIcon { Text = text }; // Throws when too long.

            string main = TrayHoverText.ForMain(new TemperatureReading(61, "CPU", new AppSettings(), new List<HardwareTemps> { gpu }));
            Assert.EndsWith(": 83°C", main);
            Assert.True(main.Length <= TrayHoverText.MaxLength);
        }
    }

    public class SettingsBackupTests
    {
        private static AppSettings OldPc() => new()
        {
            CpuLimits = new(50, 60, 70), GpuLimits = new(61, 71, 81), UseFahrenheit = true, WidgetStyle = "Pillar",
            ShowDiskWidget = true, WidgetHotkey = "Ctrl+Alt+H", ElectricityRatePerKwh = 0.31, Language = "tr-TR",
            TraySensorIds = { "/old/1" }, LogSensorIds = { "/old/2" }, LogPath = @"C:\Users\old\log.csv", LogEnabled = true,
            CpuWidgetX = 5000, CpuWidgetY = 1, DiskWidgetX = 9, DiskWidgetDiskId = "OLD|SERIAL", StartWithWindows = true,
            BenchmarkUploadUrl = "https://example.com", SendErrorReports = true, ErrorReportsOffered = true, Monitors = { new MonitorPowerEntry { Id = "OLDMON", Watts = 30 } },
        };

        [Fact]
        public void PortableSettings_Travel_AndPcBoundOnesStay()
        {
            string json = SettingsBackup.Export(OldPc());
            foreach (var secret in new[] { "/old/", "log.csv", "SERIAL", "OLDMON", "example.com", "5000" })
                Assert.DoesNotContain(secret, json);

            var here = new AppSettings { TraySensorIds = { "/new/1" }, LogPath = @"D:\log.csv", CpuWidgetX = 10, CpuWidgetY = 20, DiskWidgetDiskId = "NEW" };
            var result = SettingsBackup.Import(json, here)!;
            Assert.Equal(new TemperatureLimits(50, 60, 70), result.CpuLimits);
            Assert.Equal(new TemperatureLimits(61, 71, 81), result.GpuLimits);
            Assert.True(result.UseFahrenheit);
            Assert.True(result.ShowDiskWidget);
            Assert.Equal(("Pillar", "Ctrl+Alt+H", 0.31, "tr-TR"), (result.WidgetStyle, result.WidgetHotkey, result.ElectricityRatePerKwh, result.Language));

            Assert.Equal(new[] { "/new/1" }, result.TraySensorIds);
            Assert.Equal((@"D:\log.csv", "NEW"), (result.LogPath, result.DiskWidgetDiskId));
            Assert.Equal(new System.Drawing.Point(10, 20), result.GetArrangedSpots()[Helpers.WidgetSlot.Cpu].Location);
            Assert.False(result.StartWithWindows);
            Assert.False(result.LogEnabled);
            Assert.Equal("", result.BenchmarkUploadUrl);
            Assert.Empty(result.Monitors);
        }

        [Fact]
        public void PcBoundValues_AreIgnored_EvenWhenAFileHasThem()
        {
            string raw = System.Text.Json.JsonSerializer.Serialize(OldPc());
            var result = SettingsBackup.Import(raw, new AppSettings())!;
            Assert.Equal("Pillar", result.WidgetStyle);
            Assert.Empty(result.TraySensorIds);
            Assert.Equal("", result.BenchmarkUploadUrl);
            Assert.Empty(result.WidgetPositions);
            Assert.False(result.SendErrorReports || result.ErrorReportsOffered);
        }

        [Fact]
        public void OlderFile_KeepsWhatItDoesNotHave_AndUsesItsLimitsForTheGpu()
        {
            var here = new AppSettings { WidgetHotkey = "Ctrl+F9", GpuLimits = new(60, 75, 85) };
            var result = SettingsBackup.Import("""{"WarmThreshold":51,"HotThreshold":62,"CriticalThreshold":73,"FromTheFuture":[1]}""", here)!;
            Assert.Equal(new TemperatureLimits(51, 62, 73), result.CpuLimits);
            Assert.Equal(new TemperatureLimits(51, 62, 73), result.GpuLimits);
            Assert.Equal("Ctrl+F9", result.WidgetHotkey);
        }

        [Theory]
        [InlineData("")]
        [InlineData("not json")]
        [InlineData("[1,2]")]
        [InlineData("null")]
        [InlineData("{}")]
        [InlineData("""{"App":"HotCPU"}""")]
        [InlineData("""{"App":7,"WarmThreshold":50}""")]
        [InlineData("""{"App":"HotCPU","Settings":{"WarmThreshold":"hot"}}""")]
        [InlineData("""{"App":"HotCPU","Settings":{"WarmThreshold":50,"WarmThreshold":51}}""")]
        [InlineData("""{"App":"HotCPU","Settings":{"WarmThreshold":50""")]
        public void BrokenFile_IsRefused(string json) => Assert.Null(SettingsBackup.Import(json, new AppSettings()));

        [Fact]
        public void OutOfRangeValues_AreRepaired()
        {
            var result = SettingsBackup.Import("""{"WarmThreshold":-5,"HotThreshold":900,"CriticalThreshold":1,"RefreshIntervalMs":0,"Language":"xx-YY","TrayFontFamily":null}""", new AppSettings())!;
            Assert.Equal(250, result.RefreshIntervalMs);
            Assert.InRange(result.WarmThreshold, AppSettings.MinThreshold, AppSettings.MaxThreshold);
            Assert.Null(result.Language);
            Assert.Equal("Segoe UI", result.TrayFontFamily);
        }

        [Fact]
        public void CopyTo_ChangesTheLiveObject()
        {
            var live = new AppSettings();
            SettingsBackup.CopyTo(OldPc(), live);
            Assert.Equal("Pillar", live.WidgetStyle);
            Assert.Equal(81, live.GpuLimits.Critical);
        }
    }
}
