using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Microsoft.Win32;

namespace HotCPU.Helpers
{
    /// <summary>
    /// Complete color palette for a HotCPU UI theme (SettingsForm, DesktopWidgetForm,
    /// CostWidgetForm, and sparkline charts).
    /// </summary>
    internal sealed record AppTheme(
        string Id,
        string DisplayName,
        bool IsDark,
        Color Background,
        Color Surface,
        Color Header,
        Color NavBackground,
        Color Text,
        Color DimText,
        Color Border,
        Color Selection,
        Color Accent,
        Color WarningText,
        Color ChartBackground,
        Color ChartGrid,
        Color TempChart,
        Color LoadChart,
        Color PowerChart,
        Color ClockChart,
        Color OtherChart,
        Color? GradientStart = null,
        Color? GradientEnd = null)
    {
        public bool HasGradient => GradientStart.HasValue && GradientEnd.HasValue;
    }

    internal static class ThemeHelper
    {
        public const string AutoThemeId = "Auto";

        public static readonly AppTheme DarkTheme = new(
            Id: "Dark",
            DisplayName: "Dark",
            IsDark: true,
            Background: Color.FromArgb(32, 32, 32),
            Surface: Color.FromArgb(45, 45, 45),
            Header: Color.FromArgb(20, 20, 20),
            NavBackground: Color.FromArgb(40, 40, 40),
            Text: Color.White,
            DimText: Color.LightGray,
            Border: Color.FromArgb(60, 60, 60),
            Selection: Color.FromArgb(90, 90, 90),
            Accent: Color.Orange,
            WarningText: Color.FromArgb(255, 165, 0),
            ChartBackground: Color.FromArgb(30, 30, 30),
            ChartGrid: Color.FromArgb(60, 60, 60),
            TempChart: Color.OrangeRed,
            LoadChart: Color.Lime,
            PowerChart: Color.Gold,
            ClockChart: Color.DeepSkyBlue,
            OtherChart: Color.FromArgb(0, 230, 118));

        public static readonly AppTheme LightTheme = new(
            Id: "Light",
            DisplayName: "Light",
            IsDark: false,
            Background: Color.FromArgb(243, 243, 243),
            Surface: Color.White,
            Header: Color.FromArgb(248, 248, 248),
            NavBackground: Color.FromArgb(235, 235, 235),
            Text: Color.FromArgb(24, 24, 24),
            DimText: Color.FromArgb(92, 92, 92),
            Border: Color.FromArgb(208, 208, 208),
            Selection: Color.FromArgb(210, 224, 242),
            Accent: Color.FromArgb(205, 92, 0),
            WarningText: Color.FromArgb(180, 95, 0),
            ChartBackground: Color.FromArgb(236, 238, 242),
            ChartGrid: Color.FromArgb(205, 210, 218),
            TempChart: Color.FromArgb(215, 55, 20),
            LoadChart: Color.FromArgb(22, 155, 65),
            PowerChart: Color.FromArgb(196, 138, 0),
            ClockChart: Color.FromArgb(0, 118, 212),
            OtherChart: Color.FromArgb(16, 137, 62));

        public static readonly AppTheme NordTheme = new(
            Id: "Nord",
            DisplayName: "Nord",
            IsDark: true,
            Background: Color.FromArgb(46, 52, 64),
            Surface: Color.FromArgb(59, 66, 82),
            Header: Color.FromArgb(36, 41, 51),
            NavBackground: Color.FromArgb(50, 57, 71),
            Text: Color.FromArgb(236, 239, 244),
            DimText: Color.FromArgb(184, 194, 210),
            Border: Color.FromArgb(76, 86, 106),
            Selection: Color.FromArgb(62, 88, 122),
            Accent: Color.FromArgb(136, 192, 208),
            WarningText: Color.FromArgb(235, 203, 139),
            ChartBackground: Color.FromArgb(46, 52, 64),
            ChartGrid: Color.FromArgb(72, 82, 101),
            TempChart: Color.FromArgb(208, 135, 112),
            LoadChart: Color.FromArgb(163, 190, 140),
            PowerChart: Color.FromArgb(235, 203, 139),
            ClockChart: Color.FromArgb(136, 192, 208),
            OtherChart: Color.FromArgb(129, 161, 193));

