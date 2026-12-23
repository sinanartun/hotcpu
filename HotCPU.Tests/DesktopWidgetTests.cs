using System.Collections.Generic;
using System.Drawing;
using HotCPU.Helpers;
using Xunit;

namespace HotCPU.Tests
{
    public class DesktopWidgetTests
    {
        [Fact]
        public void ExtractWidgetMetrics_Cpu_ExtractsModelTempUsageClockPowerAndHistory()
        {
            var history = new[] { 20f, 30f, 36.6f };
            var cpuHw = new HardwareTemps("AMD Ryzen 9 9950X3D", "🔲", "Cpu");
            cpuHw.Sensors.Add(new SensorTemp("CPU Total", 36.6f, "Load", "%", history, "/amdcpu/0/load/0"));
            cpuHw.Sensors.Add(new SensorTemp("Cores (Average)", 5070f, "Clock", "MHz", new[] { 5070f }, "/amdcpu/0/clock/0"));
            cpuHw.Sensors.Add(new SensorTemp("Package", 81.6f, "Power", "W", new[] { 81.6f }, "/amdcpu/0/power/0"));

            var reading = new TemperatureReading(
                69.4f,
                "AMD Ryzen 9 9950X3D",
                new AppSettings(),
                new List<HardwareTemps> { cpuHw },
                CpuSensorStatus.Available);

            var metrics = DesktopWidgetForm.ExtractWidgetMetrics(reading, DesktopWidgetKind.Cpu);

            Assert.Equal("CPU", metrics.Title);
            Assert.Equal("AMD Ryzen 9 9950X3D", metrics.ModelName);
            Assert.Equal(69.4f, metrics.TemperatureC);
            Assert.Equal(36.6f, metrics.UsagePercent);
            Assert.Equal(5070f, metrics.ClockMhz);
            Assert.Equal(81.6f, metrics.PowerWatts);
            Assert.Equal(history, metrics.UsageHistory);
        }

        [Fact]
        public void ExtractWidgetMetrics_Gpu_ExtractsGpuSensors()
        {
            var history = new[] { 40f, 55f };
            var gpuHw = new HardwareTemps("NVIDIA RTX 5090", "🎮", "GpuNvidia");
            gpuHw.Sensors.Add(new SensorTemp("GPU Core", 52f, "Temperature", "°C", new[] { 52f }, "/gpu/temp/0"));
            gpuHw.Sensors.Add(new SensorTemp("GPU Core", 55f, "Load", "%", history, "/gpu/load/0"));
            gpuHw.Sensors.Add(new SensorTemp("GPU Core", 2520f, "Clock", "MHz", new[] { 2520f }, "/gpu/clock/0"));
            gpuHw.Sensors.Add(new SensorTemp("GPU Package", 145.5f, "Power", "W", new[] { 145.5f }, "/gpu/power/0"));

            var reading = new TemperatureReading(
                60f,
                "AMD Ryzen 9 9950X3D",
                new AppSettings(),
                new List<HardwareTemps> { gpuHw },
                CpuSensorStatus.Available);

            var metrics = DesktopWidgetForm.ExtractWidgetMetrics(reading, DesktopWidgetKind.Gpu);

            Assert.Equal("GPU", metrics.Title);
            Assert.Equal("NVIDIA RTX 5090", metrics.ModelName);
            Assert.Equal(52f, metrics.TemperatureC);
            Assert.Equal(55f, metrics.UsagePercent);
            Assert.Equal(2520f, metrics.ClockMhz);
            Assert.Equal(145.5f, metrics.PowerWatts);
            Assert.Equal(history, metrics.UsageHistory);
        }

        [Theory]
        [InlineData(0.1, 0.5)]
        [InlineData(1.8, 1.0)]
        [InlineData(double.NaN, 0.94)]
        [InlineData(0.85, 0.85)]
        public void AppSettings_Sanitize_ClampsWidgetOpacity(double raw, double expected)
        {
            var settings = new AppSettings { WidgetOpacity = raw };
            settings.Sanitize();
            Assert.Equal(expected, settings.WidgetOpacity, 2);
        }

