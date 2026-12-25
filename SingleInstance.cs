using System;
using System.Diagnostics;
using System.Threading;

namespace HotCPU
{
    /// <summary>Lets only one copy of the app run, through a named mutex.</summary>
    internal static class SingleInstance
    {
        /// <summary>
        /// False when another copy is still running after <paramref name="wait"/>. True without a
        /// mutex when Windows can't create one, because that must not keep the app from starting.
        /// </summary>
        public static bool TryAcquire(string name, TimeSpan wait, out Mutex? mutex, Action<Exception> onError)
        {
            var clock = Stopwatch.StartNew();
            while (true)
            {
                mutex = null;
                try
                {
                    mutex = new Mutex(true, name, out bool createdNew);
                    if (createdNew) return true;

                    var left = wait - clock.Elapsed;
                    if (mutex.WaitOne(left > TimeSpan.Zero ? left : TimeSpan.Zero)) return true;
                    mutex.Dispose();
                    mutex = null;
                    return false;
                }
                catch (AbandonedMutexException)
                {
                    // The previous copy ended without releasing it: this copy owns it now.
                    return true;
                }
                catch (UnauthorizedAccessException ex)
                {
                    // It exists but belongs to a copy with other rights, for example one that runs
                    // as Administrator. It can't be waited on, so look again until it is gone.
                    if (clock.Elapsed >= wait)
                    {
                        onError(ex);
                        return false;
                    }
                    Thread.Sleep(100);
                }
                catch (Exception ex)
                {
                    onError(ex);
                    return true;
                }
            }
        }
    }
}
