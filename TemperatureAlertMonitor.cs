using System;
using System.Collections.Generic;
using System.Linq;

namespace HotCPU
{
    internal sealed record TemperatureAlert(string DeviceName, double Celsius);

    /// <summary>
    /// Decides when to warn that the CPU or a GPU stays critical. Each device
    /// gives one alert, and the next one only after it has really cooled down.
    /// </summary>
    internal sealed class TemperatureAlertMonitor
    {
        /// <summary>A device has cooled down when it stays this far below its limit...</summary>
        internal const double CoolDownMargin = 3;
        /// <summary>...for this long. Stops a temperature around the limit from alerting again and again.</summary>
        internal static readonly TimeSpan CoolDownTime = TimeSpan.FromMinutes(1);
        // The slowest refresh is 60 s. A longer gap means the PC slept.
        private static readonly TimeSpan MaxGap = TimeSpan.FromSeconds(90);

        private sealed class DeviceState
        {
            public DateTime LastSeen;
            public DateTime? HotSince;
            public DateTime? CoolSince;
            public bool Alerted;
        }

        private readonly Dictionary<string, DeviceState> _devices = new(StringComparer.OrdinalIgnoreCase);

        /// <returns>The devices to warn about now; usually none.</returns>
        public List<TemperatureAlert> Update(TemperatureReading reading, AppSettings settings, DateTime now)
        {
            var alerts = new List<TemperatureAlert>();
            if (!settings.TemperatureAlertEnabled)
            {
                _devices.Clear();
                return alerts;
            }

            var hold = TimeSpan.FromSeconds(settings.TemperatureAlertSeconds);
            if (reading.HasCpuTemperature && IsDue("cpu", reading.Temperature, settings.CpuLimits.Critical, hold, now))
                alerts.Add(new(reading.CpuName, reading.Temperature));

            foreach (var gpu in reading.AllTemps.Where(h => h.Type.Contains("Gpu", StringComparison.OrdinalIgnoreCase)))
            {
                if (GetGpuTemperature(gpu) is float temp && IsDue(gpu.Name, temp, settings.GpuLimits.Critical, hold, now))
                    alerts.Add(new(gpu.Name, temp));
            }
            return alerts;
        }

        /// <summary>
        /// The core temperature. Hot spot and memory normally run 10-20 °C higher
        /// and would raise false alarms, so they only count when there is no core sensor.
        /// </summary>
        internal static float? GetGpuTemperature(HardwareTemps gpu) =>
            gpu.Sensors.FirstOrDefault(s => s.Type == "Temperature" && s.Name.StartsWith("Core", StringComparison.OrdinalIgnoreCase))?.Value
            ?? gpu.MaxTemp;

        private bool IsDue(string key, double celsius, double critical, TimeSpan hold, DateTime now)
        {
            if (!_devices.TryGetValue(key, out var state))
                _devices[key] = state = new DeviceState { LastSeen = now };

            if (now - state.LastSeen > MaxGap || now < state.LastSeen)
                state.HotSince = state.CoolSince = null;
            state.LastSeen = now;

            if (celsius >= critical)
            {
                state.HotSince ??= now;
                state.CoolSince = null;
                if (state.Alerted || now - state.HotSince < hold) return false;
                state.Alerted = true;
                return true;
            }

            state.HotSince = null;
            if (celsius >= critical - CoolDownMargin)
            {
                state.CoolSince = null;
            }
            else
            {
                state.CoolSince ??= now;
                if (now - state.CoolSince >= CoolDownTime) state.Alerted = false;
            }
            return false;
        }
    }
}
