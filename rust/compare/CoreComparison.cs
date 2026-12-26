using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU.RustCompare;

/// <summary>
/// Gives the C# program and the Rust core the same settings files, languages, numbers and
/// readings, and compares what they make of them. Reads no hardware and changes no settings.
/// </summary>
internal static class CoreComparison
{
    private sealed record Device(string Name, string Kind, object[][] Sensors);
    private sealed record Moment(int Seconds, float Temperature, int Status, Device[] Devices);
    private sealed record Run(string Settings, string[] Connected, int[] Readings);
    private sealed record Questions(string Folder, List<string> SettingsFiles, string[] Cultures, string[] FullCultures,
        string[] Keys, double[] Numbers, Moment[] Readings, Run[] Runs,
        Moment[] Computers, object[][][] Disks, object?[][][] Monitors, Desktop[] Desktops, int[][] Colors);
    private sealed record Desktop(int Style, object[][] Areas, object?[][] Widgets, object[][] Arrangement);

    private static readonly CultureInfo Invariant = CultureInfo.InvariantCulture;
    private static readonly Random Random = new(20261226);
    private static int _different;

    public static int Compare(string rustExample)
    {
        CultureInfo.CurrentCulture = CultureInfo.CurrentUICulture = Invariant;
        string folder = Directory.CreateTempSubdirectory("hotcpu-core-").FullName;
        try
        {
            var questions = Ask(folder);
            string input = Path.Combine(folder, "questions.json"), output = Path.Combine(folder, "answers.json");
            File.WriteAllText(input, JsonSerializer.Serialize(questions));
            using (var process = Process.Start(rustExample, new[] { input, output }))
            {
                process.WaitForExit();
                if (process.ExitCode != 0) return 1;
            }

            var rust = JsonSerializer.Deserialize<string[]>(File.ReadAllText(output))!;
            var today = Answer(questions).ToArray();
            Check("Number of answers", today.Length.ToString(), rust.Length.ToString());
            foreach (var (a, b) in today.Zip(rust)) Check("Answer", a, b);

            int files = 0;
            foreach (var file in Directory.GetFiles(folder, "*.today").Concat(Directory.GetFiles(folder, "*.rust").Where(f => !File.Exists(f[..^5] + ".today"))))
            {
                string name = Path.GetFileNameWithoutExtension(file);
                string todayText = Read(folder, name + ".today"), rustText = Read(folder, name + ".rust");
                bool isLog = name.StartsWith("log");
                bool same = isLog ? SameLines(todayText, rustText) : JsonNode.DeepEquals(Parse(todayText), Parse(rustText));
                if (!same) Report(name, todayText, rustText, Difference);
                files++;
            }
            // The C# program has to find everything in a file that Rust wrote.
            foreach (var name in questions.SettingsFiles)
            {
                string path = Path.Combine(folder, name + ".rust");
                string before = File.ReadAllText(path);
                AppSettings.Load(path).Save(path);
                if (!JsonNode.DeepEquals(Parse(before), Parse(File.ReadAllText(path)))) Report("read back " + name, before, File.ReadAllText(path), Difference);
            }
            Console.WriteLine($"{today.Length} answers and {files} files compared, {_different} different");
            return _different == 0 ? 0 : 1;
        }
        finally { Directory.Delete(folder, recursive: true); }
    }

    private static string Read(string folder, string name)
    {
        string path = Path.Combine(folder, name);
        return File.Exists(path) ? File.ReadAllText(path) : "";
    }

    private static JsonNode? Parse(string text) => text.Length == 0 ? null : JsonNode.Parse(text);

    /// <summary>JSON lines may write the same text differently.</summary>
    private static bool SameLines(string a, string b)
    {
        string[] x = a.Split('\n'), y = b.Split('\n');
        return x.Length == y.Length && x.Zip(y).All(p => p.First == p.Second
            || p.First.StartsWith('{') && p.Second.StartsWith('{') && JsonNode.DeepEquals(JsonNode.Parse(p.First), JsonNode.Parse(p.Second)));
    }

    private static void Check(string what, string today, string rust)
    {
        if (today != rust) Report(what, today, rust);
    }

    /// <summary>The first line that only one of them has.</summary>
    private static string Difference(string text, string other) =>
        text.Split('\n').Except(other.Split('\n')).FirstOrDefault() ?? "(the same lines)";

    private static void Report(string what, string today, string rust, Func<string, string, string>? shorten = null)
    {
        if (shorten != null) (today, rust) = (shorten(today, rust), shorten(rust, today));
        if (++_different <= 20) Console.WriteLine($"{what}\n  C#:   {today}\n  Rust: {rust}");
    }

    private static T Pick<T>(params T[] values) => values[Random.Next(values.Length)];

