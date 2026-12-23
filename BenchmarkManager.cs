using System;
using HotCPU.Helpers;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>
    /// Locates, launches, and tracks the Rust HotCPU benchmark executable.
    /// While a benchmark is active, captures live CPU temperature &amp; power
    /// peaks from <see cref="TemperatureService"/>, persists run history, and
    /// notifies UI listeners automatically when the race finishes.
    /// </summary>
    internal static class BenchmarkManager
    {
        private const string BenchmarkDirName = "benchmark";
        private const string BenchmarkExeName = "hotcpu-benchmark.exe";

        private static readonly object _runLock = new();
        private static Process? _activeProcess;

        /// <summary>True while a benchmark process launched by HotCPU is still running.</summary>
        public static bool IsRunning
        {
            get
            {
                lock (_runLock)
                {
                    if (_activeProcess == null) return false;
                    try { return !_activeProcess.HasExited; }
                    catch { return false; }
                }
            }
        }

        /// <summary>Raised when a benchmark starts (true) or finishes (false).</summary>
        public static event Action<bool>? RunStateChanged;

        /// <summary>Raised after the benchmark process exits and any new result has been recorded.</summary>
        public static event Action<BenchmarkRunEntry?>? RunCompleted;

        public static bool IsAvailable() => !string.IsNullOrEmpty(FindBenchmarkExecutable());

        /// <summary>
        /// JSON file written by the Rust benchmark after each race.
        /// </summary>
        public static string LastResultsPath => Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "HotCPU",
            "benchmark-last-result.json");

        public static string? FindBenchmarkExecutable()
        {
            string appDir = AppContext.BaseDirectory;
            // 1. Packaged / published layout: <app>/benchmark/hotcpu-benchmark.exe
            string localPath = Path.Combine(appDir, BenchmarkDirName, BenchmarkExeName);
            if (File.Exists(localPath)) return localPath;

            // 1b. Same folder as HotCPU.exe (simple drop-in)
            string besideExe = Path.Combine(appDir, BenchmarkExeName);
            if (File.Exists(besideExe)) return besideExe;

            // 2. Dev: walk up to solution root and look at cargo targets
            DirectoryInfo? dir = new DirectoryInfo(appDir);
            for (int i = 0; i < 6 && dir != null; i++)
            {
                string releasePath = Path.Combine(dir.FullName, BenchmarkDirName, "target", "release", BenchmarkExeName);
                if (File.Exists(releasePath)) return releasePath;

                string debugPath = Path.Combine(dir.FullName, BenchmarkDirName, "target", "debug", BenchmarkExeName);
                if (File.Exists(debugPath)) return debugPath;

                // Also allow a prebuilt binary committed under benchmark/
                string prebuilt = Path.Combine(dir.FullName, BenchmarkDirName, BenchmarkExeName);
                if (File.Exists(prebuilt)) return prebuilt;

                dir = dir.Parent;
            }

            return null;
        }

        /// <summary>
        /// Loads run history and ensures the latest <c>benchmark-last-result.json</c>
        /// (even if run externally) is reflected at the top of the list.
        /// </summary>
        public static List<BenchmarkRunEntry> SyncAndLoadHistory()
        {
            var last = BenchmarkHistoryStore.TryLoadLastResult(LastResultsPath);
            if (last != null)
            {
                return BenchmarkHistoryStore.RecordRun(new BenchmarkRunEntry(last));
            }
            return BenchmarkHistoryStore.LoadHistory();
        }

        /// <summary>
        /// Launch the Rust GUI benchmark. Returns false if the binary is missing
        /// or a benchmark is already running.
        /// </summary>
        public static bool RunBenchmark(AppSettings settings, TemperatureService? temperatureService = null)
        {
            lock (_runLock)
            {
                if (_activeProcess != null)
                {
                    try
                    {
                        if (!_activeProcess.HasExited)
                        {
                            DebugLog.Info("Benchmark", "Benchmark already running; ignoring duplicate launch.");
                            return false;
                        }
                    }
                    catch { /* disposed/exited */ }
                    _activeProcess = null;
                }
            }

            try
            {
                string? benchmarkPath = FindBenchmarkExecutable();
                if (string.IsNullOrEmpty(benchmarkPath))
                {
                    MessageBox.Show(
                        "The HotCPU benchmark (Rust) was not found.\n\n" +
                        "Build it with:\n" +
                        "  cd benchmark\n" +
                        "  cargo build --release\n\n" +
                        "Then copy target\\release\\hotcpu-benchmark.exe into the app's benchmark\\ folder.",
                        "Benchmark Not Found",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Warning);
                    return false;
                }

                DateTime previousWriteUtc = File.Exists(LastResultsPath)
                    ? File.GetLastWriteTimeUtc(LastResultsPath)
                    : DateTime.MinValue;

                var psi = new ProcessStartInfo
                {
                    FileName = benchmarkPath,
                    WorkingDirectory = Path.GetDirectoryName(benchmarkPath) ?? AppContext.BaseDirectory,
                    UseShellExecute = false,
                    CreateNoWindow = true,
                };
                foreach (var arg in BuildArgList(settings))
                    psi.ArgumentList.Add(arg);

                DebugLog.Info("Benchmark", $"Starting {benchmarkPath} {BuildArgs(settings)}");
                var process = Process.Start(psi);
                if (process == null)
                    return false;

                var thermalRecorder = new BenchmarkThermalRecorder();
                Action<TemperatureReading>? tempHandler = null;
                if (temperatureService != null)
                {
                    thermalRecorder.Record(temperatureService.CurrentReading);
                    tempHandler = r => thermalRecorder.Record(r);
                    temperatureService.TemperatureChanged += tempHandler;
                }

                lock (_runLock)
                {
                    _activeProcess = process;
                }

                process.EnableRaisingEvents = true;
                process.Exited += (_, _) =>
                {
                    if (temperatureService != null && tempHandler != null)
                        temperatureService.TemperatureChanged -= tempHandler;

                    lock (_runLock)
                    {
                        if (ReferenceEquals(_activeProcess, process))
                            _activeProcess = null;
                    }
                    try { process.Dispose(); } catch { }

                    BenchmarkRunEntry? completedEntry = null;
                    try
                    {
                        if (File.Exists(LastResultsPath) && File.GetLastWriteTimeUtc(LastResultsPath) > previousWriteUtc)
                        {
                            var result = BenchmarkHistoryStore.TryLoadLastResult(LastResultsPath);
                            if (result != null)
                            {
                                completedEntry = new BenchmarkRunEntry(result, thermalRecorder.BuildSnapshot());
                                BenchmarkHistoryStore.RecordRun(completedEntry);
                            }
                        }
                    }
                    catch (Exception ex)
                    {
                        DebugLog.Error("Benchmark", "Failed to process completed benchmark result", ex);
                    }

                    try { RunStateChanged?.Invoke(false); } catch { }
                    try { RunCompleted?.Invoke(completedEntry); } catch { }
                };

                try { RunStateChanged?.Invoke(true); } catch { }
                return true;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", "Failed to start benchmark", ex);
                MessageBox.Show(
                    $"Failed to start benchmark:\n{ex.Message}",
                    "HotCPU Benchmark",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error);
                return false;
            }
        }

        /// <summary>Human-readable command line, for logging only.</summary>
        internal static string BuildArgs(AppSettings settings) =>
            string.Join(' ', BuildArgList(settings).Select(Quote));

        /// <summary>The benchmark's arguments, one value per element (unquoted).</summary>
        internal static List<string> BuildArgList(AppSettings settings)
        {
            string output = LastResultsPath;
            string version = Assembly.GetExecutingAssembly().GetName().Version?.ToString() ?? "0.0.0";
            string uploadUrl = BenchmarkLeaderboardClient.ResolveApiUrl(settings);
            string machineId = HardwareIdentity.GetMachineHardwareId();

            var parts = new List<string>
            {
                "--app-version", version,
                "--output", output,
                "--upload-url", uploadUrl,
                "--machine-id", machineId,
                "--theme", BuildThemeArg(ThemeHelper.GetTheme(settings)),
            };

            string displayName = (settings.BenchmarkDisplayName ?? string.Empty).Trim();
            if (!string.IsNullOrEmpty(displayName))
            {
                parts.Add("--display-name");
                parts.Add(displayName);
            }

            return parts;
        }

        /// <summary>The palette of the selected theme, so the benchmark window matches HotCPU.</summary>
        internal static string BuildThemeArg(AppTheme t)
        {
            static string Hex(System.Drawing.Color c) => $"{c.R:X2}{c.G:X2}{c.B:X2}";
            return $"dark={(t.IsDark ? 1 : 0)},background={Hex(t.Background)},header={Hex(t.Header)}," +
                   $"panel={Hex(t.NavBackground)},card={Hex(t.Surface)},track={Hex(t.ChartBackground)}," +
                   $"border={Hex(t.Border)},text={Hex(t.Text)},muted={Hex(t.DimText)},accent={Hex(t.Accent)}," +
                   $"hot={Hex(t.TempChart)},info={Hex(t.ClockChart)},good={Hex(t.LoadChart)},warning={Hex(t.WarningText)}";
        }

        private static string Quote(string value)
        {
            if (string.IsNullOrEmpty(value)) return "\"\"";
            return "\"" + value.Replace("\"", "\\\"") + "\"";
        }
    }
}
