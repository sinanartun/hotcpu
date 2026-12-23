using System.Globalization;
using System.IO;
using Xunit;

namespace HotCPU.Tests
{
    public class TemperatureUnitTests
    {
        [Theory]
        [InlineData(0, 32)]
        [InlineData(65, 149)]
        [InlineData(100, 212)]
        public void ConvertsBothWays(double celsius, double fahrenheit)
        {
            Assert.Equal(fahrenheit, TemperatureFormat.Convert(celsius, true), 6);
            Assert.Equal(celsius, TemperatureFormat.ToCelsius(fahrenheit, true), 6);
            Assert.Equal(celsius, TemperatureFormat.Convert(celsius, false));
        }

        [Fact]
        public void EveryFahrenheitLimitSurvivesSavingInCelsius()
        {
            for (int f = 86; f <= 210; f++)
                Assert.Equal(f, System.Math.Round(TemperatureFormat.Convert(TemperatureFormat.ToCelsius(f, true), true)));
        }

        [Theory]
        [InlineData("en-US", true)]
        [InlineData("tr-TR", false)]
        [InlineData("en-GB", false)]
        public void FirstStartFollowsTheRegion(string region, bool expected) =>
            Assert.Equal(expected, TemperatureFormat.IsFahrenheitRegion(new RegionInfo(region)));

        [Fact]
        public void OldSettingsFile_KeepsItsLimitsForBothAndStaysInCelsius()
        {
            string path = Path.GetTempFileName();
            try
            {
                File.WriteAllText(path, "{\"WarmThreshold\":60,\"HotThreshold\":72,\"CriticalThreshold\":80}");
                var settings = AppSettings.Load(path);
                Assert.Equal(new TemperatureLimits(60, 72, 80), settings.CpuLimits);
                Assert.Equal(new TemperatureLimits(60, 72, 80), settings.GpuLimits);
                Assert.False(settings.UseFahrenheit);
                Assert.False(settings.TemperatureAlertEnabled);

                settings.CpuLimits = new(50, 60, 70);
                settings.Save(path);
                settings = AppSettings.Load(path);
                Assert.Equal(new TemperatureLimits(50, 60, 70), settings.CpuLimits);
                Assert.Equal(new TemperatureLimits(60, 72, 80), settings.GpuLimits);
            }
            finally { File.Delete(path); }
        }

        [Fact]
        public void LimitsFollowTheHardware()
        {
            var settings = AppSettings.CreateDefault();
            Assert.Equal(settings.GpuLimits, settings.LimitsFor("GpuAmd"));
            Assert.Equal(settings.CpuLimits, settings.LimitsFor("Cpu"));
            Assert.Equal(settings.CpuLimits, settings.LimitsFor("Storage"));
            Assert.Equal(TemperatureLevel.Hot, settings.GpuLimits.LevelOf(80));
            Assert.Equal(TemperatureLevel.Critical, settings.CpuLimits.LevelOf(80));
        }
    }
}