    private static Questions Ask(string folder)
    {
        var files = new List<string>();
        void Add(byte[] content)
        {
            string name = $"settings{files.Count:D4}";
            File.WriteAllBytes(Path.Combine(folder, name), content);
            files.Add(name);
        }
        void AddText(string text) => Add(new System.Text.UTF8Encoding(false).GetBytes(text));

        foreach (var text in Broken) AddText(text);
        AddText("\ufeff{\"FontSize\":20}");
        Add(System.Text.Encoding.Unicode.GetPreamble().Concat(System.Text.Encoding.Unicode.GetBytes("{\"CurrencySymbol\":\"₺\"}")).ToArray());
        for (int i = 0; i < 1500; i++) AddText(RandomSettings(i % 3 == 0));

        var cultures = CultureInfo.GetCultures(CultureTypes.AllCultures).Select(c => c.Name)
            .Where(n => n.Length > 0 && n != "en-US-POSIX").ToArray();
        var keys = new System.Resources.ResourceManager("HotCPU.Resources.Strings", typeof(LocalizationService).Assembly)
            .GetResourceSet(Invariant, true, false)!.Cast<System.Collections.DictionaryEntry>().Select(e => (string)e.Key).Append("No_Such_Text").ToArray();
        var numbers = new[] { 0, 0.05, 0.25, 0.35, -0.04, -0.05, 0.5, 1.5, 2.5, 43.25, 99.95, 9.9995, 0.0995, 999.9999, 1234567.85, 1e-7 }
            .Concat(Enumerable.Range(0, 400).Select(_ => Math.Round(Random.NextDouble() * Pick(1, 100, 5000, 1e6), Random.Next(6)) * Pick(1, 1, -1)))
            .Select(v => v + 0.0).ToArray(); // -0 becomes 0;
        var readings = Enumerable.Range(0, 3000).Select(RandomMoment).ToArray();
        var runs = Enumerable.Range(0, 60).Select(i => new Run(files[Broken.Length + 2 + i],
            new[] { Pick("mon-a", "MON-A", "x"), "Mon-B" }, Enumerable.Range(i * 50, 50).ToArray())).ToArray();
        var computers = Enumerable.Range(0, 1500).Select(RandomComputer).ToArray();
        long[] read = new long[4], written = new long[4];
        var disks = Enumerable.Range(0, 300).Select(_ => Enumerable.Range(0, 4).Where(_ => Random.Next(6) != 0).Select(d =>
        {
            // Now and then a counter starts again.
            read[d] = Random.Next(30) == 0 ? 0 : read[d] + Random.NextInt64(1L << Random.Next(1, 34));
            written[d] = Random.Next(30) == 0 ? 0 : written[d] + Random.NextInt64(1L << Random.Next(1, 34));
            return new object[] { $"Disk {d}", read[d], written[d] };
        }).ToArray()).ToArray();
        var monitors = Enumerable.Range(0, 300).Select(_ => Enumerable.Range(0, Random.Next(1, 5)).Select(i => new object?[]
        {
            Pick("CU34G2XP", " ", "", "Dell ü"),
            Random.Next(4) == 0 ? null : new object[] { Pick<ushort>(0xE305, 0xAC10, 0xFFFF, 0), Pick<ushort>(0x2402, 1) },
            Pick("", "odd path", "ığ", $@"\\?\DISPLAY#Dela1b2#5&{i}&0&UID1#{{guid}}", @"\\?\DISPLAY##5", @"\\?\DISPLAY#AOC2402"),
            Pick(0, 1920, 3440, 3840, 2160), Pick(0, 1080, 1440, 2160, 1720),
        }).ToArray()).ToArray();
        return new(folder, files, cultures, LocalizationService.SupportedCultures.Append("de-AT").Append("az").ToArray(), keys, numbers, readings, runs,
            computers, disks, monitors, Enumerable.Range(0, 8000).Select(RandomDesktop).ToArray(),
            Enumerable.Range(0, 300).Select(_ => new[] { Random.Next(256), Random.Next(256), Random.Next(256) }).ToArray());
    }

