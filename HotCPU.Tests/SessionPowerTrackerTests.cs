using System;
using System.Collections.Generic;
using Xunit;

namespace HotCPU.Tests
{
    public class SessionPowerTrackerTests
    {
        private static TemperatureReading MakeReading(
            float? cpuPackageW = null,
            float? nvidiaGpuW = null,
            float? amdIgpuW = null,
            float? psuInputW = null)
        {
            var all = new List<HardwareTemps>();

            if (cpuPackageW.HasValue)
            {
                var cpu = new HardwareTemps("AMD Ryzen 9 9950X3D", "🔲", "Cpu");
                cpu.Sensors.Add(new SensorTemp("Package", cpuPackageW.Value, "Power", "W", new[] { cpuPackageW.Value }, "/cpu/power/0"));
                all.Add(cpu);
            }

            if (nvidiaGpuW.HasValue)
            {
                var gpu = new HardwareTemps("NVIDIA GeForce RTX 5080", "🎮", "GpuNvidia");
                gpu.Sensors.Add(new SensorTemp("GPU Package", nvidiaGpuW.Value, "Power", "W", new[] { nvidiaGpuW.Value }, "/gpu/power/0"));
                all.Add(gpu);
            }

            if (amdIgpuW.HasValue)
            {
                var igpu = new HardwareTemps("AMD Radeon(TM) Graphics", "🎮", "GpuAmd");
                igpu.Sensors.Add(new SensorTemp("GPU Package", amdIgpuW.Value, "Power", "W", new[] { amdIgpuW.Value }, "/igpu/power/0"));
                all.Add(igpu);
            }

            if (psuInputW.HasValue)
            {
                var psu = new HardwareTemps("Corsair HX1200i", "⚡", "Psu");
                psu.Sensors.Add(new SensorTemp("Input Power", psuInputW.Value, "Power", "W", new[] { psuInputW.Value }, "/psu/power/0"));
                all.Add(psu);
            }

            return new TemperatureReading(65f, "AMD Ryzen 9 9950X3D", null, all, CpuSensorStatus.Available);
        }

        [Fact]
        public void EstimateWallWatts_DividesByPsuEfficiency_AndSkipsIntegratedGpu()
        {
            var settings = new AppSettings
            {
                PsuEfficiencyPercent = 91,
                BaseSystemOverheadWatts = 40,
            };

            // CPU 120W + RTX 5080 60W + 40W overhead = 220W DC; iGPU 25W must NOT be double-counted.
            var reading = MakeReading(cpuPackageW: 120f, nvidiaGpuW: 60f, amdIgpuW: 25f);
            var sample = SessionPowerTracker.ExtractPowerSample(reading, settings);

            Assert.True(sample.IsEstimated);
            Assert.Equal(120.0, sample.CpuWatts, 2);
            Assert.Equal(60.0, sample.GpuWatts, 2);
            Assert.Equal(40.0, sample.OverheadWatts, 2);
            Assert.Equal(220.0 / 0.91, sample.WallWatts, 2);
        }

        [Fact]
        public void DirectPsuSensor_TakesPriorityOverEstimate()
        {
            var settings = new AppSettings
            {
                PsuEfficiencyPercent = 91,
                BaseSystemOverheadWatts = 40,
            };

            var reading = MakeReading(cpuPackageW: 120f, nvidiaGpuW: 60f, psuInputW: 265f);
            var sample = SessionPowerTracker.ExtractPowerSample(reading, settings);

            Assert.False(sample.IsEstimated);
            Assert.Equal(265.0, sample.WallWatts, 2);
        }

