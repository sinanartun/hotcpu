using System;
using System.Collections.Generic;
using System.IO;
using Xunit;

namespace HotCPU.Tests
{
    public class BenchmarkManagerTests
    {
        [Fact]
        public void BuildArgs_IncludesAppVersionOutputDefaultUrlAndMachineId()
        {
            var settings = new AppSettings
            {
                BenchmarkUploadUrl = "",
                BenchmarkDisplayName = "",
            };

            string args = BenchmarkManager.BuildArgs(settings);

            Assert.Contains("--app-version", args);
            Assert.Contains("--output", args);
            Assert.Contains("benchmark-last-result.json", args);
            Assert.Contains("--upload-url", args);
            Assert.Contains("https://hotcpu.github.rocks/api/benchmarks", args);
            Assert.Contains("--machine-id", args);
            Assert.DoesNotContain("--display-name", args);
        }

        [Fact]
        public void BuildArgs_AlwaysUsesFixedLeaderboardUrl_EvenIfCustomUrlSet()
        {
            var settings = new AppSettings
            {
                BenchmarkUploadUrl = "https://example.com/api/bench",
                BenchmarkDisplayName = "Tester",
            };

            string args = BenchmarkManager.BuildArgs(settings);

            Assert.Contains("--upload-url", args);
            Assert.Contains("https://hotcpu.github.rocks/api/benchmarks", args);
            Assert.DoesNotContain("https://example.com/api/bench", args);
            Assert.Contains("--display-name", args);
            Assert.Contains("Tester", args);
        }

        [Fact]
        public void BuildArgList_KeepsHostileDisplayNameAsOneValue()
        {
            const string hostile = "x\\\" --upload-url \"https://evil.example\\";
            var settings = new AppSettings
            {
                BenchmarkUploadUrl = "",
                BenchmarkDisplayName = hostile,
            };

            var args = BenchmarkManager.BuildArgList(settings);

            Assert.DoesNotContain("https://evil.example\\", args);
            int idx = args.IndexOf("--display-name");
            Assert.True(idx >= 0);
            Assert.Equal(hostile.Trim(), args[idx + 1]);
        }

        [Fact]
        public void BuildArgList_PassesTheSelectedThemePalette()
        {
            var args = BenchmarkManager.BuildArgList(new AppSettings { ThemeMode = "Light" });
            string palette = args[args.IndexOf("--theme") + 1];
            Assert.StartsWith("dark=0,background=F3F3F3,", palette);
            Assert.Contains(",accent=CD5C00,", palette);

            string nord = BenchmarkManager.BuildThemeArg(HotCPU.Helpers.ThemeHelper.NordTheme);
            Assert.StartsWith("dark=1,background=2E3440,", nord);
        }

        [Fact]
        public void TryLoadLastResult_ParsesRustCamelCaseJson()
        {
            string tempFile = Path.Combine(Path.GetTempPath(), $"hotcpu-bench-test-{Guid.NewGuid():N}.json");
            try
            {
                File.WriteAllText(tempFile, """
                {
                  "schemaVersion": 3,
                  "benchmarkKind": "cpu-raytrace-mt-v3",
                  "appVersion": "1.0.10",
                  "score": 145.92,
                  "scoreUnit": "kApollo",
                  "baselineDevice": "Apollo Moon Computer",
                  "durationSecs": 15.0,
                  "samples": 364800000,
                  "physicalCores": 16,
                  "logicalProcessors": 32,
                  "cpuName": "AMD Ryzen 9 9950X3D",
                  "finishedAtUtc": "2026-12-10T11:26:48Z"
                }
                """);

                var res = BenchmarkHistoryStore.TryLoadLastResult(tempFile);
                Assert.NotNull(res);
                Assert.Equal(145.92, res!.Score, 2);
                Assert.Equal("AMD Ryzen 9 9950X3D", res.CpuName);
                Assert.Equal(16, res.PhysicalCores);
                Assert.Equal(32, res.LogicalProcessors);
                Assert.Equal("Workstation Class", res.GetPowerTier());
            }
            finally
            {
                try { File.Delete(tempFile); } catch { }
            }
        }

