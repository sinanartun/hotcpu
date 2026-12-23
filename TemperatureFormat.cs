using System;
using System.Globalization;

namespace HotCPU
{
    /// <summary>
    /// Writes temperatures in the unit the user chose. Everything inside the app
    /// (settings, sensors, logs, leaderboard uploads) stays in °C; only the
    /// text on screen goes through here.
    /// </summary>
    internal static class TemperatureFormat
    {
        internal const string CelsiusUnit = "°C";

        public static bool UseFahrenheit { get; private set; }

        /// <summary>Call after loading or changing the settings.</summary>
        public static void Apply(AppSettings settings) => UseFahrenheit = settings.UseFahrenheit;

        public static string Unit => UseFahrenheit ? "°F" : CelsiusUnit;

        public static double ToDisplay(double celsius) => Convert(celsius, UseFahrenheit);

        internal static double Convert(double celsius, bool toFahrenheit) =>
            toFahrenheit ? celsius * 1.8 + 32 : celsius;

        internal static double ToCelsius(double value, bool fromFahrenheit) =>
            fromFahrenheit ? (value - 32) / 1.8 : value;

        /// <summary>Whole degrees without the unit: "65".</summary>
        public static string Number(double celsius) =>
            Math.Round(ToDisplay(celsius)).ToString("0", CultureInfo.CurrentCulture);

        /// <summary>Whole degrees with the unit: "65°C".</summary>
        public static string Text(double celsius) => Number(celsius) + Unit;

        /// <summary>One decimal with the unit: "65.4°C".</summary>
        public static string Precise(double celsius) => $"{ToDisplay(celsius):0.0}{Unit}";

        /// <summary>True where people expect °F, for the default on a first start.</summary>
        internal static bool IsFahrenheitRegion(RegionInfo region) =>
            region.TwoLetterISORegionName is "US" or "BS" or "BZ" or "KY" or "PW" or "FM" or "MH" or "LR"
                or "PR" or "GU" or "VI" or "AS" or "MP";
    }
}