        public static readonly AppTheme CyberpunkTheme = new(
            Id: "Cyberpunk",
            DisplayName: "Cyberpunk",
            IsDark: true,
            Background: Color.FromArgb(15, 16, 30),
            Surface: Color.FromArgb(24, 26, 48),
            Header: Color.FromArgb(10, 11, 22),
            NavBackground: Color.FromArgb(20, 22, 42),
            Text: Color.FromArgb(240, 244, 255),
            DimText: Color.FromArgb(158, 168, 208),
            Border: Color.FromArgb(62, 46, 98),
            Selection: Color.FromArgb(95, 36, 112),
            Accent: Color.FromArgb(255, 42, 133),
            WarningText: Color.FromArgb(255, 211, 0),
            ChartBackground: Color.FromArgb(18, 20, 38),
            ChartGrid: Color.FromArgb(52, 42, 82),
            TempChart: Color.FromArgb(255, 42, 133),
            LoadChart: Color.FromArgb(0, 240, 255),
            PowerChart: Color.FromArgb(255, 211, 0),
            ClockChart: Color.FromArgb(177, 108, 255),
            OtherChart: Color.FromArgb(57, 255, 140));

        public static readonly AppTheme DraculaTheme = new(
            Id: "Dracula",
            DisplayName: "Dracula",
            IsDark: true,
            Background: Color.FromArgb(40, 42, 54),
            Surface: Color.FromArgb(52, 55, 70),
            Header: Color.FromArgb(30, 31, 41),
            NavBackground: Color.FromArgb(45, 48, 62),
            Text: Color.FromArgb(248, 248, 242),
            DimText: Color.FromArgb(176, 184, 214),
            Border: Color.FromArgb(68, 71, 90),
            Selection: Color.FromArgb(74, 86, 128),
            Accent: Color.FromArgb(189, 147, 249),
            WarningText: Color.FromArgb(255, 184, 108),
            ChartBackground: Color.FromArgb(40, 42, 54),
            ChartGrid: Color.FromArgb(68, 71, 90),
            TempChart: Color.FromArgb(255, 85, 85),
            LoadChart: Color.FromArgb(80, 250, 123),
            PowerChart: Color.FromArgb(241, 250, 140),
            ClockChart: Color.FromArgb(139, 233, 253),
            OtherChart: Color.FromArgb(255, 121, 198));

        public static readonly AppTheme EmeraldTheme = new(
            Id: "Emerald",
            DisplayName: "Emerald",
            IsDark: true,
            Background: Color.FromArgb(14, 24, 19),
            Surface: Color.FromArgb(22, 37, 29),
            Header: Color.FromArgb(9, 17, 13),
            NavBackground: Color.FromArgb(18, 31, 24),
            Text: Color.FromArgb(232, 250, 238),
            DimText: Color.FromArgb(150, 190, 166),
            Border: Color.FromArgb(42, 74, 56),
            Selection: Color.FromArgb(38, 96, 65),
            Accent: Color.FromArgb(0, 230, 118),
            WarningText: Color.FromArgb(255, 196, 0),
            ChartBackground: Color.FromArgb(14, 25, 19),
            ChartGrid: Color.FromArgb(36, 64, 48),
            TempChart: Color.FromArgb(255, 112, 67),
            LoadChart: Color.FromArgb(0, 230, 118),
            PowerChart: Color.FromArgb(255, 213, 79),
            ClockChart: Color.FromArgb(38, 198, 218),
            OtherChart: Color.FromArgb(105, 240, 174));

        public static readonly AppTheme CatppuccinTheme = new(
            Id: "Catppuccin",
            DisplayName: "Catppuccin",
            IsDark: true,
            Background: Color.FromArgb(30, 30, 46),
            Surface: Color.FromArgb(42, 42, 60),
            Header: Color.FromArgb(24, 24, 37),
            NavBackground: Color.FromArgb(36, 36, 54),
            Text: Color.FromArgb(205, 214, 244),
            DimText: Color.FromArgb(166, 173, 200),
            Border: Color.FromArgb(69, 71, 90),
            Selection: Color.FromArgb(88, 91, 112),
            Accent: Color.FromArgb(250, 179, 135),
            WarningText: Color.FromArgb(249, 226, 175),
            ChartBackground: Color.FromArgb(30, 30, 46),
            ChartGrid: Color.FromArgb(62, 64, 84),
            TempChart: Color.FromArgb(243, 139, 168),
            LoadChart: Color.FromArgb(166, 227, 161),
            PowerChart: Color.FromArgb(249, 226, 175),
            ClockChart: Color.FromArgb(137, 180, 250),
            OtherChart: Color.FromArgb(148, 226, 213));

