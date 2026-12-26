using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.Windows.Forms;
using HotCPU.Localization;

namespace HotCPU.RustCompare;

/// <summary>The memory widget in every language, in the order and size of "hotcpu-trial widgets".</summary>
internal static class WidgetSheet
{
    private const int Columns = 6, Gap = 16, CellWidth = 414 + Gap, CellHeight = 354 + Gap;

    public static void Save(string file)
    {
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
        var languages = LocalizationService.SupportedCultures.Order(StringComparer.Ordinal).ToList();
        int rows = (languages.Count + Columns - 1) / Columns;
        using var sheet = new Bitmap(CellWidth * Columns + Gap, CellHeight * rows + Gap, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(sheet))
        {
            g.Clear(Color.FromArgb(96, 104, 116));
            for (int i = 0; i < languages.Count; i++)
            {
                LocalizationService.SetCulture(CultureInfo.GetCultureInfo(languages[i]));
                using var picture = Draw();
                g.DrawImage(picture, Gap + i % Columns * CellWidth, Gap + i / Columns * CellHeight, picture.Width, picture.Height);
            }
        }
        sheet.Save(file, ImageFormat.Png);
        Console.WriteLine($"{languages.Count} languages drawn");
    }

    private static Bitmap Draw()
    {
        var settings = new AppSettings { ThemeMode = "Dark", WidgetStyle = "Bento", EnableWidgetAnimations = false };
        using (var probe = new Form())
            settings.WidgetScalePercent = (int)Math.Round(150 * 96.0 / probe.DeviceDpi);
        using var widget = new RamWidgetForm(settings);
        var history = Enumerable.Range(0, 40).Select(i => 35f + 20f * MathF.Sin(i * 0.45f)).ToArray();
        widget.UpdateSnapshot(new RamSnapshot(18.4, 45.3, 63.7, 29, history));
        var picture = new Bitmap(widget.Width, widget.Height, PixelFormat.Format32bppArgb);
        widget.DrawToBitmap(picture, new Rectangle(Point.Empty, widget.Size));
        return picture;
    }
}
