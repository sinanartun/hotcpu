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

    /// <summary>
    /// Reads some parts of the computer with both programs: today's (this program can be it too)
    /// and the Rust one. HotCPU must not notice which of them answers.
    /// </summary>
    public static int Run(string rustExe, string[] parts)
    {
        using var today = Start(Environment.ProcessPath!, [Program.TodayArg, .. parts]);
        using var rust = Start(rustExe, parts);
        var errors = rust.StandardError.ReadToEndAsync();
        var values = new Dictionary<(string Id, string Name), Pair>();
        bool same = true;
        try
        {
            for (int i = 0; i < Rounds; i++)
            {
                // Rust before and after today's, never at the same time: a reading warms up the
                // core it runs on, and the values move in between.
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
                    Add(values, expected, before!, after);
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
        Console.WriteLine(same ? "Same devices and sensors, in the same order." : "The devices or sensors differ, see above.");
        return same ? 0 : 1;
    }

    /// <summary>Everything but the values: names, types, units, identifiers and their order.</summary>
    private static bool SameSensors(List<WorkerHardware> expected, List<WorkerHardware> actual)
    {
        static List<string> Lines(List<WorkerHardware> hardware) => hardware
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

    private static void Add(
        Dictionary<(string Id, string Name), Pair> values,
        List<WorkerHardware> expected, List<WorkerHardware> before, List<WorkerHardware> after)
    {
        // An identifier alone is not enough: LibreHardwareMonitor uses load/3 twice for NVIDIA.
        static Dictionary<(string, string), float> Read(List<WorkerHardware> hardware) => hardware
            .SelectMany(h => h.Sensors).GroupBy(s => (s.Id, s.Name)).ToDictionary(g => g.Key, g => g.First().Value);

        var today = Read(expected);
        var first = Read(before);
        var second = Read(after);
        foreach (var key in today.Keys.Union(first.Keys))
        {
            if (!values.TryGetValue(key, out var pair)) values[key] = pair = new Pair();
            if (today.TryGetValue(key, out float lhm)) pair.Lhm.Add(lhm);
            if (!first.TryGetValue(key, out float one) || !second.TryGetValue(key, out float two)) continue;
            // These are averages since the last reading. "before" covers a second, like today's.
            bool average = key.Item2.StartsWith("D3D ") || !key.Item1.StartsWith("/gpu") &&
                key.Item1.Split('/') is var id && (id.Contains("load") || id.Contains("power") || id.Contains("throughput")
                    || id.Contains("clock")
                    || key.Item2.Contains("Effective"));
            float value = average ? one : (one + two) / 2;
            pair.Rust.Add(value);
            if (today.ContainsKey(key)) pair.Difference.Add(value - lhm);
        }
    }

    private static Process Start(string exe, string[] arguments) => Process.Start(new ProcessStartInfo(exe, arguments)
    {
        UseShellExecute = false,
        RedirectStandardInput = true,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        StandardOutputEncoding = Encoding.UTF8,
    })!;

    private static List<WorkerHardware>? Ask(Process rust)
    {
        rust.StandardInput.WriteLine();
        rust.StandardInput.Flush();
        string? line = rust.StandardOutput.ReadLine();
        return line == null ? null : JsonSerializer.Deserialize<List<WorkerHardware>>(line)!;
    }

    /// <summary>Today's reading of some parts, as a process that answers like the Rust one.</summary>
    public static void RunToday(string[] parts)
    {
        if (parts is ["gpu"])
        {
            GpuSensorWorker.Run();
            return;
        }
        GpuSensorWorker.Run(() => TemperatureService.CreateForWorker(new Computer
        {
            IsMotherboardEnabled = parts.Contains("motherboard"),
            IsCpuEnabled = parts.Contains("cpu"), IsMemoryEnabled = parts.Contains("memory"),
            IsStorageEnabled = parts.Contains("storage"), IsNetworkEnabled = parts.Contains("network"),
            IsControllerEnabled = parts.Contains("controllers"), IsPsuEnabled = parts.Contains("psu"),
            IsBatteryEnabled = parts.Contains("battery"),
        }), _ => true);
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