        // === Editorial Gradient Themes ===

        /// <summary>
        /// Forest jade & warm gold gradient theme inspired by modern fintech
        /// dashboards (sage-to-obsidian gradient, frosted chart cards, gold accent).
        /// </summary>
        public static readonly AppTheme JadeTheme = new(
            Id: "Jade",
            DisplayName: "Jade",
            IsDark: true,
            Background: Color.FromArgb(16, 44, 32),
            Surface: Color.FromArgb(25, 66, 48),
            Header: Color.FromArgb(14, 38, 28),
            NavBackground: Color.FromArgb(20, 54, 40),
            Text: Color.FromArgb(246, 252, 248),
            DimText: Color.FromArgb(178, 214, 194),
            Border: Color.FromArgb(52, 108, 82),
            Selection: Color.FromArgb(46, 112, 82),
            Accent: Color.FromArgb(246, 201, 69),
            WarningText: Color.FromArgb(246, 201, 69),
            ChartBackground: Color.FromArgb(115, 8, 24, 17),
            ChartGrid: Color.FromArgb(90, 130, 195, 162),
            TempChart: Color.FromArgb(255, 132, 92),
            LoadChart: Color.FromArgb(118, 238, 168),
            PowerChart: Color.FromArgb(246, 201, 69),
            ClockChart: Color.FromArgb(116, 222, 232),
            OtherChart: Color.FromArgb(164, 240, 196),
            GradientStart: Color.FromArgb(44, 108, 78),
            GradientEnd: Color.FromArgb(11, 30, 22));

        /// <summary>
        /// Deep midnight teal to twilight indigo gradient with luminous cyan accent.
        /// </summary>
        public static readonly AppTheme AuroraTheme = new(
            Id: "Aurora",
            DisplayName: "Aurora",
            IsDark: true,
            Background: Color.FromArgb(15, 28, 48),
            Surface: Color.FromArgb(24, 42, 70),
            Header: Color.FromArgb(12, 22, 40),
            NavBackground: Color.FromArgb(18, 34, 58),
            Text: Color.FromArgb(240, 247, 255),
            DimText: Color.FromArgb(168, 196, 226),
            Border: Color.FromArgb(54, 82, 122),
            Selection: Color.FromArgb(46, 92, 138),
            Accent: Color.FromArgb(92, 225, 230),
            WarningText: Color.FromArgb(255, 214, 102),
            ChartBackground: Color.FromArgb(115, 8, 15, 30),
            ChartGrid: Color.FromArgb(85, 130, 175, 225),
            TempChart: Color.FromArgb(255, 118, 148),
            LoadChart: Color.FromArgb(92, 225, 230),
            PowerChart: Color.FromArgb(255, 214, 102),
            ClockChart: Color.FromArgb(162, 155, 254),
            OtherChart: Color.FromArgb(110, 240, 196),
            GradientStart: Color.FromArgb(22, 72, 92),
            GradientEnd: Color.FromArgb(28, 20, 56));

