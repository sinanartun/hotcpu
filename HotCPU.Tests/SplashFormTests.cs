using System.Drawing;

namespace HotCPU.Tests;

public class SplashFormTests
{
    [Theory]
    [InlineData(0, 0, 0, true)]
    [InlineData(255, 255, 255, false)]
    [InlineData(32, 48, 69, true)]
    [InlineData(0, 255, 0, false)]
    [InlineData(0, 0, 255, true)]
    public void TextContrastsWithBackground(int red, int green, int blue, bool white)
    {
        using var sheet = LoadSheet();
        SplashForm.AdaptToBackground(sheet, g => g.Clear(Color.FromArgb(red, green, blue)));

        AssertText(sheet, white, white, white);
    }

    [Fact]
    public void MixedBackgroundChangesOnlyTheAffectedLines()
    {
        using var sheet = LoadSheet();
        var pepper = sheet.GetPixel(70, 512 + 100);
        SplashForm.AdaptToBackground(sheet, g =>
        {
            g.Clear(Color.Black);
            g.FillRectangle(Brushes.White, 0, 120, 256, 60);
        });

        AssertText(sheet, true, false, true);
        Assert.Equal(pepper, sheet.GetPixel(70, 512 + 100));
        Assert.Equal(0, sheet.GetPixel(132, 82).A); // Before the wordmark appears
    }

    [Fact]
    public void CaptureFailureKeepsDarkBackgroundAnimation()
    {
        using var sheet = LoadSheet();
        SplashForm.AdaptToBackground(sheet, _ => throw new System.ComponentModel.Win32Exception());
        AssertText(sheet, true, true, true);
    }

    [Fact]
    public void EvenlySplitLinesKeepWhiteText()
    {
        using var sheet = LoadSheet();
        SplashForm.AdaptToBackground(sheet, g =>
        {
            g.Clear(Color.White);
            // Four dark and four light sample rows for each word.
            g.FillRectangle(Brushes.Black, 0, 65, 256, 21);
            g.FillRectangle(Brushes.Black, 0, 126, 256, 21);
        });
        AssertText(sheet, true, true, false);
    }

    private static Bitmap LoadSheet() =>
        new(Path.Combine(AppContext.BaseDirectory, "Images", SplashForm.DefaultAnimation));

    private static void AssertText(Bitmap sheet, bool hot, bool cpu, bool address)
    {
        // Sample solid letter strokes on the third row of the 8x4 sheet.
        for (int column = 0; column < 8; column++)
        {
            int x = column * 256;
            Assert.Equal(hot, sheet.GetPixel(x + 132, 512 + 82).R > 200);
            Assert.Equal(cpu, sheet.GetPixel(x + 131, 512 + 145).R > 200);
            Assert.Equal(address, sheet.GetPixel(x + 69, 512 + 225).R > 200);
        }
    }
}
