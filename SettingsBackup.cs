using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using HotCPU.Localization;

namespace HotCPU
{
    /// <summary>
    /// Settings in a file that can be loaded on another PC. What belongs to one
    /// PC is neither written nor read: it would point at hardware, monitors or
    /// folders that do not exist there.
    /// </summary>
    internal static class SettingsBackup
    {
        internal const long MaxFileBytes = 1_000_000;
        private const string AppName = "HotCPU";

        private static readonly string[] PcBound =
        {
            nameof(AppSettings.TraySensorIds), nameof(AppSettings.LogSensorIds),
            nameof(AppSettings.LogEnabled), nameof(AppSettings.LogPath),
            nameof(AppSettings.CpuTdp), nameof(AppSettings.CpuBaseClock), nameof(AppSettings.CpuBoostClock),
            nameof(AppSettings.CpuWidgetX), nameof(AppSettings.CpuWidgetY),
            nameof(AppSettings.GpuWidgetX), nameof(AppSettings.GpuWidgetY),
            nameof(AppSettings.CostWidgetX), nameof(AppSettings.CostWidgetY),
            nameof(AppSettings.RamWidgetX), nameof(AppSettings.RamWidgetY),
            nameof(AppSettings.NetworkWidgetX), nameof(AppSettings.NetworkWidgetY),
            nameof(AppSettings.DiskWidgetX), nameof(AppSettings.DiskWidgetY),
            nameof(AppSettings.WidgetPositions), nameof(AppSettings.ArrangedWidgetStyle),
            nameof(AppSettings.DiskWidgetDiskId), nameof(AppSettings.Monitors),
            // Startup also needs a change in Windows, which a file must not make.
            nameof(AppSettings.StartWithWindows), nameof(AppSettings.AutoElevateAtStartup),
            nameof(AppSettings.DriverSetupOffered),
            nameof(AppSettings.LastUpdateCheckUtc), nameof(AppSettings.OfferedUpdate),
            // A permission counts only on the PC where the user gave it.
            nameof(AppSettings.SendErrorReports), nameof(AppSettings.ErrorReportsOffered),
            // A file from someone else must not redirect the benchmark results.
            nameof(AppSettings.BenchmarkUploadUrl),
        };

        private static readonly string[] GpuLimits =
        {
            nameof(AppSettings.GpuWarmThreshold), nameof(AppSettings.GpuHotThreshold), nameof(AppSettings.GpuCriticalThreshold),
        };

        private static readonly PropertyInfo[] Stored = typeof(AppSettings)
            .GetProperties(BindingFlags.Public | BindingFlags.Instance)
            .Where(p => p.CanRead && p.CanWrite).ToArray();

        internal static string Export(AppSettings settings)
        {
            var values = JsonSerializer.SerializeToNode(settings)!.AsObject();
            foreach (var name in PcBound) values.Remove(name);
            return new JsonObject { ["App"] = AppName, ["Settings"] = values }
                .ToJsonString(new JsonSerializerOptions { WriteIndented = true });
        }

        /// <summary>
        /// The current settings with the values from a file, or null when it is
        /// not a settings file or is damaged. Settings the file does not have,
        /// because it is older, stay as they are. Also reads a copy of settings.json.
        /// </summary>
        internal static AppSettings? Import(string json, AppSettings current)
        {
            try
            {
                if (JsonNode.Parse(json) is not JsonObject root) return null;
                var values = (string?)root["App"] == AppName ? root["Settings"] as JsonObject : root;
                if (values is null || !values.ContainsKey(nameof(AppSettings.WarmThreshold))) return null;

                var merged = JsonSerializer.SerializeToNode(current)!.AsObject();
                foreach (var name in Stored.Select(p => p.Name).Except(PcBound))
                    if (values.ContainsKey(name)) merged[name] = values[name]?.DeepClone();

                // Files from before the GPU had limits of its own: one set was meant for both.
                if (!GpuLimits.Any(values.ContainsKey))
                    foreach (var name in GpuLimits) merged[name] = null;

                var result = merged.Deserialize<AppSettings>();
                if (result is null) return null;
                if (!LocalizationService.SupportedCultures.Contains(result.Language)) result.Language = null;
                result.Sanitize();
                return result;
            }
            catch (Exception ex) when (ex is JsonException or InvalidOperationException or FormatException or ArgumentException)
            {
                DebugLog.Error("Settings", "The settings file could not be read", ex);
                return null;
            }
        }

        internal static AppSettings? ImportFile(string path, AppSettings current)
        {
            try
            {
                return new FileInfo(path).Length <= MaxFileBytes ? Import(File.ReadAllText(path), current) : null;
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                DebugLog.Error("Settings", "The settings file could not be opened", ex);
                return null;
            }
        }

        /// <summary>The rest of the app holds on to <paramref name="target"/>, so it is changed in place.</summary>
        internal static void CopyTo(AppSettings source, AppSettings target)
        {
            foreach (var property in Stored) property.SetValue(target, property.GetValue(source));
        }
    }
}