    private static readonly string[] Broken =
    {
        "", "   ", "null", "{}", "[]", "5", "{", "{\"FontSize\":20", "{\"FontSize\":\"20\"}", "{\"FontSize\":null}", "{\"FontSize\":1.0}",
        "{\"FontSize\":20,}", "{/*x*/\"FontSize\":20}", "{\"fontsize\":20}", "{\"FontSize\":9,\"FontSize\":20}", "{\"FontSize\":3000000000}",
        "{\"WarmThreshold\":\"60\"}", "{\"TraySensorIds\":\"a\"}", "{\"TraySensorIds\":[1]}", "{\"Monitors\":{}}", "{\"WidgetPositions\":[]}",
        "{\"WidgetPositions\":{\"Bento\":{\"Cpu\":{\"X\":\"1\"}}}}", "{\"UseFahrenheit\":1}", "{\"UseFahrenheit\":null}", "{\"Language\":5}",
        "{\"WarmThreshold\":60}", "{\"App\":\"HotCPU\",\"Settings\":{\"WarmThreshold\":60}}", "{\"App\":\"HotCPU\",\"Settings\":[]}",
        "{\"App\":\"Other\",\"WarmThreshold\":60}", "{\"App\":null,\"WarmThreshold\":60}", "{\"App\":[],\"WarmThreshold\":60}",
        "{\"WarmThreshold\":60,\"WarmThreshold\":61}", "{\"WarmThreshold\":60,\"GpuHotThreshold\":null}",
        "{\"WarmThreshold\":60,\"LastUpdateCheckUtc\":\"2026-12-25T10:11:12.1234567Z\"}", "{\"LastUpdateCheckUtc\":\"2026-12-25T10:11:12Z\",\"OfferedUpdate\":\"1.15.0.0\"}",
    };

    /// <summary>The names and types come from the C# settings, so a new setting is tried by itself.</summary>
    private static string RandomSettings(bool complete)
    {
        var values = new JsonObject();
        foreach (var property in typeof(AppSettings).GetProperties(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Instance)
            .Where(p => p.CanRead && p.CanWrite).OrderBy(_ => Random.Next()))
        {
            if (complete || Random.Next(3) == 0) values[property.Name] = RandomValue(property.Name, property.PropertyType);
        }
        return values.ToJsonString(new JsonSerializerOptions { WriteIndented = Random.Next(2) == 0 });
    }

    private static JsonNode? RandomValue(string name, Type type)
    {
        var inner = Nullable.GetUnderlyingType(type);
        if (inner != null) return Random.Next(3) == 0 ? null : RandomValue(name, inner);
        if (type == typeof(bool)) return name == nameof(AppSettings.TemperatureAlertEnabled) || Random.Next(2) == 0;
        if (type == typeof(int)) return Pick(-1, 0, 1, 5, 40, 95, 100, 301, 5000, 100_001, -100_001, int.MaxValue, int.MinValue, Random.Next(-3000, 3000));
        if (type == typeof(double)) return Pick(-1.0, 0, 0.0001, 0.31, 0.94, 30, 55.555555555555557, 60, 65, 70, 78, 99, 1e9, Random.NextDouble() * 110);
        if (type == typeof(DateTime)) return new DateTime(2026, 12, 25, 10, 11, 12, DateTimeKind.Utc).AddTicks(Random.Next(3) * 1_234_560);
        if (type == typeof(string)) return name switch
        {
            nameof(AppSettings.WidgetHotkey) => Pick(null, "", "ctrl + alt+h", "F13", "Shift+Ctrl+pageup", "Win+H", "Ctrl+Alt+İ", "+", "Alt+9"),
            nameof(AppSettings.WidgetStyle) or nameof(AppSettings.ArrangedWidgetStyle) => Pick(null, "", " gauge ", "Bento", "Pillar", "RINGMATRIX", "Neon"),
            nameof(AppSettings.LogFormat) => Pick(null, "", "csv", " json ", "TXT", "xml"),
            nameof(AppSettings.Language) => Pick(null, "", "tr-TR", "TR-tr", "de-AT", "xx"),
            _ => Pick(null, "", "  ", "a", " ₺ ", "Kč", "€uro €", "\u00a0x\u00a0", "Ünïcödé \"q\" \\ <b> & \n\t\u0001 😀", new string('x', 70), "/a/b/0"),
        };
        if (type == typeof(List<string>)) return Random.Next(5) == 0 ? null
            : new JsonArray(Enumerable.Range(0, Random.Next(6)).Select(_ => (JsonNode)Pick("/s/0", "/s/1", "/s/2", "/s/3", "/s/9", "ü", "")).ToArray());
        if (type == typeof(List<MonitorPowerEntry>)) return Random.Next(5) == 0 ? null
            : new JsonArray(Enumerable.Range(0, Random.Next(4)).Select(_ => Random.Next(6) == 0 ? null : (JsonNode)new JsonObject
            {
                ["Id"] = Pick(null, "", " Mon-A ", "MON-A", "mon-b", "C"), ["Name"] = Pick(null, " Dell ", "ü"), ["Enabled"] = Random.Next(4) != 0, ["Watts"] = Pick(-5, 30, 45, 999),
            }).ToArray());
        if (type == typeof(Dictionary<string, Dictionary<string, WidgetSpot>>)) return Random.Next(5) == 0 ? null
            : new JsonObject(new[] { "Bento", "Gauge", "Pillar", "Neon" }.Where(_ => Random.Next(2) == 0).Select(style => KeyValuePair.Create(style,
                Random.Next(6) == 0 ? null : (JsonNode?)new JsonObject(new[] { "Cpu", "Gpu", "Disk", "cpu", "Fan" }.Where(_ => Random.Next(2) == 0).Select(slot =>
                    KeyValuePair.Create(slot, Random.Next(6) == 0 ? null : (JsonNode?)new JsonObject { ["X"] = Random.Next(-200_000, 200_000), ["Y"] = 7, ["Width"] = -3 }))))));
        throw new NotSupportedException($"{name} has a type this comparison does not know: {type}");
    }