        [Fact]
        public void RecordReading_IntegratesKwhAndCost_AndIgnoresSleepGaps()
        {
            var settings = new AppSettings
            {
                PsuEfficiencyPercent = 100,
                BaseSystemOverheadWatts = 0,
                ElectricityRatePerKwh = 0.20,
                CurrencySymbol = "$",
            };

            var tracker = new SessionPowerTracker(settings);
            var t0 = new DateTime(2026, 12, 10, 12, 0, 0, DateTimeKind.Utc);
            var reading = MakeReading(cpuPackageW: 360f, nvidiaGpuW: 0f); // 360W = 0.0001 kWh per second

            tracker.RecordReading(reading, t0);
            var snap1 = tracker.RecordReading(reading, t0.AddSeconds(10)); // 10s -> 0.001 kWh -> $0.0002

            Assert.Equal(10.0, snap1.SessionDuration.TotalSeconds, 2);
            Assert.Equal(0.001, snap1.SessionKwh, 6);
            Assert.Equal(0.0002, snap1.SessionCost, 6);

            // Simulate a 1-hour sleep gap (> 15s max delta): must NOT inflate energy/cost.
            var snapAfterSleep = tracker.RecordReading(reading, t0.AddHours(1));
            Assert.Equal(10.0, snapAfterSleep.SessionDuration.TotalSeconds, 2);
            Assert.Equal(0.001, snapAfterSleep.SessionKwh, 6);

            // Reset clears accumulated energy and duration.
            tracker.Reset(t0.AddHours(1));
            var afterReset = tracker.GetSnapshot();
            Assert.Equal(0.0, afterReset.SessionKwh, 6);
            Assert.Equal(TimeSpan.Zero, afterReset.SessionDuration);
        }

        [Fact]
        public void DailyCost_ProjectsSessionAverageOver24Hours()
        {
            var settings = new AppSettings
            {
                PsuEfficiencyPercent = 100,
                BaseSystemOverheadWatts = 0,
                ElectricityRatePerKwh = 0.15,
                CurrencySymbol = "$",
            };

            var tracker = new SessionPowerTracker(settings);
            var t0 = new DateTime(2026, 12, 10, 12, 0, 0, DateTimeKind.Utc);
            var reading = MakeReading(cpuPackageW: 200f, nvidiaGpuW: 0f);

            // Steady 200 W for 1 hour, sampled every 10 s (below the 15 s gap limit).
            SessionPowerSnapshot snap = tracker.RecordReading(reading, t0);
            for (int i = 1; i <= 360; i++)
                snap = tracker.RecordReading(reading, t0.AddSeconds(i * 10));

            Assert.Equal(1.0, snap.SessionDuration.TotalHours, 6);
            Assert.Equal(200.0, snap.AverageWallWatts, 3);
            Assert.Equal(0.72, snap.DailyCost, 6);                 // 200/1000 * 24 * 0.15
            Assert.Equal(snap.HourlyCost * 24.0, snap.DailyCost, 6); // constant power -> hourly * 24
        }

        [Theory]
        [InlineData(0.0042, "$", "$0.0042")]
        [InlineData(0.456, "€", "€0.456")]
        [InlineData(12.345, "₺", "₺12.35")]
        [InlineData(12.345, "R$", "R$12.35")]
        [InlineData(0, "kr", "0.0000\u00A0kr")]
        [InlineData(12.345, "zł", "12.35\u00A0zł")]
        [InlineData(12.345, "₫", "12.35\u00A0₫")]
        [InlineData(12.345, "CHF", "CHF\u00A012.35")]
        [InlineData(12.345, "Rp", "Rp\u00A012.35")]
        public void FormatCost_FormatsPrecisionByMagnitude(double amount, string currency, string expected)
        {
            Assert.Equal(expected, SessionPowerTracker.FormatCost(amount, currency));
        }

        [Theory]
        [InlineData("Intel(R) UHD Graphics 770", "GpuIntel", true)]
        [InlineData("Intel(R) Iris(R) Xe Graphics", "GpuIntel", true)]
        [InlineData("Intel(R) Arc(TM) Graphics", "GpuIntel", true)]        // Core Ultra iGPU
        [InlineData("Intel(R) Arc(TM) 140V GPU (16GB)", "GpuIntel", true)] // Lunar Lake iGPU
        [InlineData("Intel(R) Arc(TM) A770 Graphics", "GpuIntel", false)]
        [InlineData("Intel(R) Arc(TM) B580 Graphics", "GpuIntel", false)]
        [InlineData("AMD Radeon(TM) Graphics", "GpuAmd", true)]
        [InlineData("AMD Radeon 780M Graphics", "GpuAmd", true)]
        [InlineData("AMD Radeon(TM) 890M", "GpuAmd", true)]
        [InlineData("AMD Radeon(TM) Vega 8 Graphics", "GpuAmd", true)]
        [InlineData("AMD Radeon RX 7900 XTX", "GpuAmd", false)]
        [InlineData("AMD Radeon RX 6800M", "GpuAmd", false)]
        [InlineData("AMD Radeon Pro W7800", "GpuAmd", false)]
        [InlineData("NVIDIA GeForce RTX 4090", "GpuNvidia", false)]
        public void IsIntegratedGpu_ClassifiesCommonNames(string name, string type, bool expected)
        {
            var gpu = new HardwareTemps(name, "🎮", type);
            Assert.Equal(expected, SessionPowerTracker.IsIntegratedGpu(gpu));
        }