        [Theory]
        [InlineData("Bento",      "Bento")]
        [InlineData("Compact",    "Compact")]
        [InlineData("Gauge",      "Gauge")]
        [InlineData("Minimal",    "Minimal")]
        [InlineData("Terminal",   "Terminal")]
        [InlineData("Editorial",  "Editorial")]
        [InlineData("Nothing",    "Nothing")]
        [InlineData("IStat",      "IStat")]
        [InlineData("Cockpit",    "Cockpit")]
        [InlineData("Pillar",     "Pillar")]
        [InlineData("SciFi",      "SciFi")]
        [InlineData("AnalogVu",   "AnalogVu")]
        [InlineData("Histogram",  "Histogram")]
        [InlineData("WideBanner", "WideBanner")]
        [InlineData("RingMatrix", "RingMatrix")]
        [InlineData("analogvu",   "AnalogVu")]
        [InlineData("unknown",    "Bento")]
        [InlineData("",           "Bento")]
        public void ParseStyle_ResolvesAllFifteenWidgetLayoutsAndDefaultsToBento(string raw, string expected)
        {
            var parsed = DesktopWidgetForm.ParseStyle(raw);
            Assert.Equal(expected, parsed.ToString());

            var size = DesktopWidgetForm.GetBaseSizeForStyle(parsed);
            Assert.True(size.Width >= 100 && size.Height >= 60);
        }

        [Fact]
        public void SmoothStep_EasesTowardTargetAndSettlesCleanly()
        {
            float? display = 40f;
            float? target = 70f;

            // First step moves smoothly toward target without jumping straight to 70.
            bool stillMoving = DesktopWidgetForm.SmoothStep(ref display, target, 0.16f, 0.1f);
            Assert.True(stillMoving);
            Assert.True(display > 40f && display < 70f);

            // Repeated steps converge and eventually settle.
            int steps = 0;
            while (DesktopWidgetForm.SmoothStep(ref display, target, 0.16f, 0.1f) && steps < 200)
                steps++;

            Assert.Equal(70f, display);
            Assert.True(steps < 200);
        }

        [Theory]
        [InlineData(0, 0, 1920, 1080, true)]    // Exact fullscreen
        [InlineData(-8, -8, 1936, 1096, true)]  // Oversized borderless fullscreen
        [InlineData(0, 0, 1920, 1040, false)]   // Maximized (leaves taskbar visible)
        [InlineData(100, 100, 800, 600, false)] // Normal window
        [InlineData(0, 0, 0, 0, false)]         // Empty window
        public void FullscreenDetector_IsWindowCoveringScreen_DetectsFullscreenAccurately(
            int x, int y, int w, int h, bool expected)
        {
            var screen = new Rectangle(0, 0, 1920, 1080);
            var win = new Rectangle(x, y, w, h);
            Assert.Equal(expected, FullscreenDetector.IsWindowCoveringScreen(win, screen));
        }

        [Theory]
        [InlineData(unchecked((int)0x16CF0000), true)]  // WS_OVERLAPPEDWINDOW + visible/clip flags: normal window (maximized or not)
        [InlineData(unchecked((int)0x96000000), false)] // WS_POPUP + visible/clip flags: borderless fullscreen
        public void FullscreenDetector_HasCaption_SeparatesMaximizedFromFullscreen(int style, bool expected)
        {
            Assert.Equal(expected, FullscreenDetector.HasCaption(style));
        }

        [Fact]
        public void AppSettings_WidgetPositions_AllowNegativeAndMigrateLegacyUnset()
        {
            var s = new AppSettings
            {
                CpuWidgetX = -1, CpuWidgetY = -1,      // legacy "unset"
                GpuWidgetX = -1700, GpuWidgetY = 40,   // monitor left of primary
                CostWidgetX = 200, CostWidgetY = -900, // monitor above primary
            };
            s.Sanitize();
            Assert.Null(s.CpuWidgetX);
            Assert.Null(s.CpuWidgetY);
            Assert.Equal(-1700, s.GpuWidgetX);
            Assert.Equal(40, s.GpuWidgetY);
            Assert.Equal(200, s.CostWidgetX);
            Assert.Equal(-900, s.CostWidgetY);
            Assert.Null(new AppSettings().CostWidgetX);
        }

        [Theory]
        [InlineData(0, 75)]
        [InlineData(125, 125)]
        [InlineData(900, 200)]
        public void AppSettings_Sanitize_ClampsWidgetScale(int raw, int expected)
        {
            Assert.Equal(100, new AppSettings().WidgetScalePercent);
            var settings = new AppSettings { WidgetScalePercent = raw };
            settings.Sanitize();
            Assert.Equal(expected, settings.WidgetScalePercent);
        }

        [Fact]
        public void AppSettings_FullscreenAndAnimationDefaultsAreEnabled()
        {
            var settings = new AppSettings();
            Assert.True(settings.EnableWidgetAnimations);
            Assert.True(settings.PauseWidgetsInFullscreen);
        }
    }
}
