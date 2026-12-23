using System;
using System.Collections.Generic;
using System.Windows.Forms;
using Xunit;

namespace HotCPU.Tests
{
    public class TemperatureAlertMonitorTests
    {
        private static readonly DateTime Start = new(2026, 1, 1, 12, 0, 0, DateTimeKind.Utc);

        private readonly TemperatureAlertMonitor _monitor = new();
        private readonly AppSettings _settings = new()
        {
            TemperatureAlertEnabled = true,
            TemperatureAlertSeconds = 10,
            CpuLimits = new(60, 70, 80),
            GpuLimits = new(60, 75, 85),
        };
        private DateTime _now = Start;

        private static HardwareTemps Gpu(string name, float core, float hotSpot)
        {
            var gpu = new HardwareTemps(name, "", "GpuNvidia");
            gpu.Sensors.Add(new SensorTemp("Hot Spot", hotSpot, "Temperature", "°C", Array.Empty<float>(), name + "/hot"));
            gpu.Sensors.Add(new SensorTemp("Core", core, "Temperature", "°C", Array.Empty<float>(), name + "/core"));
            return gpu;
        }

        /// <summary>Feeds one reading per second and counts the alerts.</summary>
        private int Run(int seconds, float cpu, params HardwareTemps[] gpus)
        {
            int alerts = 0;
            for (int i = 0; i < seconds; i++)
            {
                _now = _now.AddSeconds(1);
                alerts += _monitor.Update(new TemperatureReading(cpu, "CPU", _settings, new List<HardwareTemps>(gpus)), _settings, _now).Count;
            }
            return alerts;
        }

        [Fact]
        public void AlertsOnceAfterTheChosenTime()
        {
            Assert.Equal(0, Run(10, 82));
            Assert.Equal(1, Run(1, 82));
            Assert.Equal(0, Run(3600, 82)); // stays hot: no repeats
        }

        [Fact]
        public void ShortPeaksDoNotAlert()
        {
            for (int i = 0; i < 20; i++)
            {
                Assert.Equal(0, Run(8, 85));
                Assert.Equal(0, Run(2, 75));
            }
        }

        [Fact]
        public void TemperatureAroundTheLimitDoesNotRepeat_CoolingDownDoes()
        {
            Assert.Equal(1, Run(11, 82));
            for (int i = 0; i < 20; i++)
                Assert.Equal(0, Run(120, 78) + Run(30, 82)); // 78 is within the cool-down margin
            Assert.Equal(0, Run(30, 60) + Run(20, 82)); // cooled down too briefly
            Assert.Equal(0, Run(62, 60));
            Assert.Equal(1, Run(11, 82));
        }

        [Fact]
        public void DisabledOrWithoutSensor_NeverAlerts()
        {
            Assert.Equal(0, Run(60, 0));
            _settings.TemperatureAlertEnabled = false;
            Assert.Equal(0, Run(60, 95));
        }

        [Fact]
        public void SleepIsNotCountedAsTimeSpentHot()
        {
            Assert.Equal(0, Run(5, 82));
            _now = _now.AddHours(8);
            Assert.Equal(0, Run(5, 82));
        }

        [Fact]
        public void GpusUseTheirOwnLimitAndTheCoreSensor()
        {
            Assert.Equal(0, Run(60, 50, Gpu("A", 83, 97), Gpu("B", 40, 45)));
            Assert.Equal(1, Run(60, 50, Gpu("A", 86, 97), Gpu("B", 40, 45)));
            Assert.Equal(1, Run(60, 50, Gpu("A", 86, 97), Gpu("B", 90, 95)));
        }

        [Fact]
        public void NotifyIconStillHasTheFieldsTheSilentNotificationNeeds()
        {
            using var icon = new NotifyIcon { Icon = System.Drawing.SystemIcons.Application, Visible = true };
            Assert.True(TrayNotification.TryGetIdentity(icon, out _, out uint id));
            Assert.True(id > 0);
        }
    }
}
