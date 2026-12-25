using System.Windows.Forms;

namespace HotCPU.Tests;

public class SingleWindowTests
{
    [Fact]
    public void SecondRequestWhileTheWindowIsBuiltOpensNothing() => RunSta(() =>
    {
        var single = new SingleWindow<Form>();
        int built = 0;
        Form Create()
        {
            built++;
            if (built == 1) single.Show(Create); // the second click of a double-click
            return NewForm();
        }

        single.Show(Create);
        single.Show(Create);

        Assert.Equal(1, built);
        single.Current!.Close();
    });

    [Fact]
    public void OpensAgainAfterClosing() => RunSta(() =>
    {
        var single = new SingleWindow<Form>();
        single.Show(NewForm);
        var first = single.Current!;
        first.Close();
        Assert.Null(single.Current);

        single.Show(NewForm);
        Assert.NotNull(single.Current);
        Assert.NotSame(first, single.Current);
        single.Current!.Close();
    });

    [Fact]
    public void OpensAfterAFailedAttempt() => RunSta(() =>
    {
        var single = new SingleWindow<Form>();
        Assert.Throws<InvalidOperationException>(() => single.Show(() => throw new InvalidOperationException()));
        Assert.Null(single.Current);

        single.Show(NewForm);
        Assert.NotNull(single.Current);
        single.Current!.Close();
    });

    private static Form NewForm() => new()
    {
        ShowInTaskbar = false,
        StartPosition = FormStartPosition.Manual,
        Location = new System.Drawing.Point(-5000, -5000),
    };

    private static void RunSta(Action test)
    {
        Exception? error = null;
        var thread = new Thread(() => { try { test(); } catch (Exception ex) { error = ex; } });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        thread.Join();
        if (error != null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(error).Throw();
    }
}
