using System;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Tasks;

namespace HotCPU
{
    internal sealed record MachineRegistrationStatus(
        bool Ok,
        bool Registered,
        string? DisplayName,
        double BestScore,
        int Rank,
        string? Error = null);

    internal sealed record BenchmarkUploadResult(
        bool Ok,
        bool Updated,
        bool NeedsDisplayName,
        string? DisplayName,
        double BestScore,
        int Rank,
        string? LeaderboardUrl,
        string? Error = null);

    /// <summary>
    /// HTTP client for publishing HotCPU benchmark scores to the Cloudflare
    /// Workers + D1 leaderboard at <c>https://hotcpu.github.rocks</c>.
    /// </summary>
    internal static class BenchmarkLeaderboardClient
    {
        public const string DefaultApiUrl = "https://hotcpu.github.rocks/api/benchmarks";
        public const string DefaultLeaderboardPageUrl = "https://hotcpu.github.rocks/leaderboard";

        private static readonly HttpClient Http = new()
        {
            Timeout = TimeSpan.FromSeconds(12),
        };

        private static readonly JsonSerializerOptions JsonOptions = new()
        {
            PropertyNameCaseInsensitive = true,
        };

        public static string ResolveApiUrl(AppSettings? settings = null) => DefaultApiUrl;

        public static string ResolveMachineLookupUrl(string apiUrl, string machineId)
        {
            if (Uri.TryCreate(apiUrl, UriKind.Absolute, out var uri))
            {
                var builder = new UriBuilder(uri.Scheme, uri.Host, uri.Port, $"/api/machines/{Uri.EscapeDataString(machineId)}");
                return builder.Uri.ToString();
            }
            return $"https://hotcpu.github.rocks/api/machines/{Uri.EscapeDataString(machineId)}";
        }

        public static async Task<MachineRegistrationStatus> CheckMachineAsync(string apiUrl, string machineId)
        {
            try
            {
                string lookupUrl = ResolveMachineLookupUrl(apiUrl, machineId);
                using var resp = await Http.GetAsync(lookupUrl).ConfigureAwait(false);
                string body = await resp.Content.ReadAsStringAsync().ConfigureAwait(false);
                if (!resp.IsSuccessStatusCode)
                    return new MachineRegistrationStatus(false, false, null, 0, 0, $"HTTP {(int)resp.StatusCode}");

                var dto = JsonSerializer.Deserialize<MachineLookupDto>(body, JsonOptions);
                if (dto == null || !dto.Ok)
                    return new MachineRegistrationStatus(false, false, null, 0, 0, dto?.Error ?? "Invalid response");

                return new MachineRegistrationStatus(true, dto.Registered, dto.DisplayName, dto.BestScore, dto.Rank);
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", "Machine lookup failed", ex);
                return new MachineRegistrationStatus(false, false, null, 0, 0, ex.Message);
            }
        }

        public static async Task<BenchmarkUploadResult> SubmitAsync(
            string apiUrl,
            BenchmarkRunEntry entry,
            string machineId,
            string? displayName,
            BenchmarkHardware? hardware)
        {
            try
            {
                string json = BuildPayload(entry, machineId, displayName, hardware);
                using var content = new StringContent(json, Encoding.UTF8, "application/json");
                using var resp = await Http.PostAsync(apiUrl, content).ConfigureAwait(false);
                string body = await resp.Content.ReadAsStringAsync().ConfigureAwait(false);

                var dto = JsonSerializer.Deserialize<SubmitResponseDto>(body, JsonOptions);
                if (resp.StatusCode == (HttpStatusCode)428 || dto?.NeedsDisplayName == true)
                {
                    return new BenchmarkUploadResult(false, false, true, null, 0, 0, null, dto?.Error ?? "Display name required");
                }

                if (!resp.IsSuccessStatusCode || dto == null || !dto.Ok)
                {
                    return new BenchmarkUploadResult(false, false, false, null, 0, 0, null, dto?.Error ?? $"HTTP {(int)resp.StatusCode}");
                }

                return new BenchmarkUploadResult(
                    Ok: true,
                    Updated: dto.Updated,
                    NeedsDisplayName: false,
                    DisplayName: dto.DisplayName,
                    BestScore: dto.BestScore,
                    Rank: dto.Rank,
                    LeaderboardUrl: dto.LeaderboardUrl ?? DefaultLeaderboardPageUrl);
            }
            catch (Exception ex)
            {
                DebugLog.Error("Benchmark", "Score upload failed", ex);
                return new BenchmarkUploadResult(false, false, false, null, 0, 0, null, ex.Message);
            }
        }

        /// <summary>
        /// Everything that is sent. <paramref name="hardware"/> is null when the user does not
        /// want to publish it; the server then also clears details from an earlier upload.
        /// </summary>
        internal static string BuildPayload(BenchmarkRunEntry entry, string machineId, string? displayName, BenchmarkHardware? hardware)
        {
            var r = entry.Result;
            return JsonSerializer.Serialize(new
            {
                machineId,
                displayName = string.IsNullOrWhiteSpace(displayName) ? null : displayName.Trim(),
                score = r.Score,
                scoreUnit = r.ScoreUnit,
                baselineDevice = r.BaselineName,
                cpuName = r.CpuName,
                cpuVendor = r.CpuVendor,
                physicalCores = r.PhysicalCores,
                logicalProcessors = r.LogicalProcessors,
                totalMemoryMb = r.TotalMemoryMb,
                durationSecs = r.DurationSecs,
                samples = r.Samples,
                peakTempC = entry.Thermals != null && entry.Thermals.PeakCpuTempC > 0 ? (double?)entry.Thermals.PeakCpuTempC : null,
                peakPowerW = entry.Thermals != null && entry.Thermals.PeakCpuPowerW > 0 ? (double?)entry.Thermals.PeakCpuPowerW : null,
                appVersion = r.AppVersion,
                benchmarkKind = r.BenchmarkKind,
                subScores = r.SubScores,
                hardware,
            });
        }

        private sealed class MachineLookupDto
        {
            [JsonPropertyName("ok")] public bool Ok { get; set; }
            [JsonPropertyName("registered")] public bool Registered { get; set; }
            [JsonPropertyName("displayName")] public string? DisplayName { get; set; }
            [JsonPropertyName("bestScore")] public double BestScore { get; set; }
            [JsonPropertyName("rank")] public int Rank { get; set; }
            [JsonPropertyName("error")] public string? Error { get; set; }
        }

        private sealed class SubmitResponseDto
        {
            [JsonPropertyName("ok")] public bool Ok { get; set; }
            [JsonPropertyName("updated")] public bool Updated { get; set; }
            [JsonPropertyName("needsDisplayName")] public bool NeedsDisplayName { get; set; }
            [JsonPropertyName("displayName")] public string? DisplayName { get; set; }
            [JsonPropertyName("bestScore")] public double BestScore { get; set; }
            [JsonPropertyName("rank")] public int Rank { get; set; }
            [JsonPropertyName("leaderboardUrl")] public string? LeaderboardUrl { get; set; }
            [JsonPropertyName("error")] public string? Error { get; set; }
        }
    }
}
