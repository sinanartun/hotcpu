using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Management;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using HotCPU.Helpers;

namespace HotCPU
{
    internal sealed record MemoryModule(long Bytes, int Type, int Speed, string Manufacturer, string PartNumber);

    /// <summary>
    /// The hardware details a user can publish with a benchmark score. The texts are shown to
    /// the user before the upload and sent exactly as shown: model names and sizes, never
    /// serial numbers, volume names, or computer and user names. Keep the list in step with
    /// website/privacy.html.
    /// </summary>
    internal sealed record BenchmarkHardware(
        [property: JsonPropertyName("motherboard")] string Motherboard,
        [property: JsonPropertyName("memory")] string Memory,
        [property: JsonPropertyName("disks")] string Disks,
        [property: JsonPropertyName("gpu")] string Gpu,
        [property: JsonPropertyName("monitors")] string Monitors,
        [property: JsonPropertyName("mouse")] string Mouse,
        [property: JsonPropertyName("keyboard")] string Keyboard)
    {
        private const int MaxDisks = 4;
        private const int MaxMonitors = 4;
        private const int MaxInputDevices = 2;
        private const int MaxNameLength = 80;

        /// <summary>Written for the benchmark window, which shows the same details.</summary>
        public static string FilePath => Path.Combine(BenchmarkHistoryStore.DataFolder, "benchmark-hardware.json");

        // An empty file that both HotCPU and the benchmark window look for, so a choice made
        // in one also counts in the other.
        private static string OptOutPath => Path.Combine(BenchmarkHistoryStore.DataFolder, "benchmark-hardware-private");

        /// <summary>Whether the details are ticked when the user is asked. They are until the user unticks them.</summary>
        public static bool ShareChoice
        {
            get => !File.Exists(OptOutPath);
            set
            {
                if (value)
                {
                    File.Delete(OptOutPath);
                }
                else
                {
                    Directory.CreateDirectory(BenchmarkHistoryStore.DataFolder);
                    File.WriteAllText(OptOutPath, "");
                }
            }
        }

        /// <summary>The details in the order they are shown, with the resource key of each label.</summary>
        [JsonIgnore]
        public IEnumerable<(string LabelKey, string Value)> Rows => new[]
        {
            ("Bench_Motherboard", Motherboard), ("Widget_Memory", Memory), ("Widget_DiskShort", Disks), ("Bench_Graphics", Gpu),
            ("Bench_Monitor", Monitors), ("Bench_Mouse", Mouse), ("Bench_Keyboard", Keyboard),
        }.Where(r => r.Item2.Length > 0);

        [JsonIgnore]
        public bool IsEmpty => !Rows.Any();

        /// <summary>Asks Windows for the details. Takes a moment, so not for the UI thread.</summary>
        public static BenchmarkHardware Read()
        {
            var input = new List<InputDevice>();
            Try(() => { input = InputDeviceReader.ReadDevices(); return ""; }, "mouse and keyboard");
            return new(
                Try(() => Query("Win32_BaseBoard", "Manufacturer", "Product")
                    .Select(b => DescribeMotherboard(b[0], b[1])).FirstOrDefault(), "motherboard"),
                Try(() => DescribeMemory(Query("Win32_PhysicalMemory", "Capacity", "SMBIOSMemoryType", "ConfiguredClockSpeed", "Speed", "Manufacturer", "PartNumber")
                    .Select(m => new MemoryModule(Number(m[0]), (int)Number(m[1]), (int)(Number(m[2]) > 0 ? Number(m[2]) : Number(m[3])), m[4], m[5]))), "memory"),
                Try(() => DescribeDisks(DiskMonitor.ReadModels()), "disks"),
                Try(() => DescribeGpus(Query("Win32_VideoController", "Name", "PNPDeviceID").Select(v => (v[0], v[1]))), "graphics card"),
                Try(() => DescribeMonitors(MonitorInfoProvider.ReadModels()), "monitor"),
                DescribeInput(InputDeviceReader.Models(input, keyboards: false)),
                DescribeInput(InputDeviceReader.Models(input, keyboards: true)));
        }

        /// <summary>Hands the details to the benchmark window.</summary>
        public static void WriteFile()
        {
            try
            {
                string json = JsonSerializer.Serialize(Read());
                Directory.CreateDirectory(BenchmarkHistoryStore.DataFolder);
                // Renamed into place, so the benchmark never reads half a file.
                string tmp = FilePath + ".tmp";
                File.WriteAllText(tmp, json);
                File.Move(tmp, FilePath, overwrite: true);
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", "Writing the hardware details failed", ex);
            }
        }

        internal static string DescribeMotherboard(string manufacturer, string product)
        {
            string maker = Clean(manufacturer), model = Clean(product);
            if (maker.StartsWith("ASUSTeK", StringComparison.OrdinalIgnoreCase)) maker = "ASUS";
            else if (maker.StartsWith("Micro-Star", StringComparison.OrdinalIgnoreCase)) maker = "MSI";
            else if (maker.StartsWith("Gigabyte", StringComparison.OrdinalIgnoreCase)) maker = "Gigabyte";
            return model.StartsWith(maker, StringComparison.OrdinalIgnoreCase) ? model : $"{maker} {model}".Trim();
        }

        /// <summary>For example "96 GB DDR5-5600 · 2 × 48 GB F5-6000J2836F48G".</summary>
        internal static string DescribeMemory(IEnumerable<MemoryModule> installed)
        {
            var modules = installed.Where(m => m.Bytes > 0).ToList();
            if (modules.Count == 0) return "";

            var types = modules.Select(m => TypeName(m.Type)).Distinct().ToList();
            var speeds = modules.Select(m => m.Speed).Distinct().ToList();
            string type = types.Count == 1 ? types[0] : "";
            string speed = speeds.Count == 1 && speeds[0] > 0 ? speeds[0].ToString(CultureInfo.InvariantCulture) : "";
            string kind = type.Length > 0 && speed.Length > 0 ? $"{type}-{speed}" : type.Length > 0 ? type : speed.Length > 0 ? $"{speed} MT/s" : "";

            var kits = modules
                .Select(m => $"{MemorySize(m.Bytes)} {Maker(m.Manufacturer)} {Clean(m.PartNumber)}")
                .Select(Squeeze);
            return $"{MemorySize(modules.Sum(m => m.Bytes))} {kind}".Trim() + " · " + string.Join(", ", Count(kits));

            // Some boards give the maker as a bare JEDEC number.
            static string Maker(string value) => Regex.IsMatch(value.Trim(), "^(0x)?[0-9A-Fa-f]{4,}$") ? "" : Clean(value);
        }

        /// <summary>Windows disk first. Disks that can be unplugged are left out.</summary>
        internal static string DescribeDisks(IEnumerable<DiskModel> disks) => string.Join(", ", Count(disks
            .Where(d => d.IsInternal)
            .OrderByDescending(d => d.IsSystem)
            .Take(MaxDisks)
            .Select(d => (Name: DiskName(d), d.Bytes))
            .Where(d => d.Name.Length > 0)
            .Select(d => d.Bytes > 0 ? $"{d.Name} ({DiskSize(d.Bytes)})" : d.Name)));

        private static string DiskName(DiskModel disk)
        {
            string name = disk.Name;
            // Users name Intel RAID volumes and Storage Spaces themselves.
            if (disk.Bus == DiskModel.BusRaid && name.StartsWith("Intel", StringComparison.OrdinalIgnoreCase)) return "Intel RAID";
            if (disk.Bus == DiskModel.BusSpaces) return "Storage Space";
            // Some controllers put the serial number behind the model.
            if (disk.Serial.Length >= 6) name = name.Replace(disk.Serial, "", StringComparison.OrdinalIgnoreCase);
            return Clean(Regex.Replace(name, @"^(NVMe|ATA)\s+", "", RegexOptions.IgnoreCase));
        }

        /// <summary>Real cards only, not virtual displays. Graphics built into the processor come last.</summary>
        internal static string DescribeGpus(IEnumerable<(string Name, string DeviceId)> adapters) => string.Join(", ", Count(adapters
            .Where(a => a.DeviceId.StartsWith(@"PCI\", StringComparison.OrdinalIgnoreCase))
            .Select(a => Clean(a.Name))
            .Where(n => n.Length > 0 && !n.StartsWith("Microsoft Basic", StringComparison.OrdinalIgnoreCase))
            .OrderBy(n => Regex.IsMatch(n, @"(UHD|HD|Iris).* Graphics|Radeon(\(TM\))?( RX)?( Vega)?( \d+)? Graphics$", RegexOptions.IgnoreCase))));

        /// <summary>For example "AOC CU34G2XP 3440×1440 180 Hz". Built-in screens have no name, only a size.</summary>
        internal static string DescribeMonitors(IEnumerable<MonitorInfoProvider.RawMonitor> monitors) => string.Join(", ", Count(monitors
            .Where(m => !m.IsVirtual)
            .Take(MaxMonitors)
            .Select(m =>
            {
                string size = m.Width > 0 ? $"{Math.Max(m.Width, m.Height)}×{Math.Min(m.Width, m.Height)}" : "";
                string rate = m.RefreshHz >= 1 ? $"{Math.Round(m.RefreshHz)} Hz" : "";
                return Squeeze($"{MonitorName(m)} {size} {rate}");
            })
            .Where(t => t.Length > 0)));

        private static string MonitorName(MonitorInfoProvider.RawMonitor monitor)
        {
            string name = monitor.IsNameForced ? "" : Clean(monitor.FriendlyName);
            if (name.Length == 0 || !monitor.EdidIdsValid) return name;
            string code = MonitorInfoProvider.DecodePnpManufacturer(monitor.ManufactureId);
            string maker = code switch
            {
                "ACR" => "Acer", "AOC" => "AOC", "AUS" => "ASUS", "BNQ" => "BenQ", "DEL" => "Dell", "GBT" => "Gigabyte",
                "GSM" => "LG", "HPN" or "HWP" => "HP", "IVM" => "iiyama", "LEN" => "Lenovo", "MSI" => "MSI",
                "PHL" => "Philips", "SAM" => "Samsung", "VSC" => "ViewSonic", _ => "",
            };
            if (name.StartsWith(code + " ", StringComparison.Ordinal)) name = name[(code.Length + 1)..];
            return name.StartsWith(maker, StringComparison.OrdinalIgnoreCase) ? name : $"{maker} {name}";
        }

        private static string DescribeInput(List<string> models) =>
            string.Join(", ", models.Select(m => Clean(m)).Where(m => m.Length > 0).Take(MaxInputDevices));

        /// <summary>Equal texts once, with their number: "2 × …".</summary>
        private static IEnumerable<string> Count(IEnumerable<string> texts) =>
            texts.GroupBy(t => t).Select(g => g.Count() > 1 ? $"{g.Count()} × {g.Key}" : g.Key);

        private static string TypeName(int smbiosType) => smbiosType switch
        {
            20 => "DDR", 21 or 22 => "DDR2", 24 => "DDR3", 26 => "DDR4", 27 => "LPDDR", 28 => "LPDDR2",
            29 => "LPDDR3", 30 => "LPDDR4", 34 => "DDR5", 35 => "LPDDR5", _ => "",
        };

        private static string MemorySize(long bytes) => bytes >= 1L << 30
            ? (bytes / (double)(1L << 30)).ToString("0.#", CultureInfo.InvariantCulture) + " GB"
            : (bytes >> 20).ToString(CultureInfo.InvariantCulture) + " MB";

        // Decimal, as on the label of the disk.
        private static string DiskSize(long bytes)
        {
            double gb = Math.Round(bytes / 1e9);
            return gb >= 995
                ? (gb / 1000).ToString("0.#", CultureInfo.InvariantCulture) + " TB"
                : gb.ToString("0", CultureInfo.InvariantCulture) + " GB";
        }

        private static readonly string[] Placeholders =
        {
            "Default string", "To be filled by O.E.M.", "None", "Unknown", "Undefined", "N/A", "Not Applicable",
            "Not Specified", "System manufacturer", "System Product Name", "Base Board", "INVALID", "O.E.M.",
        };

        private static string Clean(string? text)
        {
            string clean = Squeeze(Regex.Replace(text ?? "", @"\p{C}", ""));
            if (Placeholders.Contains(clean, StringComparer.OrdinalIgnoreCase)) return "";
            return clean.Length > MaxNameLength ? clean[..MaxNameLength].TrimEnd() : clean;
        }

        private static string Squeeze(string text) => Regex.Replace(text, @"\s+", " ").Trim();

        private static long Number(string text) => long.TryParse(text, NumberStyles.Integer, CultureInfo.InvariantCulture, out long n) ? n : 0;

        private static string Try(Func<string?> read, string what)
        {
            try
            {
                return read() ?? "";
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", $"Reading the {what} model failed", ex);
                return "";
            }
        }

        private static List<string[]> Query(string wmiClass, params string[] properties)
        {
            using var searcher = new ManagementObjectSearcher($"SELECT {string.Join(", ", properties)} FROM {wmiClass}");
            using var found = searcher.Get();
            var result = new List<string[]>();
            foreach (var item in found)
            {
                using (item)
                    result.Add(properties.Select(p => Convert.ToString(item[p], CultureInfo.InvariantCulture) ?? "").ToArray());
            }
            return result;
        }
    }
}
