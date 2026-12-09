using System;
using System.Drawing;
using Microsoft.Win32;

namespace HotCPU.Helpers
{
    internal static class ThemeHelper
    {
        public static bool IsDarkMode(AppSettings settings)
        {
            var mode = (settings.ThemeMode ?? "Auto").Trim().ToLowerInvariant();
            if (mode == "dark") return true;
            if (mode == "light") return false;

            // Auto mode: Detect from Windows
            return !GetSystemIsLightTheme();
        }

        // Read on every tray icon render, so cache it and invalidate when Windows
        // reports a personalization change.
        private static bool? _cachedSystemIsLight;
        private static bool _subscribed;
        private static readonly object _cacheLock = new();

        private static bool GetSystemIsLightTheme()
        {
            lock (_cacheLock)
            {
                if (!_subscribed)
                {
                    _subscribed = true;
                    try
                    {
                        SystemEvents.UserPreferenceChanged += (_, e) =>
                        {
                            if (e.Category == UserPreferenceCategory.General ||
                                e.Category == UserPreferenceCategory.VisualStyle ||
                                e.Category == UserPreferenceCategory.Color)
                            {
                                lock (_cacheLock) { _cachedSystemIsLight = null; }
                            }
                        };
                    }
                    catch { /* no message pump (tests): fall back to reading every time */ _subscribed = false; }
                }

                if (_cachedSystemIsLight is bool cached && _subscribed)
                    return cached;

                bool value = ReadSystemIsLightTheme();
                _cachedSystemIsLight = value;
                return value;
            }
        }

        private static bool ReadSystemIsLightTheme()
        {
            try
            {
                using var key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
                if (key != null)
                {
                    var value = key.GetValue("AppsUseLightTheme");
                    if (value is int i) return i != 0;
                }
            }
            catch { }
            return false; // Default to dark if detection fails
        }

        // Standard Theme Colors
        public static Color GetBackgroundColor(bool isDark) =>
            isDark ? Color.FromArgb(32, 32, 32) : Color.FromArgb(243, 243, 243);

        public static Color GetSurfaceColor(bool isDark) =>
            isDark ? Color.FromArgb(45, 45, 45) : Color.White;

        public static Color GetHeaderColor(bool isDark) =>
            isDark ? Color.FromArgb(20, 20, 20) : Color.FromArgb(230, 230, 230);

        public static Color GetTextColor(bool isDark) =>
            isDark ? Color.White : Color.Black;

        public static Color GetDimTextColor(bool isDark) =>
            isDark ? Color.LightGray : Color.FromArgb(100, 100, 100);

        public static Color GetBorderColor(bool isDark) =>
            isDark ? Color.FromArgb(60, 60, 60) : Color.FromArgb(200, 200, 200);

        public static Color GetSelectionColor(bool isDark) =>
            isDark ? Color.FromArgb(100, 100, 100) : Color.FromArgb(210, 210, 210);

        public static Color GetNavBackgroundColor(bool isDark) =>
            isDark ? Color.FromArgb(40, 40, 40) : Color.FromArgb(235, 235, 235);
    }
}
