using System.Text.Json;
using HotCPU;

namespace HotCPU.RustCompare;

internal static class Program
{
    [STAThread]
    private static int Main(string[] args)
    {
        // Never the settings of the person who runs this.
        AppSettings.SettingsPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "HotCPU.RustTrial", "settings.json");

        switch (args)
        {
            case ["sensors", var rustExe]:
                return SensorComparison.Run(rustExe);
            case ["baseline", var file]:
                return SensorComparison.WriteBaseline(file);
            case ["widgets", var file]:
                WidgetSheet.Save(file);
                return 0;
            case []: // Started from the Start menu, as the package that gets updated.
                SaveTrialSettings();
                return 0;
            default:
                Console.Error.WriteLine("sensors <hotcpu-sensors.exe> | baseline <file.json> | widgets <file.png>");
                return 1;
        }
    }

    /// <summary>Saves settings with the app's own code. The script looks for these values after the update.</summary>
    private static void SaveTrialSettings()
    {
        Directory.CreateDirectory(Path.GetDirectoryName(AppSettings.SettingsPath)!);
        var settings = AppSettings.CreateDefault();
        settings.Language = "tr-TR";
        settings.WidgetStyle = "Gauge";
        settings.CpuLimits = new(51.5, 62, 88);
        settings.TraySensorIds = ["/amdcpu/0/temperature/2", "/gpu-nvidia/0/temperature/0"];
        settings.CurrencySymbol = "₺";
        settings.Save();
    }
}