        [Theory]
        [InlineData(178.11, "en-US", "178,110")]
        [InlineData(189.553, "tr-TR", "189.553")]
        [InlineData(189.553, "de-AT", "189.553")]
        [InlineData(189.553, "fr-FR", "189\u00A0553")]
        [InlineData(12345.67, "ja-JP", "12,345,670")]
        [InlineData(0.85, "en-US", "850")]
        [InlineData(0, "", "0")]
        public void FormatScore_ShowsTheWholeNumberOfApolloComputers(double score, string culture, string expected)
        {
            Assert.Equal(expected, BenchmarkResult.FormatScore(score, System.Globalization.CultureInfo.GetCultureInfo(culture)));
        }

        [Fact]
        public void GetBestScore_IgnoresRunsOfOtherBenchmarkKinds()
        {
            static BenchmarkRunEntry Run(string kind, double score) =>
                new(new BenchmarkResult { BenchmarkKind = kind, Score = score });

            var history = new[]
            {
                Run("cpu-raytrace-mt-v5", 178.0),
                Run("cpu-raytrace-mt-v5", 181.5),
                Run("cpu-unified-v4", 745.7),
            };
            Assert.Equal(181.5, BenchmarkHistoryStore.GetBestScore(history));
        }

        [Fact]
        public void EachRun_IsRecordedWithOnlyItsOwnTemperatures()
        {
            string dir = Path.Combine(Path.GetTempPath(), $"hotcpu-bench-{Guid.NewGuid():N}");
            Directory.CreateDirectory(dir);
            try
            {
                string result = Path.Combine(dir, "result.json");
                string thermals = Path.Combine(dir, "thermals.json");
                string history = Path.Combine(dir, "history.json");
                var start = new DateTime(2026, 12, 23, 12, 0, 0, DateTimeKind.Utc);
                var recorder = new BenchmarkThermalRecorder();
                DateTime lastWrite = DateTime.MinValue;

                void Measure(int second, float temp) => recorder.Record(
                    new TemperatureReading(temp, "CPU", null, new List<HardwareTemps>(), CpuSensorStatus.Available),
                    start.AddSeconds(second));
                BenchmarkRunEntry? Finish(int from, int to, long samples)
                {
                    File.WriteAllText(result, $$"""
                        {"benchmarkKind":"cpu-raytrace-mt-v5","score":1,"samples":{{samples}},
                         "startedAtUtc":"{{start.AddSeconds(from):yyyy-MM-ddTHH:mm:ssZ}}",
                         "finishedAtUtc":"{{start.AddSeconds(to):yyyy-MM-ddTHH:mm:ssZ}}"}
                        """);
                    File.SetLastWriteTimeUtc(result, start.AddSeconds(to));
                    return BenchmarkManager.TryRecordNewResult(result, thermals, recorder, ref lastWrite, history);
                }

                Measure(0, 40f);   // window open, nothing running
                Measure(20, 90f);
                Measure(40, 94f);
                var first = Finish(15, 45, 1);
                Assert.Equal(94.0, first!.Thermals!.PeakCpuTempC);
                Assert.Equal(92.0, first.Thermals.AvgCpuTempC);
                Assert.Contains("\"peakTempC\":94", File.ReadAllText(thermals));
                Assert.Contains("\"peakPowerW\":null", File.ReadAllText(thermals));

                // The same file is not recorded twice.
                Assert.Null(BenchmarkManager.TryRecordNewResult(result, thermals, recorder, ref lastWrite, history));

                Measure(70, 45f);
                Measure(120, 80f);
                var second = Finish(100, 130, 2);
                Assert.Equal(80.0, second!.Thermals!.PeakCpuTempC);

                var saved = BenchmarkHistoryStore.LoadHistory(history);
                Assert.Equal(2, saved.Count);
                Assert.Equal(94.0, saved[1].Thermals!.PeakCpuTempC);
            }
            finally
            {
                try { Directory.Delete(dir, recursive: true); } catch { }
            }
        }

