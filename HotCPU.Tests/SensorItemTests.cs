using Xunit;

namespace HotCPU.Tests
{
    public class SensorItemTests
    {
        [Theory]
        [InlineData("1.5", 1.5)]
        [InlineData("1,5", 1.5)]   // comma-decimal locales: must not become 15
        [InlineData(" 2 ", 2.0)]
        public void TryParseSeconds_AcceptsDotAndComma(string text, double expected)
        {
            Assert.True(SettingsForm.TryParseSeconds(text, out var seconds));
            Assert.Equal((decimal)expected, seconds);
        }

        [Theory]
        [InlineData("")]
        [InlineData("abc")]
        [InlineData("1,000.5")]
        public void TryParseSeconds_RejectsGarbage(string text)
        {
            Assert.False(SettingsForm.TryParseSeconds(text, out _));
        }

        [Fact]
        public void AverageValue_UsesHistoryMean_NotInstantaneousZero()
        {
            // Sensor is 0 right now, but history shows real activity.
            var item = new SettingsForm.SensorItem(
                "Core 0",
                "cpu/0",
                value: 0f,
                unit: "%",
                history: new[] { 12f, 18f, 0f, 22f, 15f });

            Assert.Equal(0f, item.Value);
            Assert.True(item.AverageValue > 10f);
            Assert.True(item.IsSignificantlyNonZero);
        }

        [Fact]
        public void AverageValue_FallsBackToValue_WhenHistoryEmpty()
        {
            var item = new SettingsForm.SensorItem("Fan", "fan/1", value: 1200f, unit: "RPM");

            Assert.Equal(1200f, item.AverageValue);
            Assert.True(item.IsSignificantlyNonZero);
        }

        [Fact]
        public void ToString_ShowsNetworkInBitsAndDiskInBytes()
        {
            var net = new SettingsForm.SensorItem("Download Speed", "/nic/x/dl", 12_500_000f, "B/s", isNetwork: true);
            var disk = new SettingsForm.SensorItem("Read Rate", "/nvme/0/read", 12_500_000f, "B/s");

            Assert.Equal("Download Speed (100 Mbps)", net.ToString());
            Assert.EndsWith(" MB/s)", disk.ToString());
        }

        [Fact]
        public void IsSignificantlyNonZero_False_WhenAverageNearZero()
        {
            var item = new SettingsForm.SensorItem(
                "Idle",
                "net/up",
                value: 0.001f,
                unit: "KB/s",
                history: new[] { 0f, 0f, 0.002f, 0f });

            Assert.False(item.IsSignificantlyNonZero);
        }

        [Fact]
        public void UpdateFromSensor_RefreshesHistoryForNonZeroCheck()
        {
            var item = new SettingsForm.SensorItem("Load", "cpu/load", 0f, "%", history: new[] { 0f });

            Assert.False(item.IsSignificantlyNonZero);

            var live = new SensorTemp("Load", 0f, "Load", "%", new[] { 40f, 55f, 30f }, "cpu/load");
            item.UpdateFromSensor(live);

            Assert.Equal(0f, item.Value); // current still 0
            Assert.True(item.IsSignificantlyNonZero); // average of history is not
        }
    }
}
