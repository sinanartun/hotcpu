using System;
using System.Collections.Generic;
using Xunit;

namespace HotCPU.Tests
{
    public class SystemMetricsTests
    {
        private static TemperatureReading BuildReading(params HardwareTemps[] hardware) =>
            new TemperatureReading(50f, "Test", null, new List<HardwareTemps>(hardware));

        [Fact]
        public void ExtractRam_ReadsPhysicalMemoryAndComputesTotal()
        {
            var virtualMem = new HardwareTemps("Virtual Memory", "", "Memory");
            virtualMem.Sensors.Add(new SensorTemp("Virtual Memory Used", 40f, "Data", "GB", new[] { 40f }, "/ram/vused"));
            virtualMem.Sensors.Add(new SensorTemp("Virtual Memory Available", 60f, "Data", "GB", new[] { 60f }, "/ram/vavail"));

            var physMem = new HardwareTemps("Generic Memory", "", "Memory");
            physMem.Sensors.Add(new SensorTemp("Memory Used", 24.5f, "Data", "GB", new[] { 24.5f }, "/ram/used"));
            physMem.Sensors.Add(new SensorTemp("Memory Available", 39.5f, "Data", "GB", new[] { 39.5f }, "/ram/avail"));
            physMem.Sensors.Add(new SensorTemp("Memory", 38.3f, "Load", "%", new[] { 38.3f }, "/ram/load"));

            var reading = BuildReading(virtualMem, physMem);

            var ram = SessionSystemMetricsTracker.ExtractRam(reading);

            Assert.Equal(24.5, ram.UsedGb, 2);
            Assert.Equal(39.5, ram.AvailableGb, 2);
            Assert.Equal(64.0, ram.TotalGb, 2);
            Assert.Equal(38.3, ram.UsagePercent, 1);
        }

        [Fact]
        public void ExtractNetwork_SkipsVirtualAdaptersWhenPhysicalExists()
        {
            var virtualNic = new HardwareTemps("vEthernet (Default Switch)", "", "Network");
            virtualNic.Sensors.Add(new SensorTemp("Download Speed", 9_000_000f, "Throughput", "B/s", new[] { 9_000_000f }, "/nic/v/dl"));
            virtualNic.Sensors.Add(new SensorTemp("Upload Speed", 1_000_000f, "Throughput", "B/s", new[] { 1_000_000f }, "/nic/v/ul"));

            var physNic = new HardwareTemps("Realtek Gaming 2.5GbE Family Controller", "", "Network");
            physNic.Sensors.Add(new SensorTemp("Download Speed", 12_500_000f, "Throughput", "B/s", new[] { 12_500_000f }, "/nic/p/dl"));
            physNic.Sensors.Add(new SensorTemp("Upload Speed", 2_500_000f, "Throughput", "B/s", new[] { 2_500_000f }, "/nic/p/ul"));

            var reading = BuildReading(virtualNic, physNic);

            var net = SessionSystemMetricsTracker.ExtractNetwork(reading);

            Assert.Equal(12_500_000, net.DownloadBps, 1);
            Assert.Equal(2_500_000, net.UploadBps, 1);
            Assert.Contains("Realtek", net.AdapterName);
        }

        [Fact]
        public void Tracker_IntegratesSessionBytes_AndSkipsSleepGaps()
        {
            var tracker = new SessionSystemMetricsTracker();
            var t0 = new DateTime(2026, 12, 14, 12, 0, 0, DateTimeKind.Utc);
            var nic = new HardwareTemps("Ethernet", "", "Network");
            nic.Sensors.Add(new SensorTemp("Download Speed", 1_000_000f, "Throughput", "B/s", new[] { 1_000_000f }, "/nic/dl"));
            nic.Sensors.Add(new SensorTemp("Upload Speed", 250_000f, "Throughput", "B/s", new[] { 250_000f }, "/nic/ul"));
            var reading = BuildReading(nic);

            tracker.RecordReading(reading, t0);
            tracker.RecordReading(reading, t0.AddSeconds(2));   // +2 MB down, +0.5 MB up
            tracker.RecordReading(reading, t0.AddSeconds(62));  // 60s sleep gap -> skipped
            tracker.RecordReading(reading, t0.AddSeconds(64));  // +2 MB down, +0.5 MB up

            var snap = tracker.GetNetworkSnapshot();
            Assert.Equal(4_000_000, snap.SessionDownloadedBytes, 1);
            Assert.Equal(1_000_000, snap.SessionUploadedBytes, 1);
            Assert.Equal(1_000_000, snap.PeakDownloadBytesPerSec, 1);

            tracker.ResetNetworkSession(t0.AddSeconds(65));
            var resetSnap = tracker.GetNetworkSnapshot();
            Assert.Equal(0, resetSnap.SessionDownloadedBytes, 1);
            Assert.Equal(0, resetSnap.SessionUploadedBytes, 1);
            Assert.Empty(resetSnap.DownloadHistory);
        }

        [Theory]
        [InlineData(0, "0 bps")]
        [InlineData(-5, "0 bps")]
        [InlineData(100, "800 bps")]
        [InlineData(1_000, "8.00 Kbps")]
        [InlineData(4_560, "36.5 Kbps")]
        [InlineData(124_990, "1.00 Mbps")]
        [InlineData(1_000_000, "8.00 Mbps")]
        [InlineData(4_560_000, "36.5 Mbps")]
        [InlineData(12_500_000, "100 Mbps")]
        [InlineData(124_990_000, "1.00 Gbps")]
        [InlineData(312_500_000, "2.50 Gbps")]
        public void FormatSpeed_ConvertsBytesToBits(double bytesPerSec, string expected)
        {
            Assert.Equal(expected, SessionSystemMetricsTracker.FormatSpeed(bytesPerSec));
        }

        [Theory]
        [InlineData(0, "00K")]
        [InlineData(5_000, "40K")]
        [InlineData(12_450, ".1M")]
        [InlineData(50_000, ".4M")]
        [InlineData(118_700, ".9M")]
        [InlineData(118_750, "01M")]
        [InlineData(625_000, "05M")]
        [InlineData(18_750_000, "150\nM")]
        [InlineData(125_000_000, "1G")]
        public void FormatSpeedCompact_ConvertsBytesToBits(double bytesPerSec, string expected)
        {
            Assert.Equal(expected, SessionSystemMetricsTracker.FormatSpeedCompact(bytesPerSec));
        }

        [Theory]
        [InlineData(1_000, "1.0 KB")]
        [InlineData(15_000_000, "15.0 MB")]
        [InlineData(2_500_000_000, "2.50 GB")]
        public void FormatDataSize_FormatsUnitsCleanly(double bytes, string expected)
        {
            Assert.Equal(expected, SessionSystemMetricsTracker.FormatDataSize(bytes));
        }
    }
}
