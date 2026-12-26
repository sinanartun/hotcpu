using System.Diagnostics;
using HotCPU;

namespace HotCPU.Tests;

/// <summary>Runs against a stand-in worker, so no graphics driver is involved.</summary>
public class SensorProcessTests
{
    private const string Answer =
        "[{\"Name\":\"Test GPU\",\"Icon\":\"\",\"Type\":\"GpuAmd\",\"Sensors\":[{\"Name\":\"Core\",\"Value\":50,\"Type\":\"Temperature\",\"Unit\":\"\",\"Id\":\"/gpu/0\"}]}]";

    private static readonly TimeSpan Wait = TimeSpan.FromSeconds(20);

    private DateTime _now = new(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc);
    private int _starts;

    private SensorProcess Create(Func<int, string> script, bool replaceWhenMissing = true, int maxFailures = SensorProcess.MaxFailures) => new("test", replaceWhenMissing, () =>
    {
        _starts++;
        var psi = new ProcessStartInfo("powershell.exe");
        foreach (var arg in new[] { "-NoProfile", "-NonInteractive", "-Command", script(_starts) })
            psi.ArgumentList.Add(arg);
        return psi;
    }, () => _now, maxFailures);

    private static string Healthy => $"while ([Console]::In.ReadLine()) {{ [Console]::Out.WriteLine('{Answer}') }}";
    private static string CrashOnRequest => "[void][Console]::In.ReadLine(); exit 5";

    /// <summary>Reads until the ended worker has been noticed.</summary>
    private void ReadUntil(SensorProcess gpu, Func<bool> done)
    {
        var timer = Stopwatch.StartNew();
        while (!done() && timer.Elapsed < Wait)
        {
            gpu.Read(TimeSpan.FromMilliseconds(200));
            _now += TimeSpan.FromSeconds(1);
        }
        Assert.True(done());
    }

    [Fact]
    public void UsesTheRustWorkerOnlyWhenItIsThere()
    {
        string folder = Directory.CreateTempSubdirectory("HotCPU.Tests").FullName;
        try
        {
            Assert.Equal(Program.GpuWorkerArg, SensorProcess.GpuStartInfo(folder).Arguments);

            Assert.Null(SensorProcess.ForSystem(folder));

            string worker = Path.Combine(folder, "sensors", "hotcpu-sensors.exe");
            Directory.CreateDirectory(Path.GetDirectoryName(worker)!);
            File.WriteAllBytes(worker, []);
            var start = SensorProcess.GpuStartInfo(folder);
            Assert.Equal((worker, "gpu"), (start.FileName, start.Arguments));
            using var system = SensorProcess.ForSystem(folder);
            Assert.NotNull(system);
        }
        finally { Directory.Delete(folder, recursive: true); }
    }

    [Fact]
    public void ReturnsWhatTheWorkerSends()
    {
        using var gpu = Create(_ => Healthy);
        var (hardware, isNew) = gpu.Read(Wait);
        Assert.True(isNew);
        Assert.Equal("Test GPU", Assert.Single(hardware).Name);
        Assert.Equal(50f, hardware[0].Sensors[0].Value);
    }

    [Fact]
    public void CrashedWorker_IsReplacedAndReadingContinues()
    {
        using var gpu = Create(start => start == 1 ? CrashOnRequest : Healthy);
        ReadUntil(gpu, () => _starts == 2);
        Assert.Single(gpu.Read(Wait).Hardware);
        Assert.False(gpu.GaveUp);
    }

    [Fact]
    public void WorkerThatKeepsCrashing_IsTurnedOffUntilRetry()
    {
        using var gpu = Create(start => start <= SensorProcess.MaxFailures ? CrashOnRequest : Healthy);
        ReadUntil(gpu, () => gpu.GaveUp);
        Assert.Equal(SensorProcess.MaxFailures, _starts);
        Assert.Empty(gpu.Read(Wait).Hardware);

        gpu.Retry();
        Assert.Single(gpu.Read(Wait).Hardware);
        Assert.False(gpu.GaveUp);
    }

    [Fact]
    public void WorkerThatStopsAnswering_IsReplaced()
    {
        using var gpu = Create(start => start == 1 ? "[void][Console]::In.ReadLine(); Start-Sleep 60" : Healthy);
        gpu.Read(TimeSpan.FromMilliseconds(100));
        _now += TimeSpan.FromMinutes(2);
        ReadUntil(gpu, () => _starts == 2);
        Assert.Single(gpu.Read(Wait).Hardware);
    }

    [Fact]
    public void GpuThatDisappears_IsLookedForAgain()
    {
        // As in a driver update: the card is gone for a while, without a crash.
        using var gpu = Create(start => start == 1
            ? $"[void][Console]::In.ReadLine(); [Console]::Out.WriteLine('{Answer}'); while ([Console]::In.ReadLine()) {{ [Console]::Out.WriteLine('[]') }}"
            : Healthy);
        Assert.Single(gpu.Read(Wait).Hardware);
        Assert.Empty(gpu.Read(Wait).Hardware);
        _now += TimeSpan.FromMinutes(2);
        Assert.Single(gpu.Read(Wait).Hardware);
        Assert.Equal(2, _starts);
        Assert.False(gpu.GaveUp);
    }

    [Fact]
    public void DiskThatDisappears_IsNotLookedFor()
    {
        using var system = Create(
            _ => $"[void][Console]::In.ReadLine(); [Console]::Out.WriteLine('{Answer}'); while ([Console]::In.ReadLine()) {{ [Console]::Out.WriteLine('[]') }}",
            replaceWhenMissing: false);
        Assert.Single(system.Read(Wait).Hardware);
        Assert.Empty(system.Read(Wait).Hardware);
        _now += TimeSpan.FromMinutes(2);
        Assert.Empty(system.Read(Wait).Hardware);
        Assert.Equal(1, _starts);
    }

    [Fact]
    public void SystemWorker_GivesUpBeforeTheLongPauses()
    {
        using var system = Create(_ => CrashOnRequest, replaceWhenMissing: false, SensorProcess.MaxSystemFailures);
        var start = _now;
        ReadUntil(system, () => system.GaveUp);
        Assert.Equal(SensorProcess.MaxSystemFailures, _starts);
        Assert.True(_now - start < TimeSpan.FromSeconds(30));
    }

    [Fact]
    public void Restart_StartsANewWorkerWithoutCountingAFailure()
    {
        using var system = Create(_ => Healthy, replaceWhenMissing: false);
        system.Read(Wait);
        system.Restart();
        Assert.Single(system.Read(Wait).Hardware);
        Assert.Equal(2, _starts);
    }

    [Fact]
    public void DevicesFromBothSources_KeepTheirUsualOrder()
    {
        var hardware = new[] { "Motherboard", "Cooler", "Psu", "Cpu", "Memory", "Storage", "Network", "Battery" }
            .Select(type => new HardwareTemps(type, "", type)).ToList();
        TemperatureService.SortLikeLibreHardwareMonitor(hardware);
        Assert.Equal(["Motherboard", "Cpu", "Memory", "Cooler", "Storage", "Network", "Psu", "Battery"], hardware.Select(h => h.Type));
    }
}
