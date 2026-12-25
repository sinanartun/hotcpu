using System;
using System.Globalization;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using HotCPU.Localization;

namespace HotCPU
{
    internal static class Program
    {
        private static Mutex? _mutex;

        /// <summary>Passed by the app when it relaunches itself (e.g. after a language change).</summary>
        internal const string RestartedArg = "--restarted";

        /// <summary>Suppresses startup auto-elevation (prevents elevation loops and allows manual non-admin launch).</summary>
        internal const string NoElevateArg = "--no-elevate";

        /// <summary>Starts this executable as the GPU worker (see <see cref="GpuSensorProcess"/>).</summary>
        internal const string GpuWorkerArg = "--gpu-worker";

        /// <summary>
        /// Continues the CPU temperature setup after the restart as Administrator. The user has
        /// already chosen Install, so the driver is installed right away (see <see cref="DriverSetup"/>).
        /// </summary>
        internal const string SetupDriverArg = "--setup-driver";

        /// <summary>Like <see cref="SetupDriverArg"/>, but also when the driver seems to be ready.</summary>
        internal const string ReinstallDriverArg = "--reinstall-driver";

        [STAThread]
        static void Main(string[] args)
        {
            if (args != null && args.Contains(GpuWorkerArg))
            {
                GpuSensorWorker.Run();
                return;
            }

            // Check for sensor report argument
            if (args != null && args.Length > 0 && args.Contains("--report-sensors"))
            {
                GenerateSensorReport();
                return;
            }

            // Local\ keeps the single-instance mutex per user session. A bare
            // name can collide across sessions / elevation boundaries and throw
            // on some multi-user / Terminal Server machines.
            const string mutexName = @"Local\HotCPU_SingleInstance_Mutex";
            bool createdNew;
            try
            {
                _mutex = new Mutex(true, mutexName, out createdNew);
            }
            catch (Exception ex)
            {
                // Mutex creation failure must not prevent the app from starting.
                HandleException(ex, "Mutex");
                createdNew = true;
                _mutex = null;
            }

            // After "Restart now" (language change) the old instance may still be
            // shutting down and holding the mutex. Wait for it briefly instead of
            // reporting "already running" and quitting.
            if (!createdNew && _mutex != null && args != null && args.Contains(RestartedArg))
            {
                try
                {
                    createdNew = _mutex.WaitOne(TimeSpan.FromSeconds(15));
                }
                catch (AbandonedMutexException)
                {
                    // Previous instance exited without releasing: we own it now.
                    createdNew = true;
                }
            }

            if (!createdNew)
            {
                RtlLayout.ShowMessage(
                    LocalizationService.GetString("App_AlreadyRunning"),
                    "HotCPU",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Information);
                return;
            }

            AppSettings settings = AppSettings.Load();
            ApplyCulture(settings);
            TemperatureFormat.Apply(settings);

            // Global Exception Handling — managed exceptions only. Native AVs
            // from LibreHardwareMonitor / NvAPI still tear down the process,
            // which is why those libraries are also hardened separately.
            Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
            HandleUiExceptions();
            AppDomain.CurrentDomain.UnhandledException += (s, e) => HandleException(e.ExceptionObject as Exception, "AppDomain");
            TaskScheduler.UnobservedTaskException += (s, e) =>
            {
                HandleException(e.Exception, "Task");
                e.SetObserved();
            };

            try
            {
                // If PawnIO is installed & running but requires Administrator
                // access, prompt UAC right at startup before showing the splash
                // or tray icon. Falls back gracefully if the user cancels UAC.
                if (TryAutoElevateAtStartup(args, settings))
                    return;

                ApplicationConfiguration.Initialize();
                var setup = GetDriverSetupMode(args, CpuDriverHelper.IsRunningAsAdministrator());
                try
                {
                    // Someone in the middle of the setup is waiting for its window.
                    if (setup == DriverSetupMode.WhenNeeded) Application.Run(new SplashForm());
                }
                catch (Exception ex)
                {
                    // Splash is cosmetic; never block the tray app from starting.
                    HandleException(ex, "Splash");
                }

                // Dispose the context on every exit path (menu Exit, Application.Exit
                // from Settings' restart, session end) so tray icons and the
                // LHM / NvAPI handles are always released.
                HandleUiExceptions();
                using var context = new TrayApplicationContext(settings, setup);
                Application.Run(context);
            }
            catch (Exception ex)
            {
                HandleException(ex, "Main");
                try
                {
                    RtlLayout.ShowMessage(
                        LocalizationService.Format("App_StartFailed", "%LOCALAPPDATA%\\HotCPU\\fatal_error.log"),
                        "HotCPU",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Error);
                }
                catch { /* ignore */ }
            }
            finally
            {
                try
                {
                    if (_mutex != null)
                    {
                        try { _mutex.ReleaseMutex(); } catch { /* abandoned / not owned */ }
                        _mutex.Dispose();
                    }
                }
                catch { /* ignore */ }
            }
        }

