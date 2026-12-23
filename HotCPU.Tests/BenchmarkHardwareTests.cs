using System.Text.Json;
using HotCPU.Helpers;
using Xunit;

namespace HotCPU.Tests
{
    public class BenchmarkHardwareTests
    {
        private const long GiB = 1L << 30;

        [Theory]
        [InlineData("ASRock", "X870E Taichi", "ASRock X870E Taichi")]
        [InlineData("ASUSTeK COMPUTER INC.", "ROG STRIX X670E-E GAMING WIFI", "ASUS ROG STRIX X670E-E GAMING WIFI")]
        [InlineData("Micro-Star International Co., Ltd.", "MAG B650 TOMAHAWK WIFI (MS-7D75)", "MSI MAG B650 TOMAHAWK WIFI (MS-7D75)")]
        [InlineData("To be filled by O.E.M.", "Default string", "")]
        public void Motherboard_IsMakerAndModel(string maker, string product, string expected) =>
            Assert.Equal(expected, BenchmarkHardware.DescribeMotherboard(maker, product));

        [Fact]
        public void Memory_ShowsTotalTypeSpeedAndKits()
        {
            var stick = new MemoryModule(48 * GiB, 34, 5600, "Unknown", "F5-6000J2836F48G      ");
            Assert.Equal("96 GB DDR5-5600 · 2 × 48 GB F5-6000J2836F48G", BenchmarkHardware.DescribeMemory(new[] { stick, stick }));
            Assert.Equal("24 GB DDR4-3200 · 16 GB Kingston KF432, 8 GB",
                BenchmarkHardware.DescribeMemory(new[] { new MemoryModule(16 * GiB, 26, 3200, "Kingston", "KF432"), new MemoryModule(8 * GiB, 26, 3200, "04CB", "") }));
            Assert.Equal("", BenchmarkHardware.DescribeMemory(Array.Empty<MemoryModule>()));
        }

        [Theory]
        [InlineData("NVMe Samsung SSD 990 PRO 2TB", "S6Z1NJ0", 17, 2_000_398_934_016, "Samsung SSD 990 PRO 2TB (2 TB)")]
        [InlineData("ATA WDC WD40-WCC4E1234567", "WCC4E1234567", 11, 4_000_787_030_016, "WDC WD40- (4 TB)")]
        [InlineData("AMD-RAID Array 1", "", DiskModel.BusRaid, 3_999_667_322_880, "AMD-RAID Array 1 (4 TB)")]
        [InlineData("Intel Family Photos", "", DiskModel.BusRaid, 1_000_204_886_016, "Intel RAID (1 TB)")]
        [InlineData("SanDisk Ultra", "123456", 7, 64_000_000_000, "")]
        public void Disk_IsTheWindowsDiskWithoutSerialOrNameGivenByTheUser(string name, string serial, int bus, long bytes, string expected)
        {
            var other = new DiskModel("KINGSTON SA2000M81000G", "", 17, 1_000_204_886_016, false);
            Assert.Equal(expected, BenchmarkHardware.DescribeDisk(new[] { other, new DiskModel(name, serial, bus, bytes, true) }));
            Assert.Equal("", BenchmarkHardware.DescribeDisk(new[] { other }));
        }

        [Fact]
        public void Gpus_LeaveOutVirtualDisplaysAndPutBuiltInGraphicsLast()
        {
            Assert.Equal("NVIDIA GeForce RTX 5080, AMD Radeon(TM) Graphics", BenchmarkHardware.DescribeGpus(new[]
            {
                ("Meta Virtual Monitor", @"ROOT\DISPLAY\0000"),
                ("AMD Radeon(TM) Graphics", @"PCI\VEN_1002"),
                ("NVIDIA GeForce RTX 5080", @"PCI\VEN_10DE"),
            }));
            Assert.Equal("Intel(R) Arc(TM) A770 Graphics, Intel(R) UHD Graphics 770", BenchmarkHardware.DescribeGpus(new[]
            {
                ("Intel(R) UHD Graphics 770", @"PCI\VEN_8086"), ("Intel(R) Arc(TM) A770 Graphics", @"PCI\VEN_8086"),
            }));
        }

