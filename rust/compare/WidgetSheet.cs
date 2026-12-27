using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.Windows.Forms;
using HotCPU.Localization;

namespace HotCPU.RustCompare;

/// <summary>All widgets in all styles, with the same values and places as rust/ui/examples/widget_sheet.rs.</summary>
internal static class WidgetSheet
{
    private const float Gap = 16;

    public static void Save(string file, string theme, string language, int percent)
    {
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
        LocalizationService.SetCulture(CultureInfo.GetCultureInfo(language));
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo(language);
        var settings = new AppSettings { ThemeMode = theme, EnableWidgetAnimations = false };
        TemperatureFormat.Apply(settings);
        int dpi;
        using (var probe = new Form()) dpi = probe.DeviceDpi;
        settings.WidgetScalePercent = (int)Math.Round(percent * 96.0 / dpi);

        var pictures = Enum.GetValues<DesktopWidgetStyle>().Select(style =>
        {
            settings.WidgetStyle = style.ToString();
            return Widgets(settings).ToArray();
        }).ToArray();
        float scale = percent / 100f;
        int gap = (int)(Gap * scale), width = (int)(408 * scale) + gap;
        using var sheet = new Bitmap(width * 6 + gap, pictures.Sum(row => row.Max(p => p.Height) + gap) + gap, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(sheet))
        {
            g.Clear(Color.FromArgb(96, 104, 116));
            int y = gap;
            foreach (var row in pictures)
            {
                for (int i = 0; i < row.Length; i++) g.DrawImage(row[i], gap + i * width, y, row[i].Width, row[i].Height);
                y += row.Max(p => p.Height) + gap;
            }
        }
        sheet.Save(file, ImageFormat.Png);
        Console.WriteLine($"Drawn at {dpi} DPI");
    }

    /// <summary>Width and height of a few texts in every font of the widgets.</summary>
    public static void MeasureFonts()
    {
        using var picture = new Bitmap(10, 10);
        picture.SetResolution(96, 96);
        using var g = Graphics.FromImage(picture);
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
        g.ScaleTransform(4, 4); // Without rounding to whole pixels.
        foreach (var (name, style) in new[] { ("Segoe UI", FontStyle.Regular), ("Segoe UI Light", FontStyle.Regular),
            ("Segoe UI Semibold", FontStyle.Bold), ("Segoe UI", FontStyle.Bold), ("Consolas", FontStyle.Regular), ("Consolas", FontStyle.Bold) })
        {
            using var font = new Font(name, 12, style);
            foreach (string text in new[] { "1", "118.4 W", "AMD Ryzen 9 9950X3D", "Kullanılabilir" })
            {
                var size = g.MeasureString(text, font);
                Console.WriteLine(FormattableString.Invariant($"{name} {style} {text}: {size.Width:0.00} x {size.Height:0.00}"));
            }
        }
    }

    private static float[] Wave(int count, float middle, float height, float speed) =>
        Enumerable.Range(0, count).Select(i => middle + height * MathF.Sin(i * speed)).ToArray();

    private static IEnumerable<Bitmap> Widgets(AppSettings settings)
    {
        var cpu = new HardwareTemps("", "", "Cpu");
        cpu.Sensors.AddRange([new("CPU Total", 38.6f, "Load", "%", Wave(60, 45, 30, 0.45f), "a"),
            new("Cores (Average)", 5420, "Clock", "MHz", [], "b"), new("Package", 118.4f, "Power", "W", [], "c")]);
        var gpu = new HardwareTemps("NVIDIA GeForce RTX 5080", "", "GpuNvidia");
        gpu.Sensors.AddRange([new("GPU Core", 72.4f, "Temperature", "°C", [], "d"), new("GPU Core", 91.2f, "Load", "%", Wave(40, 70, 28, 0.3f), "e"),
            new("GPU Core", 810, "Clock", "MHz", [], "f"), new("GPU Package", 312.7f, "Power", "W", [], "g")]);
        var reading = new TemperatureReading(68.4f, "AMD Ryzen 9 9950X3D 16-Core Processor", settings, [cpu, gpu], CpuSensorStatus.Available);
        foreach (var kind in new[] { DesktopWidgetKind.Cpu, DesktopWidgetKind.Gpu })
        {
            using var widget = new DesktopWidgetForm(kind, settings);
            widget.UpdateData(reading);
            yield return Draw(widget);
        }

        using (var widget = new CostWidgetForm(settings, new SessionPowerTracker(settings)))
        {
            widget.UpdateSnapshot(new(287.4, 118.4, 96.2, 41, 32, 412.6, 251.3, 1.2345, 0.4321, 0.1006, 2.1109,
                new TimeSpan(1, 23, 45), true, 90, "₺", 0.35, Wave(40, 260, 90, 0.35f)));
            yield return Draw(widget);
        }
        using (var widget = new RamWidgetForm(settings))
        {
            widget.UpdateSnapshot(new(45.3, 18.4, 63.7, 71.1, Wave(40, 55, 20, 0.45f)));
            yield return Draw(widget);
        }
        using (var widget = new NetworkWidgetForm(settings, new SessionSystemMetricsTracker()))
        {
            widget.UpdateSnapshot(new("Intel(R) Wi-Fi 7 BE200 320MHz", 8_450_000, 912_000, 12_300_000, 4.2e9, 3.1e8,
                Wave(40, 6e6f, 5e6f, 0.4f), Wave(40, 2e6f, 1.5e6f, 0.7f)));
            yield return Draw(widget);
        }
        using (var widget = new DiskWidgetForm(settings))
        {
            widget.UpdateDisks([new("0", "Samsung SSD 990 PRO 2TB", "C: D:", true, 47, 1_273_000_000_000, 2_000_398_934_016,
                184e6, 52e6, 900e6, Wave(40, 2e8f, 1.5e8f, 0.5f), Wave(40, 9e7f, 6e7f, 0.8f))]);
            yield return Draw(widget);
        }
    }

    private static Bitmap Draw(Form widget)
    {
        var picture = new Bitmap(widget.Width, widget.Height, PixelFormat.Format32bppArgb);
        widget.DrawToBitmap(picture, new Rectangle(Point.Empty, widget.Size));
        return picture;
    }
}
