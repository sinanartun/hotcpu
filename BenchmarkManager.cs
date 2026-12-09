using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>
    /// Locates and launches the Rust HotCPU benchmark executable, passing
    /// upload URL / display name / version so results can later go to a remote site.
    /// </summary>
    internal static class BenchmarkManager
    {
        private const string BenchmarkDirName = "benchmark";
        private const string BenchmarkExeName = "hotcpu-benchmark.exe";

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
        /// Launch the Rust GUI benchmark. Returns false if the binary is missing.
        /// </summary>
        public static bool RunBenchmark(AppSettings settings)
        {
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

                var psi = new ProcessStartInfo
                {
                    FileName = benchmarkPath,
                    WorkingDirectory = Path.GetDirectoryName(benchmarkPath) ?? AppContext.BaseDirectory,
                    // Direct CreateProcess so ArgumentList does the Windows
                    // command-line escaping; the GUI still gets the user's desktop.
                    UseShellExecute = false,
                };
                // ArgumentList escapes each value correctly, so a display name
                // with quotes or trailing backslashes can't inject extra flags.
                foreach (var arg in BuildArgList(settings))
                    psi.ArgumentList.Add(arg);

                DebugLog.Info("Benchmark", $"Starting {benchmarkPath} {BuildArgs(settings)}");
                Process.Start(psi);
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
        internal static System.Collections.Generic.List<string> BuildArgList(AppSettings settings)
        {
            // Results land in %LOCALAPPDATA%\HotCPU\ so MSIX can write them.
            string output = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "HotCPU",
                "benchmark-last-result.json");

            string version = Assembly.GetExecutingAssembly().GetName().Version?.ToString() ?? "0.0.0";
            var parts = new System.Collections.Generic.List<string>
            {
                "--app-version", version,
                "--output", output,
            };

            string uploadUrl = (settings.BenchmarkUploadUrl ?? string.Empty).Trim();
            if (!string.IsNullOrEmpty(uploadUrl))
            {
                parts.Add("--upload-url");
                parts.Add(uploadUrl);
            }

            string displayName = (settings.BenchmarkDisplayName ?? string.Empty).Trim();
            if (!string.IsNullOrEmpty(displayName))
            {
                parts.Add("--display-name");
                parts.Add(displayName);
            }

            return parts;
        }

        private static string Quote(string value)
        {
            if (string.IsNullOrEmpty(value)) return "\"\"";
            // Escape embedded quotes for Windows command line.
            return "\"" + value.Replace("\"", "\\\"") + "\"";
        }
    }
}