    private static Moment RandomMoment(int i)
    {
        object[] Sensor(string name, float value, string type, string unit) => new object[] { name, value, type, unit, $"/s/{Random.Next(5)}" };
        float Watts() => Pick(0f, 35.5f, 120.25f, -3f, 6000f, Random.NextSingle() * 400);
        float Celsius() => MathF.Round(60 + 45 * MathF.Sin(i / 9f), 1);
        Device Make(string name, string kind) => new(name, kind, Enumerable.Range(0, Random.Next(5)).Select(_ => Random.Next(3) switch
        {
            0 => Sensor(Pick("Package", "GPU Total", "PPT", "Input Power", "Board", "Rail"), Watts(), Pick("Power", "power"), "W"),
            1 => Sensor(Pick("Core", "Hot Spot", "core #1", "Memory"), Celsius(), "Temperature", "°C"),
            _ => Sensor(Pick("Load", "Fan, rear", "\"x\""), Random.NextSingle() * 100, "Load", "%"),
        }).ToArray());
        var devices = new List<Device>();
        if (Random.Next(5) != 0) devices.Add(Make("Ryzen", "Cpu"));
        if (Random.Next(3) != 0) devices.Add(Make(Pick("NVIDIA GeForce RTX 5080", "nvidia geforce rtx 5080"), "GpuNvidia"));
        if (Random.Next(3) == 0) devices.Add(Make(Pick("AMD Radeon(TM) Graphics", "AMD Radeon RX 7900 XTX", "Radeon 780M", "Radeon VII"), "GpuAmd"));
        if (Random.Next(3) == 0) devices.Add(Make(Pick("Intel(R) Arc(TM) A770 Graphics", "Intel(R) UHD Graphics 770", "Intel(R) Arc(TM) 140V GPU"), "GpuIntel"));
        if (Random.Next(4) == 0) devices.Add(Make("Corsair", "Psu"));
        return new(i * Pick(5, 5, 5, 5, 6), Celsius(), Random.Next(8) == 0 ? Random.Next(4) : 0, devices.ToArray());
    }

    private static Desktop RandomDesktop(int i)
    {
        var areas = new List<object[]>();
        int left = 0;
        foreach (var (width, height) in new[] { Pick((3440, 1440), (1920, 1080), (800, 600)), (3840, 2160), (1280, 1024) }.Take(Random.Next(1, 4)))
        {
            int y = areas.Count == 0 ? 0 : Random.Next(-300, 300);
            areas.Add(new object[] { new[] { left, y, width, height }, new[] { left, y + Pick(0, 48), width, height - 48 }, Pick(1f, 1f, 1.25f, 1.5f, 2f) });
            left = Random.Next(2) == 0 ? left + width : -3840 - Random.Next(2) * 1280;
        }
        // Half of them have everything close together.
        int spread = i % 2 == 0 ? 500 : 5000, x = Random.Next(-3000, 3000), top = Random.Next(1400);
        int[] Place() => new[] { x + Random.Next(spread) - spread / 2, top + Random.Next(spread) - spread / 2 };
        float scale = Pick(1f, 1f, 0.75f, 1.13f, 2f);
        var slots = Enumerable.Range(0, 6).Where(_ => Random.Next(6) != 0).ToArray();
        return new(Random.Next(15), areas.ToArray(),
            slots.Select(s => new object?[] { s, scale, Random.Next(2) == 0 ? null : Place(), Random.Next(8) == 0 ? Place().Concat(new[] { 200, 100 }).ToArray() : null }).ToArray(),
            Random.Next(3) == 0 ? [] : Enumerable.Range(0, 6).Where(_ => Random.Next(4) != 0)
                .Select(s => new object[] { s, Place().Concat(Random.Next(9) == 0 ? new[] { 0, 0 } : new[] { Random.Next(100, 420), Random.Next(70, 330) }).ToArray() }).ToArray());
    }

