using HotCPU.Localization;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace HotCPU
{
    /// <summary>Stage scores of runs made with the retired 4-stage suite (kept so saved history stays intact).</summary>
    internal sealed record BenchmarkSubScores
    {
        [JsonPropertyName("raytrace")] public double Raytrace { get; init; }
        [JsonPropertyName("singleCore")] public double SingleCore { get; init; }
        [JsonPropertyName("aiMatrix")] public double AiMatrix { get; init; }
        [JsonPropertyName("integerCache")] public double IntegerCache { get; init; }
    }

    /// <summary>
    /// Typed representation of the JSON payload written by <c>hotcpu-benchmark.exe</c>.
    /// </summary>
    internal sealed record BenchmarkResult
    {
        [JsonPropertyName("schemaVersion")] public int SchemaVersion { get; init; }
        [JsonPropertyName("benchmarkKind")] public string BenchmarkKind { get; init; } = "";
        [JsonPropertyName("appVersion")] public string AppVersion { get; init; } = "";
        [JsonPropertyName("score")] public double Score { get; init; }
        [JsonPropertyName("scoreUnit")] public string ScoreUnit { get; init; } = "kApollo";
        [JsonPropertyName("baselineDevice")] public string BaselineDevice { get; init; } = "Apollo Moon Computer";
        [JsonPropertyName("baselineSamples")] public long BaselineSamples { get; init; }
        [JsonPropertyName("durationMs")] public long DurationMs { get; init; }
        [JsonPropertyName("durationSecs")] public double DurationSecs { get; init; }
        [JsonPropertyName("targetDurationSecs")] public long TargetDurationSecs { get; init; }
        [JsonPropertyName("pixels")] public long Pixels { get; init; }
        [JsonPropertyName("samples")] public long Samples { get; init; }
        [JsonPropertyName("samplesPerPixel")] public int SamplesPerPixel { get; init; }
        [JsonPropertyName("logicalProcessors")] public int LogicalProcessors { get; init; }
        [JsonPropertyName("physicalCores")] public int PhysicalCores { get; init; }
        [JsonPropertyName("totalMemoryMb")] public long TotalMemoryMb { get; init; }
        [JsonPropertyName("cpuName")] public string CpuName { get; init; } = "";
        [JsonPropertyName("cpuVendor")] public string CpuVendor { get; init; } = "";
        [JsonPropertyName("cpuFrequencyMhz")] public long CpuFrequencyMhz { get; init; }
        [JsonPropertyName("osName")] public string OsName { get; init; } = "";
        [JsonPropertyName("osVersion")] public string OsVersion { get; init; } = "";
        [JsonPropertyName("arch")] public string Arch { get; init; } = "";
        [JsonPropertyName("displayName")] public string? DisplayName { get; init; }
        [JsonPropertyName("machineIdHash")] public string MachineIdHash { get; init; } = "";
        [JsonPropertyName("startedAtUtc")] public string StartedAtUtc { get; init; } = "";
        [JsonPropertyName("finishedAtUtc")] public string FinishedAtUtc { get; init; } = "";
        [JsonPropertyName("subScores")] public BenchmarkSubScores? SubScores { get; init; }

        public string BaselineName => "Apollo Moon Computer";

        public string FormatScore() => FormatScore(Score);

        /// <summary>
        /// A score as the whole number of Apollo Moon Computers: 178.11 is "178,110".
        /// Keep the separators in step with <c>whole_number</c> in benchmark/src/i18n.rs.
        /// </summary>
        public static string FormatScore(double score) => FormatScore(score, LocalizationService.CurrentCulture);

        internal static string FormatScore(double score, CultureInfo culture)
        {
            string separator = culture.TwoLetterISOLanguageName switch
            {
                "de" or "es" or "id" or "it" or "nl" or "pt" or "tr" or "vi" => ".",
                "cs" or "fr" or "pl" or "ru" or "sv" or "uk" => "\u00A0",
                _ => ",",
            };
            return Math.Round(Math.Max(0, score) * 1000).ToString("#,0", CultureInfo.InvariantCulture).Replace(",", separator);
        }

        public string GetPowerTier() => Score switch
        {
            < 1.5 => "Compact Device",
            < 8.0 => "Everyday Laptop",
            < 25.0 => "Mainstream Desktop",
            < 60.0 => "High-End Desktop",
            < 150.0 => "Workstation Class",
            _ => "Extreme Multi-Core",
        };

        /// <summary>The power tier in the app's language.</summary>
        public string GetLocalizedPowerTier() => LocalizationService.GetString(Score switch
        {
            < 1.5 => "Bench_Tier1",
            < 8.0 => "Bench_Tier2",
            < 25.0 => "Bench_Tier3",
            < 60.0 => "Bench_Tier4",
            < 150.0 => "Bench_Tier5",
            _ => "Bench_Tier6",
        });

        public string GetHeadlineSummary() => LocalizationService.Format("Bench_Headline", FormatScore());

        public string FormatClipboardSummary(BenchmarkThermalSnapshot? thermals = null)
        {
            static string S(string key) => LocalizationService.GetString(key);
            var lines = new List<string>
            {
                $"HotCPU Benchmark — {FormatScore()} {S("Bench_Apollo")} ({GetLocalizedPowerTier()})",
                $"CPU: {CpuName} ({PhysicalCores}C/{LogicalProcessors}T)",
                $"{S("Bench_Duration")}: {DurationSecs.ToString("0.0", CultureInfo.InvariantCulture)}s · {S("Bench_SampleCount")}: {Samples:N0}",
            };

            if (thermals != null && thermals.SampleCount > 0)
            {
                string thermalLine = $"{S("Widget_Temperature")}: " +
                    LocalizationService.Format("Bench_PeakAvg", TemperatureFormat.Precise(thermals.PeakCpuTempC), TemperatureFormat.Precise(thermals.AvgCpuTempC));
                if (thermals.PeakCpuPowerW > 0)
                    thermalLine += $" · {S("Bench_CpuPower")}: " + LocalizationService.Format("Widget_Peak", $"{thermals.PeakCpuPowerW:0.0} W");
                lines.Add(thermalLine);
            }

            if (!string.IsNullOrWhiteSpace(FinishedAtUtc))
                lines.Add($"{S("Bench_Finished")}: {FinishedAtUtc}");

            return string.Join(Environment.NewLine, lines);
        }
    }

    /// <summary>
    /// Thermal and CPU power telemetry captured by HotCPU while a benchmark run was active.
    /// </summary>
    internal sealed record BenchmarkThermalSnapshot(
        double PeakCpuTempC,
        double AvgCpuTempC,
        double PeakCpuPowerW,
        double AvgCpuPowerW,
        int SampleCount);

    /// <summary>
    /// A persisted benchmark run combining the Rust engine's result with HotCPU's
    /// live thermal/power snapshot recorded during the run.
    /// </summary>
    internal sealed record BenchmarkRunEntry(
        BenchmarkResult Result,
        BenchmarkThermalSnapshot? Thermals = null);

    /// <summary>
    /// Accumulates live CPU temperature and package power readings while a benchmark is running.
    /// </summary>
    internal sealed class BenchmarkThermalRecorder
    {
        // The benchmark window can stay open for hours; one run takes 30 seconds.
        private static readonly TimeSpan Keep = TimeSpan.FromMinutes(5);

        private readonly record struct Sample(DateTime Utc, double? TempC, double? PowerW);

        private readonly object _lock = new();
        private readonly Queue<Sample> _samples = new();

        public void Record(TemperatureReading? reading) => Record(reading, DateTime.UtcNow);

        internal void Record(TemperatureReading? reading, DateTime utc)
        {
            if (reading == null) return;

            double cpuPower = 0;
            if (reading.AllTemps != null)
            {
                var cpu = reading.AllTemps.FirstOrDefault(h =>
                    h.Type.Equals("Cpu", StringComparison.OrdinalIgnoreCase));
                if (cpu != null)
                {
                    var pwr = cpu.Sensors
                        .Where(s => s.Type.Equals("Power", StringComparison.OrdinalIgnoreCase)
                                    && !float.IsNaN(s.Value) && !float.IsInfinity(s.Value)
                                    && s.Value > 0 && s.Value < 2000f)
                        .ToList();
                    var preferred = pwr.FirstOrDefault(s =>
                                        s.Name.Contains("Package", StringComparison.OrdinalIgnoreCase) ||
                                        s.Name.Contains("Total", StringComparison.OrdinalIgnoreCase) ||
                                        s.Name.Contains("PPT", StringComparison.OrdinalIgnoreCase))
                                    ?? pwr.OrderByDescending(s => s.Value).FirstOrDefault();
                    if (preferred != null)
                        cpuPower = preferred.Value;
                }
            }

            bool hasTemp = reading.HasCpuTemperature && reading.Temperature > 0 && reading.Temperature < 150f;
            if (!hasTemp && cpuPower <= 0) return;

            lock (_lock)
            {
                _samples.Enqueue(new Sample(utc, hasTemp ? reading.Temperature : null, cpuPower > 0 ? cpuPower : null));
                while (utc - _samples.Peek().Utc > Keep) _samples.Dequeue();
            }
        }

        /// <summary>
        /// Peaks and averages of one run. The benchmark writes its times in
        /// whole seconds, so the end is extended to the end of that second.
        /// </summary>
        public BenchmarkThermalSnapshot? BuildSnapshot(BenchmarkResult run)
        {
            const DateTimeStyles utc = DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal;
            if (!DateTime.TryParse(run.StartedAtUtc, CultureInfo.InvariantCulture, utc, out var from) ||
                !DateTime.TryParse(run.FinishedAtUtc, CultureInfo.InvariantCulture, utc, out var to))
                return null;
            return BuildSnapshot(from, to.AddSeconds(1));
        }

        public BenchmarkThermalSnapshot? BuildSnapshot() => BuildSnapshot(DateTime.MinValue, DateTime.MaxValue);

        private BenchmarkThermalSnapshot? BuildSnapshot(DateTime from, DateTime to)
        {
            List<Sample> run;
            lock (_lock) run = _samples.Where(s => s.Utc >= from && s.Utc <= to).ToList();

            var temps = run.Where(s => s.TempC != null).Select(s => s.TempC!.Value).ToList();
            var powers = run.Where(s => s.PowerW != null).Select(s => s.PowerW!.Value).ToList();
            if (temps.Count == 0 && powers.Count == 0) return null;

            return new BenchmarkThermalSnapshot(
                PeakCpuTempC: Math.Round(temps.DefaultIfEmpty().Max(), 1),
                AvgCpuTempC: Math.Round(temps.DefaultIfEmpty().Average(), 1),
                PeakCpuPowerW: Math.Round(powers.DefaultIfEmpty().Max(), 1),
                AvgCpuPowerW: Math.Round(powers.DefaultIfEmpty().Average(), 1),
                SampleCount: Math.Max(temps.Count, powers.Count));
        }
    }

    /// <summary>
    /// Atomic JSON store for recent benchmark runs (up to 20 entries, newest first).
    /// </summary>
    internal static class BenchmarkHistoryStore
    {
        public const int MaxEntries = 20;

        /// <summary>The only benchmark kind the leaderboard ranks.</summary>
        public const string RankedKind = "cpu-raytrace-mt-v5";

        // The history is updated from the UI and from the benchmark watcher.
        private static readonly object RecordLock = new();

        private static readonly JsonSerializerOptions JsonOptions = new()
        {
            PropertyNameCaseInsensitive = true,
            WriteIndented = true,
        };

        /// <summary>Can be redirected, so a test program never touches the user's results.</summary>
        internal static string DataFolder { get; set; } = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "HotCPU");

        public static string DefaultHistoryPath => Path.Combine(
            DataFolder,
            "benchmark-history.json");

        public static BenchmarkResult? TryLoadLastResult(string path)
        {
            try
            {
                if (string.IsNullOrWhiteSpace(path) || !File.Exists(path))
                    return null;
                string json = File.ReadAllText(path);
                if (string.IsNullOrWhiteSpace(json))
                    return null;
                return JsonSerializer.Deserialize<BenchmarkResult>(json, JsonOptions);
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", $"Failed to parse benchmark result at {path}", ex);
                return null;
            }
        }

        public static List<BenchmarkRunEntry> LoadHistory(string? path = null)
        {
            string target = path ?? DefaultHistoryPath;
            try
            {
                if (!File.Exists(target))
                    return new List<BenchmarkRunEntry>();
                string json = File.ReadAllText(target);
                if (string.IsNullOrWhiteSpace(json))
                    return new List<BenchmarkRunEntry>();
                var list = JsonSerializer.Deserialize<List<BenchmarkRunEntry>>(json, JsonOptions);
                return list?.Where(e => e?.Result != null).Take(MaxEntries).ToList()
                       ?? new List<BenchmarkRunEntry>();
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", $"Failed to load benchmark history at {target}", ex);
                return new List<BenchmarkRunEntry>();
            }
        }

        public static List<BenchmarkRunEntry> RecordRun(BenchmarkRunEntry entry, string? path = null)
        {
            lock (RecordLock) return RecordRunCore(entry, path ?? DefaultHistoryPath);
        }

        private static List<BenchmarkRunEntry> RecordRunCore(BenchmarkRunEntry entry, string target)
        {
            var history = LoadHistory(target);

            // Deduplicate by FinishedAtUtc + Samples so refreshing the same result file
            // never creates duplicate history entries.
            int existingIdx = history.FindIndex(h =>
                string.Equals(h.Result.FinishedAtUtc, entry.Result.FinishedAtUtc, StringComparison.OrdinalIgnoreCase) &&
                h.Result.Samples == entry.Result.Samples);

            if (existingIdx >= 0)
            {
                // Preserve thermal telemetry if the existing entry had it and the new one doesn't.
                var mergedThermals = entry.Thermals ?? history[existingIdx].Thermals;
                history[existingIdx] = new BenchmarkRunEntry(entry.Result, mergedThermals);
            }
            else
            {
                history.Insert(0, entry);
            }

            if (history.Count > MaxEntries)
                history.RemoveRange(MaxEntries, history.Count - MaxEntries);

            SaveHistory(history, target);
            return history;
        }

        public static void ClearHistory(string? path = null)
        {
            string target = path ?? DefaultHistoryPath;
            try
            {
                if (File.Exists(target))
                    File.Delete(target);
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", $"Failed to clear benchmark history at {target}", ex);
            }
        }

        /// <summary>
        /// Best run of the same benchmark kind as the latest one. Scores of different kinds
        /// (e.g. the retired 4-stage suite) are not comparable.
        /// </summary>
        public static BenchmarkRunEntry? GetBestRun(IReadOnlyList<BenchmarkRunEntry> history)
        {
            if (history == null || history.Count == 0) return null;
            string kind = history[0].Result.BenchmarkKind;
            return history.Where(h => h.Result.BenchmarkKind == kind).MaxBy(h => h.Result.Score);
        }

        public static double? GetBestScore(IReadOnlyList<BenchmarkRunEntry> history)
            => GetBestRun(history)?.Result.Score;

        public static string? FormatDeltaPercent(double currentScore, double referenceScore)
        {
            if (referenceScore <= 0.0001 || currentScore <= 0) return null;
            double pct = ((currentScore - referenceScore) / referenceScore) * 100.0;
            if (Math.Abs(pct) < 0.05) return "±0.0%";
            string sign = pct > 0 ? "+" : "";
            return $"{sign}{pct.ToString("0.0", CultureInfo.InvariantCulture)}%";
        }

        private static void SaveHistory(List<BenchmarkRunEntry> history, string target)
        {
            try
            {
                string? dir = Path.GetDirectoryName(target);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    Directory.CreateDirectory(dir);

                string json = JsonSerializer.Serialize(history, JsonOptions);
                string tmp = target + ".tmp";
                File.WriteAllText(tmp, json);

                if (File.Exists(target))
                {
                    try
                    {
                        File.Replace(tmp, target, destinationBackupFileName: null);
                    }
                    catch
                    {
                        File.Copy(tmp, target, overwrite: true);
                        try { File.Delete(tmp); } catch { }
                    }
                }
                else
                {
                    File.Move(tmp, target);
                }
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", $"Failed to save benchmark history to {target}", ex);
            }
        }
    }
}