        /// <summary>
        /// Deep espresso plum to warm burgundy gradient with golden peach accent.
        /// </summary>
        public static readonly AppTheme SunsetTheme = new(
            Id: "Sunset",
            DisplayName: "Sunset",
            IsDark: true,
            Background: Color.FromArgb(38, 20, 32),
            Surface: Color.FromArgb(58, 30, 46),
            Header: Color.FromArgb(28, 15, 24),
            NavBackground: Color.FromArgb(46, 24, 38),
            Text: Color.FromArgb(255, 244, 236),
            DimText: Color.FromArgb(222, 184, 180),
            Border: Color.FromArgb(104, 56, 74),
            Selection: Color.FromArgb(124, 62, 82),
            Accent: Color.FromArgb(255, 179, 107),
            WarningText: Color.FromArgb(255, 210, 112),
            ChartBackground: Color.FromArgb(115, 18, 8, 15),
            ChartGrid: Color.FromArgb(85, 220, 150, 155),
            TempChart: Color.FromArgb(255, 107, 107),
            LoadChart: Color.FromArgb(255, 179, 107),
            PowerChart: Color.FromArgb(255, 224, 115),
            ClockChart: Color.FromArgb(228, 136, 255),
            OtherChart: Color.FromArgb(255, 154, 162),
            GradientStart: Color.FromArgb(92, 38, 54),
            GradientEnd: Color.FromArgb(22, 13, 24));

        /// <summary>
        /// Abyssal navy to cerulean slate gradient with warm champagne-gold accent.
        /// </summary>
        public static readonly AppTheme OceanTheme = new(
            Id: "Ocean",
            DisplayName: "Ocean",
            IsDark: true,
            Background: Color.FromArgb(11, 30, 48),
            Surface: Color.FromArgb(19, 48, 74),
            Header: Color.FromArgb(9, 24, 40),
            NavBackground: Color.FromArgb(15, 38, 60),
            Text: Color.FromArgb(240, 248, 255),
            DimText: Color.FromArgb(166, 200, 228),
            Border: Color.FromArgb(42, 86, 122),
            Selection: Color.FromArgb(36, 98, 146),
            Accent: Color.FromArgb(255, 209, 102),
            WarningText: Color.FromArgb(255, 209, 102),
            ChartBackground: Color.FromArgb(115, 5, 16, 28),
            ChartGrid: Color.FromArgb(85, 120, 178, 224),
            TempChart: Color.FromArgb(255, 126, 95),
            LoadChart: Color.FromArgb(72, 219, 184),
            PowerChart: Color.FromArgb(255, 209, 102),
            ClockChart: Color.FromArgb(96, 196, 255),
            OtherChart: Color.FromArgb(128, 232, 212),
            GradientStart: Color.FromArgb(22, 74, 110),
            GradientEnd: Color.FromArgb(8, 20, 36));

        /// <summary>
        /// Ordered list of all selectable theme IDs (including "Auto").
        /// </summary>
        public static readonly IReadOnlyList<string> SelectableThemeIds = new[]
        {
            AutoThemeId,
            LightTheme.Id,
            DarkTheme.Id,
            JadeTheme.Id,
            AuroraTheme.Id,
            SunsetTheme.Id,
            OceanTheme.Id,
            NordTheme.Id,
            CyberpunkTheme.Id,
            DraculaTheme.Id,
            EmeraldTheme.Id,
            CatppuccinTheme.Id,
        };

        /// <summary>
        /// All concrete theme palettes (excluding the "Auto" meta-option).
        /// </summary>
        public static readonly IReadOnlyList<AppTheme> ConcreteThemes = new[]
        {
            LightTheme,
            DarkTheme,
            JadeTheme,
            AuroraTheme,
            SunsetTheme,
            OceanTheme,
            NordTheme,
            CyberpunkTheme,
            DraculaTheme,
            EmeraldTheme,
            CatppuccinTheme,
        };

        public static AppTheme GetTheme(AppSettings? settings)
        {
            return GetThemeById(settings?.ThemeMode);
        }

        public static AppTheme GetThemeById(string? themeId)
        {
            var id = (themeId ?? AutoThemeId).Trim();
            if (string.Equals(id, AutoThemeId, StringComparison.OrdinalIgnoreCase))
            {
                return GetSystemIsLightTheme() ? LightTheme : DarkTheme;
            }

            foreach (var theme in ConcreteThemes)
            {
                if (string.Equals(theme.Id, id, StringComparison.OrdinalIgnoreCase))
                    return theme;
            }

            return GetSystemIsLightTheme() ? LightTheme : DarkTheme;
        }

