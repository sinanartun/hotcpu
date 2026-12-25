using System.Drawing;
using System.Drawing.Imaging;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace HotCPU.LayoutCheck
{
    /// <summary>
    /// Looks for text that is cut off, controls that cover each other, controls outside the
    /// visible area and sideways scrolling, on every page of the Settings window.
    /// </summary>
    internal static class SettingsWindowCheck
    {
        private const BindingFlags Private = BindingFlags.Instance | BindingFlags.NonPublic;
        private static readonly string[] Pages = { "General", "Temperature", "Tray", "Widgets", "Logging", "Benchmark" };

        private static readonly BenchmarkHardware Hardware = new(
            "ASUS ROG STRIX X670E-E GAMING WIFI", "96 GB DDR5-5600 · 2 × 48 GB G Skill Intl F5-6000J2836F48G",
            "Samsung SSD 990 PRO with Heatsink 2TB (2 TB)",
            "NVIDIA GeForce RTX 5080, AMD Radeon(TM) Graphics", "AOC CU34G2XP 3440×1440 180 Hz, Philips 276E8V 3840×2160 60 Hz",
            "Logitech G102 LIGHTSYNC Gaming Mouse", "Corsair K70 RGB MK.2 Mechanical Gaming Keyboard");

        public static List<string> Run(string language, int scale, string shots)
        {
            var faults = new List<string>();
            // 0.25 seconds is the longest text beside the refresh interval slider.
            var settings = new AppSettings { Language = language, ThemeMode = "Dark", BenchmarkDisplayName = "Gaming-PC", RefreshIntervalMs = 250 };
            using var scaling = Helpers.ScalingScope.MainMonitor();
            using var form = new SettingsForm(settings, () => { }, new List<HardwareTemps>(), openDriverSetup: () => { })
            {
                StartPosition = FormStartPosition.Manual,
                Location = new Point(-20000, 0),
                ShowInTaskbar = false,
            };
            form.Show();
            Application.DoEvents();

            CheckChildren(form, "Window", faults);
            form.Update();
            foreach (string page in Pages)
            {
                var panel = (Panel)form.GetType().GetField("_panel" + page, Private)!.GetValue(form)!;
                typeof(SettingsForm).GetMethod("ShowPanel", Private)!.Invoke(form, new object[] { panel });
                Application.DoEvents();
                if (shots.Length > 0) Save(form, Path.Combine(shots, $"{language}_{scale}_{page}.png"));
                CheckChildren(panel, page, faults);
                CheckScalingMode(panel, page, faults);
                if (page == "General") CheckUpdateResults(form, panel, language, scale, shots, faults);
                if (page == "Temperature") CheckLimitSliders(form, panel, faults);
                if (page == "Benchmark") CheckPaintedText(panel.Controls[0], faults);
            }
            form.Close();

            foreach (bool firstTime in new[] { true, false })
            {
                using var dialog = BenchmarkDashboardControl.CreatePublishDialog(
                    Helpers.ThemeHelper.GetTheme(settings), "Gaming-PC", firstTime, Hardware, shareHardware: firstTime, out _, out _);
                dialog.StartPosition = FormStartPosition.Manual;
                dialog.Location = new Point(-20000, 0);
                dialog.Show();
                Application.DoEvents();
                string name = firstTime ? "PublishFirstTime" : "Publish";
                if (shots.Length > 0) Save(dialog, Path.Combine(shots, $"{language}_{scale}_{name}.png"));
                CheckChildren(dialog, name, faults);
            }
            CheckDriverSetup(language, scale, shots, settings, faults);
            var theme = Helpers.ThemeHelper.GetTheme(settings);
            CheckNotice(new UpdateForm(theme, () => { }), "Update", language, scale, shots, faults);
            CheckNotice(new ErrorReportForm(theme, _ => { }), "ErrorReport", language, scale, shots, faults);
            return faults;
        }

        /// <summary>The texts beside the button that looks for a newer version.</summary>
        private static void CheckUpdateResults(SettingsForm form, Panel panel, string language, int scale, string shots, List<string> faults)
        {
            foreach (var result in new[] { UpdateCheckResult.None, UpdateCheckResult.NoAnswer })
            {
                form.ShowUpdateResult(result);
                if (shots.Length > 0)
                {
                    panel.ScrollControlIntoView(panel.Controls[^1]);
                    for (int i = 0; i < 20; i++, Thread.Sleep(15)) Application.DoEvents();
                    Save(form, Path.Combine(shots, $"{language}_{scale}_General{result}.png"));
                }
                CheckChildren(panel, $"General {result}", faults);
            }
        }

        private static void CheckNotice(NoticeForm notice, string name, string language, int scale, string shots, List<string> faults)
        {
            using var form = notice;
            form.StartPosition = FormStartPosition.Manual;
            form.Location = new Point(-20000, 0);
            form.ShowInTaskbar = false;
            form.Show();
            Application.DoEvents();
            if (shots.Length > 0)
            {
                // The picture comes from the screen composition, which is a little behind.
                for (int i = 0; i < 20; i++, Thread.Sleep(15)) Application.DoEvents();
                Save(form, Path.Combine(shots, $"{language}_{scale}_{name}.png"));
            }
            CheckChildren(form, name, faults);
        }

        /// <summary>Every step of the CPU temperature setup, with the longest texts it can have.</summary>
        private static void CheckDriverSetup(string language, int scale, string shots, AppSettings settings, List<string> faults)
        {
            var setup = new DriverSetup(new NoDriverHost());
            void Set(string property, object? value) => typeof(DriverSetup).GetProperty(property)!.SetValue(setup, value);
            Set("DriverState", PawnIoDriverState.NotRunning);
            Set("DownloadProgress", 0.4);
            Set("InstallProblem", new PawnIoInstallResult(PawnIoInstallOutcome.InstallerFailed, 5, Localization.LocalizationService.GetString("PawnIO_NotDetected")));

            using var form = new DriverSetupForm(setup, Helpers.ThemeHelper.GetTheme(settings), () => 52, isAdministrator: false, needsOtherAccount: true)
            {
                StartPosition = FormStartPosition.Manual,
                Location = new Point(-20000, 0),
                ShowInTaskbar = false,
            };
            form.Show();
            foreach (var step in Enum.GetValues<DriverSetupStep>())
            {
                Set("RelaunchProblem", step is DriverSetupStep.Offer or DriverSetupStep.NeedsAdministrator ? RelaunchResult.Refused : null);
                typeof(DriverSetup).GetMethod("Go", Private)!.Invoke(setup, new object[] { step });
                Application.DoEvents();
                if (shots.Length > 0)
                {
                    // The picture comes from the screen composition, which is a little behind.
                    for (int i = 0; i < 20; i++, Thread.Sleep(15)) Application.DoEvents();
                    Save(form, Path.Combine(shots, $"{language}_{scale}_Setup{step}.png"));
                }
                CheckChildren(form, "Setup" + step, faults);
            }
        }

        private sealed class NoDriverHost : IDriverSetupHost
        {
            public PawnIoDriverState DriverState => PawnIoDriverState.NotInstalled;
            public bool IsAdministrator => false;
            public bool SensorsUntouched => false;
            public float? CpuTemperature => null;
            public Task<RelaunchResult> RelaunchForSetupAsync(bool reinstall) => Task.FromResult(RelaunchResult.Refused);
            public Task<PawnIoInstallResult> InstallAsync(IProgress<double> progress, CancellationToken cancellation) =>
                Task.FromResult(new PawnIoInstallResult(PawnIoInstallOutcome.UserCancelled));
            public Task<float?> ReadCpuTemperatureAsync() => Task.FromResult<float?>(null);
        }

        private static void CheckChildren(Control parent, string path, List<string> faults)
        {
            if (parent is ScrollableControl { AutoScroll: true } scroll && scroll.HorizontalScroll.Visible)
                faults.Add($"{path}: scrolls sideways");
            if (parent is UpDownBase or ComboBox or ListBox) return; // Windows Forms places what is inside.

            var children = parent.Controls.Cast<Control>().Where(c => c.Visible && c.Width > 0 && c.Height > 0).ToList();
            bool scrolls = parent is ScrollableControl { AutoScroll: true };
            for (int i = 0; i < children.Count; i++)
            {
                var child = children[i];
                string name = $"{path} > {Describe(child)}";
                if (child.Left < 0 || child.Right > parent.ClientSize.Width || (!scrolls && (child.Top < 0 || child.Bottom > parent.ClientSize.Height)))
                    faults.Add($"{name}: outside of its panel, {child.Bounds} in {parent.ClientSize}");
                foreach (var other in children.Skip(i + 1))
                {
                    var common = Rectangle.Intersect(child.Bounds, other.Bounds);
                    if (common.Width > 1 && common.Height > 1)
                        faults.Add($"{name}: covers {Describe(other)} by {common.Width}x{common.Height}");
                }
                CheckText(child, name, faults);
                CheckChildren(child, $"{path}", faults);
            }
        }

        /// <summary>The limits on a slider must run the same way as the number boxes below it, also when dragged.</summary>
        private static void CheckLimitSliders(Form form, Panel page, List<string> faults)
        {
            foreach (string field in new[] { "_cpuLimits", "_gpuLimits" })
            {
                object editor = form.GetType().GetField(field, Private)!.GetValue(form)!;
                var slider = (SettingsForm.GradientThresholdSlider)editor.GetType().GetField("_slider", Private)!.GetValue(editor)!;
                var boxes = (NumericUpDown[])editor.GetType().GetField("_boxes", Private)!.GetValue(editor)!;
                int Left(Control control) => page.PointToClient(control.PointToScreen(Point.Empty)).X;
                bool rightToLeft = Left(boxes[0]) > Left(boxes[2]);

                using (var bitmap = new Bitmap(slider.Width, slider.Height))
                {
                    slider.DrawToBitmap(bitmap, slider.ClientRectangle);
                    int edge = slider.Height / 2;
                    var cool = bitmap.GetPixel(rightToLeft ? slider.Width - edge : edge, slider.Height / 2);
                    var critical = bitmap.GetPixel(rightToLeft ? edge : slider.Width - edge, slider.Height / 2);
                    if (cool.B < 128 || critical.R < 128 || critical.B > 127)
                        faults.Add($"Temperature > {field}: the slider's colors run against its number boxes, {cool} and {critical}");
                }

                // Drags the lowest limit to the end of the slider where the lowest number box is.
                int middle = slider.Height / 2, thumb = -1;
                var hit = typeof(SettingsForm.GradientThresholdSlider).GetMethod("CheckThumbHit", Private)!;
                int inset = slider.LogicalToDeviceUnits(12) / 2;
                var track = new Rectangle(inset, 0, slider.Width - 2 * inset, slider.Height);
                for (int x = 0; x < slider.Width && thumb < 0; x++)
                    if ((int)hit.Invoke(slider, new object[] { x, track })! == 0) thumb = x;
                void Mouse(string method, int x) => typeof(SettingsForm.GradientThresholdSlider).GetMethod(method, Private)!
                    .Invoke(slider, new object[] { new MouseEventArgs(MouseButtons.Left, 1, x, middle, 0) });
                Mouse("OnMouseDown", thumb);
                Mouse("OnMouseMove", rightToLeft ? slider.Width : 0);
                Mouse("OnMouseUp", rightToLeft ? slider.Width : 0);
                if (slider.Limits.Warm != AppSettings.MinThreshold)
                    faults.Add($"Temperature > {field}: dragging the lowest limit to its end gives {slider.Limits.Warm}");
            }
        }

        /// <summary>A control that follows the monitor on its own would get another size than its page.</summary>
        private static void CheckScalingMode(Control control, string page, List<string> faults)
        {
            if (control.IsHandleCreated && !AreDpiAwarenessContextsEqual(GetWindowDpiAwarenessContext(control.Handle), Helpers.ScalingScope.SystemAware))
                faults.Add($"{page} > {Describe(control)}: does not use the scaling of the main monitor");
            foreach (Control child in control.Controls)
                CheckScalingMode(child, page, faults);
        }

        private static void CheckText(Control control, string name, List<string> faults)
        {
            int inputHeight = control is ComboBox box ? box.ItemHeight : control is TextBoxBase or UpDownBase ? control.Height : int.MaxValue;
            if (inputHeight < control.Font.Height)
                faults.Add($"{name}: input is {inputHeight} high, its text {control.Font.Height}");
            if (control is ComboBox combo && combo.SelectedItem != null)
            {
                int needed = TextRenderer.MeasureText(combo.GetItemText(combo.SelectedItem), combo.Font).Width;
                int room = combo.Width - SystemInformation.GetVerticalScrollBarWidthForDpi(combo.DeviceDpi) - 2 - combo.LogicalToDeviceUnits(4);
                // Font names and languages are as long as they are; the list shows them in full.
                if (needed > room) faults.Add($"{name}: \"{combo.GetItemText(combo.SelectedItem)}\" needs {needed}, has {room}");
            }
            if (control.Text.Length == 0 || control is not (Label or ButtonBase or GroupBox)) return;

            Size need, has = control.ClientSize;
            if (control is Label)
            {
                need = control.GetPreferredSize(new Size(control.Width, 0));
            }
            else
            {
                need = TextRenderer.MeasureText(control.Text, control.Font);
                has.Width -= control.Padding.Horizontal;
                if (control is CheckBox) has.Width -= control.LogicalToDeviceUnits(13);
            }
            if (need.Width > has.Width + 1 || need.Height > has.Height + 1)
                faults.Add($"{name}: text needs {need.Width}x{need.Height}, has {has.Width}x{has.Height}");
        }

        private static void CheckPaintedText(Control dashboard, List<string> faults)
        {
            foreach (string field in new[] { "_heroCard", "_historyCard" })
            {
                var card = (Control)dashboard.GetType().GetField(field, Private)!.GetValue(dashboard)!;
                var painted = new List<(string Text, RectangleF Area)>();
                BenchmarkDashboardControl.PaintedText = (text, area) => painted.Add((text, area));
                using (var bitmap = new Bitmap(card.Width, card.Height))
                    card.DrawToBitmap(bitmap, card.ClientRectangle);
                BenchmarkDashboardControl.PaintedText = null;

                if (painted.Count == 0) faults.Add($"Benchmark > {field}: nothing painted");
                for (int i = 0; i < painted.Count; i++)
                {
                    var (text, area) = painted[i];
                    if (area.Left < 0 || area.Top < 0 || area.Right > card.Width || area.Bottom > card.Height)
                        faults.Add($"Benchmark > {field}: \"{text}\" is painted outside of the card");
                    foreach (var (otherText, other) in painted.Skip(i + 1))
                    {
                        var common = RectangleF.Intersect(area, other);
                        if (common.Width > 1 && common.Height > 1)
                            faults.Add($"Benchmark > {field}: \"{text}\" covers \"{otherText}\" by {common.Width:0}x{common.Height:0}");
                    }
                }
            }
        }

        private static string Describe(Control control) =>
            control.GetType().Name + (control.Text.Length > 0 ? $" \"{control.Text.ReplaceLineEndings(" ")}\"" : $" at {control.Location}");

        private static void Save(Form form, string path)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            using var bitmap = new Bitmap(form.Width, form.Height);
            using (var g = Graphics.FromImage(bitmap))
            {
                var dc = g.GetHdc();
                PrintWindow(form.Handle, dc, 2);
                g.ReleaseHdc(dc);
            }
            bitmap.Save(path, ImageFormat.Png);
        }

        [DllImport("user32.dll")] private static extern nint GetWindowDpiAwarenessContext(IntPtr window);
        [DllImport("user32.dll")] private static extern bool AreDpiAwarenessContextsEqual(nint a, nint b);
        [DllImport("user32.dll")] private static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    }
}