    private static string Places(Desktop desktop)
    {
        static Rectangle Rect(object? r) => r is int[] a ? new(a[0], a[1], a[2], a[3]) : default;
        var style = Enum.GetValues<DesktopWidgetStyle>()[desktop.Style];
        static Size Bento(Helpers.WidgetSlot slot) => slot switch
        {
            Helpers.WidgetSlot.Cost => new(276, 268), Helpers.WidgetSlot.Ram => new(276, 236),
            Helpers.WidgetSlot.Network => new(276, 248), Helpers.WidgetSlot.Disk => DiskWidgetForm.BentoSize, _ => new(272, 326),
        };
        var items = desktop.Widgets.Select(w => new Helpers.WidgetLayoutItem((Helpers.WidgetSlot)(int)w[0]!,
            Helpers.WidgetLayout.Scale(MetricWidgetStyleRenderer.GetBaseSize(style, Bento((Helpers.WidgetSlot)(int)w[0]!)), (float)w[1]!),
            w[2] is int[] p ? new Point(p[0], p[1]) : null, w[3] is int[] ? Rect(w[3]) : null)).ToList();
        var areas = desktop.Areas.Select(a => new Helpers.WidgetArea(Rect(a[0]), Rect(a[1]), (float)a[2])).ToList();
        var arrangement = desktop.Arrangement.ToDictionary(a => (Helpers.WidgetSlot)(int)a[0], a => Rect(a[1]));
        return string.Join(", ", Helpers.WidgetLayout.Arrange(items, areas, arrangement).OrderBy(s => s.Key)
            .Select(s => $"{s.Key} {s.Value.X} {s.Value.Y} {s.Value.Width} {s.Value.Height}"));
    }

    private static Moment RandomComputer(int i)
    {
        object[] Sensor(string name, float value, string type, string unit) => new object[] { name, value, type, unit, $"/s/{Random.Next(5)}" };
        float Celsius() => Pick(0f, MathF.Round(Random.NextSingle() * 110, 1));
        float Percent() => Pick(0f, Random.NextSingle() * 100);
        float Clock() => Pick(0f, 800f, MathF.Round(Random.NextSingle() * 6000, 1));
        float Watts() => Pick(0f, Random.NextSingle() * 400);
        string Long(string name) => Random.Next(8) == 0 ? name + new string('x', Random.Next(20, 140)) : name;
        Device Make(string name, string kind, params object[][] sensors) => new(Long(name), kind, sensors.Where(_ => Random.Next(6) != 0).ToArray());
        float Speed() => Pick(0f, Random.NextSingle() * 1000, Random.NextSingle() * 3e8f);
        Device Memory(string name, string part) => Make(name, Pick("Memory", "memory"),
            Sensor(part + "Memory Used", Random.NextSingle() * 60, "Data", "GB"), Sensor(part + "Memory Available", Random.NextSingle() * 60, "Data", "GB"),
            Sensor(part + "Memory", Random.NextSingle() * 104, "Load", "%"));
        var devices = new List<Device>();
        if (Random.Next(5) != 0) devices.Add(Make("Ryzen 9", "Cpu", Sensor(Pick("Core #1", "SoC", "CCD1 (Tdie)"), Celsius(), "Temperature", "°C"),
            Sensor(Pick("Package", "Core (Tctl/Tdie)", "Core #2", "VRM"), Celsius(), "Temperature", "°C"), Sensor("Bus", Random.NextSingle() * 200, "Clock", "MHz"),
            Sensor("Fan", Random.NextSingle() * 3000, "Fan", "RPM"), Sensor("VCore", Random.NextSingle() * 2, "Voltage", "V"), Sensor("Odd", 2.25f, "Factor", ""),
            Sensor(Pick("CPU Core Max", "Core #1"), Percent(), "Load", "%"), Sensor(Pick("CPU Total", "Core #2"), Percent(), "Load", "%"),
            Sensor(Pick("Cores (Average Effective)", "Core #1"), Clock(), "Clock", "MHz"), Sensor(Pick("Cores (Average)", "Core #2"), Clock(), "Clock", "MHz"),
            Sensor("Core #1 (SMU)", Watts(), "Power", "W"), Sensor(Pick("Package", "SoC"), Watts(), "Power", "W")));
        if (Random.Next(2) == 0) devices.Add(Memory("Virtual Memory", "Virtual "));
        if (Random.Next(4) != 0) devices.Add(Memory(Pick("Total Memory", "Generic Memory"), Pick("", "", "Physical ")));
        for (int n = Random.Next(3); n > 0; n--) devices.Add(Make(Pick("WDC WD40", "wdc wd40", "Samsung SSD 990"), "Storage",
            Sensor("Temperature", Celsius(), "Temperature", "°C"), Sensor("Read Rate", Speed(), "Throughput", "B/s"), Sensor("Used Space", Random.NextSingle() * 100, "Load", "%")));
        for (int n = Random.Next(4); n > 0; n--) devices.Add(Make(Pick("Ethernet", "Realtek Gaming 2.5GbE Family Controller", " Wi-Fi ", "vEthernet (Default)", "Bluetooth"), "Network",
            Sensor("Upload Speed", Speed(), "Throughput", Pick("B/s", "B/s", "KB/s", "Mbps")), Sensor("Download Speed", Speed(), "Throughput", "B/s"), Sensor("Network Utilization", 3, "Load", "%")));
        for (int n = Random.Next(3); n > 0; n--) devices.Add(Make("NVIDIA GeForce RTX 5080", "GpuNvidia", Sensor("Hot Spot", Celsius(), "Temperature", "°C"), Sensor("Core", Celsius(), "Temperature", "°C"),
            Sensor("Memory Controller", Percent(), "Load", "%"), Sensor("GPU Core", Percent(), "Load", "%"), Sensor("Memory", Clock(), "Clock", "MHz"),
            Sensor("GPU Core", Clock(), "Clock", "MHz"), Sensor(Pick("GPU Package", "GPU"), Watts(), "Power", "W")));
        return new(i * 5 + i / 20 * 30, Celsius(), Random.Next(4) == 0 ? Random.Next(4) : 0, devices.ToArray());
    }

