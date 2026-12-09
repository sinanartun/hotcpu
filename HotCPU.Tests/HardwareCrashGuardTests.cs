using System.IO;
using HotCPU;

namespace HotCPU.Tests;

public class HardwareCrashGuardTests : IDisposable
{
    private readonly string _dir = Path.Combine(Path.GetTempPath(), "HotCPU_CrashGuard_" + Guid.NewGuid().ToString("N"));

    public void Dispose()
    {
        try { Directory.Delete(_dir, recursive: true); } catch { }
    }

    [Fact]
    public void CleanExit_DoesNotBlockAnything()
    {
        using (var guard = new HardwareCrashGuard(_dir, "1.0"))
        {
            guard.Enter("GpuNvidia");
            guard.Exit();
        }

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Null(next.CrashedStage);
        Assert.Empty(next.Blocked);
    }

    [Fact]
    public void CrashDuringHardwareUpdate_BlocksThatHardwareNextTime()
    {
        SimulateCrashIn("GpuAmd", "1.0");

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Equal("GpuAmd", next.CrashedStage);
        Assert.True(next.IsBlocked("GpuAmd"));
        Assert.False(next.IsBlocked("GpuNvidia"));
    }

    [Fact]
    public void CrashWhileOpening_FirstTurnsOffGpu_ThenEverythingButCpu()
    {
        SimulateCrashIn(HardwareCrashGuard.OpenStage, "1.0");
        using (var second = new HardwareCrashGuard(_dir, "1.0"))
        {
            Assert.True(second.IsBlocked(HardwareCrashGuard.OpenWithoutGpu));
            Assert.False(second.IsBlocked(HardwareCrashGuard.OpenMinimal));
            second.Enter(HardwareCrashGuard.OpenStage);
            SimulateProcessDeath(second);
        }

        using var third = new HardwareCrashGuard(_dir, "1.0");
        Assert.True(third.IsBlocked(HardwareCrashGuard.OpenWithoutGpu));
        Assert.True(third.IsBlocked(HardwareCrashGuard.OpenMinimal));
    }

    [Fact]
    public void NewAppVersion_ClearsBlockList()
    {
        SimulateCrashIn("GpuNvidia", "1.0");
        using (var sameVersion = new HardwareCrashGuard(_dir, "1.0"))
            Assert.True(sameVersion.IsBlocked("GpuNvidia"));

        using var newVersion = new HardwareCrashGuard(_dir, "1.1");
        Assert.False(newVersion.IsBlocked("GpuNvidia"));
    }

    private void SimulateCrashIn(string stage, string version)
    {
        var guard = new HardwareCrashGuard(_dir, version);
        guard.Enter(stage);
        SimulateProcessDeath(guard);
    }

    // A crashed process never runs Dispose, so the stage stays written. Here
    // the mapping is released without the clean-exit reset.
    private static void SimulateProcessDeath(HardwareCrashGuard guard)
    {
        var view = (System.IO.MemoryMappedFiles.MemoryMappedViewAccessor?)typeof(HardwareCrashGuard)
            .GetField("_view", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)!
            .GetValue(guard);
        var map = (System.IO.MemoryMappedFiles.MemoryMappedFile?)typeof(HardwareCrashGuard)
            .GetField("_map", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)!
            .GetValue(guard);
        view?.Flush();
        view?.Dispose();
        map?.Dispose();
        GC.SuppressFinalize(guard);
    }
}
