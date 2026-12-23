using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Linq;
using Microsoft.Win32;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace HotCPU
{
    internal static class TrayIconGenerator
    {
        public static Icon CreateIcon(string text, float value, TemperatureLevel level, AppSettings settings, bool forceDefaultTextColor = false, bool renderBadge = true, TemperatureLimits? limits = null)
        {
            var sizes = GetPreferredIconSizes();
            var bitmaps = new List<Bitmap>(sizes.Count);
            try
            {
                foreach (var size in sizes)
                {
                    bitmaps.Add(RenderIconBitmap(size, text, value, level, settings, forceDefaultTextColor, renderBadge, limits));
                }
                return CreateIconFromBitmaps(bitmaps);
            }
            finally
            {
                foreach (var bmp in bitmaps)
                    bmp.Dispose();
            }
        }

        /// <summary>
        /// Renders a crisp amber warning triangle ("!") tray icon for states
        /// that require user action (such as restarting as Administrator).
        /// </summary>
        public static Icon CreateWarningIcon()
        {
            var sizes = GetPreferredIconSizes();
            var bitmaps = new List<Bitmap>(sizes.Count);
            try
            {
                foreach (var size in sizes)
                {
                    bitmaps.Add(RenderWarningBitmap(size));
                }
                return CreateIconFromBitmaps(bitmaps);
            }
            finally
            {
                foreach (var bmp in bitmaps)
                    bmp.Dispose();
            }
        }

        /// <summary>HotCPU's pepper with a dot in the color of the temperature, for a tray icon without a number.</summary>
        public static Icon CreateStatusIcon(TrayStatus status, AppSettings settings)
        {
            var bitmaps = new List<Bitmap>();
            try
            {
                foreach (var size in GetPreferredIconSizes())
                    bitmaps.Add(RenderStatusBitmap(size, GetStatusColor(status, settings)));
                return CreateIconFromBitmaps(bitmaps);
            }
            finally
            {
                foreach (var bmp in bitmaps)
                    bmp.Dispose();
            }
        }

        /// <summary>The user's color for the temperature; grey when there is none.</summary>
        internal static Color GetStatusColor(TrayStatus status, AppSettings settings)
        {
            if (status.Celsius is not float celsius) return Color.FromArgb(255, 145, 145, 145);
            return settings.UseGradientColors
                ? GetTextColor(celsius, status.Level, settings, false, status.Limits)
                : status.Level switch
                {
                    TemperatureLevel.Critical => settings.GetCriticalColorValue(),
                    TemperatureLevel.Hot => settings.GetHotColorValue(),
                    TemperatureLevel.Warm => settings.GetWarmColorValue(),
                    _ => settings.GetCoolColorValue(),
                };
        }

        private static readonly Lazy<Bitmap> _pepper = new(() =>
        {
            using var stream = typeof(TrayIconGenerator).Assembly.GetManifestResourceStream("HotCPU.Pepper.png")!;
            using var file = new Bitmap(stream);
            TryGetInkedBounds(file, out var ink);
            return file.Clone(ink, PixelFormat.Format32bppArgb);
        });

        internal static Bitmap RenderStatusBitmap(int iconSize, Color dotColor)
        {
            var bmp = new Bitmap(iconSize, iconSize, PixelFormat.Format32bppArgb);
            using var g = Graphics.FromImage(bmp);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.Clear(Color.Transparent);

            float s = iconSize;
            var pepper = _pepper.Value;
            lock (pepper)
            {
                float width = s * pepper.Width / pepper.Height;
                g.DrawImage(pepper, new RectangleF(s * 0.06f, 0, width, s), new RectangleF(0, 0, pepper.Width, pepper.Height), GraphicsUnit.Pixel);
            }

            // A clear gap separates the dot from the pepper on any taskbar color.
            float dot = MathF.Round(s * 0.44f);
            float gap = Math.Max(1f, s * 0.07f);
            var rect = new RectangleF(s - dot, s - dot, dot, dot);
            using (var clear = new SolidBrush(Color.Transparent))
            {
                g.CompositingMode = CompositingMode.SourceCopy;
                g.FillEllipse(clear, RectangleF.Inflate(rect, gap, gap));
                g.CompositingMode = CompositingMode.SourceOver;
            }

            // The darker rim keeps light colors such as cyan visible on a light taskbar.
            float rim = Math.Max(0.75f, s * 0.05f);
            using (var rimBrush = new SolidBrush(Color.FromArgb(255, dotColor.R * 6 / 10, dotColor.G * 6 / 10, dotColor.B * 6 / 10)))
                g.FillEllipse(rimBrush, rect);
            using (var fill = new SolidBrush(Color.FromArgb(255, dotColor)))
                g.FillEllipse(fill, RectangleF.Inflate(rect, -rim, -rim));

            return bmp;
        }

        internal static Bitmap RenderWarningBitmap(int iconSize)
        {
            var bmp = new Bitmap(iconSize, iconSize, PixelFormat.Format32bppArgb);
            TrySetBitmapDpi(bmp);

            using var g = Graphics.FromImage(bmp);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.Clear(Color.Transparent);

            float s = iconSize;
            float margin = Math.Max(1f, s * 0.08f);
            float topY = margin;
            float bottomY = s - margin;
            float leftX = margin;
            float rightX = s - margin;
            float midX = s * 0.5f;

            // Filled amber warning triangle with rounded corners via LineJoin.Round.
            var triangle = new[]
            {
                new PointF(midX, topY + s * 0.04f),
                new PointF(rightX - s * 0.02f, bottomY - s * 0.04f),
                new PointF(leftX + s * 0.02f, bottomY - s * 0.04f),
            };

            Color fillColor = Color.FromArgb(255, 255, 185, 0);   // Windows Fluent amber
            Color strokeColor = Color.FromArgb(255, 210, 130, 0); // Subtle darker rim for light taskbars
            Color markColor = Color.FromArgb(255, 28, 28, 28);    // High-contrast dark exclamation mark

            using (var fillBrush = new SolidBrush(fillColor))
            using (var borderPen = new Pen(strokeColor, Math.Max(1f, s * 0.07f)) { LineJoin = LineJoin.Round })
            {
                g.FillPolygon(fillBrush, triangle);
                g.DrawPolygon(borderPen, triangle);
            }

            // Exclamation stem
            float stemWidth = Math.Max(1.6f, s * 0.13f);
            float stemTop = s * 0.34f;
            float stemBottom = s * 0.65f;
            using (var markPen = new Pen(markColor, stemWidth) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                g.DrawLine(markPen, midX, stemTop, midX, stemBottom);
            }

            // Exclamation dot
            float dotDiameter = Math.Max(1.8f, s * 0.14f);
            float dotCenterY = s * 0.78f;
            using (var markBrush = new SolidBrush(markColor))
            {
                g.FillEllipse(
                    markBrush,
                    midX - dotDiameter * 0.5f,
                    dotCenterY - dotDiameter * 0.5f,
                    dotDiameter,
                    dotDiameter);
            }

            return bmp;
        }

        private static readonly Dictionary<(float, string, FontStyle), Font> _fontCache = new();

        private static Font GetFont(float sizePx, string fontFamily, FontStyle style)
        {
            var key = (sizePx, fontFamily, style);
            lock (_fontCache)
            {
            if (_fontCache.TryGetValue(key, out var cachedFont))
                return cachedFont;

            Font font;
            try 
            { 
                font = new Font(fontFamily, sizePx, style, GraphicsUnit.Pixel); 
            }
            catch 
            {
                // Fallback sequence
                try { font = new Font("Segoe UI Variable Text", sizePx, style, GraphicsUnit.Pixel); }
                catch 
                {
                    try { font = new Font("Segoe UI", sizePx, style, GraphicsUnit.Pixel); }
                    catch { font = new Font(FontFamily.GenericSansSerif, sizePx, style, GraphicsUnit.Pixel); }
                }
            }

            _fontCache[key] = font;
            return font;
            }
        }

        private static Color GetTextColor(float value, TemperatureLevel level, AppSettings settings, bool forceDefaultTextColor, TemperatureLimits limits)
        {
            if (forceDefaultTextColor || !settings.UseGradientColors)
                return GetDefaultTextColor(settings);

            // Get colors for interpolation
            return level switch
            {
                TemperatureLevel.Cool => settings.GetCoolColorValue(),
                TemperatureLevel.Warm => InterpolateColor(
                    settings.GetCoolColorValue(), 
                    settings.GetWarmColorValue(),
                    value, limits.Warm - 10, limits.Warm),
                TemperatureLevel.Hot => InterpolateColor(
                    settings.GetWarmColorValue(), 
                    settings.GetHotColorValue(),
                    value, limits.Warm, limits.Hot),
                TemperatureLevel.Critical => settings.GetCriticalColorValue(),
                _ => Color.White
            };
        }

        internal static Color GetDefaultTextColor(AppSettings settings)
        {
            bool isDark = Helpers.ThemeHelper.IsDarkMode(settings);
            return isDark ? settings.GetDarkTextColorValue() : settings.GetLightTextColorValue();
        }

        private static Color InterpolateColor(Color from, Color to, float value, double min, double max)
        {
            if (value <= min) return from;
            if (value >= max) return to;
            double span = max - min;
            if (span <= 0) return to;

            float t = (float)((value - min) / span);
            if (float.IsNaN(t) || float.IsInfinity(t)) return from;
            t = Math.Clamp(t, 0f, 1f);
            return Color.FromArgb(
                255,
                (int)(from.R + (to.R - from.R) * t),
                (int)(from.G + (to.G - from.G) * t),
                (int)(from.B + (to.B - from.B) * t));
        }

        internal static Bitmap RenderIconBitmap(int iconSize, string text, float value, TemperatureLevel level, AppSettings settings, bool forceDefaultTextColor, bool renderBadge, TemperatureLimits? limits = null)
        {
            float scale = iconSize / 16f;
            var bmp = new Bitmap(iconSize, iconSize, PixelFormat.Format32bppArgb);
            TrySetBitmapDpi(bmp);

            using var g = Graphics.FromImage(bmp);

            // Enable antialiasing
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;

            g.Clear(Color.Transparent);

            // Font size from settings, adjusted for digit count (slightly larger for tray)
            string line1 = text;
            string line2 = string.Empty;
            bool isMultiLine = false;
            if (!string.IsNullOrEmpty(text) && (text.Contains('\n') || text.Contains('\r')))
            {
                var parts = text.Split(new[] { "\r\n", "\n", "\r" }, StringSplitOptions.None);
                line1 = parts.Length > 0 ? parts[0] : string.Empty;
                line2 = parts.Length > 1 ? parts[1] : string.Empty;
                isMultiLine = !string.IsNullOrWhiteSpace(line2);
                if (!isMultiLine)
                    text = line1;
            }

            int lengthForSizing = line1?.Length ?? 0;
            float baseSize = lengthForSizing switch
            {
                <= 2 => settings.FontSize + 8, // Slightly reduced from +10 to prevent clipping
                3 => settings.FontSize + 5,
                4 => settings.FontSize + 3,
                _ => settings.FontSize + 1
            };
            if (!string.IsNullOrEmpty(line1) && (line1.Contains('↑') || line1.Contains('↓')))
                baseSize -= 1;
            if (isMultiLine)
                baseSize -= 1;
            if (!renderBadge)
                baseSize += 3;

            float fontSize = baseSize * scale;
            var font = GetFont(fontSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);

            // Adjust vertical position - center it better
            int yOffset = 0; 
            // settings.FontSize >= 14 ? -1 : 0; // Removed aggressive offset
            yOffset = (int)Math.Round(yOffset * scale);
            var flags = TextFormatFlags.NoPadding |
                        TextFormatFlags.HorizontalCenter |
                        TextFormatFlags.NoClipping |
                        TextFormatFlags.SingleLine;

            // Get color based on settings
            var textColor = GetTextColor(value, level, settings, forceDefaultTextColor, limits ?? settings.CpuLimits);

            if (!string.IsNullOrWhiteSpace(text))
            {
                // Badge mode: draw opaque rounded rectangle so ClearType can kick in.
                var badgeBack = Color.Transparent; // Fully transparent as requested
                var badgeBorder = Color.Transparent;
                var paddingX = 0; // Reset to 0 to prevent clipping
                var paddingY = 0;

                var measureFlags = TextFormatFlags.NoPadding | TextFormatFlags.SingleLine;
                Size textSize = Size.Empty;
                Size unitSize = Size.Empty;
                int lineGap = 0;
                float finalUnitFontSize = 0f;

                if (isMultiLine)
                {
                    float unitScale = 0.55f;
                    float fitValueSize = fontSize;
                    float fitUnitSize = Math.Max(5f, fitValueSize * unitScale);
                    var valueFont = GetFont(fitValueSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
                    var unitFont = GetFont(fitUnitSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
                    lineGap = Math.Max(0, (int)Math.Round(scale * 0.25f));

                    textSize = TextRenderer.MeasureText(g, line1, valueFont, new Size(int.MaxValue, int.MaxValue), measureFlags);
                    unitSize = TextRenderer.MeasureText(g, line2, unitFont, new Size(int.MaxValue, int.MaxValue), measureFlags);

                    int guard = 64;
                    // DPI-aware horizontal margin so bold/antialiased glyphs
                    // (e.g. "69", "88") don't clip at the bitmap edge.
                    int horizontalMargin = Math.Max(2, (int)Math.Ceiling(2f * scale));
                    int verticalMargin = Math.Max(1, (int)Math.Ceiling(scale));
                    int availableWidth = Math.Max(1, iconSize - horizontalMargin);
                    int availableHeight = Math.Max(1, iconSize - verticalMargin);
                    while ((Math.Max(textSize.Width, unitSize.Width) + (paddingX * 2) > availableWidth
                            || (textSize.Height + unitSize.Height + lineGap + (paddingY * 2) > availableHeight))
                           && guard-- > 0)
                    {
                        fitValueSize -= Math.Max(1f, scale);
                        if (fitValueSize < 6f) break;
                        fitUnitSize = Math.Max(5f, fitValueSize * unitScale);
                        valueFont = GetFont(fitValueSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
                        unitFont = GetFont(fitUnitSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
                        textSize = TextRenderer.MeasureText(g, line1, valueFont, new Size(int.MaxValue, int.MaxValue), measureFlags);
                        unitSize = TextRenderer.MeasureText(g, line2, unitFont, new Size(int.MaxValue, int.MaxValue), measureFlags);
                    }

                    font = valueFont;
                    finalUnitFontSize = unitFont.Size;
                }
                else
                {
                    textSize = TextRenderer.MeasureText(g, text, font, new Size(int.MaxValue, int.MaxValue), measureFlags);

                    // Keep the full requested font size whenever it fits within
                    // iconSize; DrawSingleLineCenteredByInk then centers the exact
                    // inked glyph bounds so bold overhang never clips.
                    float fitFontSize = fontSize;
                    int guard = 12;
                    int available = Math.Max(1, iconSize);
                    while ((textSize.Width + (paddingX * 2) > available || textSize.Height + (paddingY * 2) > available) && guard-- > 0)
                    {
                        fitFontSize -= Math.Max(0.5f, scale * 0.5f);

                        if (fitFontSize < 6f) break;
                        font = GetFont(fitFontSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
                        textSize = TextRenderer.MeasureText(g, text, font, new Size(int.MaxValue, int.MaxValue), measureFlags);
                    }
                }

                var badgeRect = new Rectangle(0, 0, iconSize, iconSize);
                if (renderBadge)
                {
                    int radius = 0; // full-size square badge
                    using (var path = CreateRoundedRectPath(badgeRect, radius))
                    using (var brush = new SolidBrush(badgeBack))
                    {
                        g.FillPath(brush, path);
                        using var pen = new Pen(badgeBorder, Math.Max(1f, scale * 0.75f));
                        g.DrawPath(pen, path);
                    }
                }

                var textRect = Rectangle.Inflate(badgeRect, -paddingX, -paddingY);
                if (yOffset != 0)
                    textRect = new Rectangle(textRect.X, textRect.Y + yOffset, textRect.Width, textRect.Height);

                if (isMultiLine)
                {
                    float unitScale = 0.55f;
                    float unitFontSize = finalUnitFontSize > 0f ? finalUnitFontSize : Math.Max(5f, font.Size * unitScale);
                    var unitFont = GetFont(unitFontSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
                    int totalHeight = textSize.Height + unitSize.Height + lineGap;
                    int startY = textRect.Y + (textRect.Height - totalHeight) / 2;
                    var valueRect = new Rectangle(textRect.X, startY, textRect.Width, textSize.Height);
                    var unitRect = new Rectangle(textRect.X, startY + textSize.Height + lineGap, textRect.Width, unitSize.Height);
                    if (renderBadge)
                    {
                        TextRenderer.DrawText(g, line1, font, valueRect, textColor, badgeBack, flags);
                        TextRenderer.DrawText(g, line2, unitFont, unitRect, textColor, badgeBack, flags);
                    }
                    else
                    {
                        TextRenderer.DrawText(g, line1, font, valueRect, textColor, flags);
                        TextRenderer.DrawText(g, line2, unitFont, unitRect, textColor, flags);
                    }
                }
                else
                {
                    // Render onto a slightly larger scratch bitmap and crop to the
                    // exact inked glyph bounds so GDI's bold right-side overhang
                    // never clips against the icon edge and we don't have to shrink
                    // the font unnecessarily.
                    DrawSingleLineCenteredByInk(
                        g,
                        iconSize,
                        text,
                        font,
                        settings,
                        textColor,
                        badgeBack,
                        renderBadge,
                        flags | TextFormatFlags.VerticalCenter,
                        yOffset);
                }
            }

            return bmp;
        }

        private static void DrawSingleLineCenteredByInk(
            Graphics targetGraphics,
            int iconSize,
            string text,
            Font initialFont,
            AppSettings settings,
            Color textColor,
            Color badgeBack,
            bool renderBadge,
            TextFormatFlags drawFlags,
            int yOffset)
        {
            int pad = Math.Max(8, iconSize / 2);
            int scratchSize = iconSize + (pad * 2);
            var scratchRect = new Rectangle(0, 0, scratchSize, scratchSize);

            Font currentFont = initialFont;
            float currentSize = initialFont.Size;

            for (int attempt = 0; attempt < 16; attempt++)
            {
                using var scratch = new Bitmap(scratchSize, scratchSize, PixelFormat.Format32bppArgb);
                TrySetBitmapDpi(scratch);

                using (var sg = Graphics.FromImage(scratch))
                {
                    sg.Clear(Color.Transparent);
                    if (renderBadge)
                        TextRenderer.DrawText(sg, text, currentFont, scratchRect, textColor, badgeBack, drawFlags);
                    else
                        TextRenderer.DrawText(sg, text, currentFont, scratchRect, textColor, drawFlags);
                }

                if (!TryGetInkedBounds(scratch, out var ink))
                    return;

                // If the actual inked pixels fit inside iconSize (or we're at the
                // minimum font size), blit them pixel-centered into the target.
                if ((ink.Width <= iconSize && ink.Height <= iconSize) || currentSize <= 6f || attempt == 15)
                {
                    Rectangle destRect;
                    if (ink.Width <= iconSize && ink.Height <= iconSize)
                    {
                        int destX = (iconSize - ink.Width) / 2;
                        int destY = (iconSize - ink.Height) / 2 + yOffset;
                        destY = Math.Clamp(destY, 0, Math.Max(0, iconSize - ink.Height));
                        destRect = new Rectangle(destX, destY, ink.Width, ink.Height);
                        targetGraphics.InterpolationMode = InterpolationMode.NearestNeighbor;
                    }
                    else
                    {
                        float fitScale = Math.Min((float)iconSize / ink.Width, (float)iconSize / ink.Height);
                        int w = Math.Max(1, (int)Math.Floor(ink.Width * fitScale));
                        int h = Math.Max(1, (int)Math.Floor(ink.Height * fitScale));
                        destRect = new Rectangle((iconSize - w) / 2, (iconSize - h) / 2, w, h);
                        targetGraphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    }

                    targetGraphics.DrawImage(scratch, destRect, ink, GraphicsUnit.Pixel);
                    return;
                }

                // Bare minimum shrink only when the inked pixels actually exceed iconSize.
                currentSize = Math.Max(6f, currentSize - 0.5f);
                currentFont = GetFont(currentSize, settings.TrayFontFamily, (FontStyle)settings.TrayFontStyle);
            }
        }

        internal static bool TryGetInkedBounds(Bitmap bmp, out Rectangle bounds)
        {
            var rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            var data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try
            {
                int width = data.Width;
                int height = data.Height;
                int stride = data.Stride;
                byte[] pixels = new byte[stride * height];
                Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);

                int minX = width;
                int minY = height;
                int maxX = -1;
                int maxY = -1;

                for (int y = 0; y < height; y++)
                {
                    int row = y * stride;
                    for (int x = 0; x < width; x++)
                    {
                        byte alpha = pixels[row + (x * 4) + 3];
                        if (alpha > 8)
                        {
                            if (x < minX) minX = x;
                            if (x > maxX) maxX = x;
                            if (y < minY) minY = y;
                            if (y > maxY) maxY = y;
                        }
                    }
                }

                if (maxX < minX || maxY < minY)
                {
                    bounds = Rectangle.Empty;
                    return false;
                }

                bounds = Rectangle.FromLTRB(minX, minY, maxX + 1, maxY + 1);
                return true;
            }
            finally
            {
                bmp.UnlockBits(data);
            }
        }

        private static Icon CreateIconFromBitmaps(List<Bitmap> bitmaps)
        {
            using var ms = new MemoryStream();
            using var bw = new BinaryWriter(ms);

            bw.Write((short)0); // reserved
            bw.Write((short)1); // type: icon
            bw.Write((short)bitmaps.Count);

            int headerSize = 6 + (16 * bitmaps.Count);
            int offset = headerSize;

            var imageData = new List<byte[]>(bitmaps.Count);
            foreach (var bmp in bitmaps)
            {
                using var imgStream = new MemoryStream();
                bmp.Save(imgStream, ImageFormat.Png);
                var data = imgStream.ToArray();
                imageData.Add(data);
            }

            for (int i = 0; i < bitmaps.Count; i++)
            {
                var bmp = bitmaps[i];
                int width = bmp.Width;
                int height = bmp.Height;
                var data = imageData[i];

                bw.Write((byte)(width >= 256 ? 0 : width));
                bw.Write((byte)(height >= 256 ? 0 : height));
                bw.Write((byte)0); // color count
                bw.Write((byte)0); // reserved
                bw.Write((short)1); // planes
                bw.Write((short)32); // bitcount
                bw.Write(data.Length);
                bw.Write(offset);

                offset += data.Length;
            }

            for (int i = 0; i < imageData.Count; i++)
            {
                bw.Write(imageData[i]);
            }

            bw.Flush();
            ms.Position = 0;
            using var icon = new Icon(ms);
            return (Icon)icon.Clone();
        }

        private static List<int> GetPreferredIconSizes()
        {
            // Previously this rendered ~10 bitmaps (16..64) on every tray
            // refresh (often 1 Hz × N icons). That burned GDI handles and
            // CPU, and could hard-crash long-running sessions on low-resource
            // machines. One size matching the current tray is enough; Windows
            // will scale if DPI changes (next refresh picks up the new size).
            int systemSize = GetTrayIconSizePx();
            if (systemSize <= 0) systemSize = 16;
            if (systemSize > 64) systemSize = 64;

            // Include 16 as a tiny fallback for shell hosts that only sample
            // the first directory entry at 16×16.
            var sizes = new HashSet<int> { 16, systemSize };
            return sizes.OrderBy(s => s).ToList();
        }

        [DllImport("user32.dll")]
        private static extern int GetSystemMetrics(int nIndex);

        [DllImport("user32.dll")]
        private static extern int GetSystemMetricsForDpi(int nIndex, uint dpi);

        [DllImport("user32.dll")]
        private static extern uint GetDpiForSystem();

        [DllImport("user32.dll", SetLastError = true)]
        private static extern IntPtr FindWindow(string lpClassName, string? lpWindowName);

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll")]
        private static extern IntPtr GetDC(IntPtr hWnd);

        [DllImport("user32.dll")]
        private static extern int ReleaseDC(IntPtr hWnd, IntPtr hDC);

        [DllImport("gdi32.dll")]
        private static extern uint GetPixel(IntPtr hdc, int nXPos, int nYPos);

        private const int SM_CXSMICON = 49;
        private const int SM_CYSMICON = 50;
        private const uint CLR_INVALID = 0xFFFFFFFF;

        [StructLayout(LayoutKind.Sequential)]
        private struct RECT
        {
            public int Left;
            public int Top;
            public int Right;
            public int Bottom;
        }

        private static int GetTrayIconSizePx()
        {
            try
            {
                uint dpi = GetDpiForSystem();
                int cx = GetSystemMetricsForDpi(SM_CXSMICON, dpi);
                int cy = GetSystemMetricsForDpi(SM_CYSMICON, dpi);
                int size = Math.Max(cx, cy);
                if (size > 0) return size;
            }
            catch { }

            try
            {
                int size = Math.Max(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
                if (size > 0) return size;
            }
            catch { }

            return 16;
        }

        private static void TrySetBitmapDpi(Bitmap bmp)
        {
            try
            {
                uint dpi = GetDpiForSystem();
                if (dpi >= 96 && dpi <= 768)
                {
                    bmp.SetResolution(dpi, dpi);
                }
            }
            catch { }
        }

        private static readonly TimeSpan TaskbarColorCacheDuration = TimeSpan.FromSeconds(5);
        private static Color _cachedTaskbarColor = Color.Empty;
        private static DateTime _cachedTaskbarColorAtUtc = DateTime.MinValue;

        internal static Color GetTaskbarBackgroundColor()
        {
            var now = DateTime.UtcNow;
            if (!_cachedTaskbarColor.IsEmpty && (now - _cachedTaskbarColorAtUtc) < TaskbarColorCacheDuration)
                return _cachedTaskbarColor;

            if (TryGetTaskbarColor(out var color))
            {
                _cachedTaskbarColor = color;
                _cachedTaskbarColorAtUtc = now;
                return color;
            }

            return Color.FromArgb(255, 26, 26, 26);
        }

        private static bool TryGetTaskbarColor(out Color color)
        {
            color = default;
            if (!TryGetTaskbarRect(out var rect))
                return false;

            var points = GetTaskbarSamplePoints(rect);
            if (points.Count == 0)
                return false;

            IntPtr hdc = IntPtr.Zero;
            try
            {
                hdc = GetDC(IntPtr.Zero);
                if (hdc == IntPtr.Zero) return false;

                var samples = new List<Color>(points.Count);
                foreach (var p in points)
                {
                    uint pixel = GetPixel(hdc, p.X, p.Y);
                    if (pixel == CLR_INVALID) continue;
                    byte r = (byte)(pixel & 0xFF);
                    byte g = (byte)((pixel >> 8) & 0xFF);
                    byte b = (byte)((pixel >> 16) & 0xFF);
                    samples.Add(Color.FromArgb(255, r, g, b));
                }

                if (samples.Count == 0) return false;
                color = MedianColor(samples);
                return true;
            }
            finally
            {
                if (hdc != IntPtr.Zero)
                    ReleaseDC(IntPtr.Zero, hdc);
            }
        }

        private static List<Point> GetTaskbarSamplePoints(Rectangle rect)
        {
            var points = new List<Point>(10);
            bool horizontal = rect.Width >= rect.Height;
            int length = horizontal ? rect.Width : rect.Height;
            int thickness = horizontal ? rect.Height : rect.Width;

            if (length <= 0 || thickness <= 0) return points;

            double[] tPositions = { 0.15, 0.35, 0.50, 0.65, 0.85 };
            double[] tOffsets = { 0.30, 0.70 };

            foreach (var t in tPositions)
            {
                foreach (var o in tOffsets)
                {
                    int x, y;
                    if (horizontal)
                    {
                        x = rect.Left + (int)Math.Round(length * t);
                        y = rect.Top + (int)Math.Round(thickness * o);
                    }
                    else
                    {
                        x = rect.Left + (int)Math.Round(thickness * o);
                        y = rect.Top + (int)Math.Round(length * t);
                    }

                    x = Math.Clamp(x, rect.Left + 1, rect.Right - 2);
                    y = Math.Clamp(y, rect.Top + 1, rect.Bottom - 2);
                    points.Add(new Point(x, y));
                }
            }

            return points;
        }

        private static bool TryGetTaskbarRect(out Rectangle rect)
        {
            rect = Rectangle.Empty;
            IntPtr hWnd = FindWindow("Shell_TrayWnd", null);
            if (hWnd == IntPtr.Zero) return false;
            if (!GetWindowRect(hWnd, out var rc)) return false;
            rect = Rectangle.FromLTRB(rc.Left, rc.Top, rc.Right, rc.Bottom);
            return !rect.IsEmpty && rect.Width > 0 && rect.Height > 0;
        }

        private static Color MedianColor(List<Color> samples)
        {
            int count = samples.Count;
            var rs = new int[count];
            var gs = new int[count];
            var bs = new int[count];
            for (int i = 0; i < count; i++)
            {
                var c = samples[i];
                rs[i] = c.R;
                gs[i] = c.G;
                bs[i] = c.B;
            }
            Array.Sort(rs);
            Array.Sort(gs);
            Array.Sort(bs);
            int mid = count / 2;
            return Color.FromArgb(255, rs[mid], gs[mid], bs[mid]);
        }

        private static Color AdjustColor(Color color, int delta)
        {
            int r = Math.Clamp(color.R + delta, 0, 255);
            int g = Math.Clamp(color.G + delta, 0, 255);
            int b = Math.Clamp(color.B + delta, 0, 255);
            return Color.FromArgb(255, r, g, b);
        }

        private static GraphicsPath CreateRoundedRectPath(Rectangle rect, int radius)
        {
            int diameter = radius * 2;
            var path = new GraphicsPath();
            if (radius <= 0)
            {
                path.AddRectangle(rect);
                path.CloseFigure();
                return path;
            }

            var arc = new Rectangle(rect.X, rect.Y, diameter, diameter);
            path.AddArc(arc, 180, 90);

            arc.X = rect.Right - diameter;
            path.AddArc(arc, 270, 90);

            arc.Y = rect.Bottom - diameter;
            path.AddArc(arc, 0, 90);

            arc.X = rect.X;
            path.AddArc(arc, 90, 90);

            path.CloseFigure();
            return path;
        }
    }
}