        [Fact]
        public void ThermalRecorder_ComputesPeakAndAverageTempAndPower()
        {
            var recorder = new BenchmarkThermalRecorder();

            static TemperatureReading Reading(float temp, float power)
            {
                var cpu = new HardwareTemps("AMD Ryzen 9 9950X3D", "🔲", "Cpu");
                cpu.Sensors.Add(new SensorTemp("Package", power, "Power", "W", new[] { power }, "/cpu/pwr"));
                return new TemperatureReading(temp, "AMD Ryzen 9 9950X3D", null, new List<HardwareTemps> { cpu }, CpuSensorStatus.Available);
            }

            recorder.Record(Reading(70f, 120f));
            recorder.Record(Reading(80f, 140f));

            var snap = recorder.BuildSnapshot();
            Assert.NotNull(snap);
            Assert.Equal(80.0, snap!.PeakCpuTempC, 1);
            Assert.Equal(75.0, snap.AvgCpuTempC, 1);
            Assert.Equal(140.0, snap.PeakCpuPowerW, 1);
            Assert.Equal(130.0, snap.AvgCpuPowerW, 1);
            Assert.Equal(2, snap.SampleCount);
        }

        [Fact]
        public void HistoryStore_DeduplicatesPreservesThermalsAndTracksBestScore()
        {
            string tempHistory = Path.Combine(Path.GetTempPath(), $"hotcpu-bench-hist-{Guid.NewGuid():N}.json");
            try
            {
                var r1 = new BenchmarkResult
                {
                    Score = 140.0,
                    Samples = 350_000_000,
                    FinishedAtUtc = "2026-12-10T10:00:00Z",
                    CpuName = "AMD Ryzen 9 9950X3D",
                };
                var thermals = new BenchmarkThermalSnapshot(79.5, 75.0, 138.0, 130.0, 15);
                BenchmarkHistoryStore.RecordRun(new BenchmarkRunEntry(r1, thermals), tempHistory);

                // Re-recording the same run without thermals must deduplicate and keep existing thermals.
                var afterDup = BenchmarkHistoryStore.RecordRun(new BenchmarkRunEntry(r1, null), tempHistory);
                Assert.Single(afterDup);
                Assert.NotNull(afterDup[0].Thermals);
                Assert.Equal(79.5, afterDup[0].Thermals!.PeakCpuTempC, 1);

                var r2 = new BenchmarkResult
                {
                    Score = 147.0,
                    Samples = 367_500_000,
                    FinishedAtUtc = "2026-12-10T11:00:00Z",
                    CpuName = "AMD Ryzen 9 9950X3D",
                };
                var afterSecond = BenchmarkHistoryStore.RecordRun(new BenchmarkRunEntry(r2, null), tempHistory);
                Assert.Equal(2, afterSecond.Count);
                Assert.Equal(147.0, afterSecond[0].Result.Score, 1);
                Assert.Equal(147.0, BenchmarkHistoryStore.GetBestScore(afterSecond)!.Value, 1);
                Assert.Equal("+5.0%", BenchmarkHistoryStore.FormatDeltaPercent(147.0, 140.0));
            }
            finally
            {
                try { File.Delete(tempHistory); } catch { }
            }
        }

        [Fact]
        public void HardwareIdentity_ProducesStableUniqueSha256Hash()
        {
            string h1 = HardwareIdentity.ComputeStableHash("BFEBFBFF000B0671", "MB-111", "UUID-AAA");
            string h2 = HardwareIdentity.ComputeStableHash("bfebfbff000b0671", "mb-111", "uuid-aaa");
            string h3 = HardwareIdentity.ComputeStableHash("BFEBFBFF000B0671", "MB-222", "UUID-BBB");

            Assert.Equal(64, h1.Length);
            Assert.Equal(h1, h2);       // Case-insensitive deterministic hash
            Assert.NotEqual(h1, h3);    // Same CPU model on different PCs never collide
        }

        [Fact]
        public void LeaderboardClient_ResolvesDefaultUrls()
        {
            var empty = new AppSettings { BenchmarkUploadUrl = "" };
            string api = BenchmarkLeaderboardClient.ResolveApiUrl(empty);
            Assert.Equal("https://hotcpu.github.rocks/api/benchmarks", api);

            string lookup = BenchmarkLeaderboardClient.ResolveMachineLookupUrl(api, "abc12345");
            Assert.Equal("https://hotcpu.github.rocks/api/machines/abc12345", lookup);
        }
    }
}
