using System;

namespace HotCPU
{
    /// <summary>The temperatures (°C) where a device counts as warm, hot and critical.</summary>
    internal readonly record struct TemperatureLimits(double Warm, double Hot, double Critical)
    {
        public TemperatureLevel LevelOf(double celsius)
        {
            // Comparisons with NaN are false, so a bad reading ends up as Cool.
            if (celsius >= Critical) return TemperatureLevel.Critical;
            if (celsius >= Hot) return TemperatureLevel.Hot;
            return celsius >= Warm ? TemperatureLevel.Warm : TemperatureLevel.Cool;
        }

        /// <summary>
        /// Keeps the limits strictly Warm &lt; Hot &lt; Critical (otherwise levels
        /// are skipped and tray colors flicker) and inside the range the
        /// Settings window can show. Each one leaves room for those above it.
        /// </summary>
        public TemperatureLimits Clamp(double min)
        {
            const double max = AppSettings.MaxThreshold;
            double warm = Math.Clamp(Finite(Warm), min, max - 2);
            double hot = Math.Clamp(Finite(Hot), warm + 1, max - 1);
            double critical = Math.Clamp(Finite(Critical), hot + 1, max);
            return new(warm, hot, critical);
        }

        private static double Finite(double value) => double.IsFinite(value) ? value : 0;
    }
}