        /// <summary>
        /// Logs exceptions of this thread's windows instead of showing the .NET error window.
        /// Windows Forms forgets the handler when a message loop ends, so call this before each
        /// <see cref="Application.Run(ApplicationContext)"/>.
        /// </summary>
        internal static void HandleUiExceptions(Action<Exception, string>? handle = null) =>
            Application.ThreadException += (s, e) => (handle ?? HandleException)(e.Exception, "UI Thread");

        /// <summary>
        /// Without Administrator rights the arguments mean nothing: the approval in Windows is what
        /// shows that the user wants the driver.
        /// </summary>
        internal static DriverSetupMode GetDriverSetupMode(string[]? args, bool isAdmin)
        {
            if (args == null || !isAdmin) return DriverSetupMode.WhenNeeded;
            if (args.Contains(ReinstallDriverArg)) return DriverSetupMode.Reinstall;
            return args.Contains(SetupDriverArg) ? DriverSetupMode.Continue : DriverSetupMode.WhenNeeded;
        }

        internal static bool ShouldAutoElevateAtStartup(
            string[]? args,
            bool isAdmin,
            PawnIoDriverState driverState,
            bool autoElevateEnabled = true,
            bool launchedAtLogon = false)
        {
            if (isAdmin) return false;
            if (driverState != PawnIoDriverState.AccessDenied) return false;
            if (args != null && args.Contains(NoElevateArg)) return false;
            // The user declined before: don't nag on every launch.
            if (!autoElevateEnabled) return false;
            // Never put a UAC prompt in front of the user at logon. The tray
            // menu still offers "Restart as Administrator".
            if (launchedAtLogon) return false;
            return true;
        }

        /// <summary>
        /// True when Windows started this packaged app through its startup task
        /// (at sign-in). Returns false when unpackaged or on any API failure.
        /// </summary>
        internal static bool IsLaunchedByStartupTask()
        {
            try
            {
                var activation = Windows.ApplicationModel.AppInstance.GetActivatedEventArgs();
                return activation?.Kind == Windows.ApplicationModel.Activation.ActivationKind.StartupTask;
            }
            catch
            {
                return false;
            }
        }

        private static bool TryAutoElevateAtStartup(string[]? args, AppSettings settings)
        {
            bool isAdmin = CpuDriverHelper.IsRunningAsAdministrator();
            if (isAdmin) return false;
            var driverState = CpuDriverHelper.GetPawnIoDriverState();
            if (driverState != PawnIoDriverState.AccessDenied) return false;

            if (!ShouldAutoElevateAtStartup(args, isAdmin, driverState,
                    settings.AutoElevateAtStartup, IsLaunchedByStartupTask()))
                return false;

            try
            {
                var exe = Environment.ProcessPath;
                if (string.IsNullOrEmpty(exe))
                    exe = Application.ExecutablePath;

                var psi = new System.Diagnostics.ProcessStartInfo
                {
                    FileName = exe,
                    Arguments = $"{RestartedArg} {NoElevateArg}",
                    UseShellExecute = true,
                    Verb = "runas",
                };

                DebugLog.Info("App", "Auto-elevating at startup because PawnIO requires Administrator access");
                var proc = System.Diagnostics.Process.Start(psi);
                return proc != null;
            }
            catch (System.ComponentModel.Win32Exception ex) when (unchecked((uint)ex.NativeErrorCode) == 0x800704C7u || ex.NativeErrorCode == 1223)
            {
                DebugLog.Info("App", "Startup auto-elevation cancelled by user; continuing without admin and not asking again");
                try
                {
                    settings.AutoElevateAtStartup = false;
                    settings.Save();
                }
                catch (Exception saveEx)
                {
                    DebugLog.Error("App", "Could not save AutoElevateAtStartup", saveEx);
                }
                return false;
            }
            catch (Exception ex)
            {
                DebugLog.Error("App", "Startup auto-elevation failed; continuing without admin", ex);
                return false;
            }
        }

        private static void GenerateSensorReport()
        {
            try 
            {
                var settings = AppSettings.Load();
                using var tempService = new TemperatureService(settings);
                // Opens LibreHardwareMonitor and takes one reading; the poll
                // timer it starts is stopped again by Dispose.
                tempService.Start();
                tempService.Stop();

                string report = tempService.GetFullHardwareReport();
                File.WriteAllText(Path.Combine(GetUserDataDirectory(), "sensor_report.txt"), report);
            }
            catch (Exception ex)
            {
                try
                {
                    File.WriteAllText(Path.Combine(GetUserDataDirectory(), "sensor_error.txt"), ex.ToString());
                }
                catch { /* nowhere left to report */ }
            }
        }

        /// <summary>
        /// %LOCALAPPDATA%\HotCPU. The install folder is read-only under MSIX, so
        /// anything the app writes goes here.
        /// </summary>
        private static string GetUserDataDirectory()
        {
            string dir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "HotCPU");
            Directory.CreateDirectory(dir);
            return dir;
        }

