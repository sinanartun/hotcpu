using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
using HotCPU;

static class Shot
{
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }

    static string Out = "";

    static void Pump(int ms)
    {
        var end = DateTime.UtcNow.AddMilliseconds(ms);
        while (DateTime.UtcNow < end) { Application.DoEvents(); Thread.Sleep(15); }
    }

    static void Capture(Form f, string name)
    {
        Pump(400);
        GetWindowRect(f.Handle, out var wr);
        DwmGetWindowAttribute(f.Handle, 9, out var fr, 16);
        int bw = wr.R - wr.L, bh = wr.B - wr.T;
        using var bmp = new Bitmap(bw, bh);
        using (var g = Graphics.FromImage(bmp))
        {
            var hdc = g.GetHdc();
            PrintWindow(f.Handle, hdc, 2);
            g.ReleaseHdc(hdc);
        }
        var crop = new Rectangle(fr.L - wr.L, fr.T - wr.T, fr.R - fr.L, fr.B - fr.T);
        if (crop.Width <= 0 || crop.Height <= 0) crop = new Rectangle(0, 0, bw, bh);
        using var c = bmp.Clone(crop, bmp.PixelFormat);
        c.Save(Path.Combine(Out, name + ".png"), ImageFormat.Png);
        Console.WriteLine($"{name} {c.Width}x{c.Height}");
    }

    static void Draw(Form f, string name)
    {
        f.Invalidate(); Pump(100);
        using var bmp = new Bitmap(f.ClientSize.Width, f.ClientSize.Height, PixelFormat.Format32bppArgb);
        f.DrawToBitmap(bmp, new Rectangle(Point.Empty, f.ClientSize));
        bmp.Save(Path.Combine(Out, name + ".png"), ImageFormat.Png);
        Console.WriteLine($"{name} {bmp.Width}x{bmp.Height} cpu={((TemperatureService)null)?.ToString()}");
    }

    static void Call(object o, string method, params object[] args) =>
        o.GetType().GetMethod(method, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)!.Invoke(o, args);

    static T Field<T>(object o, string name) =>
        (T)o.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)!.GetValue(o)!;

    [STAThread]
    static void Main(string[] args)
    {
        Out = args[0];
        string settingsPath = args[1];
        Directory.CreateDirectory(Out);
        var en = CultureInfo.GetCultureInfo("en-US");
        CultureInfo.CurrentCulture = CultureInfo.CurrentUICulture = CultureInfo.DefaultThreadCurrentCulture = CultureInfo.DefaultThreadCurrentUICulture = en;
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);

        var settings = AppSettings.Load(settingsPath);
        settings.Language = "en-US";
        var temp = new TemperatureService(settings);
        temp.Start();
        var power = new SessionPowerTracker(settings);
        var metrics = new SessionSystemMetricsTracker();
        for (int i = 0; i < 8; i++)
        {
            Pump(1000);
            power.RecordReading(temp.CurrentReading);
            metrics.RecordReading(temp.CurrentReading);
        }

        var offscreen = new Point(-6000, 100);

        if (args.Length < 3) {
        // Settings window, every tab.
        var form = new SettingsForm(settings, () => { }, temp.CurrentReading.AllTemps, temp)
        {
            StartPosition = FormStartPosition.Manual,
            Location = offscreen,
        };
        form.Show();
        form.Size = new Size(1000, 720);
        Pump(1500);
        foreach (var p in new[] { "General", "Temperature", "Tray", "Widgets", "Logging", "Benchmark" })
        {
            Call(form, "ShowPanel", Field<Panel>(form, "_panel" + p));
            Pump(800);
            Capture(form, "settings_" + p.ToLowerInvariant());
        }
        form.Close();
        }

        // Widgets in every style.
        foreach (var style in new[] { "Bento","Gauge","Cockpit","RingMatrix","AnalogVu","Histogram","IStat","Nothing","Editorial","SciFi","Terminal","WideBanner","Pillar","Compact","Minimal" })
        {
            settings.WidgetStyle = style;
            settings.WidgetOpacity = 1;
            var forms = new List<(Form f, string n)>();
            var gpu = new DesktopWidgetForm(DesktopWidgetKind.Gpu, settings);
            var cpu = new DesktopWidgetForm(DesktopWidgetKind.Cpu, settings);
            var cost = new CostWidgetForm(settings, power);
            var ram = new RamWidgetForm(settings);
            var net = new NetworkWidgetForm(settings, metrics);
            forms.Add((gpu, "gpu")); forms.Add((cpu, "cpu")); forms.Add((cost, "cost")); forms.Add((ram, "ram")); forms.Add((net, "net"));
            foreach (var (f, _) in forms) { f.StartPosition = FormStartPosition.Manual; f.Location = offscreen; f.Show(); f.Location = offscreen; }
            for (int i = 0; i < 3; i++)
            {
                Pump(700);
                power.RecordReading(temp.CurrentReading);
                metrics.RecordReading(temp.CurrentReading);
                gpu.UpdateData(temp.CurrentReading);
                cpu.UpdateData(temp.CurrentReading);
                cost.UpdateSnapshot(power.GetSnapshot());
                ram.UpdateSnapshot(metrics.GetRamSnapshot());
                net.UpdateSnapshot(metrics.GetNetworkSnapshot());
            }
            Pump(1200);
            foreach (var (f, n) in forms) { Draw(f, $"widget_{style.ToLowerInvariant()}_{n}"); f.Close(); }
        }

        temp.Dispose();
    }
}
