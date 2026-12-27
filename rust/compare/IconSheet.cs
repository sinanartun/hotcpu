using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;

namespace HotCPU.RustCompare;

/// <summary>Tray icons with the same values and places as rust/ui/examples/icon_sheet.rs, five times as large.</summary>
internal static class IconSheet
{
    private const int Zoom = 5, Cell = 34 * Zoom;

    public static void Save(string file)
    {
        Color green = Color.FromArgb(0, 200, 120), white = Color.White;
        Func<int, AppSettings, Bitmap> Text(string text, Color color, bool isSpeed) => (size, settings) =>
        {
            settings.DarkTextColor = color.ToArgb();
            return TrayIconGenerator.RenderIconBitmap(size, text, 0, TemperatureLevel.Cool, settings, true, !isSpeed);
        };
        Func<int, AppSettings, Bitmap>[] faces =
        [
            Text("5", green, false),
            Text("57", green, false),
            Text("100", green, false),
            Text("1.9k", white, false),
            Text("--", white, false),
            Text("40K", white, true),
            Text("↑.4M", white, true),
            Text("250\nM", white, true),
            (size, _) => TrayIconGenerator.RenderStatusBitmap(size, green),
            (size, _) => TrayIconGenerator.RenderStatusBitmap(size, Color.FromArgb(255, 60, 40)),
            (size, _) => TrayIconGenerator.RenderWarningBitmap(size),
        ];
        static AppSettings Settings() => new() { ThemeMode = "Dark" };
        var bold = Settings();
        (bold.TrayFontStyle, bold.FontSize) = (1, 11);
        (int Size, AppSettings Settings)[] rows = [(16, Settings()), (20, Settings()), (24, bold), (32, Settings())];

        using var sheet = new Bitmap(faces.Length * Cell, rows.Length * Cell, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(sheet))
        {
            g.Clear(Color.FromArgb(40, 40, 40));
            g.InterpolationMode = InterpolationMode.NearestNeighbor;
            g.PixelOffsetMode = PixelOffsetMode.Half;
            for (int row = 0; row < rows.Length; row++)
            {
                for (int column = 0; column < faces.Length; column++)
                {
                    using var icon = faces[column](rows[row].Size, rows[row].Settings);
                    int size = rows[row].Size * Zoom;
                    g.DrawImage(icon, new Rectangle(column * Cell, row * Cell, size, size), 0, 0, icon.Width, icon.Height, GraphicsUnit.Pixel);
                }
            }
        }
        sheet.Save(file, ImageFormat.Png);
    }
}