        private static void ApplyCulture(AppSettings settings)
        {
            var fallback = CultureInfo.CurrentUICulture;
            var cultureName = string.IsNullOrWhiteSpace(settings.Language)
                ? fallback.Name
                : settings.Language;

            try
            {
                var culture = CultureInfo.GetCultureInfo(cultureName);
                CultureInfo.CurrentCulture = culture;
                CultureInfo.CurrentUICulture = culture;
                CultureInfo.DefaultThreadCurrentCulture = culture;
                CultureInfo.DefaultThreadCurrentUICulture = culture;
                LocalizationService.SetCulture(culture);
            }
            catch (CultureNotFoundException)
            {
                LocalizationService.SetCulture(fallback);
            }
        }

        private static void HandleException(Exception? ex, string source)
        {
            if (ex == null) return;
            try
            {
                // MSIX install directories are read-only for Store packages, so
                // BaseDirectory writes always fail there. Prefer LocalAppData.
                string path = Path.Combine(GetUserDataDirectory(), "fatal_error.log");

                // Rotate at ~1 MB so a crash loop can't grow the file forever.
                if (File.Exists(path) && new FileInfo(path).Length > 1_048_576)
                {
                    string rotated = path + ".1";
                    try { File.Delete(rotated); } catch { }
                    try { File.Move(path, rotated); } catch { }
                }

                string message = $"[{DateTime.Now}] [{source}] Critical Error: {ex}\n\n";
                File.AppendAllText(path, message);
                DebugLog.Error("Fatal", $"{source}: {ex.Message}", ex);
            }
            catch 
            {
                // Last resort: failsafe
            }
        }
    }

    internal enum DriverSetupMode
    {
        /// <summary>A normal start: the setup only offers itself when there is no CPU temperature.</summary>
        WhenNeeded,
        /// <summary>The user chose Install before the restart as Administrator.</summary>
        Continue,
        Reinstall,
    }

    /// <summary>
    /// Application context that manages the tray icon without a main window.
    /// </summary>
    internal class TrayApplicationContext : ApplicationContext
    {
        private readonly AppSettings _settings;
        private readonly TemperatureService _temperatureService;
        private readonly LoggerService _loggerService;
        private readonly TrayIconManager _trayIconManager;
        private Task? _sensorStart;

        public TrayApplicationContext(AppSettings settings, DriverSetupMode setup)
        {
            _settings = settings;
            TemperatureService? temperatureService = null;
            LoggerService? loggerService = null;
            try
            {
                temperatureService = new TemperatureService(_settings, HardwareCrashGuard.CreateDefault(), new GpuSensorProcess());
                loggerService = new LoggerService(temperatureService, _settings);
                _trayIconManager = new TrayIconManager(temperatureService, loggerService, _settings, ExitApplication, StartSensorsAsync);
                _temperatureService = temperatureService;
                _loggerService = loggerService;
                Microsoft.Win32.SystemEvents.SessionEnded += OnSessionEnded;
                // The setup installs the driver first and then starts the sensors itself.
                if (setup == DriverSetupMode.WhenNeeded) StartSensorsAsync();
                else _trayIconManager.ContinueDriverSetup(reinstall: setup == DriverSetupMode.Reinstall);
            }
            catch (Exception ex)
            {
                DebugLog.Error("App", "TrayApplicationContext init failed", ex);
                // Release whatever was already created (NvAPI, LHM, timers)
                // before rethrowing; Dispose is never called on a context
                // whose constructor threw.
                try { _trayIconManager?.Dispose(); } catch { }
                try { loggerService?.Dispose(); } catch { }
                try { temperatureService?.Dispose(); } catch { }
                // Re-throw so Program.Main can show a user-visible error and log it.
                // Leaving a half-constructed context running would only crash later.
                throw;
            }
        }

        /// <summary>
        /// Opening LibreHardwareMonitor can take several seconds (driver and SMART probing). Doing
        /// it on the UI thread before the message loop runs made Windows report HotCPU as not
        /// responding. The tray shows "--" until the first reading.
        /// </summary>
        private Task StartSensorsAsync() => _sensorStart ??= Task.Run(() =>
        {
            try { _temperatureService.Start(); }
            catch (Exception ex) { DebugLog.Error("App", "Temperature service start failed", ex); }
        });

        private void OnSessionEnded(object? sender, Microsoft.Win32.SessionEndedEventArgs e) =>
            _temperatureService.PrepareForShutdown();

        private void ExitApplication()
        {
            DebugLog.Info("App", "ExitApplication: disposing services and calling Application.Exit");
            try { _trayIconManager.Dispose(); } catch (Exception ex) { DebugLog.Error("App", "tray dispose failed", ex); }
            try { _loggerService.Dispose(); } catch (Exception ex) { DebugLog.Error("App", "logger dispose failed", ex); }
            try { _temperatureService.Dispose(); } catch (Exception ex) { DebugLog.Error("App", "temp service dispose failed", ex); }
            Application.Exit();
            DebugLog.Info("App", "Application.Exit returned");
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                Microsoft.Win32.SystemEvents.SessionEnded -= OnSessionEnded;
                _trayIconManager?.Dispose();
                _loggerService?.Dispose();
                _temperatureService?.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
