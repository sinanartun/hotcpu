using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Nodes;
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
        string[] Keys, double[] Numbers, Moment[] Readings, Run[] Runs);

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
        return new(folder, files, cultures, LocalizationService.SupportedCultures.Append("de-AT").Append("az").ToArray(), keys, numbers, readings, runs);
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
        CultureInfo.CurrentCulture = Invariant;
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
            var devices = moment.Devices.Select(d =>
            {
                var device = new HardwareTemps(d.Name, "", d.Kind);
                device.Sensors.AddRange(d.Sensors.Select(s => new SensorTemp((string)s[0], (float)s[1], (string)s[2], (string)s[3], [], (string)s[4])));
                return device;
            }).ToList();
            var reading = new TemperatureReading(moment.Temperature, "Ryzen", settings, devices, (CpuSensorStatus)moment.Status);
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