        [Fact]
        public void AppSettings_Sanitize_ClampsCostSettings()
        {
            var s = new AppSettings
            {
                ElectricityRatePerKwh = -5,
                CurrencySymbol = "   ",
                PsuEfficiencyPercent = 25,
                BaseSystemOverheadWatts = 999,
            };

            s.Sanitize();

            Assert.Equal(0.15, s.ElectricityRatePerKwh);
            Assert.Equal("$", s.CurrencySymbol);
            Assert.Equal(60, s.PsuEfficiencyPercent);
            Assert.Equal(300, s.BaseSystemOverheadWatts);
        }

        private static List<MonitorPowerEntry> TwoMonitors() => new()
        {
            new MonitorPowerEntry { Id = "AOC-2402", Name = "CU34G2XP", Enabled = true, Watts = 45 },
            new MonitorPowerEntry { Id = "PHL-C18F", Name = "PHL 276E8V", Enabled = true, Watts = 30 },
        };

        private static readonly string[] BothConnected = { "AOC-2402", "PHL-C18F" };

        [Fact]
        public void Monitors_AreAddedToWallDraw_AfterPsuEfficiency()
        {
            var settings = new AppSettings
            {
                PsuEfficiencyPercent = 100,
                BaseSystemOverheadWatts = 0,
                Monitors = TwoMonitors(),
            };

            var sample = SessionPowerTracker.ExtractPowerSample(MakeReading(cpuPackageW: 100f, nvidiaGpuW: 0f), settings, BothConnected);
            Assert.Equal(75.0, sample.MonitorWatts, 2);
            Assert.Equal(175.0, sample.WallWatts, 2);

            // Monitors bypass the PC's PSU: they must not be divided by efficiency.
            settings.PsuEfficiencyPercent = 80;
            sample = SessionPowerTracker.ExtractPowerSample(MakeReading(cpuPackageW: 100f, nvidiaGpuW: 0f), settings, BothConnected);
            Assert.Equal(100.0 / 0.80 + 75.0, sample.WallWatts, 2);
        }

        [Fact]
        public void Monitors_AreAddedOnTopOfDirectPsuSensor()
        {
            var settings = new AppSettings
            {
                Monitors = new() { new MonitorPowerEntry { Id = "PHL-C18F", Watts = 30 } },
            };

            var sample = SessionPowerTracker.ExtractPowerSample(MakeReading(cpuPackageW: 120f, nvidiaGpuW: 60f, psuInputW: 300f), settings, BothConnected);
            Assert.False(sample.IsEstimated);
            Assert.Equal(30.0, sample.MonitorWatts, 2);
            Assert.Equal(330.0, sample.WallWatts, 2);
        }

        [Fact]
        public void Monitors_AreNotChargedWithoutAnyReading()
        {
            var settings = new AppSettings { Monitors = TwoMonitors() };

            var sample = SessionPowerTracker.ExtractPowerSample(null, settings, BothConnected);
            Assert.Equal(0.0, sample.WallWatts, 2);
            Assert.Equal(0.0, sample.MonitorWatts, 2);

            var snap = new SessionPowerTracker(settings, () => BothConnected).RecordReading(null);
            Assert.Equal(0.0, snap.CurrentWallWatts, 2);
            Assert.Equal(0.0, snap.MonitorWatts, 2);
        }

        [Fact]
        public void Tracker_SumsOnlyEnabledAndConnectedMonitors()
        {
            var monitors = TwoMonitors();
            monitors[1].Enabled = false;
            monitors.Add(new MonitorPowerEntry { Id = "DEL-A0B1", Name = "Old monitor", Enabled = true, Watts = 60 });
            var settings = new AppSettings { PsuEfficiencyPercent = 100, BaseSystemOverheadWatts = 0, Monitors = monitors };

            var tracker = new SessionPowerTracker(settings, () => BothConnected);
            var snap = tracker.RecordReading(MakeReading(cpuPackageW: 100f), DateTime.UtcNow);

            // AOC is counted; Philips is disabled; the Dell entry is not connected.
            Assert.Equal(45.0, snap.MonitorWatts, 2);
            Assert.Equal(145.0, snap.CurrentWallWatts, 2);
        }