        public static string GetLocalizedLabel(string? themeId)
        {
            var id = (themeId ?? AutoThemeId).Trim().ToLowerInvariant();
            return id switch
            {
                "auto"  => Localization.LocalizationService.GetString("SettingsForm_General_Theme_Auto"),
                "light" => Localization.LocalizationService.GetString("SettingsForm_General_Theme_Light"),
                "dark"  => Localization.LocalizationService.GetString("SettingsForm_General_Theme_Dark"),
                _       => GetDisplayLabel(themeId),
            };
        }

        public static string GetDisplayLabel(string? themeId)
        {
            var id = (themeId ?? AutoThemeId).Trim();
            if (string.Equals(id, AutoThemeId, StringComparison.OrdinalIgnoreCase))
                return "Auto";

            foreach (var theme in ConcreteThemes)
            {
                if (string.Equals(theme.Id, id, StringComparison.OrdinalIgnoreCase))
                    return theme.DisplayName;
            }

            return "Auto";
        }

        /// <summary>
        /// Returns the next theme ID in the cycle.
        /// </summary>
        public static string GetNextThemeId(string? currentId)
        {
            var id = (currentId ?? AutoThemeId).Trim();
            for (int i = 0; i < SelectableThemeIds.Count; i++)
            {
                if (string.Equals(SelectableThemeIds[i], id, StringComparison.OrdinalIgnoreCase))
                {
                    return SelectableThemeIds[(i + 1) % SelectableThemeIds.Count];
                }
            }
            return SelectableThemeIds[0];
        }

        public static bool IsDarkMode(AppSettings settings) => GetTheme(settings).IsDark;

        /// <summary>
        /// Computes WCAG 2.1 relative luminance (0 = black, 1 = white).
        /// </summary>
        public static double GetRelativeLuminance(Color c)
        {
            static double Channel(byte b)
            {
                double v = b / 255.0;
                return v <= 0.03928 ? v / 12.92 : Math.Pow((v + 0.055) / 1.055, 2.4);
            }
            return (0.2126 * Channel(c.R)) + (0.7152 * Channel(c.G)) + (0.0722 * Channel(c.B));
        }

        /// <summary>
        /// Computes WCAG 2.1 contrast ratio between two opaque colors (1.0 .. 21.0).
        /// </summary>
        public static double GetContrastRatio(Color a, Color b)
        {
            double l1 = GetRelativeLuminance(a);
            double l2 = GetRelativeLuminance(b);
            double lighter = Math.Max(l1, l2);
            double darker = Math.Min(l1, l2);
            return (lighter + 0.05) / (darker + 0.05);
        }

        /// <summary>
        /// Alpha-blends a translucent foreground color onto an opaque background.
        /// </summary>
        public static Color CompositeOver(Color fg, Color bg)
        {
            if (fg.A >= 255) return fg;
            double a = fg.A / 255.0;
            return Color.FromArgb(
                255,
                (int)Math.Round(fg.R * a + bg.R * (1.0 - a)),
                (int)Math.Round(fg.G * a + bg.G * (1.0 - a)),
                (int)Math.Round(fg.B * a + bg.B * (1.0 - a)));
        }

        /// <summary>
        /// Lightens (on dark surfaces) or darkens (on light surfaces) <paramref name="fg"/>
        /// until it meets <paramref name="minRatio"/> contrast against <paramref name="bg"/>.
        /// </summary>
        public static Color EnsureContrast(Color fg, Color bg, double minRatio = 4.5)
        {
            Color opaqueFg = Color.FromArgb(255, fg.R, fg.G, fg.B);
            if (GetContrastRatio(opaqueFg, bg) >= minRatio)
                return opaqueFg;

            bool bgIsDark = GetRelativeLuminance(bg) < 0.45;
            Color target = bgIsDark ? Color.White : Color.FromArgb(16, 18, 24);

            for (int step = 1; step <= 20; step++)
            {
                double t = step / 20.0;
                Color candidate = Color.FromArgb(
                    255,
                    (int)Math.Round(opaqueFg.R + (target.R - opaqueFg.R) * t),
                    (int)Math.Round(opaqueFg.G + (target.G - opaqueFg.G) * t),
                    (int)Math.Round(opaqueFg.B + (target.B - opaqueFg.B) * t));
                if (GetContrastRatio(candidate, bg) >= minRatio)
                    return candidate;
            }
            return target;
        }

