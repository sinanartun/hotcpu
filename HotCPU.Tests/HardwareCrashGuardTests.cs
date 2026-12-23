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
            guard.Enter("Storage");
            guard.Exit();
        }

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Null(next.CrashedStage);
        Assert.Empty(next.Blocked);
    }

    [Fact]
    public void EndedOnceDuringHardwareUpdate_BlocksNothing()
    {
        // Looks the same as Task Manager or a Store update ending the app.
        SimulateCrashIn("Storage", "1.0");

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Equal("Storage", next.CrashedStage);
        Assert.Empty(next.Blocked);
    }

    [Fact]
    public void CrashTwiceInARow_BlocksThatHardware()
    {
        SimulateCrashIn("Storage", "1.0");
        SimulateCrashIn("Storage", "1.0");

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.True(next.IsBlocked("Storage"));
        Assert.False(next.IsBlocked("Memory"));
    }

    [Fact]
    public void CleanExitBetweenCrashes_BlocksNothing()
    {
        SimulateCrashIn("Storage", "1.0");
        new HardwareCrashGuard(_dir, "1.0").Dispose();
        SimulateCrashIn("Storage", "1.0");

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Empty(next.Blocked);
    }

    [Fact]
    public void EndedAfterWindowsShutdownStarted_IsNotACrash()
    {
        var guard = new HardwareCrashGuard(_dir, "1.0");
        guard.Enter("Storage");
        guard.Disarm();
        guard.Enter("Memory");
        SimulateProcessDeath(guard);

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Null(next.CrashedStage);
    }

    [Fact]
    public void ClearBlocked_GivesHardwareAnotherChance()
    {
        SimulateCrashIn("Storage", "1.0");
        SimulateCrashIn("Storage", "1.0");
        using (var guard = new HardwareCrashGuard(_dir, "1.0"))
        {
            guard.ClearBlocked();
            Assert.False(guard.IsBlocked("Storage"));
        }

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.Empty(next.Blocked);
    }

    [Fact]
    public void CrashTwiceWhileOpening_KeepsOnlyTheBasics()
    {
        SimulateCrashIn(HardwareCrashGuard.OpenStage, "1.0");
        SimulateCrashIn(HardwareCrashGuard.OpenStage, "1.0");

        using var next = new HardwareCrashGuard(_dir, "1.0");
        Assert.True(next.IsBlocked(HardwareCrashGuard.OpenMinimal));
    }

    [Fact]
    public void NewAppVersion_ClearsBlockList()
    {
        SimulateCrashIn("Storage", "1.0");
        SimulateCrashIn("Storage", "1.0");
        using (var sameVersion = new HardwareCrashGuard(_dir, "1.0"))
            Assert.True(sameVersion.IsBlocked("Storage"));

        using var newVersion = new HardwareCrashGuard(_dir, "1.1");
        Assert.False(newVersion.IsBlocked("Storage"));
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
