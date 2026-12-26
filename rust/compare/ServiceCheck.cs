using System.Diagnostics;

namespace HotCPU.RustCompare;

/// <summary>Runs the app's own sensor code, once with LibreHardwareMonitor alone and once with the Rust processes.</summary>
internal static class ServiceCheck
{
    private const string Worker = "hotcpu-sensors";

    public static int Run()
    {
        if (Process.GetProcessesByName(Worker).Length > 0)
        {
            Console.Error.WriteLine("Another program is using hotcpu-sensors.exe. End HotCPU first.");
            return 1;
        }
        if (SensorProcess.ForSystem() is not { } system)
        {
            Console.Error.WriteLine("hotcpu-sensors.exe is not next to this program. Build it, then build this again.");
            return 1;
        }

        Console.WriteLine("LibreHardwareMonitor alone");
        List<string> before;
        using (var today = new TemperatureService(new AppSettings())) before = Watch(today, 5);
        Console.WriteLine("With the Rust processes");
        using var service = new TemperatureService(new AppSettings(), null, SensorProcess.ForGpus(), system);
        var after = Watch(service, 5);

        // The graphics cards come last in the app, but not when it reads them itself.
        var expected = before.Where(line => !line.StartsWith("Gpu")).ToList();
        var actual = after.Where(line => !line.StartsWith("Gpu")).ToList();
        bool same = expected.SequenceEqual(actual);
        foreach (string line in expected.Except(actual)) Console.WriteLine("Only without Rust: " + line);
        foreach (string line in actual.Except(expected)) Console.WriteLine("Only with Rust:    " + line);
        Console.WriteLine(same ? "Same devices in the same order." : "The devices or their order differ.");

        Console.WriteLine("The processes are ended once");
        EndWorkers();
        Watch(service, 12);
        Console.WriteLine("They are ended until HotCPU gives up; LibreHardwareMonitor has to take over");
        for (int i = 0; i < 40; i++)
        {
            EndWorkers();
            Watch(service, 3);
            if (Process.GetProcessesByName(Worker).Length == 0 && i > 25) break;
        }
        bool recovered = service.CurrentReading.HasCpuTemperature;
        Console.WriteLine(recovered ? "There is a CPU temperature again." : "There is no CPU temperature.");
        return same && recovered ? 0 : 1;
    }

    private static void EndWorkers()
    {
        foreach (var process in Process.GetProcessesByName(Worker))
        {
            try { process.Kill(); } catch (InvalidOperationException) { } // Already ended.
        }
    }

    private static List<string> Watch(TemperatureService service, int seconds)
    {
        if (service.CurrentReading.AllTemps.Count == 0)
        {
            var timer = Stopwatch.StartNew();
            service.Start();
            Console.WriteLine($"  first reading after {timer.ElapsedMilliseconds} ms");
        }
        for (int i = 0; i < seconds; i++)
        {
            Thread.Sleep(1000);
            var reading = service.CurrentReading;
            Console.WriteLine($"  {reading.CpuStatus}, {reading.CpuName}, {reading.Temperature:0.0} °C, " +
                $"{reading.AllTemps.Count} devices, {reading.AllTemps.Sum(h => h.Sensors.Count)} sensors");
        }
        return service.CurrentReading.AllTemps.Select(h => $"{h.Type} | {h.Name} | {h.Sensors.Count} sensors").ToList();
    }
}
