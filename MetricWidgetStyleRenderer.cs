using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.Linq;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    internal sealed record MetricWidgetData(
        string Title,
        string Command,
        string Subtitle,
        string HeroValue,
        string BadgeText,
        Color AccentColor,
        Color SecondaryColor,
        float PrimaryPercent,
        float SecondaryPercent,
        string Stat1Label,
        string Stat1Value,
        string Stat2Label,
        string Stat2Value,
        string Stat3Label,
        string Stat3Value,
        float[] PrimaryHistory,
        float[]? SecondaryHistory = null,
        float? Stat1Percent = null);

    /// <summary>
    /// Shared multi-style renderer so RAM, Network, and Session Cost desktop widgets
    /// transform seamlessly across all 15 <see cref="DesktopWidgetStyle"/> layouts.
    /// </summary>
    internal static class MetricWidgetStyleRenderer
    {
        public static Size GetBaseSize(DesktopWidgetStyle style, Size bentoSize)
        {
            return style == DesktopWidgetStyle.Bento
                ? bentoSize
                : DesktopWidgetForm.GetBaseSizeForStyle(style);
        }

        public static void Paint(
            Graphics g,
            DesktopWidgetStyle style,
            AppTheme theme,
            MetricWidgetData data,
            SizeF size,
            float k,
            RectangleF menuButtonRect,
            bool menuHovered)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            float w = size.Width;
            float h = size.Height;
            var fullRect = new RectangleF(0, 0, w, h);

            // Base surface matching theme gradients
            Color bgTop = theme.HasGradient
                ? theme.GradientStart!.Value
                : (theme.IsDark ? Blend(theme.Surface, theme.Header, 0.55f) : theme.Surface);
            Color bgBottom = theme.HasGradient ? theme.GradientEnd!.Value : theme.Header;
            using (var bgBrush = new LinearGradientBrush(fullRect, bgTop, bgBottom, 135f))
                g.FillRectangle(bgBrush, fullRect);

            // Outer frame
            DrawFrame(g, theme, size);

            switch (style)
            {
                case DesktopWidgetStyle.Gauge:
                    PaintGauge(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Cockpit:
                    PaintCockpit(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.RingMatrix:
                    PaintRingMatrix(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.AnalogVu:
                    PaintAnalogVu(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Histogram:
                    PaintHistogram(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.IStat:
                    PaintIStat(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Nothing:
                    PaintNothing(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Editorial:
                    PaintEditorial(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.SciFi:
                    PaintSciFi(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Terminal:
                    PaintTerminal(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.WideBanner:
                    PaintWideBanner(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Pillar:
                    PaintPillar(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Compact:
                    PaintCompact(g, theme, data, w, h, k);
                    break;
                case DesktopWidgetStyle.Minimal:
                    PaintMinimal(g, theme, data, w, h, k);
                    break;
                default:
                    PaintGauge(g, theme, data, w, h, k);
                    break;
            }

            DrawMenuButton(g, theme, menuButtonRect, menuHovered, k);
        }

        /// <summary>The outer frame: always one crisp screen pixel, whatever the widget scale is.</summary>
        internal static void DrawFrame(Graphics g, AppTheme theme, SizeF size)
        {
            float px;
            using (var transform = g.Transform)
                px = 1f / transform.Elements[0];
            using var pen = new Pen(
                theme.IsDark ? Color.FromArgb(46, 255, 255, 255) : Color.FromArgb(90, theme.Border), px);
            g.DrawRectangle(pen, px / 2f, px / 2f, size.Width - px, size.Height - px);
        }

        internal static Color CardBg(AppTheme theme) =>
            theme.IsDark ? Color.FromArgb(42, 0, 0, 0) : Color.FromArgb(185, theme.Background);

        private static Color TrackBg(AppTheme theme) =>
            theme.IsDark ? Color.FromArgb(65, 255, 255, 255) : Color.FromArgb(38, 0, 0, 0);

        private static Color Blend(Color a, Color b, float t) => Color.FromArgb(
            (int)Math.Round(a.R + (b.R - a.R) * t),
            (int)Math.Round(a.G + (b.G - a.G) * t),
            (int)Math.Round(a.B + (b.B - a.B) * t));

        // ── 1. Radial Gauge (242×266) ────────────────────────────────────────
        private static void PaintGauge(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 14 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.BadgeText, accent, pad, 10 * k, w - pad * 2 - 20 * k, k);

            float dialSize = Math.Min(w - pad * 2.4f, 134 * k);
            var dialRect = new RectangleF((w - dialSize) / 2f, 44 * k, dialSize, dialSize);

            DrawArcGauge(g, theme, dialRect, d.PrimaryPercent, d.AccentColor, 10 * k);

            using var fHero = new Font("Segoe UI", 15.5f, FontStyle.Bold);
            using var fSub = new Font("Segoe UI", 7.8f, FontStyle.Regular);
            DrawCenteredText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(dialRect.X + 8 * k, dialRect.Y + dialRect.Height * 0.34f, dialRect.Width - 16 * k, 28 * k), shrinkToFit: true);
            DrawCenteredText(g, d.Subtitle, fSub, theme.DimText,
                new RectangleF(dialRect.X + 10 * k, dialRect.Y + dialRect.Height * 0.60f, dialRect.Width - 20 * k, 18 * k));

            float tileY = h - 58 * k;
            float tileW = (w - pad * 2 - 8 * k) / 2f;
            float tileH = 44 * k;
            DrawStatTile(g, theme, new RectangleF(pad, tileY, tileW, tileH), d.Stat1Label, d.Stat1Value, accent, k);
            DrawStatTile(g, theme, new RectangleF(pad + tileW + 8 * k, tileY, tileW, tileH), d.Stat2Label, d.Stat2Value, theme.Text, k);
        }

        // ── 2. Dual Cockpit (308×184) ────────────────────────────────────────
        private static void PaintCockpit(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color c1 = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);
            Color c2 = ThemeHelper.EnsureContrast(d.SecondaryColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.Subtitle, c1, pad, 9 * k, w - pad * 2 - 22 * k, k);

            float dialSize = 86 * k;
            float dialY = 38 * k;
            float gap = 18 * k;
            float startX = (w - (dialSize * 2 + gap)) / 2f;

            var leftDial = new RectangleF(startX, dialY, dialSize, dialSize);
            var rightDial = new RectangleF(startX + dialSize + gap, dialY, dialSize, dialSize);

            DrawArcGauge(g, theme, leftDial, d.Stat1Percent ?? d.PrimaryPercent, d.AccentColor, 8 * k);
            DrawArcGauge(g, theme, rightDial, d.SecondaryPercent, d.SecondaryColor, 8 * k);

            using var fVal = new Font("Segoe UI Semibold", 9.4f, FontStyle.Bold);
            using var fLbl = new Font("Segoe UI", 7.2f, FontStyle.Bold);

            DrawCenteredText(g, d.Stat1Value, fVal, theme.Text,
                new RectangleF(leftDial.X + 4 * k, leftDial.Y + dialSize * 0.34f, dialSize - 8 * k, 20 * k));
            DrawCenteredText(g, d.Stat1Label, fLbl, c1,
                new RectangleF(leftDial.X + 4 * k, leftDial.Y + dialSize * 0.60f, dialSize - 8 * k, 15 * k));

            DrawCenteredText(g, d.Stat2Value, fVal, theme.Text,
                new RectangleF(rightDial.X + 4 * k, rightDial.Y + dialSize * 0.34f, dialSize - 8 * k, 20 * k));
            DrawCenteredText(g, d.Stat2Label, fLbl, c2,
                new RectangleF(rightDial.X + 4 * k, rightDial.Y + dialSize * 0.60f, dialSize - 8 * k, 15 * k));

            var strip = new RectangleF(pad, h - 38 * k, w - pad * 2, 26 * k);
            FillRounded(g, CardBg(theme), strip, 4 * k);
            DrawRounded(g, theme.Border, strip, 4 * k, 1f);
            using var fStrip = new Font("Segoe UI Semibold", 8.0f, FontStyle.Bold);
            DrawLeftText(g, d.Stat3Label, fStrip, theme.DimText, new RectangleF(strip.X + 8 * k, strip.Y, strip.Width * 0.4f, strip.Height));
            DrawRightText(g, d.Stat3Value, fStrip, theme.Text, new RectangleF(strip.X + strip.Width * 0.38f, strip.Y, strip.Width * 0.62f - 8 * k, strip.Height));
        }

        // ── 3. Ring Matrix (264×246) ─────────────────────────────────────────
        private static void PaintRingMatrix(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color c1 = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);
            Color c2 = ThemeHelper.EnsureContrast(d.SecondaryColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.BadgeText, c1, pad, 10 * k, w - pad * 2 - 20 * k, k);

            float topY = 40 * k;
            float cellW = (w - pad * 2 - 8 * k) / 2f;
            float cellH = (h - topY - pad - 8 * k) / 2f;

            var cells = new[]
            {
                (new RectangleF(pad, topY, cellW, cellH), d.PrimaryPercent, d.AccentColor, d.HeroValue, d.Title),
                (new RectangleF(pad + cellW + 8 * k, topY, cellW, cellH), d.SecondaryPercent, d.SecondaryColor, d.Stat2Value, d.Stat2Label),
                (new RectangleF(pad, topY + cellH + 8 * k, cellW, cellH), d.Stat1Percent ?? Math.Clamp(d.PrimaryPercent * 0.85f, 8f, 100f), c1, d.Stat1Value, d.Stat1Label),
                (new RectangleF(pad + cellW + 8 * k, topY + cellH + 8 * k, cellW, cellH), Math.Clamp(100f - d.PrimaryPercent, 8f, 100f), c2, d.Stat3Value, d.Stat3Label),
            };

            using var fVal = new Font("Segoe UI Semibold", 8.6f, FontStyle.Bold);
            using var fLbl = new Font("Segoe UI", 7.0f, FontStyle.Bold);

            foreach (var (rect, pct, col, val, lbl) in cells)
            {
                FillRounded(g, CardBg(theme), rect, 5 * k);
                DrawRounded(g, theme.Border, rect, 5 * k, 1f);

                float ring = Math.Min(rect.Width - 22 * k, rect.Height - 26 * k);
                var rRect = new RectangleF(rect.X + (rect.Width - ring) / 2f, rect.Y + 6 * k, ring, ring);
                DrawRing(g, theme, rRect, pct, col, 5.5f * k);

                // Kept inside the ring, so that a long amount does not run over it.
                float inner = ring - 4 * k;
                DrawCenteredText(g, val, fVal, theme.Text,
                    new RectangleF(rRect.X + (ring - inner) / 2f, rRect.Y + (ring - 16 * k) / 2f, inner, 16 * k), shrinkToFit: true);
                DrawCenteredText(g, lbl, fLbl, theme.DimText,
                    new RectangleF(rect.X + 4 * k, rect.Bottom - 18 * k, rect.Width - 8 * k, 14 * k));
            }
        }

        // ── 4. Analog Needle (296×198) ───────────────────────────────────────
        private static void PaintAnalogVu(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.Subtitle, accent, pad, 9 * k, w - pad * 2 - 22 * k, k);

            var meterRect = new RectangleF(pad, 36 * k, w - pad * 2, 102 * k);
            FillRounded(g, CardBg(theme), meterRect, 5 * k);
            DrawRounded(g, theme.Border, meterRect, 5 * k, 1f);

            float cx = meterRect.X + meterRect.Width / 2f;
            float cy = meterRect.Bottom - 12 * k;
            float radius = Math.Min(meterRect.Width * 0.40f, meterRect.Height - 22 * k);

            for (int i = 0; i <= 10; i++)
            {
                double deg = -160.0 + i * 14.0;
                double rad = deg * Math.PI / 180.0;
                float rIn = radius - (i % 5 == 0 ? 10 * k : 6 * k);
                float rOut = radius;
                Color tickCol = i >= 8 ? theme.TempChart : theme.DimText;
                using var pen = new Pen(tickCol, (i % 5 == 0 ? 2f : 1.2f) * k);
                g.DrawLine(pen,
                    cx + (float)(Math.Cos(rad) * rIn), cy + (float)(Math.Sin(rad) * rIn),
                    cx + (float)(Math.Cos(rad) * rOut), cy + (float)(Math.Sin(rad) * rOut));
            }

            float pct = Math.Clamp(d.PrimaryPercent, 0f, 100f);
            double needleDeg = -160.0 + (pct / 100.0) * 140.0;
            double needleRad = needleDeg * Math.PI / 180.0;
            using (var needlePen = new Pen(d.AccentColor, 2.4f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                g.DrawLine(needlePen, cx, cy,
                    cx + (float)(Math.Cos(needleRad) * (radius - 6 * k)),
                    cy + (float)(Math.Sin(needleRad) * (radius - 6 * k)));
            }
            using (var pivotBrush = new SolidBrush(theme.Text))
                g.FillEllipse(pivotBrush, cx - 4 * k, cy - 4 * k, 8 * k, 8 * k);

            using var fHero = new Font("Segoe UI", 12.5f, FontStyle.Bold);
            DrawCenteredText(g, d.HeroValue, fHero, accent,
                new RectangleF(meterRect.X + 8 * k, meterRect.Y + 8 * k, meterRect.Width - 16 * k, 22 * k), shrinkToFit: true);

            float tileY = meterRect.Bottom + 8 * k;
            float tileW = (w - pad * 2 - 8 * k) / 2f;
            float tileH = h - tileY - pad;
            DrawStatTile(g, theme, new RectangleF(pad, tileY, tileW, tileH), d.Stat1Label, d.Stat1Value, theme.Text, k);
            DrawStatTile(g, theme, new RectangleF(pad + tileW + 8 * k, tileY, tileW, tileH), d.Stat2Label, d.Stat2Value, accent, k);
        }

        // ── 5. Histogram Card (298×210) ──────────────────────────────────────
        private static void PaintHistogram(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.BadgeText, accent, pad, 10 * k, w - pad * 2 - 22 * k, k);

            using var fHero = new Font("Segoe UI", 18f, FontStyle.Bold);
            using var fSub = new Font("Segoe UI", 8.0f, FontStyle.Regular);
            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 34 * k, w * 0.56f, 30 * k), shrinkToFit: true);
            DrawRightText(g, d.Subtitle, fSub, theme.DimText, new RectangleF(w * 0.50f, 42 * k, w * 0.50f - pad, 18 * k));

            var chartRect = new RectangleF(pad, 72 * k, w - pad * 2, h - 118 * k);
            FillRounded(g, CardBg(theme), chartRect, 5 * k);
            DrawRounded(g, theme.Border, chartRect, 5 * k, 1f);

            var samples = d.PrimaryHistory is { Length: > 0 } ? d.PrimaryHistory : new[] { d.PrimaryPercent };
            int count = Math.Min(24, samples.Length);
            float maxVal = Math.Max(1f, samples.Skip(samples.Length - count).Max());
            float innerW = chartRect.Width - 12 * k;
            float barStep = innerW / 24f;
            float barW = Math.Max(2f * k, barStep - 2 * k);

            for (int i = 0; i < count; i++)
            {
                float v = Math.Max(0f, samples[samples.Length - count + i]);
                float ratio = Math.Clamp(v / maxVal, 0.06f, 1f);
                float bh = (chartRect.Height - 12 * k) * ratio;
                float bx = chartRect.Right - 6 * k - (count - i) * barStep;
                var br = new RectangleF(bx, chartRect.Bottom - 6 * k - bh, barW, bh);
                FillRounded(g, d.AccentColor, br, 1.5f * k);
            }

            using var fFoot = new Font("Segoe UI Semibold", 8.0f, FontStyle.Bold);
            DrawLeftText(g, LabelValue(g, d.Stat1Label, d.Stat1Value, fFoot, (w - pad * 2) * 0.52f), fFoot, theme.DimText, new RectangleF(pad, h - 34 * k, (w - pad * 2) * 0.52f, 22 * k));
            DrawRightText(g, LabelValue(g, d.Stat2Label, d.Stat2Value, fFoot, (w - pad * 2) * 0.52f), fFoot, accent, new RectangleF(w * 0.48f, h - 34 * k, w * 0.52f - pad, 22 * k));
        }

        // ── 6. Stacked Bars / IStat (276×226) ────────────────────────────────
        private static void PaintIStat(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color c1 = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);
            Color c2 = ThemeHelper.EnsureContrast(d.SecondaryColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.HeroValue, c1, pad, 10 * k, w - pad * 2 - 22 * k, k);

            float y = 42 * k;
            float barW = w - pad * 2;
            DrawLabeledBar(g, theme, pad, y, barW, d.Stat1Label, d.Stat1Value, d.Stat1Percent ?? d.PrimaryPercent, d.AccentColor, k);
            y += 38 * k;
            DrawLabeledBar(g, theme, pad, y, barW, d.Stat2Label, d.Stat2Value, d.SecondaryPercent, d.SecondaryColor, k);
            y += 38 * k;

            var sparkRect = new RectangleF(pad, y + 4 * k, barW, h - y - 42 * k);
            DrawSparklineBox(g, theme, sparkRect, d.PrimaryHistory, d.SecondaryHistory, d.AccentColor, d.SecondaryColor, k);

            using var fFoot = new Font("Segoe UI", 7.8f, FontStyle.Regular);
            DrawLeftText(g, d.Stat3Label, fFoot, theme.DimText, new RectangleF(pad, h - 28 * k, barW * 0.4f, 18 * k));
            DrawRightText(g, d.Stat3Value, fFoot, c2, new RectangleF(pad + barW * 0.35f, h - 28 * k, barW * 0.65f, 18 * k));
        }

        // ── 7. Retro Dot / Nothing (262×236) ─────────────────────────────────
        private static void PaintNothing(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 14 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            using var fDotTitle = new Font("Consolas", 9.5f, FontStyle.Bold);
            DrawLeftText(g, d.Title, fDotTitle, accent, new RectangleF(pad, 10 * k, w * 0.6f, 20 * k));

            using (var dotBrush = new SolidBrush(theme.Border))
            {
                for (float dx = pad; dx < w - pad - 22 * k; dx += 6 * k)
                    g.FillEllipse(dotBrush, dx, 34 * k, 2.2f * k, 2.2f * k);
            }

            using var fHero = new Font("Consolas", 19.5f, FontStyle.Bold);
            using var fSub = new Font("Consolas", 8.2f, FontStyle.Regular);
            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 42 * k, w - pad * 2, 34 * k), shrinkToFit: true);
            DrawLeftText(g, d.Subtitle, fSub, theme.DimText, new RectangleF(pad, 78 * k, w - pad * 2, 18 * k));

            int cols = 16;
            int rows = 3;
            int litCols = (int)Math.Round((Math.Clamp(d.PrimaryPercent, 0f, 100f) / 100f) * cols);
            float gridY = 104 * k;
            float cellStepX = (w - pad * 2) / cols;
            float dotSize = Math.Min(6.5f * k, cellStepX * 0.62f);

            using var onBrush = new SolidBrush(d.AccentColor);
            using var offBrush = new SolidBrush(Color.FromArgb(55, theme.DimText));
            for (int r = 0; r < rows; r++)
            {
                for (int c = 0; c < cols; c++)
                {
                    var brush = c < litCols ? onBrush : offBrush;
                    g.FillEllipse(brush, pad + c * cellStepX + 1 * k, gridY + r * (dotSize + 5 * k), dotSize, dotSize);
                }
            }

            float tileY = h - 64 * k;
            float tileW = (w - pad * 2 - 8 * k) / 2f;
            float tileH = 48 * k;
            DrawStatTile(g, theme, new RectangleF(pad, tileY, tileW, tileH), d.Stat1Label, d.Stat1Value, theme.Text, k);
            DrawStatTile(g, theme, new RectangleF(pad + tileW + 8 * k, tileY, tileW, tileH), d.Stat2Label, d.Stat2Value, accent, k);
        }

        // ── 8. Swiss Editorial (286×224) ─────────────────────────────────────
        private static void PaintEditorial(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 16 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            using (var accentBrush = new SolidBrush(d.AccentColor))
                g.FillRectangle(accentBrush, pad, 12 * k, 32 * k, 3 * k);

            using var fKicker = new Font("Segoe UI Semibold", 8.2f, FontStyle.Bold);
            DrawLeftText(g, d.Title, fKicker, theme.DimText, new RectangleF(pad, 20 * k, w - pad * 2 - 22 * k, 18 * k));

            using var fHero = new Font("Segoe UI Light", 25f, FontStyle.Regular);
            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad - 2 * k, 40 * k, w - pad * 2, 46 * k), shrinkToFit: true);

            using var fSub = new Font("Segoe UI", 8.5f, FontStyle.Regular);
            DrawLeftText(g, d.Subtitle, fSub, accent, new RectangleF(pad, 92 * k, w - pad * 2, 18 * k));

            using (var rulePen = new Pen(theme.Border, 1f))
                g.DrawLine(rulePen, pad, 118 * k, w - pad, 118 * k);

            float colY = 128 * k;
            float colW = (w - pad * 2 - 12 * k) / 2f;
            using var fLbl = new Font("Segoe UI", 7.2f, FontStyle.Bold);
            using var fVal = new Font("Segoe UI Semibold", 10.2f, FontStyle.Bold);

            DrawLeftText(g, d.Stat1Label, fLbl, theme.DimText, new RectangleF(pad, colY, colW, 14 * k));
            DrawLeftText(g, d.Stat1Value, fVal, theme.Text, new RectangleF(pad, colY + 15 * k, colW, 20 * k));

            DrawLeftText(g, d.Stat2Label, fLbl, theme.DimText, new RectangleF(pad + colW + 12 * k, colY, colW, 14 * k));
            DrawLeftText(g, d.Stat2Value, fVal, theme.Text, new RectangleF(pad + colW + 12 * k, colY + 15 * k, colW, 20 * k));

            DrawProgressBar(g, theme, new RectangleF(pad, h - 22 * k, w - pad * 2, 5 * k), d.PrimaryPercent, d.AccentColor);
        }

        // ── 9. Sci-Fi HUD (292×218) ──────────────────────────────────────────
        private static void PaintSciFi(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 14 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            float bl = 12 * k;
            using (var bp = new Pen(d.AccentColor, 2f * k))
            {
                g.DrawLines(bp, new[] { new PointF(4 * k, 4 * k + bl), new PointF(4 * k, 4 * k), new PointF(4 * k + bl, 4 * k) });
                g.DrawLines(bp, new[] { new PointF(w - 4 * k - bl, h - 4 * k), new PointF(w - 4 * k, h - 4 * k), new PointF(w - 4 * k, h - 4 * k - bl) });
            }

            using var fHud = new Font("Consolas", 8.8f, FontStyle.Bold);
            DrawLeftText(g, $"// {d.Title}", fHud, accent, new RectangleF(pad, 10 * k, w * 0.65f, 18 * k));

            using var fHero = new Font("Consolas", 18.5f, FontStyle.Bold);
            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 34 * k, w - pad * 2, 30 * k), shrinkToFit: true);

            int segs = 18;
            int lit = (int)Math.Round(Math.Clamp(d.PrimaryPercent, 0f, 100f) / 100f * segs);
            float segStep = (w - pad * 2) / segs;
            float segW = Math.Max(3 * k, segStep - 3 * k);
            for (int i = 0; i < segs; i++)
            {
                var r = new RectangleF(pad + i * segStep, 70 * k, segW, 10 * k);
                using var b = new SolidBrush(i < lit ? d.AccentColor : Color.FromArgb(45, theme.DimText));
                g.FillRectangle(b, r);
            }

            var sparkRect = new RectangleF(pad, 88 * k, w - pad * 2, 62 * k);
            DrawSparklineBox(g, theme, sparkRect, d.PrimaryHistory, d.SecondaryHistory, d.AccentColor, d.SecondaryColor, k);

            using var fStat = new Font("Consolas", 8.0f, FontStyle.Bold);
            DrawLeftText(g, $"{d.Stat1Label}:{LocalizationService.KeepTogether(d.Stat1Value)}", fStat, theme.DimText, new RectangleF(pad, h - 52 * k, w - pad * 2, 18 * k));
            DrawLeftText(g, $"{d.Stat2Label}:{LocalizationService.KeepTogether(d.Stat2Value)}  |  {d.Stat3Value}", fStat, accent, new RectangleF(pad, h - 32 * k, w - pad * 2, 18 * k));
        }

        // ── 10. Terminal (276×232) ───────────────────────────────────────────
        private static void PaintTerminal(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            using var fMonoBold = new Font("Consolas", 9.0f, FontStyle.Bold);
            using var fMono = new Font("Consolas", 8.4f, FontStyle.Regular);
            using var fHero = new Font("Consolas", 15f, FontStyle.Bold);

            DrawLeftText(g, $"> hotcpu --{d.Command}", fMonoBold, accent,
                new RectangleF(pad, 10 * k, w - pad * 2 - 22 * k, 18 * k));

            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 34 * k, w - pad * 2, 26 * k), shrinkToFit: true);

            int blocks = 20;
            int filled = (int)Math.Round(Math.Clamp(d.PrimaryPercent, 0f, 100f) / 100f * blocks);
            string asciiBar = "[" + new string('#', filled) + new string('-', blocks - filled) + $"] {d.PrimaryPercent:0}%";
            DrawLeftText(g, asciiBar, fMono, accent, new RectangleF(pad, 64 * k, w - pad * 2, 18 * k));

            float y = 92 * k;
            DrawKeyValMono(g, fMono, theme, pad, y, w - pad * 2, d.Stat1Label, d.Stat1Value); y += 22 * k;
            DrawKeyValMono(g, fMono, theme, pad, y, w - pad * 2, d.Stat2Label, d.Stat2Value); y += 22 * k;
            DrawKeyValMono(g, fMono, theme, pad, y, w - pad * 2, d.Stat3Label, d.Stat3Value); y += 26 * k;

            var sparkRect = new RectangleF(pad, y, w - pad * 2, Math.Max(34 * k, h - y - pad));
            DrawSparklineBox(g, theme, sparkRect, d.PrimaryHistory, d.SecondaryHistory, d.AccentColor, d.SecondaryColor, k);
        }

        // ── 11. Wide Banner (408×92) ─────────────────────────────────────────
        /// <summary>"Label: value", with the label shortened when both do not fit.</summary>
        private static string LabelValue(Graphics g, string label, string value, Font font, float width)
        {
            string tail = ": " + LocalizationService.KeepTogether(value);
            float room = width - g.MeasureString(tail, font).Width;
            return DesktopWidgetForm.TruncateToWidth(g, label, font, room) + tail;
        }

        private static void PaintWideBanner(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            using (var ab = new SolidBrush(d.AccentColor))
                g.FillRectangle(ab, 0, 0, 4 * k, h);

            using var fTitle = new Font("Segoe UI Semibold", 8.2f, FontStyle.Bold);
            using var fHero = new Font("Segoe UI", 16.5f, FontStyle.Bold);
            using var fSub = new Font("Segoe UI", 7.8f, FontStyle.Regular);

            DrawLeftText(g, d.Title, fTitle, accent, new RectangleF(pad + 2 * k, 10 * k, 130 * k, 16 * k));
            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad + 2 * k, 28 * k, 140 * k, 28 * k), shrinkToFit: true);
            DrawLeftText(g, d.Subtitle, fSub, theme.DimText, new RectangleF(pad + 2 * k, 60 * k, 145 * k, 18 * k));

            var sparkRect = new RectangleF(158 * k, 14 * k, 114 * k, h - 28 * k);
            DrawSparklineBox(g, theme, sparkRect, d.PrimaryHistory, d.SecondaryHistory, d.AccentColor, d.SecondaryColor, k);

            float rx = sparkRect.Right + 10 * k;
            float rw = w - rx - 28 * k;
            using var fStat = new Font("Segoe UI Semibold", 8.2f, FontStyle.Bold);
            DrawLeftText(g, LabelValue(g, d.Stat1Label, d.Stat1Value, fStat, rw), fStat, theme.Text, new RectangleF(rx, 14 * k, rw, 18 * k));
            DrawLeftText(g, LabelValue(g, d.Stat2Label, d.Stat2Value, fStat, rw), fStat, theme.DimText, new RectangleF(rx, 36 * k, rw, 18 * k));
            DrawProgressBar(g, theme, new RectangleF(rx, 62 * k, rw, 8 * k), d.PrimaryPercent, d.AccentColor);
        }

        // ── 12. Vertical Pillar (118×294) ────────────────────────────────────
        private static void PaintPillar(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 10 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            using var fTitle = new Font("Segoe UI Semibold", 8.0f, FontStyle.Bold);
            using var fHero = new Font("Segoe UI", 12.2f, FontStyle.Bold);
            using var fSmall = new Font("Segoe UI", 7.2f, FontStyle.Bold);
            using var fVal = new Font("Segoe UI Semibold", 8.4f, FontStyle.Bold);

            DrawLeftText(g, d.Title, fTitle, accent, new RectangleF(pad, 10 * k, w - pad - 24 * k, 18 * k));
            DrawCenteredText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 34 * k, w - pad * 2, 24 * k), shrinkToFit: true);

            float barW = 24 * k;
            float barH = 128 * k;
            var track = new RectangleF((w - barW) / 2f, 66 * k, barW, barH);
            FillRounded(g, CardBg(theme), track, 4 * k);
            DrawRounded(g, theme.Border, track, 4 * k, 1f);

            float fillH = Math.Max(4 * k, (barH - 4 * k) * Math.Clamp(d.PrimaryPercent, 0f, 100f) / 100f);
            var fill = new RectangleF(track.X + 2 * k, track.Bottom - 2 * k - fillH, barW - 4 * k, fillH);
            FillRounded(g, d.AccentColor, fill, 3 * k);

            float sy = track.Bottom + 12 * k;
            DrawCenteredText(g, d.Stat1Label, fSmall, theme.DimText, new RectangleF(pad, sy, w - pad * 2, 13 * k));
            DrawCenteredText(g, d.Stat1Value, fVal, theme.Text, new RectangleF(pad, sy + 13 * k, w - pad * 2, 16 * k));

            DrawCenteredText(g, d.Stat2Label, fSmall, theme.DimText, new RectangleF(pad, sy + 36 * k, w - pad * 2, 13 * k));
            DrawCenteredText(g, d.Stat2Value, fVal, accent, new RectangleF(pad, sy + 49 * k, w - pad * 2, 16 * k));
        }

        // ── 13. Compact Strip (288×102) ──────────────────────────────────────
        private static void PaintCompact(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 12 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);

            DrawHeader(g, theme, d.Title, d.BadgeText, accent, pad, 9 * k, w - pad * 2 - 22 * k, k);

            using var fHero = new Font("Segoe UI", 16f, FontStyle.Bold);
            using var fStat = new Font("Segoe UI Semibold", 8.2f, FontStyle.Bold);

            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 34 * k, w * 0.52f, 28 * k), shrinkToFit: true);
            DrawRightText(g, $"{d.Stat1Value} · {d.Stat2Value}", fStat, theme.DimText,
                new RectangleF(w * 0.45f, 40 * k, w * 0.55f - pad, 18 * k));

            DrawProgressBar(g, theme, new RectangleF(pad, h - 22 * k, w - pad * 2, 8 * k), d.PrimaryPercent, d.AccentColor);
        }

        // ── 14. Minimal HUD (194×74) ─────────────────────────────────────────
        private static void PaintMinimal(Graphics g, AppTheme theme, MetricWidgetData d, float w, float h, float k)
        {
            float pad = 11 * k;
            Color accent = ThemeHelper.EnsureContrast(d.AccentColor, theme.Surface, 4.5);
            Color secondary = ThemeHelper.EnsureContrast(d.SecondaryColor, theme.Surface, 4.5);

            using var fTitle = new Font("Segoe UI Semibold", 7.8f, FontStyle.Bold);
            using var fHero = new Font("Segoe UI", 14.5f, FontStyle.Bold);

            float rightLimit = w - 26 * k;
            DrawLeftText(g, d.Title, fTitle, accent, new RectangleF(pad, 8 * k, 64 * k, 16 * k));
            if (!string.IsNullOrWhiteSpace(d.BadgeText))
            {
                DrawRightText(g, d.BadgeText, fTitle, secondary,
                    new RectangleF(pad + 58 * k, 8 * k, Math.Max(30 * k, rightLimit - (pad + 58 * k)), 16 * k));
            }

            DrawLeftText(g, d.HeroValue, fHero, theme.Text,
                new RectangleF(pad, 26 * k, w - pad * 2, 26 * k), shrinkToFit: true);
            DrawProgressBar(g, theme, new RectangleF(pad, h - 13 * k, w - pad * 2, 5 * k), d.PrimaryPercent, d.AccentColor);
        }

        // ── Shared Primitives ────────────────────────────────────────────────
        internal static void DrawHeader(Graphics g, AppTheme theme, string title, string badgeText, Color accent, float x, float y, float width, float k)
        {
            using var fTitle = new Font("Segoe UI Semibold", 8.8f, FontStyle.Bold);
            DrawLeftText(g, title, fTitle, theme.Text, new RectangleF(x, y, width * 0.52f, 18 * k));

            if (!string.IsNullOrWhiteSpace(badgeText))
            {
                using var fBadge = new Font("Segoe UI Semibold", 7.6f, FontStyle.Bold);
                var sz = g.MeasureString(badgeText, fBadge);
                float bw = Math.Min(width * 0.50f, sz.Width + 12 * k);
                var rect = new RectangleF(x + width - bw, y + 0.5f * k, bw, 17 * k);
                var (fill, border, fg) = ThemeHelper.GetReadableBadgeColors(accent, theme);
                FillRounded(g, fill, rect, 4 * k);
                DrawRounded(g, border, rect, 4 * k, 1f);
                DrawCenteredText(g, badgeText, fBadge, fg, rect);
            }
        }

        private static void DrawArcGauge(Graphics g, AppTheme theme, RectangleF rect, float percent, Color accent, float thickness)
        {
            float startAngle = 150f;
            float sweepTotal = 240f;
            float sweepValue = sweepTotal * Math.Clamp(percent, 0f, 100f) / 100f;

            using var trackPen = new Pen(TrackBg(theme), thickness) { StartCap = LineCap.Round, EndCap = LineCap.Round };
            g.DrawArc(trackPen, rect, startAngle, sweepTotal);

            if (sweepValue > 0.5f)
            {
                using var valPen = new Pen(accent, thickness) { StartCap = LineCap.Round, EndCap = LineCap.Round };
                g.DrawArc(valPen, rect, startAngle, sweepValue);
            }
        }

        private static void DrawRing(Graphics g, AppTheme theme, RectangleF rect, float percent, Color accent, float thickness)
        {
            using var trackPen = new Pen(TrackBg(theme), thickness);
            g.DrawEllipse(trackPen, rect);

            float sweep = 360f * Math.Clamp(percent, 0f, 100f) / 100f;
            if (sweep > 1f)
            {
                using var valPen = new Pen(accent, thickness) { StartCap = LineCap.Round, EndCap = LineCap.Round };
                g.DrawArc(valPen, rect, -90f, sweep);
            }
        }

        internal static void DrawProgressBar(Graphics g, AppTheme theme, RectangleF rect, float percent, Color accent)
        {
            float r = Math.Min(3f, rect.Height / 2f);
            FillRounded(g, TrackBg(theme), rect, r);
            float fillW = rect.Width * Math.Clamp(percent, 0f, 100f) / 100f;
            if (fillW > 2f)
                FillRounded(g, accent, new RectangleF(rect.X, rect.Y, fillW, rect.Height), r);
        }

        private static void DrawLabeledBar(Graphics g, AppTheme theme, float x, float y, float w, string label, string value, float pct, Color accent, float k)
        {
            using var fLbl = new Font("Segoe UI", 7.6f, FontStyle.Bold);
            using var fVal = new Font("Segoe UI Semibold", 8.2f, FontStyle.Bold);
            DrawLeftText(g, label, fLbl, theme.DimText, new RectangleF(x, y, w * 0.5f, 16 * k));
            DrawRightText(g, value, fVal, theme.Text, new RectangleF(x + w * 0.45f, y, w * 0.55f, 16 * k));
            DrawProgressBar(g, theme, new RectangleF(x, y + 18 * k, w, 9 * k), pct, accent);
        }

        internal static void DrawStatTile(Graphics g, AppTheme theme, RectangleF rect, string label, string value, Color valueColor, float k)
        {
            FillRounded(g, CardBg(theme), rect, 4 * k);
            DrawRounded(g, theme.Border, rect, 4 * k, 1f);
            using var fLbl = new Font("Segoe UI", 7.0f, FontStyle.Bold);
            using var fVal = new Font("Segoe UI Semibold", 9.2f, FontStyle.Bold);
            DrawLeftText(g, label, fLbl, theme.DimText, new RectangleF(rect.X + 8 * k, rect.Y + 4 * k, rect.Width - 16 * k, 13 * k));
            DrawLeftText(g, value, fVal, valueColor, new RectangleF(rect.X + 8 * k, rect.Y + 18 * k, rect.Width - 16 * k, rect.Height - 22 * k));
        }

        internal static void DrawSparklineBox(Graphics g, AppTheme theme, RectangleF rect, float[] primary, float[]? secondary, Color c1, Color c2, float k)
        {
            FillRounded(g, CardBg(theme), rect, 4 * k);
            DrawRounded(g, theme.Border, rect, 4 * k, 1f);

            float maxVal = 1f;
            if (primary is { Length: > 0 }) maxVal = Math.Max(maxVal, primary.Max());
            if (secondary is { Length: > 0 }) maxVal = Math.Max(maxVal, secondary.Max());

            DrawSparkSeries(g, rect, primary, maxVal, c1, fillArea: true, k);
            if (secondary is { Length: > 1 })
                DrawSparkSeries(g, rect, secondary, maxVal, c2, fillArea: false, k);
        }

        private static void DrawSparkSeries(Graphics g, RectangleF rect, float[]? samples, float maxVal, Color color, bool fillArea, float k)
        {
            if (samples == null || samples.Length < 2) return;
            float padX = 5 * k;
            float padY = 5 * k;
            float innerW = rect.Width - padX * 2;
            float innerH = rect.Height - padY * 2;
            if (innerW <= 4 || innerH <= 4) return;

            var pts = new PointF[samples.Length];
            for (int i = 0; i < samples.Length; i++)
            {
                float x = rect.X + padX + (innerW * i / (samples.Length - 1));
                float norm = Math.Clamp(samples[i] / maxVal, 0f, 1f);
                float y = rect.Bottom - padY - norm * innerH;
                pts[i] = new PointF(x, y);
            }

            if (fillArea)
            {
                using var path = new GraphicsPath();
                path.AddLine(pts[0].X, rect.Bottom - padY, pts[0].X, pts[0].Y);
                path.AddLines(pts);
                path.AddLine(pts[^1].X, pts[^1].Y, pts[^1].X, rect.Bottom - padY);
                path.CloseFigure();
                using var fill = new SolidBrush(Color.FromArgb(42, color));
                g.FillPath(fill, path);
            }

            using var pen = new Pen(color, Math.Max(1.4f, 1.5f * k)) { LineJoin = LineJoin.Round };
            g.DrawLines(pen, pts);
        }

        private static void DrawKeyValMono(Graphics g, Font f, AppTheme theme, float x, float y, float w, string key, string val)
        {
            DrawLeftText(g, key.ToLower(LocalizationService.CurrentCulture) + ":", f, theme.DimText, new RectangleF(x, y, w * 0.44f, 18));
            DrawRightText(g, val, f, theme.Text, new RectangleF(x + w * 0.40f, y, w * 0.60f, 18));
        }

        internal static void DrawMenuButton(Graphics g, AppTheme theme, RectangleF rect, bool hovered, float k)
        {
            if (hovered)
                FillRounded(g, CardBg(theme), rect, 4 * k);

            using var dotBrush = new SolidBrush(hovered ? theme.Text : theme.DimText);
            float cx = rect.X + rect.Width / 2f;
            float r = 1.4f * k;
            float step = 4.2f * k;
            float cy = rect.Y + rect.Height / 2f;
            g.FillEllipse(dotBrush, cx - r, cy - step - r, r * 2, r * 2);
            g.FillEllipse(dotBrush, cx - r, cy - r, r * 2, r * 2);
            g.FillEllipse(dotBrush, cx - r, cy + step - r, r * 2, r * 2);
        }

        /// <summary>
        /// The largest smaller font that shows the text in full, or null when the given
        /// one already fits. Never goes below 60%, after which the text is cut off.
        /// </summary>
        internal static Font? SmallerFontToFit(Graphics g, string text, Font font, float width)
        {
            float needed = g.MeasureString(text, font).Width;
            if (needed <= width) return null;
            float min = font.Size * 0.6f;
            float size = Math.Max(min, font.Size * Math.Max(0f, width) / needed);
            while (true)
            {
                var smaller = new Font(font.FontFamily, size, font.Style, font.Unit);
                if (size <= min || g.MeasureString(text, smaller).Width <= width) return smaller;
                smaller.Dispose();
                size = Math.Max(min, size - 0.25f);
            }
        }

        internal static void DrawLeftText(Graphics g, string text, Font font, Color color, RectangleF rect, bool shrinkToFit = false)
        {
            using var brush = new SolidBrush(color);
            using var sf = new StringFormat
            {
                Alignment = StringAlignment.Near,
                LineAlignment = StringAlignment.Center,
                Trimming = StringTrimming.EllipsisCharacter,
                FormatFlags = StringFormatFlags.NoWrap,
            };
            using var smaller = shrinkToFit ? SmallerFontToFit(g, text, font, rect.Width) : null;
            g.DrawString(text, smaller ?? font, brush, rect, sf);
        }

        internal static void DrawRightText(Graphics g, string text, Font font, Color color, RectangleF rect)
        {
            using var brush = new SolidBrush(color);
            using var sf = new StringFormat
            {
                Alignment = StringAlignment.Far,
                LineAlignment = StringAlignment.Center,
                Trimming = StringTrimming.EllipsisCharacter,
                FormatFlags = StringFormatFlags.NoWrap,
            };
            g.DrawString(text, font, brush, rect, sf);
        }

        private static void DrawCenteredText(Graphics g, string text, Font font, Color color, RectangleF rect, bool shrinkToFit = false)
        {
            using var brush = new SolidBrush(color);
            using var sf = new StringFormat
            {
                Alignment = StringAlignment.Center,
                LineAlignment = StringAlignment.Center,
                Trimming = StringTrimming.EllipsisCharacter,
                FormatFlags = StringFormatFlags.NoWrap,
            };
            using var smaller = shrinkToFit ? SmallerFontToFit(g, text, font, rect.Width) : null;
            g.DrawString(text, smaller ?? font, brush, rect, sf);
        }

        internal static void FillRounded(Graphics g, Color color, RectangleF rect, float radius)
        {
            using var path = CreateRoundedRect(rect, radius);
            using var brush = new SolidBrush(color);
            g.FillPath(brush, path);
        }

        internal static void DrawRounded(Graphics g, Color color, RectangleF rect, float radius, float width)
        {
            using var path = CreateRoundedRect(rect, radius);
            using var pen = new Pen(color, width);
            g.DrawPath(pen, path);
        }

        private static GraphicsPath CreateRoundedRect(RectangleF rect, float radius)
        {
            var path = new GraphicsPath();
            float r = Math.Min(radius, Math.Min(rect.Width, rect.Height) / 2f);
            if (r <= 0.5f)
            {
                path.AddRectangle(rect);
                return path;
            }
            float d = r * 2f;
            path.AddArc(rect.X, rect.Y, d, d, 180, 90);
            path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
            path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
            path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }
    }
}
