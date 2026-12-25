using Windows.ApplicationModel;
using Windows.Services.Store;

namespace HotCPU
{
    internal enum UpdateCheckResult { Found, None, NoAnswer }

    /// <summary>
    /// Looks once a day whether the Microsoft Store has a newer HotCPU for this person, and shows
    /// a window about it: once for each version, and not over a game or video. The user can also
    /// ask at any time, from Settings.
    /// </summary>
    internal sealed class UpdateReminder(AppSettings settings, Func<Task<string?>> findUpdate, Func<bool> isBusy, Action show)
    {
        internal static readonly TimeSpan CheckInterval = TimeSpan.FromDays(1);
        /// <summary>After a check that failed, for example without a network.</summary>
        internal static readonly TimeSpan RetryInterval = TimeSpan.FromHours(1);

        private DateTime _retryAt = DateTime.MinValue;
        private string? _waiting; // A version found while a full-screen app was running.
        private Task<string?>? _running;

        /// <summary>Called every minute on the UI thread.</summary>
        public async Task TickAsync(DateTime utcNow)
        {
            if (_running != null) return;
            if (settings.CheckForUpdates && IsDue(utcNow))
            {
                try
                {
                    string? version = await AskStoreAsync(utcNow);
                    settings.Save();
                    _waiting = version == settings.OfferedUpdate ? null : version;
                }
                catch (Exception ex)
                {
                    LogNoAnswer(ex);
                    _retryAt = utcNow + RetryInterval;
                }
            }

            // Also when it was turned off during the check.
            if (!settings.CheckForUpdates) _waiting = null;
            if (_waiting == null || isBusy()) return;
            settings.OfferedUpdate = _waiting;
            settings.Save();
            _waiting = null;
            show();
        }

        /// <summary>
        /// The user asks. A newer version is shown even when the daily check is off, the user was
        /// told about it before or a full-screen app is running.
        /// </summary>
        public async Task<UpdateCheckResult> CheckNowAsync(DateTime utcNow)
        {
            string? version;
            try { version = await AskStoreAsync(utcNow); }
            catch (Exception ex)
            {
                LogNoAnswer(ex);
                return UpdateCheckResult.NoAnswer;
            }

            _waiting = null;
            if (version == null) return UpdateCheckResult.None;
            // Not saved here: the open Settings window may be trying out values that are not saved yet.
            settings.OfferedUpdate = version;
            show();
            return UpdateCheckResult.Found;
        }

        /// <summary>Asks once when the daily check and the user want to know at the same time.</summary>
        private async Task<string?> AskStoreAsync(DateTime utcNow)
        {
            var running = _running ??= findUpdate();
            try
            {
                string? version = await running;
                settings.LastUpdateCheckUtc = utcNow;
                return version;
            }
            finally { if (_running == running) _running = null; }
        }

        private static void LogNoAnswer(Exception ex) =>
            DebugLog.Info("Update", $"The Store gave no answer (0x{ex.HResult:X8}): {ex.Message}");

        private bool IsDue(DateTime utcNow)
        {
            if (utcNow < _retryAt && _retryAt - utcNow <= RetryInterval) return false;
            // A time in the future means that the clock was wrong then.
            return settings.LastUpdateCheckUtc is not { } last || last > utcNow || utcNow - last >= CheckInterval;
        }
    }

    /// <summary>HotCPU in the Microsoft Store.</summary>
    internal static class StoreUpdates
    {
        private const string ProductPage = "ms-windows-store://pdp/?ProductId=9N4RGS8PMT7S";
        private static readonly TimeSpan Timeout = TimeSpan.FromMinutes(2);

        /// <summary>
        /// Something that identifies the newer version Windows would install now, or null when
        /// there is none. Throws when the Store does not answer.
        /// </summary>
        public static Task<string?> FindAsync() => Task.Run(async () =>
        {
            var installed = Package.Current.Id; // Throws for a copy without a package, which the Store knows nothing about.
            var updates = await StoreContext.GetDefault().GetAppAndOptionalStorePackageUpdatesAsync().AsTask().WaitAsync(Timeout);
            var update = updates.FirstOrDefault(u => u.Package.Id.FamilyName == installed.FamilyName);
            return update == null ? null : Describe(ToVersion(update.Package.Id.Version), ToVersion(installed.Version));
        });

        /// <summary>
        /// The documentation leaves open whether the Store names the new or the installed version.
        /// With the installed one, the window comes once for each version that is installed.
        /// </summary>
        internal static string Describe(Version reported, Version installed) =>
            reported > installed ? reported.ToString() : $"after {installed}";

        private static Version ToVersion(PackageVersion v) => new(v.Major, v.Minor, v.Build, v.Revision);

        /// <summary>Opens the page of HotCPU, where the Store shows its Update button.</summary>
        public static void OpenProductPage()
        {
            // Explorer opens it without Administrator rights when HotCPU itself has them.
            foreach (var (file, arguments) in new[] { (ProductPage, ""), ("explorer.exe", $"\"{ProductPage}\"") })
            {
                try
                {
                    System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(file, arguments) { UseShellExecute = true })?.Dispose();
                    return;
                }
                catch (Exception ex)
                {
                    DebugLog.Error("Update", $"Opening the Store with {file} failed", ex);
                }
            }
        }
    }
}
