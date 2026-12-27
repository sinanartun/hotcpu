using System.Text.Json;
using HotCPU;

namespace HotCPU.RustCompare;

internal static class Program
{
    /// <summary>Makes this program read the hardware like today's HotCPU.</summary>
    internal const string TodayArg = "--today";

    [STAThread]
    private static int Main(string[] args)
    {
        // Never the settings of the person who runs this.
        AppSettings.SettingsPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "HotCPU.RustTrial", "settings.json");

        switch (args)
        {
            case ["sensors", var rustExe, _, ..]:
                return SensorComparison.Run(rustExe, args[2..]);
            case [TodayArg, ..]:
                SensorComparison.RunToday(args[1..]);
                return 0;
            case ["service"]:
                return ServiceCheck.Run();
            case ["core", var rustExample]:
                return CoreComparison.Compare(rustExample);
            case ["windows"]:
                return CoreComparison.ShowComputer();
            case ["baseline", var file]:
                return SensorComparison.WriteBaseline(file);
            case ["usb"]:
                // Next to: cargo test -p hotcpu-sensors identifiers_of_this_computer -- --ignored --nocapture
                foreach (var device in HidSharp.DeviceList.Local.GetHidDevices())
                    Console.WriteLine(new LibreHardwareMonitor.Hardware.Identifier(device));
                return 0;
            case ["widgets", var file, var theme, var language, var percent]:
                WidgetSheet.Save(file, theme, language, int.Parse(percent));
                return 0;
            case ["icons", var file]:
                IconSheet.Save(file);
                return 0;
            case ["fonts"]:
                WidgetSheet.MeasureFonts();
                return 0;
            case []: // Started from the Start menu, as the package that gets updated.
                SaveTrialSettings();
                return 0;
            default:
                Console.Error.WriteLine("sensors <hotcpu-sensors.exe> <motherboard, cpu, memory, gpu, controllers, storage, network, psu, battery> | service | core <same_as_csharp.exe> | usb | baseline <file.json> | widgets <file.png> <theme> <language> <percent>");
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