        [Fact]
        public void Tracker_DisconnectedMonitorIsNotCounted()
        {
            var settings = new AppSettings { PsuEfficiencyPercent = 100, BaseSystemOverheadWatts = 0, Monitors = TwoMonitors() };
            IReadOnlyCollection<string> connected = BothConnected;
            var tracker = new SessionPowerTracker(settings, () => connected);

            Assert.Equal(75.0, tracker.RecordReading(MakeReading(cpuPackageW: 100f)).MonitorWatts, 2);

            connected = new[] { "PHL-C18F" };
            Assert.Equal(30.0, tracker.RecordReading(MakeReading(cpuPackageW: 100f)).MonitorWatts, 2);

            connected = Array.Empty<string>();
            Assert.Equal(0.0, tracker.RecordReading(MakeReading(cpuPackageW: 100f)).MonitorWatts, 2);
        }

        [Fact]
        public void Tracker_ConnectedMonitorWithoutEntryIsNotCounted()
        {
            var settings = new AppSettings { PsuEfficiencyPercent = 100, BaseSystemOverheadWatts = 0 };
            var tracker = new SessionPowerTracker(settings, () => BothConnected);

            Assert.Equal(0.0, tracker.RecordReading(MakeReading(cpuPackageW: 100f)).MonitorWatts, 2);
        }

        [Fact]
        public void Tracker_FailingMonitorSourceCountsNoMonitors()
        {
            var settings = new AppSettings { PsuEfficiencyPercent = 100, BaseSystemOverheadWatts = 0, Monitors = TwoMonitors() };
            var tracker = new SessionPowerTracker(settings, () => throw new InvalidOperationException("boom"));

            var snap = tracker.RecordReading(MakeReading(cpuPackageW: 100f));
            Assert.Equal(0.0, snap.MonitorWatts, 2);
            Assert.Equal(100.0, snap.CurrentWallWatts, 2);
        }

        [Fact]
        public void AppSettings_Sanitize_NullMonitorListBecomesEmpty()
        {
            var s = new AppSettings { Monitors = null! };
            s.Sanitize();
            Assert.NotNull(s.Monitors);
            Assert.Empty(s.Monitors);
        }

        [Fact]
        public void AppSettings_Sanitize_DedupesDropsEmptyIdsAndClamps()
        {
            var s = new AppSettings
            {
                Monitors = new()
                {
                    new MonitorPowerEntry { Id = "AOC-2402", Name = "  CU34G2XP  ", Watts = 999 },
                    new MonitorPowerEntry { Id = "", Name = "no id", Watts = 30 },
                    new MonitorPowerEntry { Id = "   ", Name = "blank id", Watts = 30 },
                    null!,
                    new MonitorPowerEntry { Id = "AOC-2402", Name = "duplicate", Watts = 10 },
                    new MonitorPowerEntry { Id = "PHL-C18F", Name = "PHL 276E8V", Enabled = false, Watts = -5 },
                },
            };

            s.Sanitize();

            Assert.Equal(2, s.Monitors.Count);
            Assert.Equal("AOC-2402", s.Monitors[0].Id);
            Assert.Equal("CU34G2XP", s.Monitors[0].Name);
            Assert.Equal(300, s.Monitors[0].Watts);
            Assert.Equal("PHL-C18F", s.Monitors[1].Id);
            Assert.False(s.Monitors[1].Enabled);
            Assert.Equal(0, s.Monitors[1].Watts);
        }

        [Fact]
        public void AppSettings_Monitors_RoundTripThroughJson()
        {
            var s = new AppSettings { Monitors = TwoMonitors() };
            s.Monitors[1].Enabled = false;

            var json = System.Text.Json.JsonSerializer.Serialize(s);
            var loaded = System.Text.Json.JsonSerializer.Deserialize<AppSettings>(json)!;

            Assert.Equal(2, loaded.Monitors.Count);
            Assert.Equal("PHL 276E8V", loaded.Monitors[1].Name);
            Assert.False(loaded.Monitors[1].Enabled);
            Assert.Equal(30, loaded.Monitors[1].Watts);
        }
    }
}
