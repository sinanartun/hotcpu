using System;
using System.Management;
using System.Security.Cryptography;
using System.Text;

namespace HotCPU
{
    /// <summary>
    /// Builds a stable, privacy-preserving hardware fingerprint for benchmark
    /// leaderboard deduplication. Combines CPU ProcessorId + Motherboard serial +
    /// SMBIOS system UUID and hashes them with SHA-256 so raw hardware serials
    /// never leave the machine and two PCs with the same CPU model never collide.
    /// </summary>
    internal static class HardwareIdentity
    {
        private static readonly object _cacheLock = new();
        private static string? _cachedMachineId;

        public static string GetMachineHardwareId()
        {
            lock (_cacheLock)
            {
                if (!string.IsNullOrEmpty(_cachedMachineId))
                    return _cachedMachineId;

                string cpuId = QueryWmiFirst("SELECT ProcessorId FROM Win32_Processor", "ProcessorId");
                string boardSerial = QueryWmiFirst("SELECT SerialNumber FROM Win32_BaseBoard", "SerialNumber");
                string systemUuid = QueryWmiFirst("SELECT UUID FROM Win32_ComputerSystemProduct", "UUID");

                _cachedMachineId = ComputeStableHash(cpuId, boardSerial, systemUuid, Environment.MachineName);
                return _cachedMachineId;
            }
        }

        internal static string ComputeStableHash(string? cpuProcessorId, string? motherboardSerial, string? systemUuid, string? fallbackMachineName = null)
        {
            string cpu = NormalizeToken(cpuProcessorId);
            string board = NormalizeToken(motherboardSerial);
            string uuid = NormalizeToken(systemUuid);

            // If WMI returned only generic placeholders, mix in machine name so we still get a deterministic ID.
            string raw = string.IsNullOrEmpty(board) && string.IsNullOrEmpty(uuid)
                ? $"hotcpu-v1|{cpu}|{NormalizeToken(fallbackMachineName)}|{Environment.ProcessorCount}"
                : $"hotcpu-v1|{cpu}|{board}|{uuid}";

            byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes(raw));
            return Convert.ToHexString(hash).ToLowerInvariant();
        }

        private static string NormalizeToken(string? raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return string.Empty;
            string trimmed = raw.Trim();
            // Ignore common OEM placeholder strings that aren't unique.
            if (trimmed.Equals("Default string", StringComparison.OrdinalIgnoreCase)
                || trimmed.Equals("To be filled by O.E.M.", StringComparison.OrdinalIgnoreCase)
                || trimmed.Equals("None", StringComparison.OrdinalIgnoreCase)
                || trimmed.Equals("00000000-0000-0000-0000-000000000000", StringComparison.OrdinalIgnoreCase)
                || trimmed.Equals("FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF", StringComparison.OrdinalIgnoreCase))
            {
                return string.Empty;
            }
            return trimmed.ToUpperInvariant();
        }

        private static string QueryWmiFirst(string wql, string property)
        {
            try
            {
                using var searcher = new ManagementObjectSearcher(wql);
                foreach (var obj in searcher.Get())
                {
                    using (obj)
                    {
                        var val = obj[property]?.ToString();
                        if (!string.IsNullOrWhiteSpace(val))
                            return val.Trim();
                    }
                }
            }
            catch (Exception ex)
            {
                DebugLog.Error("Identity", $"WMI query failed ({property})", ex);
            }
            return string.Empty;
        }
    }
}
