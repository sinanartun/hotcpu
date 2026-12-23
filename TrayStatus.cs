using System;
using System.Linq;

namespace HotCPU
{
    /// <summary>
    /// What the single tray icon stands for while "Show temperature on tray icon"
    /// is off: the hottest of the temperatures chosen for the tray, or the CPU
    /// when none is chosen. <see cref="Celsius"/> is null when there is no reading.
    /// </summary>
    internal sealed record TrayStatus(float? Celsius, TemperatureLevel Level, TemperatureLimits Limits, bool NeedsAdministrator, string HoverText)
    {
        internal static TrayStatus From(TemperatureReading reading, AppSettings settings)
        {
            // The level comes first: 78 °C can be hot for a CPU while 80 °C is only warm for a GPU.
            var hottest = reading.AllTemps
                .SelectMany(h => h.Sensors.Select(s => (Device: h, Sensor: s, Limits: settings.LimitsFor(h.Type))))
                .Where(x => settings.TraySensorIds.Contains(x.Sensor.Identifier)
                            && string.Equals(x.Sensor.Type, "Temperature", StringComparison.OrdinalIgnoreCase)
                            && float.IsFinite(x.Sensor.Value) && x.Sensor.Value > 0)
                .OrderByDescending(x => x.Limits.LevelOf(x.Sensor.Value))
                .ThenByDescending(x => x.Sensor.Value)
                .FirstOrDefault();

            if (hottest.Sensor != null)
                return new(hottest.Sensor.Value, hottest.Limits.LevelOf(hottest.Sensor.Value), hottest.Limits, false,
                    TrayHoverText.ForSensor(hottest.Device.Name, hottest.Sensor, isNetwork: false));

            return new(reading.HasCpuTemperature ? reading.Temperature : null, reading.Level, settings.CpuLimits,
                reading.CpuStatus == CpuSensorStatus.ElevationRequired, TrayHoverText.ForMain(reading));
        }
    }
}
