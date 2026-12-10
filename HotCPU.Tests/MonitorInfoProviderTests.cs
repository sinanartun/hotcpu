using System.Collections.Generic;
using HotCPU.Helpers;
using Xunit;

namespace HotCPU.Tests
{
    public class MonitorInfoProviderTests
    {
        // DISPLAYCONFIG_TARGET_DEVICE_NAME reports EDID bytes 8-9 as a little-endian
        // word: "AOC" is EDID 0x05E3 -> 0xE305, "PHL" is EDID 0x410C -> 0x0C41.
        [Theory]
        [InlineData((ushort)0xE305, "AOC")]
        [InlineData((ushort)0x0C41, "PHL")]
        [InlineData((ushort)0xAC10, "DEL")]
        [InlineData((ushort)0x2D4C, "SAM")]
        public void DecodePnpManufacturer_DecodesEdidId(ushort raw, string expected)
        {
            Assert.Equal(expected, MonitorInfoProvider.DecodePnpManufacturer(raw));
        }

        [Fact]
        public void DecodePnpManufacturer_InvalidIdFallsBackToHex()
        {
            Assert.Equal("0000", MonitorInfoProvider.DecodePnpManufacturer(0));
        }

        [Theory]
        [InlineData(3440, 1440, 45)] // 21:9 ultrawide
        [InlineData(5120, 1440, 45)] // 32:9 super-ultrawide
        [InlineData(3840, 2160, 45)] // 4K
        [InlineData(1920, 1080, 30)]
        [InlineData(2560, 1440, 30)]
        [InlineData(0, 0, 30)]       // unknown resolution
        public void GetDefaultWatts_UltrawideAnd4kGetMore(int width, int height, int expected)
        {
            Assert.Equal(expected, MonitorInfoProvider.GetDefaultWatts(width, height));
        }

        [Fact]
        public void BuildMonitors_UsesManufacturerAndProductCode()
        {
            var monitors = MonitorInfoProvider.BuildMonitors(new[]
            {
                new MonitorInfoProvider.RawMonitor("CU34G2XP", true, 0xE305, 0x2402,
                    @"\\?\DISPLAY#AOC2402#5&1a2b3c&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}", 3440, 1440),
                new MonitorInfoProvider.RawMonitor("", true, 0x0C41, 0xC18F,
                    @"\\?\DISPLAY#PHLC18F#5&1a2b3c&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}", 1920, 1080),
            });

            Assert.Equal(2, monitors.Count);
            Assert.Equal(new ConnectedMonitor("AOC-2402", "CU34G2XP", 3440, 1440), monitors[0]);
            Assert.Equal("PHL-C18F", monitors[1].Id);
            Assert.Equal("Monitor 2", monitors[1].Name);
        }

        [Fact]
        public void BuildMonitors_DisambiguatesIdenticalModelsStably()
        {
            var raw = new[]
            {
                new MonitorInfoProvider.RawMonitor("VG27", true, 0xB306, 0x27A1, @"\\?\DISPLAY#AUS27A1#5&aa&0&UID1#{x}", 2560, 1440),
                new MonitorInfoProvider.RawMonitor("VG27", true, 0xB306, 0x27A1, @"\\?\DISPLAY#AUS27A1#5&aa&0&UID2#{x}", 2560, 1440),
            };

            var first = MonitorInfoProvider.BuildMonitors(raw);
            var second = MonitorInfoProvider.BuildMonitors(raw);

            Assert.NotEqual(first[0].Id, first[1].Id);
            Assert.StartsWith("AUS-27A1-", first[0].Id);
            Assert.Equal(first[0].Id, second[0].Id);
            Assert.Equal(first[1].Id, second[1].Id);
        }

        [Fact]
        public void BuildMonitors_WithoutEdidIdsUsesHardwareIdFromPath()
        {
            var monitors = MonitorInfoProvider.BuildMonitors(new[]
            {
                new MonitorInfoProvider.RawMonitor("Generic", false, 0, 0, @"\\?\DISPLAY#ABC1234#5&1&0&UID1#{x}", 1920, 1080),
            });

            Assert.Equal("ABC1234", monitors[0].Id);
        }

        [Fact]
        public void GetConnected_DoesNotThrow()
        {
            IReadOnlyList<ConnectedMonitor> monitors = MonitorInfoProvider.Refresh();
            Assert.NotNull(monitors);
            foreach (var m in monitors)
                System.Console.WriteLine($"Detected monitor: {m.Id} | {m.Name} | {m.Width}x{m.Height}");
            MonitorInfoProvider.Shutdown();
        }
    }
}
