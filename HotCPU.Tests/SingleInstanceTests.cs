using System.Security.AccessControl;
using System.Security.Principal;

namespace HotCPU.Tests;

public class SingleInstanceTests
{
    private readonly string _name = @"Local\HotCPU_Test_" + Guid.NewGuid().ToString("N");
    private readonly List<Exception> _errors = new();

    [Fact]
    public void FirstCopyRunsAndSecondDoesNot()
    {
        Assert.True(TryAcquire(TimeSpan.Zero, out var first));
        using (first)
        {
            Assert.False(OnOtherThread(() => TryAcquire(TimeSpan.Zero, out _)));
            first!.ReleaseMutex();
        }
        Assert.Empty(_errors);
    }

    [Fact]
    public void CopyThatCannotBeOpenedCountsAsRunning()
    {
        using var held = CreateInaccessible();
        Assert.False(TryAcquire(TimeSpan.Zero, out var mutex));
        Assert.Null(mutex);
        Assert.IsType<UnauthorizedAccessException>(Assert.Single(_errors));
    }

    [Fact]
    public void RestartWaitsForACopyThatCannotBeOpened()
    {
        var held = CreateInaccessible();
        using var close = new System.Threading.Timer(_ => held.Dispose(), null, 500, Timeout.Infinite);
        Assert.True(TryAcquire(TimeSpan.FromSeconds(15), out var mutex));
        Assert.NotNull(mutex);
        mutex!.ReleaseMutex();
        mutex.Dispose();
        Assert.Empty(_errors);
    }

    private bool TryAcquire(TimeSpan wait, out Mutex? mutex) =>
        SingleInstance.TryAcquire(_name, wait, out mutex, _errors.Add);

    /// <summary>Like the mutex of a copy that runs as Administrator, seen from a normal one.</summary>
    private Mutex CreateInaccessible()
    {
        var security = new MutexSecurity();
        security.AddAccessRule(new MutexAccessRule(new SecurityIdentifier(WellKnownSidType.WorldSid, null),
            MutexRights.FullControl, AccessControlType.Deny));
        return MutexAcl.Create(false, _name, out _, security);
    }

    private static bool OnOtherThread(Func<bool> action)
    {
        bool result = false;
        var thread = new Thread(() => result = action());
        thread.Start();
        thread.Join();
        return result;
    }
}
