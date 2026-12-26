using System.Diagnostics;
using System.Text;
using System.Text.Json;
using LibreHardwareMonitor.Hardware;

namespace HotCPU.RustCompare;

/// <summary>Reads the same sensors with LibreHardwareMonitor and with the Rust sensor process.</summary>
internal static class SensorComparison
{
    private const int Rounds = 15;

    private sealed class Pair
    {
        public string Name = "";
        public readonly List<float> Lhm = [], Rust = [], Difference = [];
    }

    public static int Run(string rustExe)
    {
        using var rust = Start(rustExe, "cpu");
        var errors = rust.StandardError.ReadToEndAsync();

        var computer = new Computer { IsCpuEnabled = true };
        computer.Open();
        var pairs = new SortedDictionary<string, Pair>(StringComparer.Ordinal);
        try
        {
            for (int i = 0; i < Rounds; i++)
            {
                // Rust before and after LibreHardwareMonitor, never at the same time: a reading
                // warms up the core it runs on, and the temperature moves in between.
                var before = Ask(rust);
                foreach (var hardware in computer.Hardware) hardware.Update();
                var after = before == null ? null : Ask(rust);
                if (after == null)
                {
                    Console.Error.WriteLine("The Rust process ended: " + errors.Result);
                    return 1;
                }
                // The first power value has nothing to be measured against yet.
                if (i > 0) Add(pairs, computer, before!, after);
                Thread.Sleep(1000);
            }
        }
        finally
        {
            computer.Close();
            rust.StandardInput.Close();
            rust.WaitForExit(5000);
        }

        Console.WriteLine($"{"identifier",-28} {"name",-24} {"LHM",8} {"Rust",8} {"mean diff",10} {"max diff",9}");
        bool same = pairs.Values.Any(p => p.Difference.Count > 0);
        foreach (var (id, p) in pairs)
        {
            if (p.Rust.Count == 0) continue; // Not read in Rust yet.
            same &= p.Lhm.Count > 0;
            string lhm = p.Lhm.Count > 0 ? $"{p.Lhm.Average():0.00}" : "none";
            string difference = p.Difference.Count > 0
                ? $"{p.Difference.Average():0.00}".PadLeft(10) + $"{p.Difference.Max(Math.Abs):0.00}".PadLeft(10) : "";
            Console.WriteLine($"{id,-28} {p.Name,-24} {lhm,8} {p.Rust.Average(),8:0.00} {difference}");
        }
        Console.WriteLine();
        Console.WriteLine("Only in LibreHardwareMonitor: " + string.Join(", ",
            pairs.Where(p => p.Value.Rust.Count == 0).Select(p => $"{p.Key} ({p.Value.Name})")));
        return same ? 0 : 1;
    }

    /// <summary>
    /// Both graphics card processes, side by side: today's (this program can be it too) and
    /// the Rust one. HotCPU must not notice which of them answers.
    /// </summary>
    public static int RunGpu(string rustExe)
    {
        using var today = Start(Environment.ProcessPath!, Program.GpuWorkerArg);
        using var rust = Start(rustExe, "gpu");
        var errors = rust.StandardError.ReadToEndAsync();
        var values = new Dictionary<(string Id, string Name), Pair>();
        bool same = true;
        try
        {
            for (int i = 0; i < Rounds; i++)
            {
                // In turns, like above.
                var before = Ask(rust);
                var expected = Ask(today);
                var after = before == null ? null : Ask(rust);
                if (expected == null || after == null)
                {
                    Console.Error.WriteLine("A process ended: " + (expected == null ? "today's" : "Rust " + errors.Result));
                    return 1;
                }
                // The first loads and powers have nothing to be measured against yet.
                if (i > 0)
                {
                    same &= SameSensors(expected, after);
                    AddGpu(values, expected, before!, after);
                }
                Thread.Sleep(1000);
            }
        }
        finally
        {
            today.StandardInput.Close();
            rust.StandardInput.Close();
            today.WaitForExit(5000);
            rust.WaitForExit(5000);
        }

        Console.WriteLine($"{"identifier",-34} {"name",-30} {"today",10} {"Rust",10} {"mean diff",10} {"max diff",10}");
        foreach (var ((id, name), p) in values)
        {
            string Mean(List<float> list) => list.Count > 0 ? $"{list.Average():0.00}" : "none";
            string difference = p.Difference.Count > 0
                ? $"{p.Difference.Average(),10:0.00} {p.Difference.Max(Math.Abs),10:0.00}" : "";
            Console.WriteLine($"{id,-34} {name,-30} {Mean(p.Lhm),10} {Mean(p.Rust),10} {difference}");
        }
        Console.WriteLine();
        Console.WriteLine(same ? "Same cards and sensors, in the same order." : "The cards or sensors differ, see above.");
        return same ? 0 : 1;
    }

