using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace HotCPU
{
    internal sealed record RamSnapshot(
        double UsedGb,
        double AvailableGb,
        double TotalGb,
        double UsagePercent,
        float[] UsageHistory);

    internal sealed record NetworkSnapshot(
        string AdapterName,
        double DownloadBytesPerSec,
        double UploadBytesPerSec,
        double PeakDownloadBytesPerSec,
        double SessionDownloadedBytes,
        double SessionUploadedBytes,
        float[] DownloadHistory,
        float[] UploadHistory);

    /// <summary>
    /// Extracts clean RAM and Network telemetry from <see cref="TemperatureReading"/>
    /// and tracks per-session network traffic totals &amp; history for desktop widgets.
    /// </summary>
    internal sealed class SessionSystemMetricsTracker
    {
        private const int MaxHistorySamples = 40;
        private const double MaxSampleDeltaSeconds = 15.0;

        private readonly object _lock = new();
        private readonly Queue<float> _ramHistory = new();
        private readonly Queue<float> _downHistory = new();
        private readonly Queue<float> _upHistory = new();

        private RamSnapshot _latestRam = new(0, 0, 0, 0, Array.Empty<float>());
        private string _adapterName = "Network";
        private double _downBps;
        private double _upBps;
        private double _peakDownBps;
        private double _sessionDownBytes;
        private double _sessionUpBytes;
        private DateTime? _lastNetUtc;

        public void RecordReading(TemperatureReading? reading, DateTime? utcNow = null)
        {
            var now = utcNow ?? DateTime.UtcNow;
            var ram = ExtractRam(reading);
            var net = ExtractNetwork(reading);

            lock (_lock)
            {
                if (ram.TotalGb > 0 || ram.UsagePercent > 0)
                {
                    _ramHistory.Enqueue((float)ram.UsagePercent);
                    while (_ramHistory.Count > MaxHistorySamples)
                        _ramHistory.Dequeue();
                    _latestRam = ram with { UsageHistory = _ramHistory.ToArray() };
                }

                _adapterName = net.AdapterName;
                _downBps = net.DownloadBps;
                _upBps = net.UploadBps;
                if (_downBps > _peakDownBps)
                    _peakDownBps = _downBps;

                if (_lastNetUtc.HasValue)
                {
                    double dt = (now - _lastNetUtc.Value).TotalSeconds;
                    if (dt > 0 && dt <= MaxSampleDeltaSeconds)
                    {
                        _sessionDownBytes += _downBps * dt;
                        _sessionUpBytes += _upBps * dt;
                    }
                }
                _lastNetUtc = now;

                _downHistory.Enqueue((float)_downBps);
                while (_downHistory.Count > MaxHistorySamples)
                    _downHistory.Dequeue();

                _upHistory.Enqueue((float)_upBps);
                while (_upHistory.Count > MaxHistorySamples)
                    _upHistory.Dequeue();
            }
        }

        public RamSnapshot GetRamSnapshot()
        {
            lock (_lock) return _latestRam;
        }

        public NetworkSnapshot GetNetworkSnapshot()
        {
            lock (_lock)
            {
                return new NetworkSnapshot(
                    AdapterName: _adapterName,
                    DownloadBytesPerSec: _downBps,
                    UploadBytesPerSec: _upBps,
                    PeakDownloadBytesPerSec: _peakDownBps,
                    SessionDownloadedBytes: _sessionDownBytes,
                    SessionUploadedBytes: _sessionUpBytes,
                    DownloadHistory: _downHistory.ToArray(),
                    UploadHistory: _upHistory.ToArray());
            }
        }

        public void ResetNetworkSession(DateTime? utcNow = null)
        {
            lock (_lock)
            {
                _sessionDownBytes = 0;
                _sessionUpBytes = 0;
                _peakDownBps = _downBps;
                _lastNetUtc = utcNow ?? DateTime.UtcNow;
                _downHistory.Clear();
                _upHistory.Clear();
            }
        }

        internal static RamSnapshot ExtractRam(TemperatureReading? reading)
        {
            if (reading?.AllTemps == null || reading.AllTemps.Count == 0)
                return new RamSnapshot(0, 0, 0, 0, Array.Empty<float>());

            // Prefer physical "Generic Memory" / "Memory" hardware over virtual memory if separated.
            var memHw = reading.AllTemps.FirstOrDefault(h =>
                h.Type.Equals("Memory", StringComparison.OrdinalIgnoreCase) &&
                !h.Name.Contains("Virtual", StringComparison.OrdinalIgnoreCase))
                ?? reading.AllTemps.FirstOrDefault(h => h.Type.Equals("Memory", StringComparison.OrdinalIgnoreCase));

            if (memHw == null)
                return new RamSnapshot(0, 0, 0, 0, Array.Empty<float>());

            var dataSensors = memHw.Sensors
                .Where(s => s.Type.Equals("Data", StringComparison.OrdinalIgnoreCase) && IsValid(s.Value))
                .ToList();

            var usedSensor = dataSensors.FirstOrDefault(s =>
                s.Name.Equals("Memory Used", StringComparison.OrdinalIgnoreCase))
                ?? dataSensors.FirstOrDefault(s =>
                    s.Name.Contains("Used", StringComparison.OrdinalIgnoreCase) &&
                    !s.Name.Contains("Virtual", StringComparison.OrdinalIgnoreCase));

            var availSensor = dataSensors.FirstOrDefault(s =>
                s.Name.Equals("Memory Available", StringComparison.OrdinalIgnoreCase))
                ?? dataSensors.FirstOrDefault(s =>
                    s.Name.Contains("Available", StringComparison.OrdinalIgnoreCase) &&
                    !s.Name.Contains("Virtual", StringComparison.OrdinalIgnoreCase));

            var loadSensor = memHw.Sensors.FirstOrDefault(s =>
                s.Type.Equals("Load", StringComparison.OrdinalIgnoreCase) &&
                s.Name.Equals("Memory", StringComparison.OrdinalIgnoreCase) &&
                IsValid(s.Value))
                ?? memHw.Sensors.FirstOrDefault(s =>
                    s.Type.Equals("Load", StringComparison.OrdinalIgnoreCase) &&
                    !s.Name.Contains("Virtual", StringComparison.OrdinalIgnoreCase) &&
                    IsValid(s.Value));

            double usedGb = usedSensor?.Value ?? 0;
            double availGb = availSensor?.Value ?? 0;
            double totalGb = usedGb + availGb;
            double pct = loadSensor != null
                ? Math.Clamp(loadSensor.Value, 0, 100)
                : (totalGb > 0.01 ? Math.Clamp((usedGb / totalGb) * 100.0, 0, 100) : 0);

            return new RamSnapshot(usedGb, availGb, totalGb, pct, loadSensor?.History ?? Array.Empty<float>());
        }

        internal readonly record struct RawNetworkSample(string AdapterName, double DownloadBps, double UploadBps);

        internal static RawNetworkSample ExtractNetwork(TemperatureReading? reading)
        {
            if (reading?.AllTemps == null || reading.AllTemps.Count == 0)
                return new RawNetworkSample("Network", 0, 0);

            var netAdapters = reading.AllTemps
                .Where(h => h.Type.Equals("Network", StringComparison.OrdinalIgnoreCase))
                .ToList();

            if (netAdapters.Count == 0)
                return new RawNetworkSample("Network", 0, 0);

            bool hasPhysical = netAdapters.Any(h => !IsVirtualAdapter(h.Name));

            // Sum physical traffic across active adapters and name the busiest non-virtual adapter.
            double totalDown = 0;
            double totalUp = 0;
            string bestName = netAdapters[0].Name;
            double bestTraffic = -1;

            foreach (var hw in netAdapters)
            {
                bool isVirtual = IsVirtualAdapter(hw.Name);
                if (isVirtual && hasPhysical)
                    continue;

                var throughput = hw.Sensors
                    .Where(s => s.Type.Equals("Throughput", StringComparison.OrdinalIgnoreCase) && IsValid(s.Value))
                    .ToList();

                double down = 0;
                double up = 0;
                foreach (var s in throughput)
                {
                    double bps = ToBytesPerSecond(s.Value, s.Unit);
                    if (s.Name.Contains("Download", StringComparison.OrdinalIgnoreCase))
                        down += bps;
                    else if (s.Name.Contains("Upload", StringComparison.OrdinalIgnoreCase))
                        up += bps;
                }

                totalDown += down;
                totalUp += up;

                double traffic = down + up;
                if (traffic > bestTraffic || (bestTraffic < 0 && !isVirtual))
                {
                    bestTraffic = traffic;
                    bestName = hw.Name;
                }
            }

            return new RawNetworkSample(ShortenAdapterName(bestName), totalDown, totalUp);
        }

        private static bool IsVirtualAdapter(string name)
        {
            return name.Contains("vEthernet", StringComparison.OrdinalIgnoreCase)
                || name.Contains("Loopback", StringComparison.OrdinalIgnoreCase)
                || name.Contains("Virtual", StringComparison.OrdinalIgnoreCase)
                || name.Contains("Bluetooth", StringComparison.OrdinalIgnoreCase);
        }

        internal static double ToBytesPerSecond(float value, string? unit)
        {
            if (!IsValid(value) || value < 0) return 0;
            string u = (unit ?? string.Empty).Trim();
            if (u.Contains("GB/s", StringComparison.OrdinalIgnoreCase)) return value * 1_000_000_000d;
            if (u.Contains("MB/s", StringComparison.OrdinalIgnoreCase)) return value * 1_000_000d;
            if (u.Contains("KB/s", StringComparison.OrdinalIgnoreCase)) return value * 1_000d;
            if (u.Contains("bps", StringComparison.OrdinalIgnoreCase)) return value / 8d;
            return value; // LibreHardwareMonitor Throughput defaults to B/s
        }

        /// <summary>
        /// Format a network speed measured in bytes per second as bits per second
        /// (Kbps, Mbps, Gbps), the unit internet connections are sold in.
        /// </summary>
        internal static string FormatSpeed(double bytesPerSec)
        {
            double bits = ToBits(bytesPerSec);

            // Thresholds sit just below each unit so rounding never prints "1000 Mbps".
            if (bits >= 999_500_000d)
                return $"{(bits / 1_000_000_000d).ToString("0.00", CultureInfo.InvariantCulture)} Gbps";
            if (bits >= 999_500d)
                return $"{FormatThreeDigits(bits / 1_000_000d)} Mbps";
            if (bits >= 999.5d)
                return $"{FormatThreeDigits(bits / 1_000d)} Kbps";
            return $"{Math.Round(bits):0} bps";
        }

        /// <summary>
        /// Same as <see cref="FormatSpeed"/>, shortened for a 16x16 tray icon: "40K", ".4M", "05M", "2G".
        /// Four characters on one line are unreadable there, so 100 Mbps and up puts the unit on a second line.
        /// </summary>
        internal static string FormatSpeedCompact(double bytesPerSec)
        {
            double bits = ToBits(bytesPerSec);
            if (bits >= 999_500_000d)
                return $"{Math.Min(999, Math.Round(bits / 1_000_000_000d)):0}G";
            if (bits >= 99_500_000d)
                return $"{Math.Round(bits / 1_000_000d):0}\nM";
            if (bits >= 950_000d)
                return $"{Math.Round(bits / 1_000_000d):00}M";
            if (bits >= 99_500d)
                return $".{Math.Round(bits / 100_000d):0}M";
            return $"{Math.Round(bits / 1_000d):00}K";
        }

        private static double ToBits(double bytesPerSec) =>
            double.IsNaN(bytesPerSec) || double.IsInfinity(bytesPerSec) || bytesPerSec < 0 ? 0 : bytesPerSec * 8d;

        private static string FormatThreeDigits(double value) =>
            value.ToString(value >= 99.95d ? "0" : value >= 9.995d ? "0.0" : "0.00", CultureInfo.InvariantCulture);

        internal static string FormatDataSize(double bytes)
        {
            if (double.IsNaN(bytes) || double.IsInfinity(bytes) || bytes < 0)
                bytes = 0;

            if (bytes >= 1_000_000_000d)
                return $"{(bytes / 1_000_000_000d).ToString("0.00", CultureInfo.InvariantCulture)} GB";
            if (bytes >= 1_000_000d)
                return $"{(bytes / 1_000_000d).ToString("0.0", CultureInfo.InvariantCulture)} MB";
            if (bytes >= 1_000d)
                return $"{(bytes / 1_000d).ToString("0.0", CultureInfo.InvariantCulture)} KB";
            return $"{Math.Round(bytes):0} B";
        }

        private static string ShortenAdapterName(string name)
        {
            if (string.IsNullOrWhiteSpace(name)) return "Network";
            string s = name.Trim();
            if (s.Length > 26) s = s.Substring(0, 25) + "…";
            return s;
        }

        private static bool IsValid(float v) => !float.IsNaN(v) && !float.IsInfinity(v) && v >= 0f;
    }
}