    private static TemperatureReading Reading(Moment moment, AppSettings settings) => new(moment.Temperature, "Ryzen", settings, moment.Devices.Select(d =>
    {
        var device = new HardwareTemps(d.Name, "", d.Kind);
        device.Sensors.AddRange(d.Sensors.Select(s => new SensorTemp((string)s[0], (float)s[1], (string)s[2], (string)s[3], [], (string)s[4])));
        return device;
    }).ToList(), (CpuSensorStatus)moment.Status);

    private static IEnumerable<string> Answer(Questions q)
    {
        foreach (var name in q.SettingsFiles)
        {
            string path = Path.Combine(q.Folder, name);
            var settings = Load(path);
            settings.Save(path + ".today");
            yield return settings.LogPath;
            var file = SettingsBackup.ImportFile(path, new AppSettings());
            yield return file != null ? "read" : "refused";
            file?.Save(path + ".imported.today");
            File.WriteAllText(path + ".exported.today", SettingsBackup.Export(settings));
        }

        foreach (var name in q.Cultures)
        {
            var culture = CultureInfo.GetCultureInfo(name);
            LocalizationService.SetCulture(culture);
            yield return $"{name} {LocalizationService.GetString("Common_Save")} {(LocalizationService.IsRightToLeft ? "true" : "false")}";
            yield return $"{1234.5.ToString("F1", culture)} {(-0.5).ToString("F1", culture)} {(-1_234_567_890L).ToString("N0", culture)}";
        }
        foreach (var name in q.FullCultures)
        {
            LocalizationService.SetCulture(CultureInfo.GetCultureInfo(name));
            foreach (var key in q.Keys)
            {
                yield return LocalizationService.GetString(key);
                yield return LocalizationService.Upper(key);
                yield return LocalizationService.GetString(key).ToLower(LocalizationService.CurrentCulture);
                yield return LocalizationService.Format(key, "12 GB", "Core", "-5", "x");
            }
        }

        foreach (var name in new[] { "", "tr-TR", "fa-IR", "sv-SE", "hi-IN" })
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo(name);
            foreach (double v in q.Numbers)
            {
                float small = (float)v;
                foreach (var format in new[] { "F0", "F1", "F2", "F3", "0", "0.0", "0.#", "0.###" })
                {
                    yield return v.ToString(format);
                    yield return small.ToString(format);
                }
                yield return SessionSystemMetricsTracker.FormatSpeed(v * 1000);
                yield return SessionSystemMetricsTracker.FormatSpeedCompact(v * 1000);
                yield return SessionSystemMetricsTracker.FormatDataSize(v * 1000);
                yield return Helpers.StringHelper.FormatBytesPerSecond(small * 1000);
                yield return Helpers.StringHelper.FormatDiskSize((long)(Math.Abs(v) * 1e8));
                TemperatureFormat.Apply(new AppSettings { UseFahrenheit = true });
                yield return TemperatureFormat.Text(v);
                TemperatureFormat.Apply(new AppSettings());
                yield return TemperatureFormat.Precise(v);
                foreach (var currency in new[] { "₺", "kr", "CHF" }) yield return SessionPowerTracker.FormatCost(v, currency);
                yield return SessionPowerTracker.FormatDuration(TimeSpan.FromSeconds(Math.Clamp(v, 0, 1e7)));
            }
        }

        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("de-AT");
        for (int i = 0; i < q.Runs.Length; i++)
            foreach (var answer in Follow(i, q.Runs[i], q)) yield return answer;
        foreach (var answer in Computers(q).Concat(DisksAndMonitors(q)).Concat(q.Colors.SelectMany(Paint)).Concat(q.Desktops.Select(Places))) yield return answer;
        CultureInfo.CurrentCulture = Invariant;
    }

    private static IEnumerable<string> Paint(int[] color)
    {
        var accent = Color.FromArgb(color[0], color[1], color[2]);
        foreach (var theme in ThemeHelper.ConcreteThemes)
        {
            var (fill, border, text) = ThemeHelper.GetReadableBadgeColors(accent, theme);
            var colors = new[] { fill, border, text, ThemeHelper.EnsureContrast(accent, theme.Surface) };
            yield return $"{theme.Id} {string.Join(' ', colors.Select(c => c.ToArgb().ToString("x8")))}";
        }
    }

    /// <summary>The texts of the tray, and memory and network for the widgets.</summary>
    private static IEnumerable<string> Computers(Questions q)
    {
        static string Number(double? value) => value is { } v ? $"Some({(v % 1 == 0 ? v.ToString("0.0", Invariant) : ((float)v).ToString(Invariant))})" : "None";
        var tracker = new SessionSystemMetricsTracker();
        for (int i = 0; i < q.Computers.Length; i++)
        {
            var settings = Load(Path.Combine(q.Folder, q.SettingsFiles[q.Runs.Length + i % 500]));
            TemperatureFormat.Apply(settings);
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo(new[] { "de-AT", "ar-SA", "en-US" }[i % 3]);
            LocalizationService.SetCulture(CultureInfo.CurrentCulture);
            var reading = Reading(q.Computers[i], settings);
            var now = new DateTime(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc).AddSeconds(q.Computers[i].Seconds);

            var status = TrayStatus.From(reading, settings);
            yield return $"{Number(status.Celsius)} {status.Level} {(status.NeedsAdministrator ? "true" : "false")}";
            yield return status.HoverText;
            foreach (var kind in new[] { DesktopWidgetKind.Cpu, DesktopWidgetKind.Gpu })
            {
                var m = DesktopWidgetForm.ExtractWidgetMetrics(reading, kind);
                yield return $"{m.ModelName} {Number(m.TemperatureC)} {Number(m.UsagePercent)} {Number(m.ClockMhz)} {Number(m.PowerWatts)}";
            }
            foreach (var device in reading.AllTemps)
            {
                yield return Number(TemperatureService.GetMainCpuTemp(device.Sensors));
                double? disk = DiskMonitor.FindTemperature(reading, device.Name);
                // Rust shows all digits of the larger number type.
                yield return disk is { } d && d % 1 != 0 ? $"Some({d.ToString(Invariant)})" : Number(disk);
                foreach (var sensor in device.Sensors) yield return TrayHoverText.ForSensor(device.Name, sensor, i % 2 == 0);
            }

            tracker.RecordReading(reading, now);
            if (i % 50 == 49) tracker.ResetNetworkSession(now);
            var (ram, net) = (tracker.GetRamSnapshot(), tracker.GetNetworkSnapshot());
            yield return net.AdapterName;
            foreach (double v in new[] { ram.UsedGb, ram.AvailableGb, ram.TotalGb, ram.UsagePercent }) yield return v.ToString("F6", Invariant);
            foreach (double v in new[] { net.DownloadBytesPerSec, net.UploadBytesPerSec, net.PeakDownloadBytesPerSec }) yield return v.ToString("F3", Invariant);
            foreach (double v in new[] { net.SessionDownloadedBytes, net.SessionUploadedBytes }) yield return v.ToString("F0", Invariant);
            yield return $"[{ram.UsageHistory.Length}, {net.DownloadHistory.Length}, {net.UploadHistory.Length}]";
        }
        CultureInfo.CurrentCulture = Invariant;
    }

    private static IEnumerable<string> DisksAndMonitors(Questions q)
    {
        var tracker = new DiskTracker();
        for (int i = 0; i < q.Disks.Length; i++)
        {
            var samples = q.Disks[i].Select(d => new DiskSample((string)d[0], "", "", false, null, 0, 0, (long)d[1], (long)d[2])).ToList();
            // Every tenth pause is too long for a speed.
            var now = new DateTime(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc).AddSeconds(i * 2 + i / 10 * 40);
            foreach (var d in tracker.Record(samples, now))
                yield return string.Create(Invariant, $"{d.Id} {d.ReadSpeed:F3} {d.WriteSpeed:F3} {d.PeakSpeed:F3} {d.ReadHistory.Length}");
        }
        foreach (var list in q.Monitors)
        {
            var raw = list.Select(m => new Helpers.MonitorInfoProvider.RawMonitor((string?)m[0], m[1] != null,
                m[1] is object[] a ? (ushort)a[0] : (ushort)0, m[1] is object[] b ? (ushort)b[1] : (ushort)0, (string?)m[2], (int)m[3]!, (int)m[4]!));
            foreach (var m in Helpers.MonitorInfoProvider.BuildMonitors(raw))
                yield return $"{m.Id} {m.Name} {Helpers.MonitorInfoProvider.GetDefaultWatts(m.Width, m.Height)}";
        }
    }

    /// <summary>
    /// What the C# program says about this computer, to hold against
    /// <c>cargo test -p hotcpu-core of_this_computer -- --ignored --nocapture --test-threads 1</c>.
    /// </summary>
    public static int ShowComputer()
    {
        CultureInfo.CurrentCulture = Invariant;
        static string Text(bool value) => value ? "true" : "false";
        foreach (var d in DiskMonitor.ReadDisks())
            Console.WriteLine($"disk {d.Name} [{d.Volumes}] system {Text(d.IsSystem)} {(d.TemperatureC is { } t ? $"Some({t:0.0})" : "None")} total {d.TotalBytes} id length {d.Id.Length}");
        foreach (var m in Helpers.MonitorInfoProvider.GetConnected()) Console.WriteLine($"monitor {m.Id} {m.Name} {m.Width}x{m.Height}");
        bool isAdministrator = CpuDriverHelper.IsRunningAsAdministrator();
        Console.WriteLine($"driver {CpuDriverHelper.GetPawnIoDriverState()}");
        Console.WriteLine($"administrator {Text(isAdministrator)}");
        Console.WriteLine($"region {RegionInfo.CurrentRegion.TwoLetterISORegionName}");
        Console.WriteLine($"startup {Text(StartupManager.IsStartupEnabledAsync().GetAwaiter().GetResult())}");
        Console.WriteLine($"log path {new AppSettings().LogPath}");
        const string category = "Thermal Zone Information";
        if (PerformanceCounterCategory.Exists(category))
        {
            foreach (var zone in new PerformanceCounterCategory(category).GetInstanceNames())
            {
                using var counter = new PerformanceCounter(category, "High Precision Temperature", zone, readOnly: true);
                counter.NextValue();
                Console.WriteLine($"zone Perf_TZ_{zone} {counter.NextValue() / 10 - 273.15:0.0}");
            }
        }
        return 0;
    }

    /// <summary>The Rust side is told that the region is Turkey.</summary>
    private static AppSettings Load(string path)
    {
        var settings = AppSettings.Load(path);
        if (!File.ReadAllText(path).Contains(nameof(AppSettings.UseFahrenheit))) settings.UseFahrenheit = false;
        return settings;
    }

    private static IEnumerable<string> Follow(int number, Run run, Questions q)
    {
        var settings = Load(Path.Combine(q.Folder, run.Settings));
        settings.LogPath = Path.Combine(q.Folder, $"log{number}.today");
        TemperatureFormat.Apply(settings);
        var alerts = new TemperatureAlertMonitor();
        var tracker = new SessionPowerTracker(settings, () => run.Connected);
        // The names of earlier sensors live as long as the program; every run starts fresh here.
        ((System.Collections.IDictionary)typeof(LoggerService).GetField("_knownColumnNames",
            System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static)!.GetValue(null)!).Clear();
        foreach (int place in run.Readings)
        {
            var moment = q.Readings[place];
            var now = new DateTime(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc).AddSeconds(moment.Seconds);
            var reading = Reading(moment, settings);
            yield return reading.TooltipText;
            yield return $"{reading.DisplayText} {reading.Level}";
            foreach (var alert in alerts.Update(reading, settings, now)) yield return $"{alert.DeviceName} {((float)alert.Celsius).ToString(Invariant)}";
            if (LoggerService.BuildLogEntry(reading, settings) is { } entry)
            {
                entry["Timestamp"] = now.ToString("yyyy-MM-dd HH:mm:ss", Invariant);
                LoggerService.WriteLogEntry(entry, settings);
                // Files that were put aside get their time as a name. Collected, they can be compared.
                foreach (var old in Directory.GetFiles(q.Folder, $"log{number}.today.*.bak"))
                {
                    File.AppendAllText(Path.Combine(q.Folder, $"log{number}.old.today"), File.ReadAllText(old));
                    File.Delete(old);
                }
            }
            var s = tracker.RecordReading(reading, now);
            foreach (double v in new[] { s.CurrentWallWatts, s.CpuWatts, s.GpuWatts, s.OverheadWatts, s.MonitorWatts, s.PeakWallWatts, s.AverageWallWatts })
                yield return v.ToString("F6", Invariant);
            foreach (double v in new[] { s.SessionKwh, s.SessionCost, s.HourlyCost, s.DailyCost }) yield return v.ToString("F9", Invariant);
            yield return $"{(int)s.SessionDuration.TotalSeconds} {(s.IsEstimated ? "true" : "false")} {s.WallPowerHistory.Length}";
        }
    }
}