        /// <summary>
        /// Returns a guaranteed-legible (Fill, Border, Text) triplet for status pills
        /// and badges on top of <paramref name="surface"/>.
        /// </summary>
        public static (Color Fill, Color Border, Color Text) GetReadableBadgeColors(Color accent, AppTheme theme, Color? surface = null)
        {
            Color baseBg = surface ?? theme.Surface;
            int fillAlpha = theme.IsDark ? 34 : 26;
            int borderAlpha = theme.IsDark ? 120 : 105;
            Color fill = CompositeOver(Color.FromArgb(fillAlpha, accent), baseBg);
            Color border = CompositeOver(Color.FromArgb(borderAlpha, accent), baseBg);
            Color text = EnsureContrast(accent, fill, minRatio: 5.0);
            return (fill, border, text);
        }

        /// <summary>
        /// The colors of a theme's main button. Bright accents get dark text. The others get white text,
        /// on a fill that is darkened until the text can be read.
        /// </summary>
        public static (Color Fill, Color Hover, Color Text) GetAccentButtonColors(AppTheme theme)
        {
            Color accent = theme.Accent;
            if (GetContrastRatio(Color.White, accent) < 3.0)
                return (accent, CompositeOver(Color.FromArgb(50, Color.White), accent), Color.FromArgb(20, 20, 20));

            Color fill = accent;
            for (int alpha = 5; GetContrastRatio(Color.White, fill) < 4.5; alpha += 5)
                fill = CompositeOver(Color.FromArgb(alpha, Color.Black), accent);
            return (fill, CompositeOver(Color.FromArgb(30, Color.Black), fill), Color.White);
        }

