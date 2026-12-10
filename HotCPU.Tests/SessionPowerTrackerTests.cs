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

        [Theory]
        [InlineData(0.0042, "$", "$0.0042")]
        [InlineData(0.456, "€", "€0.456")]
        [InlineData(12.345, "₺", "₺12.35")]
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
    }
}
