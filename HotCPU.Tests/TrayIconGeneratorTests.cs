using System.Drawing;
using Xunit;

namespace HotCPU.Tests
{
    public class TrayIconGeneratorTests
    {
        [Theory]
        [InlineData(16, "69")]
        [InlineData(24, "69")]
        [InlineData(32, "69")]
        [InlineData(24, "88")]
        [InlineData(32, "100")]
        public void RenderIconBitmap_CentersInkedGlyphsWithoutOverShrinking(int iconSize, string text)
        {
            var settings = new AppSettings();
            using Bitmap bmp = TrayIconGenerator.RenderIconBitmap(
                iconSize,
                text,
                69f,
                TemperatureLevel.Warm,
                settings,
                forceDefaultTextColor: false,
                renderBadge: true);

            Assert.True(TrayIconGenerator.TryGetInkedBounds(bmp, out var ink),
                $"Icon bitmap for '{text}' at {iconSize}px had no visible pixels");

            // Inked glyphs must fit within the icon and stay visually centered
            // (left and right margins differ by at most 1px).
            int leftMargin = ink.Left;
            int rightMargin = bmp.Width - ink.Right;
            Assert.True(leftMargin >= 0 && rightMargin >= 0);
            Assert.InRange(System.Math.Abs(leftMargin - rightMargin), 0, 1);

            // Guard against over-shrinking: rendered digits should stay large
            // and legible (at least 60% of the icon width).
            Assert.True(ink.Width >= iconSize * 0.6,
                $"Icon text '{text}' at {iconSize}px shrank too much (inkWidth={ink.Width})");
        }

        [Theory]
        [InlineData(16)]
        [InlineData(24)]
        [InlineData(32)]
        public void RenderWarningBitmap_DrawsVisibleCenteredWarningTriangle(int iconSize)
        {
            using Bitmap bmp = TrayIconGenerator.RenderWarningBitmap(iconSize);

            Assert.True(TrayIconGenerator.TryGetInkedBounds(bmp, out var ink),
                $"Warning bitmap at {iconSize}px had no visible pixels");
            Assert.True(ink.Width >= iconSize * 0.6 && ink.Height >= iconSize * 0.6,
                $"Warning triangle at {iconSize}px was unexpectedly small ({ink.Width}x{ink.Height})");
        }
    }
}