    /// <summary>Everything but the values: names, types, units, identifiers and their order.</summary>
    private static bool SameSensors(List<GpuHardwareData> expected, List<GpuHardwareData> actual)
    {
        static List<string> Lines(List<GpuHardwareData> hardware) => hardware
            .SelectMany(h => h.Sensors.Select(s => $"{s.Id} | {s.Name} | {s.Type} | {s.Unit}")
                .Prepend($"{h.Name} | {h.Icon} | {h.Type}")).ToList();

        var today = Lines(expected);
        var rust = Lines(actual);
        if (today.SequenceEqual(rust)) return true;
        foreach (string line in today.Except(rust)) Console.WriteLine("Only today: " + line);
        foreach (string line in rust.Except(today)) Console.WriteLine("Only Rust:  " + line);
        if (!today.Except(rust).Any() && !rust.Except(today).Any())
            Console.WriteLine("Another order. Rust: " + string.Join("; ", rust));
        return false;
    }

    private static void AddGpu(
        Dictionary<(string Id, string Name), Pair> values,
        List<GpuHardwareData> expected, List<GpuHardwareData> before, List<GpuHardwareData> after)
    {
        // An identifier alone is not enough: LibreHardwareMonitor uses load/3 twice for NVIDIA.
        static Dictionary<(string, string), float> Read(List<GpuHardwareData> hardware) => hardware
            .SelectMany(h => h.Sensors).GroupBy(s => (s.Id, s.Name)).ToDictionary(g => g.Key, g => g.First().Value);

        var today = Read(expected);
        var first = Read(before);
        var second = Read(after);
        foreach (var key in today.Keys.Union(first.Keys))
        {
            if (!values.TryGetValue(key, out var pair)) values[key] = pair = new Pair();
            if (today.TryGetValue(key, out float lhm)) pair.Lhm.Add(lhm);
            if (!first.TryGetValue(key, out float one) || !second.TryGetValue(key, out float two)) continue;
            // An engine's load is an average since the last reading. "before" covers a second, like today's.
            float value = key.Item2.StartsWith("D3D ") && key.Item1.Contains("/load/") ? one : (one + two) / 2;
            pair.Rust.Add(value);
            if (today.ContainsKey(key)) pair.Difference.Add(value - lhm);
        }
    }

    private static Process Start(string exe, string argument) => Process.Start(new ProcessStartInfo(exe, argument)
    {
        UseShellExecute = false,
        RedirectStandardInput = true,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        StandardOutputEncoding = Encoding.UTF8,
    })!;

    private static List<GpuHardwareData>? Ask(Process rust)
    {
        rust.StandardInput.WriteLine();
        rust.StandardInput.Flush();
        string? line = rust.StandardOutput.ReadLine();
        return line == null ? null : JsonSerializer.Deserialize<List<GpuHardwareData>>(line)!;
    }

    private static void Add(
        SortedDictionary<string, Pair> pairs, Computer computer, List<GpuHardwareData> before, List<GpuHardwareData> after)
    {
        var later = after.SelectMany(h => h.Sensors).ToDictionary(s => s.Id, s => s.Value);
        var values = new Dictionary<string, float>();
        foreach (var sensor in computer.Hardware.SelectMany(h => h.Sensors))
        {
            if (sensor.Value is not float reading) continue;
            string id = sensor.Identifier.ToString();
            values[id] = reading;
            var pair = Get(id, sensor.Name);
            pair.Lhm.Add(reading);
        }
        foreach (var sensor in before.SelectMany(h => h.Sensors))
        {
            if (!later.TryGetValue(sensor.Id, out float second)) continue;
            // Power is an average since the last reading; the one before covers the same second.
            float value = sensor.Type == "Power" ? sensor.Value : (sensor.Value + second) / 2;
            var pair = Get(sensor.Id, sensor.Name);
            if (pair.Name != sensor.Name) pair.Name = $"{pair.Name} / {sensor.Name}"; // Names must match too.
            pair.Rust.Add(value);
            if (values.TryGetValue(sensor.Id, out float lhm)) pair.Difference.Add(value - lhm);
        }

        Pair Get(string id, string name)
        {
            if (!pairs.TryGetValue(id, out var pair)) pairs[id] = pair = new Pair { Name = name };
            return pair;
        }
    }

    /// <summary>Every sensor of this PC, as the list that the later stages have to reach.</summary>
    public static int WriteBaseline(string file)
    {
        var computer = new Computer
        {
            IsCpuEnabled = true, IsGpuEnabled = true, IsMotherboardEnabled = true, IsStorageEnabled = true,
            IsMemoryEnabled = true, IsNetworkEnabled = true, IsControllerEnabled = true, IsPsuEnabled = true,
            IsBatteryEnabled = true,
        };
        computer.Open();
        try
        {
            var rows = new List<object>();
            foreach (var hardware in computer.Hardware) Collect(hardware, rows);
            File.WriteAllText(file, JsonSerializer.Serialize(rows, new JsonSerializerOptions { WriteIndented = true }));
            Console.WriteLine($"{rows.Count} sensors");
            return 0;
        }
        finally { computer.Close(); }
    }

    private static void Collect(IHardware hardware, List<object> rows)
    {
        hardware.Update();
        rows.AddRange(hardware.Sensors.Select(s => new
        {
            Hardware = hardware.Name, HardwareType = hardware.HardwareType.ToString(),
            Id = s.Identifier.ToString(), s.Name, Type = s.SensorType.ToString(),
            // JSON has no NaN or infinity, and they mean "no value".
            Value = s.Value is float v && float.IsFinite(v) ? v : (float?)null,
        }));
        foreach (var sub in hardware.SubHardware) Collect(sub, rows);
    }
}
