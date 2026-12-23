using System.Drawing;
using System.IO;

namespace HotCPU.Tests
{
    public class TrayStatusTests
    {
        private static TemperatureReading Reading(AppSettings settings, float cpu = 50, float gpu = 78, CpuSensorStatus status = CpuSensorStatus.Available)
        {
            var c = new HardwareTemps("Test CPU", "", "Cpu");
            c.Sensors.Add(new("Package", cpu, "Temperature", "°C", [], "/cpu"));
            var g = new HardwareTemps("Test GPU", "", "GpuNvidia");
            g.Sensors.Add(new("Core", gpu, "Temperature", "°C", [], "/gpu"));
            g.Sensors.Add(new("Fan", 1900, "Fan", "RPM", [], "/fan"));
            var n = new HardwareTemps("Ethernet", "", "Network");
            n.Sensors.Add(new("Upload Speed", 5000, "Throughput", "B/s", [], "/up"));
            return new(cpu, "Test CPU", settings, [c, g, n], status);
        }

        private static AppSettings Settings(params string[] ids) => new()
        {
            ShowTrayIconTemperature = false,
            CpuLimits = new(60, 75, 85),
            GpuLimits = new(70, 85, 95),
            TraySensorIds = [.. ids],
        };

        [Fact]
        public void NothingChosen_FollowsTheCpu()
        {
            var s = Settings();
            var status = TrayStatus.From(Reading(s), s);
            Assert.Equal(50f, status.Celsius);
            Assert.Equal(TemperatureLevel.Cool, status.Level);
            Assert.Contains("Test CPU", status.HoverText);
        }

        [Fact]
        public void SeveralChosen_FollowsTheOneClosestToTrouble()
        {
            var s = Settings("/cpu", "/gpu", "/fan", "/up");
            Assert.Equal(78f, TrayStatus.From(Reading(s), s).Celsius);

            // 76 is hot for this CPU, 78 only warm for this GPU.
            var status = TrayStatus.From(Reading(s, cpu: 76), s);
            Assert.Equal(76f, status.Celsius);
            Assert.Equal(TemperatureLevel.Hot, status.Level);
            Assert.StartsWith("Test CPU", status.HoverText);
        }

        [Theory]
        [InlineData("/up")]
        [InlineData("/unplugged")]
        public void NoTemperatureChosen_FollowsTheCpu(string id)
        {
            var s = Settings(id);
            Assert.Equal(50f, TrayStatus.From(Reading(s), s).Celsius);
        }

        [Fact]
        public void NoCpuReading_IsGreyOrAsksForAdministrator()
        {
            var s = Settings();
            var missing = TrayStatus.From(Reading(s, cpu: 0, status: CpuSensorStatus.DriverMissing), s);
            Assert.Null(missing.Celsius);
            Assert.False(missing.NeedsAdministrator);
            var grey = TrayIconGenerator.GetStatusColor(missing, s);
            Assert.True(grey.R == grey.G && grey.G == grey.B);

            Assert.True(TrayStatus.From(Reading(s, cpu: 0, status: CpuSensorStatus.ElevationRequired), s).NeedsAdministrator);
        }

        [Theory]
        [InlineData(true)]
        [InlineData(false)]
        public void Dot_UsesTheUsersColors(bool gradient)
        {
            var s = Settings();
            s.UseGradientColors = gradient;
            s.SetCoolColor(Color.FromArgb(255, 1, 2, 3));
            s.SetCriticalColor(Color.FromArgb(255, 200, 0, 200));
            Assert.Equal(Color.FromArgb(255, 1, 2, 3), TrayIconGenerator.GetStatusColor(TrayStatus.From(Reading(s, cpu: 40), s), s));
            Assert.Equal(Color.FromArgb(255, 200, 0, 200), TrayIconGenerator.GetStatusColor(TrayStatus.From(Reading(s, cpu: 99), s), s));
        }

        [Theory]
        [InlineData(16)]
        [InlineData(20)]
        [InlineData(24)]
        [InlineData(32)]
        [InlineData(48)]
        public void StatusBitmap_ShowsPepperAndDot(int size)
        {
            var color = Color.FromArgb(255, 0, 255, 255);
            using var bmp = TrayIconGenerator.RenderStatusBitmap(size, color);
            int center = size - (int)System.MathF.Round(size * 0.44f) / 2 - 1;
            Assert.Equal(color.ToArgb(), bmp.GetPixel(center, center).ToArgb());
            var body = bmp.GetPixel(size * 4 / 10, size * 4 / 10);
            Assert.True(body.A > 240 && body.R > 150 && body.G < 120, $"No pepper at {size}px: {body}");

            // Set HOTCPU_ICON_DIR to look at the icons.
            if (System.Environment.GetEnvironmentVariable("HOTCPU_ICON_DIR") is { Length: > 0 } dir)
            {
                foreach (var (name, c) in new[] { ("cool", color), ("warm", Color.Lime), ("hot", Color.Orange), ("critical", Color.Red), ("none", Color.FromArgb(145, 145, 145)) })
                {
                    using var b = TrayIconGenerator.RenderStatusBitmap(size, c);
                    b.Save(Path.Combine(dir, $"{name}-{size}.png"));
                }
            }
        }
    }
}
