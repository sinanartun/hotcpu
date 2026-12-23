using System.Drawing;
using System.Globalization;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using HotCPU.Localization;

namespace HotCPU.LayoutCheck
{
    /// <summary>
    /// Shows every page of the Settings window off screen at a display scaling and prints the
    /// layout faults it finds, one per line. The exit code is 1 when there are any.
    /// Usage: HotCPU.LayoutCheck --scale 150 [--lang tr-TR,ar-SA] [--shots folder]
    /// Without --lang it goes through all languages.
    /// </summary>
    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
            string Arg(string name, string fallback)
            {
                int i = Array.IndexOf(args, name);
                return i >= 0 && i + 1 < args.Length ? args[i + 1] : fallback;
            }
            int scale = int.Parse(Arg("--scale", "100"), CultureInfo.InvariantCulture);
            FakeDpi.Install((uint)(96 * scale / 100));
            string shots = Arg("--shots", "");
            var languages = Arg("--lang", string.Join(',', LocalizationService.SupportedCultures)).Split(',');


            // Never touch the settings and results of the user.
            string temp = Path.Combine(Path.GetTempPath(), "HotCPU.LayoutCheck", Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(temp);
            AppSettings.SettingsPath = Path.Combine(temp, "settings.json");
            BenchmarkHistoryStore.DataFolder = temp;
            AddBenchmarkResults();

            Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Console.OutputEncoding = System.Text.Encoding.UTF8;

            int faults = 0;
            foreach (string language in languages)
            {
                LocalizationService.SetCulture(CultureInfo.GetCultureInfo(language));
                foreach (string fault in SettingsWindowCheck.Run(language, scale, shots))
                {
                    Console.WriteLine($"{language} {scale}%: {fault}");
                    faults++;
                }
            }
            Directory.Delete(temp, recursive: true);
            Console.WriteLine($"{faults} faults in {languages.Length} languages at {scale}%");
            return faults == 0 ? 0 : 1;
        }

        private static void AddBenchmarkResults()
        {
            foreach (int minute in new[] { 1, 12, 25, 38 })
            {
                var result = new BenchmarkResult
                {
                    BenchmarkKind = BenchmarkHistoryStore.RankedKind,
                    Score = 122.8 - minute,
                    CpuName = "13th Gen Intel(R) Core(TM) i9-13900HX",
                    PhysicalCores = 24,
                    LogicalProcessors = 32,
                    DurationSecs = 30,
                    Samples = 621_900_000 - minute,
                    FinishedAtUtc = $"2026-12-23T19:{minute:00}:00Z",
                };
                BenchmarkHistoryStore.RecordRun(new BenchmarkRunEntry(result, new BenchmarkThermalSnapshot(97, 93.4, 90.9, 85, 30)));
            }
        }
    }
}
