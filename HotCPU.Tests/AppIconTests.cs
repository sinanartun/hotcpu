using System.Drawing;
using Xunit;

namespace HotCPU.Tests
{
    public class AppIconTests
    {
        [Theory]
        [InlineData(16)]
        [InlineData(24)]
        [InlineData(32)]
        [InlineData(48)]
        public void Icon_HasItsOwnPictureForEachSizeOnATransparentBackground(int size)
        {
            using var all = AppIcon.Create();
            using var icon = new Icon(all, new Size(size, size));
            using var bitmap = icon.ToBitmap();

            Assert.Equal(new Size(size, size), bitmap.Size);
            Assert.Equal(0, bitmap.GetPixel(0, 0).A);
            Assert.Equal(0, bitmap.GetPixel(size - 1, size - 1).A);
            var middle = bitmap.GetPixel(size / 2, size / 2);
            Assert.True(middle.A == 255 && middle.R > 2 * middle.G, $"The middle is {middle}, not the red pepper.");
        }
    }
}