        [Fact]
        public void Monitors_ShowModelResolutionAndRefreshRate()
        {
            Assert.Equal("AOC CU34G2XP 3440×1440 180 Hz, 2560×1600 60 Hz", BenchmarkHardware.DescribeMonitors(new[]
            {
                new MonitorInfoProvider.RawMonitor("CU34G2XP", true, 0xE305, 0x2402, "", 1440, 3440, 179.98),
                new MonitorInfoProvider.RawMonitor("", true, 0xE305, 1, "", 2560, 1600, 59.94),
                new MonitorInfoProvider.RawMonitor("Meta Virtual Monitor", false, 0, 0, "", 1920, 1080, 60, IsVirtual: true),
            }));
            Assert.Equal("1920×1080 60 Hz", BenchmarkHardware.DescribeMonitors(new[]
            {
                new MonitorInfoProvider.RawMonitor("Anna's screen", true, 0xE305, 1, "", 1920, 1080, 60, IsNameForced: true),
            }));
        }

        [Fact]
        public void Input_KeepsOnlyRealModelNames()
        {
            InputDevice Device(string path, bool keyboard, string maker, string product) => new(@"\\?\HID#" + path + "#8&1&0&0000#{0}", keyboard, maker, product);
            var devices = new[]
            {
                // One mouse with an interface for macro keys, one keyboard with one for its wheel.
                Device("VID_046D&PID_C092&MI_01&Col01", true, "Logitech", "G203 LIGHTSYNC Gaming Mouse"),
                Device("VID_046D&PID_C092&MI_00", false, "Logitech", "G203 LIGHTSYNC Gaming Mouse"),
                Device("VID_1B1C&PID_1B49&MI_00", true, "Corsair", "Corsair K70 RGB MK.2"),
                Device("VID_1B1C&PID_1B49&MI_01&Col02", false, "Corsair", "Corsair K70 RGB MK.2"),
                Device("VID_046D&PID_C52B&MI_00", true, "Logitech", "USB Receiver"),
                Device("VID_046D&PID_C52C&MI_02", true, "Logitech", "Cordless Device"),
                Device("VID_0000&PID_0001", false, "PixArt", "USB Optical Mouse"),
                Device("{00001124-0000-1000-8000-00805F9B34FB}_VID&0002046D_PID&B342", true, "", "Anna's keyboard"),
                Device("ELAN0001&Col01", false, "", "Touchpad"),
            };
            Assert.Equal(new[] { "Logitech G203 LIGHTSYNC Gaming Mouse" }, InputDeviceReader.Models(devices, keyboards: false));
            Assert.Equal(new[] { "Corsair K70 RGB MK.2" }, InputDeviceReader.Models(devices, keyboards: true));
        }

        [Fact]
        public void Upload_HasHardwareOnlyWhenTheUserAgrees()
        {
            var entry = new BenchmarkRunEntry(new BenchmarkResult { Score = 5, CpuName = "CPU" });
            var hardware = new BenchmarkHardware("Board", "RAM", "Disk", "GPU", "Monitor", "Mouse", "");

            using var with = JsonDocument.Parse(BenchmarkLeaderboardClient.BuildPayload(entry, "machine-1", "synan", hardware));
            var sent = with.RootElement.GetProperty("hardware").EnumerateObject().ToDictionary(p => p.Name, p => p.Value.GetString());
            Assert.Equal(new[] { "disks", "gpu", "keyboard", "memory", "monitors", "motherboard", "mouse" }, sent.Keys.OrderBy(k => k));
            Assert.Equal("Board", sent["motherboard"]);
            Assert.Equal(6, hardware.Rows.Count());

            using var without = JsonDocument.Parse(BenchmarkLeaderboardClient.BuildPayload(entry, "machine-1", "synan", null));
            Assert.Equal(JsonValueKind.Null, without.RootElement.GetProperty("hardware").ValueKind);
        }

        [Fact]
        public void Read_FindsNoSerialNumbersOnThisPc()
        {
            var hardware = BenchmarkHardware.Read();
            string all = string.Join("\n", hardware.Rows.Select(r => r.Value));
            Assert.DoesNotContain(DiskMonitor.ReadModels(), d => d.Serial.Length >= 6 && all.Contains(d.Serial, StringComparison.OrdinalIgnoreCase));
        }
    }
}
