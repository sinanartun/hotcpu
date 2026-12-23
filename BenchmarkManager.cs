using HotCPU.Localization;
using System;
using HotCPU.Helpers;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>
    /// Locates, launches, and tracks the Rust HotCPU benchmark executable.
    /// While a benchmark is active, captures live CPU temperature &amp; power
    /// peaks from <see cref="TemperatureService"/>, persists run history, and
    /// notifies UI listeners as soon as each race finishes.
    /// </summary>
    internal static class BenchmarkManager
    {
        private const string BenchmarkDirName = "benchmark";
        private const string BenchmarkExeName = "hotcpu-benchmark.exe";

        private static readonly object _runLock = new();
        private static Process? _activeProcess;

        /// <summary>True while a benchmark window launched by HotCPU is open.</summary>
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

        /// <summary>Raised when the benchmark window opens (true) or closes (false).</summary>
        public static event Action<bool>? RunStateChanged;

        /// <summary>Raised after each finished run, once its result has been recorded.</summary>
        public static event Action<BenchmarkRunEntry>? RunCompleted;

        public static bool IsAvailable() => !string.IsNullOrEmpty(FindBenchmarkExecutable());

        /// <summary>
        /// JSON file written by the Rust benchmark after each race.
        /// </summary>
        public static string LastResultsPath => Path.Combine(
            BenchmarkHistoryStore.DataFolder,
            "benchmark-last-result.json");

        /// <summary>
        /// Written by HotCPU after each race: the peak temperature and power of
        /// that run, which the benchmark window adds to its upload.
        /// </summary>
        public static string LastThermalsPath => Path.Combine(
            Path.GetDirectoryName(LastResultsPath)!, "benchmark-last-thermals.json");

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
                    RtlLayout.ShowMessage(
                        LocalizationService.GetString("Bench_NotFound") + "\n\n" +
                        "cd benchmark\n" +
                        "cargo build --release\n" +
                        "target\\release\\hotcpu-benchmark.exe \u2192 benchmark\\",
                        LocalizationService.GetString("Bench_NotFound_Title"),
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

                // Ready long before the first race ends, which is when the window shows them.
                _ = Task.Run(BenchmarkHardware.WriteFile);

                _ = Task.Run(() =>
                {
                    // One window can run the test several times, so results are
                    // picked up while it is open, not when it closes.
                    bool exited = false;
                    while (!exited)
                    {
                        try { exited = process.WaitForExit(500); }
                        catch { exited = true; }

                        var completed = TryRecordNewResult(LastResultsPath, LastThermalsPath, thermalRecorder, ref previousWriteUtc);
                        if (completed != null)
                        {
                            try { RunCompleted?.Invoke(completed); } catch { }
                        }
                    }

                    if (temperatureService != null && tempHandler != null)
                        temperatureService.TemperatureChanged -= tempHandler;

                    lock (_runLock)
                    {
                        if (ReferenceEquals(_activeProcess, process))
                            _activeProcess = null;
                    }
                    try { process.Dispose(); } catch { }
                    try { RunStateChanged?.Invoke(false); } catch { }
                });

                try { RunStateChanged?.Invoke(true); } catch { }
                return true;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", "Failed to start benchmark", ex);
                RtlLayout.ShowMessage(
                    LocalizationService.Format("Bench_StartFailed", ex.Message),
                    "HotCPU Benchmark",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error);
                return false;
            }
        }

        /// <summary>
        /// Records the result file if it changed since <paramref name="lastWriteUtc"/>,
        /// with the temperatures and power measured during that run.
        /// </summary>
        internal static BenchmarkRunEntry? TryRecordNewResult(
            string resultPath,
            string thermalsPath,
            BenchmarkThermalRecorder recorder,
            ref DateTime lastWriteUtc,
            string? historyPath = null)
        {
            try
            {
                if (!File.Exists(resultPath)) return null;
                DateTime writeUtc = File.GetLastWriteTimeUtc(resultPath);
                if (writeUtc <= lastWriteUtc) return null;
                lastWriteUtc = writeUtc;

                var result = BenchmarkHistoryStore.TryLoadLastResult(resultPath);
                if (result == null) return null;

                var entry = new BenchmarkRunEntry(result, recorder.BuildSnapshot(result));
                WriteThermals(thermalsPath, entry);
                BenchmarkHistoryStore.RecordRun(entry, historyPath);
                return entry;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", "Failed to process completed benchmark result", ex);
                return null;
            }
        }

        private static void WriteThermals(string path, BenchmarkRunEntry entry)
        {
            static double? Positive(double? v) => v > 0 ? v : null;
            string json = JsonSerializer.Serialize(new
            {
                finishedAtUtc = entry.Result.FinishedAtUtc,
                peakTempC = Positive(entry.Thermals?.PeakCpuTempC),
                peakPowerW = Positive(entry.Thermals?.PeakCpuPowerW),
            });
            // Renamed into place, so the benchmark never reads half a file.
            string tmp = path + ".tmp";
            File.WriteAllText(tmp, json);
            File.Move(tmp, path, overwrite: true);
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
                "--thermals", LastThermalsPath,
                "--hardware", BenchmarkHardware.FilePath,
                "--upload-url", uploadUrl,
                "--machine-id", machineId,
                "--lang", LocalizationService.ResourceCultureCode,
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