        /// <summary>Gives a flat button the colors of the theme's main button.</summary>
        public static void StyleAccentButton(Button button, AppTheme theme)
        {
            var (fill, hover, text) = GetAccentButtonColors(theme);
            button.BackColor = fill;
            button.ForeColor = text;
            button.FlatAppearance.BorderSize = 0;
            button.FlatAppearance.MouseOverBackColor = hover;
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

        // Legacy compatibility helpers (delegate to Dark/Light palettes)
        public static Color GetBackgroundColor(bool isDark) => isDark ? DarkTheme.Background : LightTheme.Background;
        public static Color GetSurfaceColor(bool isDark) => isDark ? DarkTheme.Surface : LightTheme.Surface;
        public static Color GetHeaderColor(bool isDark) => isDark ? DarkTheme.Header : LightTheme.Header;
        public static Color GetTextColor(bool isDark) => isDark ? DarkTheme.Text : LightTheme.Text;
        public static Color GetDimTextColor(bool isDark) => isDark ? DarkTheme.DimText : LightTheme.DimText;
        public static Color GetBorderColor(bool isDark) => isDark ? DarkTheme.Border : LightTheme.Border;
        public static Color GetSelectionColor(bool isDark) => isDark ? DarkTheme.Selection : LightTheme.Selection;
        public static Color GetNavBackgroundColor(bool isDark) => isDark ? DarkTheme.NavBackground : LightTheme.NavBackground;

        [DllImport("dwmapi.dll", PreserveSig = true)]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

        [DllImport("uxtheme.dll", ExactSpelling = true, CharSet = CharSet.Unicode)]
        private static extern int SetWindowTheme(IntPtr hWnd, string? pszSubAppName, string? pszSubIdList);

        /// <summary>
        /// Applies the native Windows 10/11 dark or light scrollbar theme to
        /// any scrollable WinForms control (Panel, FlowLayoutPanel, ListBox, etc.).
        /// </summary>
        public static void ApplyScrollBarTheme(Control control, bool isDark)
        {
            if (control.IsDisposed) return;
            // Windows forgets the theme when a control gets a new handle, for example when its
            // reading direction changes, so it is applied again for every handle.
            if (!_scrollBarIsDark.TryGetValue(control, out _))
                control.HandleCreated += (_, _) => SetScrollBarTheme(control);
            _scrollBarIsDark.AddOrUpdate(control, isDark);
            SetScrollBarTheme(control);
        }

        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Control, object> _scrollBarIsDark = new();

        private static void SetScrollBarTheme(Control control)
        {
            if (control.IsDisposed || !control.IsHandleCreated) return;
            bool isDark = _scrollBarIsDark.TryGetValue(control, out var value) && value is true;
            try { SetWindowTheme(control.Handle, isDark ? "DarkMode_Explorer" : "Explorer", null); }
            catch { /* unsupported Windows build */ }
        }

        private const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;
        private const int DWMWA_BORDER_COLOR = 34;
        private const int DWMWCP_ROUND = 2;

        /// <summary>
        /// Applies a live <see cref="AppTheme"/>-aware Fluent renderer and
        /// Windows 11 native rounded corners to a <see cref="ContextMenuStrip"/>
        /// and all of its nested submenus.
        /// </summary>
        public static void ApplyMenuTheme(ContextMenuStrip menu, AppSettings settings)
        {
            var theme = GetTheme(settings);
            menu.Renderer = new ThemedMenuRenderer(() => GetTheme(settings));
            menu.BackColor = theme.Surface;
            menu.ForeColor = theme.Text;
            menu.ShowImageMargin = true;
            menu.Padding = new Padding(2, 4, 2, 4);
            AttachRoundedDropDown(menu, settings);
            ApplyMenuItemsTheme(menu.Items, theme, settings);
        }

        private static void AttachRoundedDropDown(ToolStripDropDown dropDown, AppSettings settings)
        {
            if (dropDown.Tag as string != "RoundedMenuHooked")
            {
                dropDown.Tag = "RoundedMenuHooked";
                dropDown.HandleCreated += (_, _) => ApplyDwmRoundedCorners(dropDown, GetTheme(settings));
                dropDown.Opened += (_, _) => ApplyDwmRoundedCorners(dropDown, GetTheme(settings));
            }
            if (dropDown.IsHandleCreated)
                ApplyDwmRoundedCorners(dropDown, GetTheme(settings));
        }

        private static void ApplyDwmRoundedCorners(ToolStripDropDown dropDown, AppTheme theme)
        {
            try
            {
                if (!dropDown.IsHandleCreated) return;
                int pref = DWMWCP_ROUND;
                DwmSetWindowAttribute(dropDown.Handle, DWMWA_WINDOW_CORNER_PREFERENCE, ref pref, sizeof(int));

                int borderRef = theme.Border.R | (theme.Border.G << 8) | (theme.Border.B << 16);
                DwmSetWindowAttribute(dropDown.Handle, DWMWA_BORDER_COLOR, ref borderRef, sizeof(int));
            }
            catch { /* Pre-Windows 11 */ }
        }

        private static void ApplyMenuItemsTheme(ToolStripItemCollection items, AppTheme theme, AppSettings settings)
        {
            foreach (ToolStripItem item in items)
            {
                item.ForeColor = theme.Text;
                item.BackColor = theme.Surface;
                if (item is ToolStripMenuItem mi && mi.HasDropDownItems)
                {
                    mi.DropDown.BackColor = theme.Surface;
                    mi.DropDown.ForeColor = theme.Text;
                    mi.DropDown.Padding = new Padding(2, 4, 2, 4);
                    AttachRoundedDropDown(mi.DropDown, settings);
                    ApplyMenuItemsTheme(mi.DropDownItems, theme, settings);
                }
            }
        }
    }

    internal sealed class ThemedMenuRenderer : ToolStripProfessionalRenderer
    {
        private readonly Func<AppTheme> _getTheme;

        public ThemedMenuRenderer(Func<AppTheme> getTheme)
            : base(new ThemedColorTable(getTheme))
        {
            _getTheme = getTheme;
            RoundedEdges = false;
        }

        protected override void OnRenderToolStripBackground(ToolStripRenderEventArgs e)
        {
            var theme = _getTheme();
            using var bg = new SolidBrush(theme.Surface);
            e.Graphics.FillRectangle(bg, e.AffectedBounds);
        }

        protected override void OnRenderImageMargin(ToolStripRenderEventArgs e)
        {
            var theme = _getTheme();
            using var bg = new SolidBrush(theme.Surface);
            e.Graphics.FillRectangle(bg, e.AffectedBounds);
        }

        protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e)
        {
            // On Windows 11, DWM draws the anti-aliased rounded border cleanly
            // via DWMWA_WINDOW_CORNER_PREFERENCE + DWMWA_BORDER_COLOR; drawing
            // a sharp GDI rectangle here would clip across the rounded corners.
            if (OperatingSystem.IsWindowsVersionAtLeast(10, 0, 22000))
                return;

            var theme = _getTheme();
            var r = e.AffectedBounds;
            using var pen = new Pen(theme.Border, 1f);
            e.Graphics.DrawRectangle(pen, r.X, r.Y, r.Width - 1, r.Height - 1);
        }

        protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e)
        {
            var theme = _getTheme();
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            var rect = new Rectangle(4, 1, e.Item.Width - 8, e.Item.Height - 2);
            if (e.Item.Selected && e.Item.Enabled)
            {
                using var path = CreateRoundedRect(rect, 5);
                using var brush = new SolidBrush(theme.Selection);
                g.FillPath(brush, path);
            }
            else
            {
                using var brush = new SolidBrush(theme.Surface);
                g.FillRectangle(brush, new Rectangle(Point.Empty, e.Item.Size));
            }
        }

        protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
        {
            var theme = _getTheme();
            e.TextColor = e.Item.Enabled ? theme.Text : theme.DimText;
            base.OnRenderItemText(e);
        }

        protected override void OnRenderSeparator(ToolStripSeparatorRenderEventArgs e)
        {
            var theme = _getTheme();
            int y = e.Item.Height / 2;
            using var pen = new Pen(theme.Border, 1f);
            e.Graphics.DrawLine(pen, 8, y, e.Item.Width - 8, y);
        }

        protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e)
        {
            var theme = _getTheme();
            e.ArrowColor = (e.Item?.Selected == true) ? theme.Accent : theme.DimText;
            base.OnRenderArrow(e);
        }

        protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e)
        {
            var theme = _getTheme();
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            var box = new Rectangle(e.ImageRectangle.X + 1, e.ImageRectangle.Y + 1, e.ImageRectangle.Width - 2, e.ImageRectangle.Height - 2);
            using (var path = CreateRoundedRect(box, 4))
            using (var bg = new SolidBrush(Color.FromArgb(45, theme.Accent)))
                g.FillPath(bg, path);

            using var pen = new Pen(theme.Accent, 2f)
            {
                StartCap = LineCap.Round,
                EndCap = LineCap.Round,
                LineJoin = LineJoin.Round,
            };
            float cx = box.X + box.Width / 2f;
            float cy = box.Y + box.Height / 2f;
            g.DrawLines(pen, new[]
            {
                new PointF(cx - 4f, cy),
                new PointF(cx - 1f, cy + 3f),
                new PointF(cx + 4.5f, cy - 3.5f),
            });
        }

        private static GraphicsPath CreateRoundedRect(Rectangle rect, int radius)
        {
            int d = radius * 2;
            var path = new GraphicsPath();
            path.AddArc(rect.X, rect.Y, d, d, 180, 90);
            path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
            path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
            path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        private sealed class ThemedColorTable : ProfessionalColorTable
        {
            private readonly Func<AppTheme> _getTheme;
            public ThemedColorTable(Func<AppTheme> getTheme) => _getTheme = getTheme;

            public override Color ToolStripDropDownBackground => _getTheme().Surface;
            public override Color ImageMarginGradientBegin => _getTheme().Surface;
            public override Color ImageMarginGradientMiddle => _getTheme().Surface;
            public override Color ImageMarginGradientEnd => _getTheme().Surface;
            public override Color MenuBorder => _getTheme().Border;
            public override Color MenuItemBorder => Color.Transparent;
            public override Color MenuItemSelected => _getTheme().Selection;
            public override Color MenuItemSelectedGradientBegin => _getTheme().Selection;
            public override Color MenuItemSelectedGradientEnd => _getTheme().Selection;
            public override Color MenuItemPressedGradientBegin => _getTheme().Selection;
            public override Color MenuItemPressedGradientEnd => _getTheme().Selection;
            public override Color SeparatorDark => _getTheme().Border;
            public override Color SeparatorLight => _getTheme().Border;
        }
    }
}
