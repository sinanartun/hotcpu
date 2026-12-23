using System;
using System.Collections.Generic;
using System.Linq;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    /// <summary>
    /// What a tray icon says on hover: always which device a value comes from.
    /// A long device name is shortened, never the value.
    /// </summary>
    internal static class TrayHoverText
    {
        /// <summary>The most that <see cref="System.Windows.Forms.NotifyIcon.Text"/> takes.</summary>
        internal const int MaxLength = 127;

        /// <summary>The main icon: the CPU and every graphics card, one per line.</summary>
        internal static string ForMain(TemperatureReading reading)
        {
            var lines = new List<string> { reading.CpuTooltipText };
            var gpus = reading.AllTemps
                .Where(h => h.Type.Contains("Gpu", StringComparison.Ordinal) && h.MaxTemp != null)
                .Select(h => (h.Name, Value: ": " + TemperatureFormat.Text(h.MaxTemp!.Value)));
            foreach (var (name, value) in gpus)
            {
                int room = MaxLength - lines.Sum(l => l.Length + 1);
                if (room < value.Length + 8) break; // No room for a name anyone could recognise.
                lines.Add(Shorten(name, room - value.Length) + value);
            }
            return Shorten(string.Join("\n", lines), MaxLength);
        }

        /// <summary>An icon for one chosen sensor: the device, then the sensor and its value.</summary>
        internal static string ForSensor(string device, SensorTemp sensor, bool isNetwork)
        {
            string value = sensor.Unit switch
            {
                TemperatureFormat.CelsiusUnit => TemperatureFormat.Text(sensor.Value),
                "B/s" when isNetwork => SessionSystemMetricsTracker.FormatSpeed(sensor.Value),
                "B/s" => StringHelper.FormatBytesPerSecond(sensor.Value),
                "%" or "RPM" => $"{Math.Round(sensor.Value):0} {sensor.Unit}",
                _ => $"{sensor.Value:0.#} {sensor.Unit}".TrimEnd(),
            };
            string line = Shorten(sensor.Name, 60) + ": " + LocalizationService.KeepTogether(value);
            return Shorten(device, MaxLength - line.Length - 1) + "\n" + line;
        }

        private static string Shorten(string text, int length) =>
            text.Length <= length ? text : text[..(length - 1)] + "…";
    }
}
