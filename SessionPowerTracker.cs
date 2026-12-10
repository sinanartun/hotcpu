using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace HotCPU
{
    internal sealed record SessionPowerSnapshot(
        double CurrentWallWatts,
        double CpuWatts,
        double GpuWatts,
        double OverheadWatts,
        double PeakWallWatts,
        double AverageWallWatts,
        double SessionKwh,
        double SessionCost,
        double HourlyCost,
        TimeSpan SessionDuration,
        bool IsEstimated,
        int PsuEfficiencyPercent,
        string CurrencySymbol,
        double RatePerKwh,
        float[] WallPowerHistory);

    /// <summary>
    /// Integrates live system power draw into session energy (kWh) and estimated
    /// electricity cost. Uses a direct PSU power sensor when available; otherwise
    /// estimates wall draw from CPU Package + discrete GPU(s) + configurable base
    /// system overhead divided by PSU efficiency.
    /// </summary>
    internal sealed class SessionPowerTracker
    {
        private const int MaxHistorySamples = 40;
        private const double MaxSampleDeltaSeconds = 15.0;

        private readonly AppSettings _settings;
        private readonly object _lock = new();
        private readonly Queue<float> _history = new();

        private DateTime? _lastSampleUtc;
        private double _sessionKwh;
        private TimeSpan _sessionDuration = TimeSpan.Zero;
        private double _currentWallWatts;
        private double _cpuWatts;
        private double _gpuWatts;
        private double _overheadWatts;
        private double _peakWallWatts;
        private bool _isEstimated = true;

        public SessionPowerTracker(AppSettings settings)
        {
            _settings = settings ?? throw new ArgumentNullException(nameof(settings));
        }

        public SessionPowerSnapshot RecordReading(TemperatureReading? reading, DateTime? utcNow = null)
        {
            var now = utcNow ?? DateTime.UtcNow;

            lock (_lock)
            {
                var sample = ExtractPowerSample(reading, _settings);
                _currentWallWatts = sample.WallWatts;
                _cpuWatts = sample.CpuWatts;
                _gpuWatts = sample.GpuWatts;
                _overheadWatts = sample.OverheadWatts;
                _isEstimated = sample.IsEstimated;

                if (_currentWallWatts > _peakWallWatts)
                    _peakWallWatts = _currentWallWatts;

                if (_lastSampleUtc.HasValue)
                {
                    double dt = (now - _lastSampleUtc.Value).TotalSeconds;
                    if (dt > 0 && dt <= MaxSampleDeltaSeconds)
                    {
                        _sessionDuration += TimeSpan.FromSeconds(dt);
                        _sessionKwh += (_currentWallWatts * dt) / 3_600_000.0;
                    }
                }
                _lastSampleUtc = now;

                _history.Enqueue((float)_currentWallWatts);
                while (_history.Count > MaxHistorySamples)
                    _history.Dequeue();

                return BuildSnapshotLocked();
            }
        }

        public SessionPowerSnapshot GetSnapshot()
        {
            lock (_lock)
            {
                return BuildSnapshotLocked();
            }
        }

        public void Reset(DateTime? utcNow = null)
        {
            lock (_lock)
            {
                _sessionKwh = 0;
                _sessionDuration = TimeSpan.Zero;
                _peakWallWatts = _currentWallWatts;
                _lastSampleUtc = utcNow ?? DateTime.UtcNow;
                _history.Clear();
                if (_currentWallWatts > 0)
                    _history.Enqueue((float)_currentWallWatts);
            }
        }

        private SessionPowerSnapshot BuildSnapshotLocked()
        {
            double rate = Math.Clamp(_settings.ElectricityRatePerKwh, 0.0001, 1000.0);
            int eff = Math.Clamp(_settings.PsuEfficiencyPercent, 60, 100);
            string currency = string.IsNullOrWhiteSpace(_settings.CurrencySymbol) ? "$" : _settings.CurrencySymbol.Trim();

            double hours = _sessionDuration.TotalHours;
            double avgWatts = hours > 0.0001 ? (_sessionKwh * 1000.0) / hours : _currentWallWatts;
            double sessionCost = _sessionKwh * rate;
            double hourlyCost = (_currentWallWatts / 1000.0) * rate;

            return new SessionPowerSnapshot(
                CurrentWallWatts: _currentWallWatts,
                CpuWatts: _cpuWatts,
                GpuWatts: _gpuWatts,
                OverheadWatts: _overheadWatts,
                PeakWallWatts: _peakWallWatts,
                AverageWallWatts: avgWatts,
                SessionKwh: _sessionKwh,
                SessionCost: sessionCost,
                HourlyCost: hourlyCost,
                SessionDuration: _sessionDuration,
                IsEstimated: _isEstimated,
                PsuEfficiencyPercent: eff,
                CurrencySymbol: currency,
                RatePerKwh: rate,
                WallPowerHistory: _history.ToArray());
        }

        internal readonly record struct PowerSample(
            double WallWatts,
            double CpuWatts,
            double GpuWatts,
            double OverheadWatts,
            bool IsEstimated);

        internal static PowerSample ExtractPowerSample(TemperatureReading? reading, AppSettings settings)
        {
            double overhead = Math.Clamp(settings.BaseSystemOverheadWatts, 0, 300);
            double efficiency = Math.Clamp(settings.PsuEfficiencyPercent, 60, 100) / 100.0;

            if (reading == null || reading.AllTemps == null || reading.AllTemps.Count == 0)
                return new PowerSample(0, 0, 0, overhead, IsEstimated: true);

            double cpuW = ExtractCpuWatts(reading.AllTemps);
            double gpuW = ExtractDiscreteGpuWatts(reading.AllTemps, hasCpuPower: cpuW > 0);

            // 1. Prefer a direct hardware PSU input/total wattage sensor when present.
            double? psuW = ExtractDirectPsuWatts(reading.AllTemps);
            if (psuW.HasValue && psuW.Value > 0)
            {
                double impliedOverhead = Math.Max(0, psuW.Value - cpuW - gpuW);
                return new PowerSample(psuW.Value, cpuW, gpuW, impliedOverhead, IsEstimated: false);
            }

            // 2. Estimate AC wall draw from DC component load + base system overhead.
            double dcTotal = cpuW + gpuW + overhead;
            double wallW = dcTotal > 0 ? dcTotal / efficiency : 0;
            return new PowerSample(wallW, cpuW, gpuW, overhead, IsEstimated: true);
        }

        private static double? ExtractDirectPsuWatts(List<HardwareTemps> hardware)
        {
            var psu = hardware.FirstOrDefault(h =>
                h.Type.Equals("Psu", StringComparison.OrdinalIgnoreCase));
            if (psu == null) return null;

            var powerSensors = psu.Sensors
                .Where(s => s.Type.Equals("Power", StringComparison.OrdinalIgnoreCase) && IsValidPower(s.Value))
                .ToList();
            if (powerSensors.Count == 0) return null;

            var preferred = powerSensors.FirstOrDefault(s =>
                                s.Name.Contains("Input", StringComparison.OrdinalIgnoreCase) ||
                                s.Name.Contains("Total", StringComparison.OrdinalIgnoreCase) ||
                                s.Name.Contains("AC", StringComparison.OrdinalIgnoreCase))
                            ?? powerSensors.OrderByDescending(s => s.Value).First();
            return preferred.Value;
        }

        private static double ExtractCpuWatts(List<HardwareTemps> hardware)
        {
            var cpu = hardware.FirstOrDefault(h =>
                h.Type.Equals("Cpu", StringComparison.OrdinalIgnoreCase));
            if (cpu == null) return 0;

            var powerSensors = cpu.Sensors
                .Where(s => s.Type.Equals("Power", StringComparison.OrdinalIgnoreCase) && IsValidPower(s.Value))
                .ToList();
            if (powerSensors.Count == 0) return 0;

            var preferred = powerSensors.FirstOrDefault(s =>
                                s.Name.Contains("Package", StringComparison.OrdinalIgnoreCase) ||
                                s.Name.Contains("Total", StringComparison.OrdinalIgnoreCase) ||
                                s.Name.Contains("PPT", StringComparison.OrdinalIgnoreCase))
                            ?? powerSensors.OrderByDescending(s => s.Value).First();
            return preferred.Value;
        }

        private static double ExtractDiscreteGpuWatts(List<HardwareTemps> hardware, bool hasCpuPower)
        {
            var gpus = hardware.Where(h =>
                h.Type.StartsWith("Gpu", StringComparison.OrdinalIgnoreCase)).ToList();
            if (gpus.Count == 0) return 0;

            double total = 0;
            foreach (var gpu in gpus)
            {
                // Integrated GPUs share the CPU package power budget on AMD Ryzen
                // and Intel desktop/mobile chips; skip them when CPU package power
                // is already reported so we don't double-count.
                if (hasCpuPower && IsIntegratedGpu(gpu))
                    continue;

                var powerSensors = gpu.Sensors
                    .Where(s => s.Type.Equals("Power", StringComparison.OrdinalIgnoreCase) && IsValidPower(s.Value))
                    .ToList();
                if (powerSensors.Count == 0) continue;

                var preferred = powerSensors.FirstOrDefault(s =>
                                    s.Name.Contains("Package", StringComparison.OrdinalIgnoreCase) ||
                                    s.Name.Contains("Total", StringComparison.OrdinalIgnoreCase) ||
                                    s.Name.Contains("Board", StringComparison.OrdinalIgnoreCase))
                                ?? powerSensors.OrderByDescending(s => s.Value).First();
                total += preferred.Value;
            }

            return total;
        }

        // Discrete Intel Arc: "Arc(TM) A770", "Arc A380", "Arc B580", "Arc Pro A60".
        // Integrated Arc (Core Ultra / Lunar Lake): "Arc(TM) Graphics", "Arc(TM) 140V GPU".
        private static readonly Regex IntelDiscreteArc = new(
            @"\bArc(\(TM\))?\s+(Pro\s+)?[AB]\d{2,3}", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        // AMD APU graphics: "Radeon 780M", "Radeon 890M", "Radeon 8060S", "Vega 8 Graphics".
        private static readonly Regex AmdApuModel = new(
            @"\b\d{3,4}[MS]\b|\bVega\s+\d{1,2}\s+Graphics", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        // Discrete AMD: "RX 7900 XTX", "RX Vega 64", "Pro W7800", "FirePro", "Radeon VII", "Instinct", "R9 290", "R7 370".
        private static readonly Regex AmdDiscrete = new(
            @"\bRX[\s-]|\bPro\s+W\d|FirePro|Radeon\s+VII|Instinct|\bR[79]\s+\d{3}", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

        internal static bool IsIntegratedGpu(HardwareTemps gpu)
        {
            if (gpu.Type.Equals("GpuNvidia", StringComparison.OrdinalIgnoreCase))
                return false;

            string name = gpu.Name ?? string.Empty;
            if (name.Contains("Intel", StringComparison.OrdinalIgnoreCase))
            {
                // Intel's discrete cards are the Arc A/B series; every other
                // Intel GPU (UHD, Iris Xe, HD Graphics, Core Ultra "Arc Graphics",
                // Lunar Lake "Arc 140V") shares the CPU package power budget.
                return !IntelDiscreteArc.IsMatch(name);
            }

            if (name.Contains("AMD", StringComparison.OrdinalIgnoreCase) ||
                name.Contains("Radeon", StringComparison.OrdinalIgnoreCase))
            {
                if (AmdDiscrete.IsMatch(name))
                    return false;

                return name.Contains("Radeon(TM) Graphics", StringComparison.OrdinalIgnoreCase)
                    || name.Contains("Radeon Graphics", StringComparison.OrdinalIgnoreCase)
                    || AmdApuModel.IsMatch(name);
            }

            return false;
        }

        private static bool IsValidPower(float value) =>
            !float.IsNaN(value) && !float.IsInfinity(value) && value >= 0f && value < 5000f;

        internal static string FormatCost(double amount, string currency)
        {
            string sym = string.IsNullOrWhiteSpace(currency) ? "$" : currency.Trim();
            if (double.IsNaN(amount) || double.IsInfinity(amount) || amount < 0) amount = 0;

            string formatted = amount switch
            {
                < 0.10 => amount.ToString("F4", CultureInfo.InvariantCulture),
                < 10.0 => amount.ToString("F3", CultureInfo.InvariantCulture),
                _ => amount.ToString("F2", CultureInfo.InvariantCulture),
            };
            return $"{sym}{formatted}";
        }

        internal static string FormatDuration(TimeSpan duration)
        {
            if (duration < TimeSpan.Zero) duration = TimeSpan.Zero;
            int totalHours = (int)duration.TotalHours;
            return totalHours >= 1
                ? $"{totalHours:D2}:{duration.Minutes:D2}:{duration.Seconds:D2}"
                : $"{duration.Minutes:D2}:{duration.Seconds:D2}";
        }
    }
}
