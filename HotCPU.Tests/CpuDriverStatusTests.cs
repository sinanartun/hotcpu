using System.Collections.Generic;
using Xunit;

namespace HotCPU.Tests
{
    /// <summary>
    /// Tests for the CPU-sensor status surfaced on <see cref="TemperatureReading"/>.
    /// These cover the user-visible behavior for the "CPU temperature unavailable"
    /// case that used to silently surface a non-CPU sensor as the CPU temperature.
    /// </summary>
    public class CpuDriverStatusTests
    {
        [Fact]
        public void HasCpuTemperature_TrueForAvailablePositiveTemp()
        {
            var reading = new TemperatureReading(50f, "CPU", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.Available);
            Assert.True(reading.HasCpuTemperature);
        }

        [Fact]
        public void HasCpuTemperature_FalseWhenDriverMissing()
        {
            var reading = new TemperatureReading(0f, "CPU", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.DriverMissing);
            Assert.False(reading.HasCpuTemperature);
        }

        [Fact]
        public void HasCpuTemperature_FalseWhenCpuNotDetected()
        {
            var reading = new TemperatureReading(0f, "CPU", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
            Assert.False(reading.HasCpuTemperature);
        }

        [Fact]
        public void DisplayText_ShowsDashesWhenCpuUnavailable()
        {
            var reading = new TemperatureReading(0f, "CPU", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.DriverMissing);
            Assert.Equal("--", reading.DisplayText);
        }

        [Fact]
        public void DisplayText_ShowsNumberWhenAvailable()
        {
            var reading = new TemperatureReading(63.8f, "Ryzen 9", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.Available);
            Assert.Equal("64", reading.DisplayText);
        }

        [Fact]
        public void TooltipText_MentionsPawnIoWhenDriverMissing()
        {
            var reading = new TemperatureReading(0f, "Ryzen 9 9950X3D", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.DriverMissing);
            // Should NOT pretend there is a temperature value.
            Assert.DoesNotContain("0°C", reading.TooltipText);
            Assert.Contains("PawnIO", reading.TooltipText);
        }

        [Fact]
        public void TooltipText_StatesCpuNotDetected()
        {
            var reading = new TemperatureReading(0f, "CPU", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
            Assert.Contains("not detected", reading.TooltipText);
        }

        [Fact]
        public void Level_StaysCoolWhenCpuUnavailable_RegardlessOfTemperatureField()
        {
            // Defensive: even if the numeric field somehow contains garbage
            // (e.g. from a stale reading), status-driven fallback keeps the
            // tray icon from turning red.
            var reading = new TemperatureReading(99f, "CPU", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.DriverMissing);
            Assert.Equal(TemperatureLevel.Cool, reading.Level);
        }

        [Fact]
        public void PawnIoReleasesUrl_UsesOfficialGithubSource()
        {
            // Guard against typos in the link that opens from the tray menu.
            Assert.StartsWith("https://github.com/", CpuDriverHelper.PawnIoReleasesUrl);
            Assert.Contains("PawnIO.Setup/releases", CpuDriverHelper.PawnIoReleasesUrl);
        }

        [Fact]
        public void TooltipText_DriverMissing_FitsNotifyIconLimitForLongRyzenName()
        {
            var reading = new TemperatureReading(0f, "AMD Ryzen 9 9950X3D", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.DriverMissing);
            Assert.True(reading.TooltipText.Length <= 63, $"Tooltip exceeded 63 chars: '{reading.TooltipText}' ({reading.TooltipText.Length})");
        }

        [Fact]
        public void ElevationRequired_ShowsDashesAndFitsTooltipLimit()
        {
            var reading = new TemperatureReading(0f, "AMD Ryzen 9 9950X3D", new AppSettings(), new List<HardwareTemps>(), CpuSensorStatus.ElevationRequired);
            Assert.False(reading.HasCpuTemperature);
            Assert.Equal("--", reading.DisplayText);
            Assert.Equal(TemperatureLevel.Cool, reading.Level);
            Assert.Contains("Administrator", reading.TooltipText);
            Assert.True(reading.TooltipText.Length <= 63, $"Tooltip exceeded 63 chars: '{reading.TooltipText}' ({reading.TooltipText.Length})");
        }

        [Theory]
        [InlineData(false, false, 2, "NotInstalled")]  // Nothing present
        [InlineData(false, true,  2, "NotRunning")]    // Stopped DEMAND_START DriverStore service only
        [InlineData(true,  true,  2, "NotRunning")]    // Installed, but service stopped
        [InlineData(true,  true,  5, "AccessDenied")]  // Restricted mode (non-admin denied)
        [InlineData(false, true,  5, "AccessDenied")]  // Restricted mode without Uninstall entry
        [InlineData(false, true,  0, "NotInstalled")]  // Device openable, but LHM Uninstall key missing
        [InlineData(true,  true,  0, "Ready")]         // Properly installed, running, and accessible
        public void ClassifyDriverState_DistinguishesAllFailureModes(
            bool hasUninstall,
            bool hasServiceOrFile,
            int deviceOpenError,
            string expected)
        {
            Assert.Equal(expected, CpuDriverHelper.ClassifyDriverState(hasUninstall, hasServiceOrFile, deviceOpenError).ToString());
        }

        [Theory]
        [InlineData(false, "AccessDenied", false, true)]   // Non-admin + PawnIO access denied -> auto-elevate
        [InlineData(true,  "AccessDenied", false, false)]  // Already admin -> never re-elevate
        [InlineData(false, "AccessDenied", true,  false)]  // --no-elevate set -> prevent loop
        [InlineData(false, "NotInstalled", false, false)]  // PawnIO not installed -> no UAC on startup
        [InlineData(false, "NotRunning",   false, false)]  // PawnIO stopped -> no UAC on startup
        [InlineData(false, "Ready",        false, false)]  // PawnIO already accessible -> no UAC on startup
        public void ShouldAutoElevateAtStartup_OnlyTriggersWhenNeeded(
            bool isAdmin,
            string driverStateName,
            bool hasNoElevateArg,
            bool expected)
        {
            var state = System.Enum.Parse<PawnIoDriverState>(driverStateName);
            var args = hasNoElevateArg ? new[] { Program.NoElevateArg } : System.Array.Empty<string>();
            Assert.Equal(expected, Program.ShouldAutoElevateAtStartup(args, isAdmin, state));
        }

        [Fact]
        public void ShouldAutoElevateAtStartup_RespectsDeclineAndLogon()
        {
            var noArgs = System.Array.Empty<string>();
            // Declined earlier -> don't ask again.
            Assert.False(Program.ShouldAutoElevateAtStartup(noArgs, false, PawnIoDriverState.AccessDenied, autoElevateEnabled: false));
            // Started by the Windows startup task at sign-in -> never prompt.
            Assert.False(Program.ShouldAutoElevateAtStartup(noArgs, false, PawnIoDriverState.AccessDenied, autoElevateEnabled: true, launchedAtLogon: true));
            // Manual launch, not declined -> prompt.
            Assert.True(Program.ShouldAutoElevateAtStartup(noArgs, false, PawnIoDriverState.AccessDenied, autoElevateEnabled: true, launchedAtLogon: false));
        }
    }
}
