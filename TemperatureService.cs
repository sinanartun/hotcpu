using System;
using System.Collections.Generic;
using System.Linq;
using System.Management;
using System.Threading;
using System.Timers;
using System.Diagnostics;
using LibreHardwareMonitor.Hardware;

namespace HotCPU
{
    internal sealed class TemperatureService : IDisposable
    {
        private readonly Computer _computer;
        private readonly System.Timers.Timer _timer;
        private readonly PerformanceCounterCategory? _thermalCategory;
        private readonly AppSettings _settings;
        // Serializes all LibreHardwareMonitor / NvAPI / history access.
        // LHM and NvAPI are not thread-safe; concurrent Open/Update/Close is a
        // common source of native AVs that only show up on some machines.
        private readonly object _computerLock = new();
        private volatile bool _disposed;
        private readonly HardwareCrashGuard? _crashGuard;
        private string _cachedCpuName = "CPU";
        // Motherboard thermal zones come from Performance Counters (non-admin,
        // Store-compliant). The old WMI fallbacks were permanently disabled and
        // have been removed.
        private bool _autoReloadTried;
        private bool _driverMissingLogged;
        private bool _computerOpen;
        private readonly SensorProcess? _gpuProcess;
        // Reads the CPU, memory, disks, network and battery. When it keeps
        // failing, LibreHardwareMonitor reads them in this process again.
        private readonly SensorProcess? _systemProcess;
        private bool _systemProcessInUse;
        private bool _systemProcessOpening;
        private IReadOnlyList<WorkerHardware> _systemHardware = Array.Empty<WorkerHardware>();
        private DateTime _systemHardwareAt;

        // How long a poll waits for a worker. A late answer is used by the next
        // poll instead.
        private static readonly TimeSpan WorkerWait = TimeSpan.FromMilliseconds(500);

        // The first answer includes opening the drivers. Without it there is
        // no CPU temperature to show at all.
        private static readonly TimeSpan SystemOpenWait = TimeSpan.FromSeconds(10);

        // The last values stay visible this long while a worker is replaced.
        private static readonly TimeSpan SystemValuesValid = TimeSpan.FromSeconds(10);

        public event Action<TemperatureReading>? TemperatureChanged;
        public TemperatureReading CurrentReading { get; private set; } = new(0, "Initializing...", null, new List<HardwareTemps>(), CpuSensorStatus.NotDetected);

        /// <param name="gpuProcess">Reads the GPUs outside this process. Without it they are read here.</param>
        /// <param name="systemProcess">The same for the motherboard, CPU, memory, disks, network and battery.</param>
        public TemperatureService(AppSettings settings, HardwareCrashGuard? crashGuard = null, SensorProcess? gpuProcess = null, SensorProcess? systemProcess = null)
            : this(settings, crashGuard, gpuProcess, systemProcess, workerComputer: null)
        {
        }

        /// <summary>The service used inside the GPU worker process: opens and reads graphics cards only.</summary>
        internal static TemperatureService CreateForGpuWorker() => CreateForWorker(new Computer
        {
            IsGpuEnabled = true,
            // LibreHardwareMonitor finds Intel graphics through the CPU.
            IsCpuEnabled = System.Runtime.Intrinsics.X86.X86Base.IsSupported && IsIntelCpu(),
        });

        /// <summary>A service that only answers <see cref="ReadOnce"/>, for the hardware chosen in the computer.</summary>
        internal static TemperatureService CreateForWorker(Computer computer) =>
            new(new AppSettings(), null, null, null, computer);

        private TemperatureService(AppSettings settings, HardwareCrashGuard? crashGuard, SensorProcess? gpuProcess, SensorProcess? systemProcess, Computer? workerComputer)
        {
            _settings = settings;
            _crashGuard = crashGuard;
            _gpuProcess = gpuProcess;
            _systemProcess = systemProcess;

            _timer = new System.Timers.Timer(_settings.RefreshIntervalMs);
            _timer.Elapsed += OnTimerElapsed;
            _timer.AutoReset = false; // Prevent reentrancy

            _computer = workerComputer ?? new Computer();
            if (workerComputer != null) return;
            SelectHardware();

            // Initialize Performance Counters
            try
            {
                if (PerformanceCounterCategory.Exists("Thermal Zone Information"))
                {
                    _thermalCategory = new PerformanceCounterCategory("Thermal Zone Information");
                }
            }
            catch { /* Ignore permission errors */ }

            // NVIDIA GPUs are read through LibreHardwareMonitor only. The
            // separate NvAPIWrapper path was removed: it duplicated the same
            // sensors and its fixed-size array marshalling crashed the app
            // with access violations on some drivers.

            _cachedCpuName = GetCpuNameFromWmi();
        }

        private static bool IsIntelCpu()
        {
            // CPUID leaf 0 returns the vendor name in EBX, EDX, ECX: "Genu" "ineI" "ntel".
            var (_, ebx, ecx, edx) = System.Runtime.Intrinsics.X86.X86Base.CpuId(0, 0);
            return ebx == 0x756E6547 && edx == 0x49656E69 && ecx == 0x6C65746E;
        }

        /// <summary>
        /// Chooses what LibreHardwareMonitor opens. Hardware whose native
        /// libraries crashed HotCPU before stays off (see HardwareCrashGuard).
        /// Only call this while the computer is closed.
        /// </summary>
        private void SelectHardware()
        {
            bool extras = _crashGuard?.IsBlocked(HardwareCrashGuard.OpenMinimal) != true;
            _systemProcessInUse = _systemProcess is { GaveUp: false };
            _systemProcessOpening = _systemProcessInUse;
            bool here = !_systemProcessInUse;
            _computer.IsCpuEnabled = here;
            _computer.IsMotherboardEnabled = here;
            _computer.IsGpuEnabled = _gpuProcess == null && extras;
            _computer.IsStorageEnabled = here && extras;
            // Also enabled because users can pin these sensors to the tray
            // or log them (network throughput, RAM load, fans, battery):
            _computer.IsNetworkEnabled = here && extras;
            _computer.IsControllerEnabled = here && extras;
            _computer.IsMemoryEnabled = here && extras;
            _computer.IsPsuEnabled = here && extras;
            _computer.IsBatteryEnabled = here && extras;
        }

        /// <summary>True when some hardware is skipped because reading it kept crashing.</summary>
        public bool HasSkippedHardware => _crashGuard?.Blocked.Count > 0 || _gpuProcess?.GaveUp == true;

        /// <summary>Gives skipped hardware another chance. Takes seconds; call it off the UI thread.</summary>
        public void RetrySkippedHardware()
        {
            DebugLog.Info("Temp", "Retrying skipped hardware");
            _crashGuard?.ClearBlocked();
            _gpuProcess?.Retry();
            _systemProcess?.Retry();
            Reload();
        }

        /// <summary>Windows is shutting down: being ended during a poll is not a crash.</summary>
        public void PrepareForShutdown() => _crashGuard?.Disarm();

        internal static bool IsGpu(HardwareType type) =>
            type is HardwareType.GpuAmd or HardwareType.GpuNvidia or HardwareType.GpuIntel;

        /// <summary>Reads the wanted hardware once. Used by the worker process.</summary>
        internal List<HardwareTemps> ReadOnce(Func<HardwareType, bool> wanted)
        {
            lock (_computerLock)
            {
                var result = new List<HardwareTemps>();
                if (_disposed) return result;
                if (!_computerOpen) OpenComputer();
                foreach (var hardware in _computer.Hardware)
                {
                    if (!wanted(hardware.HardwareType)) continue;
                    var temps = ReadHardware(hardware);
                    if (temps != null) result.Add(temps);
                }
                return result;
            }
        }

        public void Start()
        {
            TemperatureReading? reading = null;
            try
            {
                lock (_computerLock)
                {
                    if (_disposed) return;
                    try
                    {
                        OpenComputer();
                    }
                    catch (Exception ex)
                    {
                        reading = new TemperatureReading(0, $"Error: {ex.Message}", _settings, new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
                        CurrentReading = reading;
                        // Still start the timer so UI can keep retrying via Reload
                        // once the user installs PawnIO / drivers.
                    }

                    if (_computerOpen)
                        reading = UpdateTemperatureCore();
                }

                if (reading != null)
                    PublishReading(reading);

                if (!_disposed)
                    _timer.Start();
            }
            catch (Exception ex)
            {
                reading = new TemperatureReading(0, $"Error: {ex.Message}", _settings, new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
                PublishReading(reading);
            }
        }

        public void Stop()
        {
            try { _timer.Stop(); } catch { /* ignore */ }
        }

        public void UpdateInterval(int intervalMs)
        {
            if (intervalMs < 250) intervalMs = 250;
            try { _timer.Interval = intervalMs; } catch { /* disposed */ }
        }

        /// <summary>
        /// Tear down the LibreHardwareMonitor computer and re-open it so that
        /// newly installed drivers (notably PawnIO) start producing data
        /// without requiring a full app restart.
        /// </summary>
        public void Reload() => ReloadInternal(resetAutoReload: true);

        private void ReloadInternal(bool resetAutoReload)
        {
            if (_disposed) return;

            try { _timer.Stop(); } catch { /* timer may already be stopped */ }

            TemperatureReading? reading = null;
            lock (_computerLock)
            {
                if (_disposed) return;

                // Only reset the auto-reload latch for explicit/manual reloads.
                // Auto-reloads must stay latched so a persistent DriverMissing
                // state cannot loop if OpenComputer fails.
                if (resetAutoReload)
                    _autoReloadTried = false;

                if (_computerOpen)
                {
                    try { _computer.Close(); } catch { /* close errors are non-fatal here */ }
                    _computerOpen = false;
                }

                try
                {
                    // PawnIO may be there by now, and the worker only looks once.
                    _systemProcess?.Restart();
                    SelectHardware();
                    OpenComputer();
                    reading = UpdateTemperatureCore();
                }
                catch (Exception ex)
                {
                    reading = new TemperatureReading(0, $"Error: {ex.Message}", _settings, new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
                    CurrentReading = reading;
                }
            }

            if (reading != null)
                PublishReading(reading);

            if (!_disposed)
            {
                try { _timer.Start(); } catch { /* safe to ignore when disposed */ }
            }
        }

        /// <summary>Opens LibreHardwareMonitor. Caller holds _computerLock.</summary>
        private void OpenComputer()
        {
            _crashGuard?.Enter(HardwareCrashGuard.OpenStage);
            try
            {
                _computer.Open();
                _computerOpen = true;
            }
            finally
            {
                _crashGuard?.Exit();
            }
        }

        private void OnTimerElapsed(object? sender, ElapsedEventArgs e)
        {
            if (_disposed) return;
            try 
            {
                UpdateTemperature();
            }
            catch (Exception ex)
            {
                // Never let a timer-thread exception kill the process.
                try
                {
                    var reading = new TemperatureReading(0, $"Error: {ex.Message}", _settings, new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
                    PublishReading(reading);
                }
                catch { /* last resort */ }
            }
            finally
            {
                // Only restart if not disposed
                if (!_disposed)
                {
                    try { _timer.Start(); } catch { }
                }
            }
        }

        private void UpdateTemperature()
        {
            if (_disposed) return;

            TemperatureReading? reading = null;
            bool scheduleReload = false;

            try
            {
                lock (_computerLock)
                {
                    if (_disposed || !_computerOpen) return;
                    reading = UpdateTemperatureCore(out scheduleReload);
                }
            }
            catch (Exception ex)
            {
                reading = new TemperatureReading(0, $"Error: {ex.Message}", _settings, new List<HardwareTemps>(), CpuSensorStatus.NotDetected);
            }

            // Publish outside the lock so UI handlers (which may call Reload
            // or block on Control.Invoke) cannot deadlock with the timer thread.
            if (reading != null)
                PublishReading(reading);

            if (scheduleReload && !_disposed)
            {
                // Run asynchronously so we don't recurse into UpdateTemperature
                // while already inside it, and so we never hold _computerLock.
                System.Threading.Tasks.Task.Run(() =>
                {
                    try { ReloadInternal(resetAutoReload: false); } catch { /* best-effort */ }
                });
            }
        }

        private void PublishReading(TemperatureReading reading)
        {
            CurrentReading = reading;
            try
            {
                TemperatureChanged?.Invoke(reading);
            }
            catch
            {
                // Subscriber failures must never tear down the timer loop.
            }
        }

        /// <summary>
        /// Collect sensor data. Caller MUST hold <see cref="_computerLock"/>.
        /// Event publish is intentionally left to the caller (outside the lock).
        /// </summary>
        private TemperatureReading UpdateTemperatureCore() => UpdateTemperatureCore(out _);

        private TemperatureReading UpdateTemperatureCore(out bool scheduleReload)
        {
            scheduleReload = false;
            float? mainCpuTemp = null;
            string cpuName = "CPU";
            var allHardwareTemps = new List<HardwareTemps>();

            // === LibreHardwareMonitor (Primary Source) ===
            try
            {
            foreach (var hardware in _computer.Hardware)
            {
                string stage = hardware.HardwareType.ToString();
                if (_crashGuard?.IsBlocked(stage) == true)
                    continue;

                // Recorded so a native crash inside this device's vendor
                // library is known on the next start (see HardwareCrashGuard).
                _crashGuard?.Enter(stage);
                var hwTemps = ReadHardware(hardware);
                if (hwTemps == null) continue;

                if (hwTemps.Sensors.Any())
                    allHardwareTemps.Add(hwTemps);

                // Track main CPU temp for icon
                if (hardware.HardwareType == HardwareType.Cpu)
                {
                    cpuName = hardware.Name;
                    mainCpuTemp = GetMainCpuTemp(hwTemps.Sensors);
                }
            }
            }
            finally
            {
                _crashGuard?.Exit();
            }

            if (_systemProcessInUse)
            {
                AddFromSystemWorker(allHardwareTemps);
                var cpu = allHardwareTemps.LastOrDefault(h => h.Type == nameof(HardwareType.Cpu));
                if (cpu != null)
                {
                    cpuName = cpu.Name;
                    mainCpuTemp = GetMainCpuTemp(cpu.Sensors);
                }
                // Reload brings LibreHardwareMonitor back for these parts.
                scheduleReload = _systemProcess!.GaveUp;
            }
            AddGpusFromWorker(allHardwareTemps);

            // === Performance Counters (Non-Admin Fallback for Motherboard) ===
            if (_thermalCategory != null)
            {
                try
                {
                    var perfTemps = GetPerformanceCounterTemperatures();
                    if (perfTemps.Sensors.Any())
                        allHardwareTemps.Add(perfTemps);
                }
                catch { }
            }

            // Classify the CPU-sensor state so the UI can be honest about
            // what it's showing. Previously we silently fell back to the
            // hottest non-CPU sensor and labelled it "CPU Core", which on
            // Ryzen systems without PawnIO produced numbers like 51C that
            // were really the iGPU VR SoC or an NVME controller.
            bool hasCpuHardware = allHardwareTemps.Any(h => h.Type == "Cpu");
            bool hasCpuTemp = mainCpuTemp.HasValue && mainCpuTemp.Value > 0;

            CpuSensorStatus status;
            if (hasCpuTemp)
            {
                // Real reading - reset the auto-reload latch so a later
                // uninstall/reinstall cycle can re-trigger it.
                _autoReloadTried = false;
                _driverMissingLogged = false;
                status = CpuSensorStatus.Available;
            }
            else if (hasCpuHardware)
            {
                // LHM detected the CPU but every temperature sensor was 0.
                // This is the classic "PawnIO driver missing / stopped /
                // restricted" signature on AMD Ryzen; on Intel it can also
                // mean missing ring-0 access.
                //
                // If PawnIO is actually installed, running, and accessible,
                // LHM may have missed it on Computer.Open() (e.g. HotCPU
                // started before the driver did). Trigger a one-shot
                // auto-reload; otherwise don't waste a Close/Open cycle.
                var driverState = CpuDriverHelper.GetPawnIoDriverState();
                bool isAdmin = CpuDriverHelper.IsRunningAsAdministrator();
                if (!_driverMissingLogged)
                {
                    _driverMissingLogged = true;
                    DebugLog.Warn("Temp", $"CPU temperature unavailable ({_cachedCpuName}); PawnIO state={driverState}, isAdmin={isAdmin}");
                }

                if (driverState == PawnIoDriverState.Ready && !_autoReloadTried)
                {
                    _autoReloadTried = true;
                    scheduleReload = true;
                }

                status = (driverState == PawnIoDriverState.AccessDenied && !isAdmin)
                    ? CpuSensorStatus.ElevationRequired
                    : CpuSensorStatus.DriverMissing;
                cpuName = HotCPU.Helpers.StringHelper.SimplifyHardwareName(_cachedCpuName);
                mainCpuTemp = null;
            }
            else
            {
                status = CpuSensorStatus.NotDetected;
                cpuName = HotCPU.Helpers.StringHelper.SimplifyHardwareName(_cachedCpuName);
                mainCpuTemp = null;
            }

            var reading = new TemperatureReading(
                mainCpuTemp ?? 0,
                cpuName,
                _settings,
                allHardwareTemps,
                status);

            CurrentReading = reading;
            return reading;
        }



        /// <summary>Updates one device and collects its sensors; null when the update failed.</summary>
        private HardwareTemps? ReadHardware(IHardware hardware)
        {
            try
            {
                hardware.Update();
            }
            catch
            {
                // A single misbehaving device (e.g. flaky USB sensor /
                // storage SMART) must not abort the whole poll cycle.
                return null;
            }

            // Debug: Log ALL hardware detected before filtering
            System.Diagnostics.Debug.WriteLine($"[HotCPU LHM] Hardware: {hardware.Name}, Type: {hardware.HardwareType}, RawSensors: {hardware.Sensors.Length}, SubHW: {hardware.SubHardware.Length}");

            var hwTemps = new HardwareTemps(
                HotCPU.Helpers.StringHelper.SimplifyHardwareName(hardware.Name),
                GetHardwareTypeIcon(hardware.HardwareType),
                hardware.HardwareType.ToString());

            try
            {
                // Get ALL sensors from this hardware
                CollectAllSensors(hardware, hwTemps);

                // Check sub-hardware recursively
                CollectSubHardware(hardware, hwTemps);
            }
            catch
            {
                // Keep any sensors already collected for this hardware.
            }

            // Debug: Log after filtering
            System.Diagnostics.Debug.WriteLine($"[HotCPU LHM] -> After filter: {hwTemps.Sensors.Count} sensors");
            return hwTemps;
        }

        private void AddGpusFromWorker(List<HardwareTemps> target)
        {
            if (_gpuProcess == null) return;

            var (hardware, isNew) = _gpuProcess.Read(WorkerWait);
            AddFromWorker(target, hardware, isNew);
        }

        private void AddFromSystemWorker(List<HardwareTemps> target)
        {
            var (hardware, isNew) = _systemProcess!.Read(_systemProcessOpening ? SystemOpenWait : WorkerWait);
            _systemProcessOpening = false;
            if (hardware.Count > 0)
            {
                _systemHardware = hardware;
                if (isNew) _systemHardwareAt = DateTime.UtcNow;
            }
            else if (DateTime.UtcNow - _systemHardwareAt > SystemValuesValid)
            {
                _systemHardware = Array.Empty<WorkerHardware>();
            }
            AddFromWorker(target, _systemHardware, isNew);
            SortLikeLibreHardwareMonitor(target);
        }

        /// <summary>Puts devices from both sources in the order LibreHardwareMonitor lists them.</summary>
        internal static void SortLikeLibreHardwareMonitor(List<HardwareTemps> hardware)
        {
            static int Place(string type) => type switch
            {
                nameof(HardwareType.Motherboard) => 0,
                nameof(HardwareType.Cpu) => 1,
                nameof(HardwareType.Memory) => 2,
                nameof(HardwareType.Storage) => 4,
                nameof(HardwareType.Network) => 5,
                nameof(HardwareType.Psu) => 6,
                nameof(HardwareType.Battery) => 7,
                _ => 3, // fan controllers
            };
            var sorted = hardware.OrderBy(h => Place(h.Type)).ToList();
            hardware.Clear();
            hardware.AddRange(sorted);
        }

        private void AddFromWorker(List<HardwareTemps> target, IReadOnlyList<WorkerHardware> hardware, bool isNew)
        {
            foreach (var hw in hardware)
            {
                var temps = new HardwareTemps(hw.Name, hw.Icon, hw.Type);
                foreach (var s in hw.Sensors)
                {
                    if (isNew) UpdateHistory(s.Id, s.Value);
                    temps.Sensors.Add(new SensorTemp(s.Name, s.Value, s.Type, s.Unit, GetHistory(s.Id), s.Id));
                }
                if (temps.Sensors.Count > 0) target.Add(temps);
            }
        }

        // History tracking
        private readonly Dictionary<string, Queue<float>> _sensorHistory = new();
        private readonly Dictionary<string, DateTime> _sensorLastSeen = new();
        internal const int MAX_HISTORY = 60;
        private const int STALE_SENSOR_THRESHOLD_MINUTES = 5;
        private DateTime _lastCleanup = DateTime.UtcNow;

        private void UpdateHistory(string identifier, float temperature)
        {
            _sensorLastSeen[identifier] = DateTime.UtcNow;
            
            if (!_sensorHistory.ContainsKey(identifier))
                _sensorHistory[identifier] = new Queue<float>();

            var queue = _sensorHistory[identifier];
            queue.Enqueue(temperature);
            
            if (queue.Count > MAX_HISTORY)
                queue.Dequeue();
            
            // Periodic cleanup of stale sensors (every minute)
            if ((DateTime.UtcNow - _lastCleanup).TotalMinutes >= 1)
            {
                CleanupStaleSensors();
                _lastCleanup = DateTime.UtcNow;
            }
        }

        private void CleanupStaleSensors()
        {
            var now = DateTime.UtcNow;
            var staleIds = _sensorLastSeen
                .Where(kvp => (now - kvp.Value).TotalMinutes > STALE_SENSOR_THRESHOLD_MINUTES)
                .Select(kvp => kvp.Key)
                .ToList();
            
            foreach (var id in staleIds)
            {
                _sensorHistory.Remove(id);
                _sensorLastSeen.Remove(id);
            }
        }

        private float[] GetHistory(string identifier)
        {
            return _sensorHistory.ContainsKey(identifier) 
                ? _sensorHistory[identifier].ToArray() 
                : Array.Empty<float>();
        }

        /// <summary>
        /// Logs weird/invalid sensor data to Debug output for troubleshooting.
        /// </summary>
        [System.Diagnostics.Conditional("DEBUG")]
        private void LogWeirdSensor(string reason, string sensorName, string? sensorId, SensorType sensorType, float value, string? hardwareName = null)
        {
            var hw = hardwareName != null ? $" [{hardwareName}]" : "";
            var msg = $"[HotCPU SENSOR]{hw} {reason}: {sensorName} (Type: {sensorType}, Value: {value}, ID: {sensorId ?? "N/A"})";
            System.Diagnostics.Debug.WriteLine(msg);
        }

        private void CollectAllSensors(IHardware hardware, HardwareTemps hwTemps)
        {
            foreach (var sensor in hardware.Sensors)
            {
                if (sensor.Value.HasValue)
                {
                    var val = sensor.Value.Value;
                    var id = sensor.Identifier.ToString();
                    
                    // Check for weird temperature readings
                    if (sensor.SensorType == SensorType.Temperature)
                    {
                        if (val <= 0)
                        {
                            LogWeirdSensor("SKIPPED (temp <= 0)", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                            continue;
                        }
                        if (val >= 200)
                        {
                            LogWeirdSensor("SKIPPED (temp >= 200)", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                            continue;
                        }
                    }
                    
                    // Check for weird voltage readings (should be 0-20V typically)
                    if (sensor.SensorType == SensorType.Voltage && (val < -1 || val > 50))
                    {
                        LogWeirdSensor("WEIRD VOLTAGE", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                    }
                    
                    // Check for weird fan readings (should be 0-10000 RPM typically)
                    if (sensor.SensorType == SensorType.Fan && val > 20000)
                    {
                        LogWeirdSensor("WEIRD FAN RPM", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                    }
                    
                    // Check for weird power readings (should be 0-2000W typically)
                    if (sensor.SensorType == SensorType.Power && (val < 0 || val > 5000))
                    {
                        LogWeirdSensor("WEIRD POWER", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                    }
                    
                    // Check for weird clock readings (should be 0-20000 MHz - GDDR7 runs at ~15000+ MHz)
                    if (sensor.SensorType == SensorType.Clock && (val < 0 || val > 20000))
                    {
                        LogWeirdSensor("WEIRD CLOCK", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                    }
                    
                    // Check for weird load readings (should be 0-100%)
                    if (sensor.SensorType == SensorType.Load && (val < 0 || val > 100))
                    {
                        LogWeirdSensor("WEIRD LOAD %", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                    }

                    var simplifiedName = HotCPU.Helpers.StringHelper.CleanSensorName(sensor.Name, hwTemps.Name);
                    var type = sensor.SensorType.ToString();
                    var unit = GetUnitForSensorType(sensor.SensorType);

                    // Safety Check: If unit is Celsius but value is garbage (driver bug), skip it
                    if (unit == "°C" && (val <= 0 || val >= 200)) 
                    {
                        LogWeirdSensor("HIDDEN (bad temp in °C unit)", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                        continue;
                    }
                    
                    // Final sanity check for extreme values - only for sensor types with known bounds
                    // (Throughput can be 100s of MB/s, Data can be 100s of GB, etc.)
                    bool isExtreme = sensor.SensorType switch
                    {
                        SensorType.Temperature => val > 500 || val < -50,  // -50 to 500°C
                        SensorType.Voltage => val > 100 || val < -50,      // -50 to 100V
                        SensorType.Power => val > 10000 || val < -100,     // -100 to 10000W
                        SensorType.Fan => val > 50000,                      // 0 to 50000 RPM
                        SensorType.Load => val > 200 || val < -10,          // -10 to 200%
                        SensorType.Clock => val > 50000 || val < -100,      // -100 to 50000 MHz
                        _ => false  // Don't block other types (Throughput, Data, etc.)
                    };
                    
                    if (isExtreme)
                    {
                        LogWeirdSensor("BLOCKED (extreme value)", sensor.Name, id, sensor.SensorType, val, hardware.Name);
                        continue;
                    }

                    // Only accepted readings go into the history (sparklines,
                    // "non-zero average" filter).
                    UpdateHistory(id, val);

                    hwTemps.Sensors.Add(new SensorTemp(
                        simplifiedName, 
                        val,
                        type,
                        unit,
                        GetHistory(id),
                        id));
                }
            }
        }

        private void CollectSubHardware(IHardware hardware, HardwareTemps hwTemps)
        {
            foreach (var subHardware in hardware.SubHardware)
            {
                try
                {
                    subHardware.Update();
                }
                catch
                {
                    continue;
                }

                foreach (var sensor in subHardware.Sensors)
                {
                    if (sensor.Value.HasValue)
                    {
                        var val = sensor.Value.Value;
                        var id = sensor.Identifier.ToString();
                        var hwName = $"{hardware.Name}/{subHardware.Name}";
                        
                        // Check for weird temperature readings
                        if (sensor.SensorType == SensorType.Temperature)
                        {
                            if (val <= 0)
                            {
                                LogWeirdSensor("SKIPPED (temp <= 0)", sensor.Name, id, sensor.SensorType, val, hwName);
                                continue;
                            }
                            if (val >= 200)
                            {
                                LogWeirdSensor("SKIPPED (temp >= 200)", sensor.Name, id, sensor.SensorType, val, hwName);
                                continue;
                            }
                        }
                        
                        // Check for weird voltage readings
                        if (sensor.SensorType == SensorType.Voltage && (val < -1 || val > 50))
                        {
                            LogWeirdSensor("WEIRD VOLTAGE", sensor.Name, id, sensor.SensorType, val, hwName);
                        }
                        
                        // Check for weird fan readings
                        if (sensor.SensorType == SensorType.Fan && val > 20000)
                        {
                            LogWeirdSensor("WEIRD FAN RPM", sensor.Name, id, sensor.SensorType, val, hwName);
                        }
                        
                        // Check for weird power readings
                        if (sensor.SensorType == SensorType.Power && (val < 0 || val > 5000))
                        {
                            LogWeirdSensor("WEIRD POWER", sensor.Name, id, sensor.SensorType, val, hwName);
                        }
                        
                        // Check for weird clock readings (should be 0-20000 MHz - GDDR7 runs at ~15000+ MHz)
                        if (sensor.SensorType == SensorType.Clock && (val < 0 || val > 20000))
                        {
                            LogWeirdSensor("WEIRD CLOCK", sensor.Name, id, sensor.SensorType, val, hwName);
                        }
                        
                        // Check for weird load readings
                        if (sensor.SensorType == SensorType.Load && (val < 0 || val > 100))
                        {
                            LogWeirdSensor("WEIRD LOAD %", sensor.Name, id, sensor.SensorType, val, hwName);
                        }

                        var name = sensor.Name;

                        // If the subhardware name is NOT in the sensor name, check if we need to prefix/combine
                        // But for Nuvoton/ITE chips, usually the sensor name alone is cleaner (e.g. "CPU", "System")
                        if (subHardware.Name != hardware.Name)
                        {
                            // Heuristic: If subhardware is a controller (Nuvoton, ITE, etc), 
                            // we usually just want the sensor name itself if it's unique enough.
                            // Otherwise we might prefix it.
                            
                            bool isController = subHardware.Name.Contains("Nuvoton", StringComparison.OrdinalIgnoreCase) ||
                                              subHardware.Name.Contains("ITE", StringComparison.OrdinalIgnoreCase) ||
                                              subHardware.Name.Contains("NCT", StringComparison.OrdinalIgnoreCase);

                            if (!isController)
                            {
                                name = $"{subHardware.Name} - {sensor.Name}";
                            }
                        }
                            
                        
                        // Clean sensor name relative to SUBhardware name: drop the
                        // "<SubHardware> - " prefix but keep the rest intact, even
                        // if it contains dashes itself.
                        int sep = name.IndexOf(" - ", StringComparison.Ordinal);
                        if (sep >= 0 && sep + 3 < name.Length)
                            name = name.Substring(sep + 3).Trim();
                        
                        var simplifiedSensor = HotCPU.Helpers.StringHelper.CleanSensorName(name, subHardware.Name);

                        var type = sensor.SensorType.ToString();
                        var unit = GetUnitForSensorType(sensor.SensorType);

                        // Safety Check: If unit is Celsius but value is garbage (driver bug), skip it
                        if (unit == "°C" && (val <= 0 || val >= 200)) 
                        {
                            LogWeirdSensor("HIDDEN (bad temp in °C unit)", sensor.Name, id, sensor.SensorType, val, hwName);
                            continue;
                        }
                        
                        // Final sanity check for extreme values - only for sensor types with known bounds
                        bool isExtreme = sensor.SensorType switch
                        {
                            SensorType.Temperature => val > 500 || val < -50,
                            SensorType.Voltage => val > 100 || val < -50,
                            SensorType.Power => val > 10000 || val < -100,
                            SensorType.Fan => val > 50000,
                            SensorType.Load => val > 200 || val < -10,
                            SensorType.Clock => val > 50000 || val < -100,
                            _ => false
                        };
                        
                        if (isExtreme)
                        {
                            LogWeirdSensor("BLOCKED (extreme value)", sensor.Name, id, sensor.SensorType, val, hwName);
                            continue;
                        }

                        UpdateHistory(id, val);

                        hwTemps.Sensors.Add(new SensorTemp(
                            simplifiedSensor, 
                            val,
                            type,
                            unit,
                            GetHistory(id),
                            id));
                    }
                }

                CollectSubHardware(subHardware, hwTemps);
            }
        }

        private string GetCpuNameFromWmi()
        {
            try
            {
                using var searcher = new ManagementObjectSearcher("root\\CIMv2", "SELECT Name FROM Win32_Processor");
                using var collection = searcher.Get();
                foreach (ManagementObject obj in collection)
                {
                    using (obj)
                    {
                        var name = obj["Name"]?.ToString();
                        if (!string.IsNullOrWhiteSpace(name)) 
                            return name.Trim();
                    }
                }
            }
            catch { }
            return "CPU (System Estimate)";
        }

        internal static float? GetMainCpuTemp(List<SensorTemp> sensors)
        {
            // Restrict to temperature sensors up front. Without this guard, the
            // fallback branches could pick up Voltage, Load, Power, Clock, etc.
            // and present them as a "CPU temperature".
            var temps = sensors.Where(s => s.Type == "Temperature").ToList();
            if (temps.Count == 0) return null;

            // Priority order for main CPU temperature
            var priorities = new[] { "Package", "Tctl", "Tdie", "CPU", "Core (Tctl", "CCD" };

            foreach (var priority in priorities)
            {
                var match = temps.FirstOrDefault(s =>
                    s.Name.Contains(priority, StringComparison.OrdinalIgnoreCase));
                if (match != null) return match.Temperature;
            }

            // Fallback to max of any core temps
            var cores = temps.Where(s =>
                s.Name.Contains("Core", StringComparison.OrdinalIgnoreCase) ||
                s.Name.Contains("CCD", StringComparison.OrdinalIgnoreCase)).ToList();
            if (cores.Count > 0) return cores.Max(s => s.Temperature);

            return temps[0].Temperature;
        }

        private string GetHardwareTypeIcon(HardwareType type) => type switch
        {
            HardwareType.Cpu => "🔲",
            HardwareType.GpuNvidia => "🎮",
            HardwareType.GpuAmd => "🎮",
            HardwareType.GpuIntel => "🎮",
            HardwareType.Motherboard => "🖥️",
            HardwareType.Storage => "💾",
            HardwareType.Network => "🌐",
            HardwareType.Cooler => "❄️",
            HardwareType.Memory => "📊",
            HardwareType.Psu => "⚡",
            HardwareType.Battery => "🔋",
            _ => "📟"
        };

        public string GetFullHardwareReport()
        {
            var sb = new System.Text.StringBuilder();
            sb.AppendLine("=== HotCPU Hardware Report ===");
            sb.AppendLine($"Generated: {DateTime.Now}");
            sb.AppendLine();

            sb.AppendLine("=== LibreHardwareMonitor Sensors ===");
            lock (_computerLock)
            {
                if (!_computerOpen)
                {
                    sb.AppendLine("(computer not open)");
                    return sb.ToString();
                }

                foreach (var hardware in _computer.Hardware)
                {
                    try
                    {
                        AppendHardwareSensorsRecursive(hardware, sb, depth: 0);
                    }
                    catch (Exception ex)
                    {
                        sb.AppendLine($"  (error reading hardware: {ex.Message})");
                    }
                    sb.AppendLine();
                }
            }

            return sb.ToString();
        }

        private void AppendHardwareSensorsRecursive(IHardware hardware, System.Text.StringBuilder sb, int depth)
        {
            hardware.Update();
            var indent = new string(' ', depth * 2);
            var sensorIndent = new string(' ', (depth + 1) * 2);
            var label = depth == 0 ? "Hardware" : "SubHardware";
            var typeSuffix = depth == 0 ? $" (Type: {hardware.HardwareType})" : "";

            sb.AppendLine($"{indent}- {label}: {hardware.Name}{typeSuffix}");

            foreach (var sensor in hardware.Sensors)
            {
                sb.AppendLine($"{sensorIndent}- Sensor: {sensor.Name} | Type: {sensor.SensorType} | Value: {sensor.Value}");
            }

            foreach (var subHardware in hardware.SubHardware)
            {
                AppendHardwareSensorsRecursive(subHardware, sb, depth + 1);
            }
        }

        private string GetUnitForSensorType(SensorType type) => type switch
        {
            SensorType.Temperature => "°C",
            SensorType.Voltage => "V",
            SensorType.Current => "A",
            SensorType.Power => "W",
            SensorType.Clock => "MHz",
            SensorType.Load => "%",
            SensorType.Fan => "RPM",
            SensorType.Flow => "L/h",
            SensorType.Control => "%",
            SensorType.Level => "%",
            SensorType.Factor => "x",
            SensorType.Data => "GB",
            SensorType.SmallData => "MB",
            SensorType.Throughput => "B/s", // LHM reports bytes per second
            SensorType.TimeSpan => "s",
            SensorType.Energy => "mWh",
            _ => ""
        };

        // Thermal-zone counters are expensive to create, so they are built once
        // and reused; the instance list is refreshed once a minute.
        private readonly Dictionary<string, PerformanceCounter> _thermalCounters = new();
        private DateTime _thermalInstancesRefreshedUtc = DateTime.MinValue;
        private static readonly TimeSpan ThermalInstanceRefreshInterval = TimeSpan.FromMinutes(1);

        private void RefreshThermalCounters()
        {
            if (_thermalCategory == null) return;
            if (DateTime.UtcNow - _thermalInstancesRefreshedUtc < ThermalInstanceRefreshInterval) return;
            _thermalInstancesRefreshedUtc = DateTime.UtcNow;

            var instanceNames = new HashSet<string>(_thermalCategory.GetInstanceNames());

            foreach (var gone in _thermalCounters.Keys.Where(k => !instanceNames.Contains(k)).ToList())
            {
                try { _thermalCounters[gone].Dispose(); } catch { }
                _thermalCounters.Remove(gone);
            }

            foreach (var instance in instanceNames)
            {
                if (_thermalCounters.ContainsKey(instance)) continue;
                try
                {
                    var counter = new PerformanceCounter("Thermal Zone Information", "High Precision Temperature", instance, readOnly: true);
                    counter.NextValue(); // prime: the first read of some counters is 0
                    _thermalCounters[instance] = counter;
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"[HotCPU PERF] Cannot open counter for {instance}: {ex.Message}");
                }
            }
        }

        private HardwareTemps GetPerformanceCounterTemperatures()
        {
            var temps = new HardwareTemps("Thermal Zones (Perf)", "🌡️", "ThermalZone");

            try
            {
                if (_thermalCategory == null) return temps;
                RefreshThermalCounters();

                foreach (var (instance, counter) in _thermalCounters)
                {
                    try
                    {
                        var rawValue = counter.NextValue();

                        // "High Precision Temperature" is typically in 1/10ths of Kelvin.
                        // Standard: 273.15 K = 0 C. So 3010 = 301.0 K = 27.85 C.
                        if (rawValue > 0)
                        {
                            float celsius = rawValue;

                            // Heuristic to determine unit
                            if (rawValue > 2000) // Likely 1/10 K (e.g. 3010)
                            {
                                celsius = (rawValue / 10.0f) - 273.15f;
                            }
                            else if (rawValue > 200) // Likely Kelvin (e.g. 301)
                            {
                                celsius = rawValue - 273.15f;
                            }
                            // Else assume Celsius

                            if (celsius > -50 && celsius < 200)
                            {
                                var id = $"Perf_TZ_{instance}";
                                UpdateHistory(id, celsius);
                                temps.Sensors.Add(new SensorTemp(instance, celsius, "Temperature", "°C", GetHistory(id), id));
                            }
                        }
                    }
                    catch (Exception ex)
                    {
                        System.Diagnostics.Debug.WriteLine($"[HotCPU PERF] Error reading instance {instance}: {ex.Message}");
                    }
                }
            }
            catch { }

            return temps;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;

            // Stop the timer first so OnTimerElapsed cannot re-enter while we
            // tear down native resources.
            try { _timer.Stop(); } catch { }
            try { _timer.Elapsed -= OnTimerElapsed; } catch { }
            try { _timer.Dispose(); } catch { }

            // Wait a little for a poll in progress, but never hang the UI
            // thread on exit (or at Windows sign-out) behind a stuck driver
            // call. If the lock is not free, the process is about to end and
            // Windows releases the handles anyway.
            bool locked = false;
            try
            {
                Monitor.TryEnter(_computerLock, TimeSpan.FromSeconds(2), ref locked);
                if (locked)
                {
                    if (_computerOpen)
                    {
                        try { _computer.Close(); } catch { }
                        _computerOpen = false;
                    }

                    foreach (var counter in _thermalCounters.Values)
                    {
                        try { counter.Dispose(); } catch { }
                    }
                    _thermalCounters.Clear();
                }
                else
                {
                    DebugLog.Warn("Temp", "Dispose: a sensor poll is still running; skipping hardware close");
                }
            }
            finally
            {
                if (locked) Monitor.Exit(_computerLock);
            }

            try { _gpuProcess?.Dispose(); } catch { }
            try { _systemProcess?.Dispose(); } catch { }

            // Without the lock a poll may still be using the guard: only tell
            // it that being ended now is not a crash.
            try
            {
                if (locked) _crashGuard?.Dispose();
                else _crashGuard?.Disarm();
            }
            catch { }
        }
    }

    // Data classes
    internal record SensorTemp(string Name, float Value, string Type, string Unit, float[] History, string Identifier = "")
    {
        public int RoundedValue
        {
            get
            {
                if (float.IsNaN(Value) || float.IsInfinity(Value)) return 0;
                return (int)Math.Round(Value);
            }
        }
        // Compat property, prefer Value
        public float Temperature => Value; 
    }

    internal record HardwareTemps(string Name, string Icon, string Type)
    {
        public List<SensorTemp> Sensors { get; } = new();
        public float? MaxTemp => Sensors
            .Where(s => s.Type == "Temperature")
            .OrderByDescending(s => s.Value)
            .Select(s => (float?)s.Value)
            .FirstOrDefault();
    }

    internal record TemperatureReading(
        float Temperature,
        string CpuName,
        AppSettings? Settings,
        List<HardwareTemps> AllTemps,
        CpuSensorStatus CpuStatus = CpuSensorStatus.Available)
    {
        public int RoundedTemperature =>
            float.IsNaN(Temperature) || float.IsInfinity(Temperature)
                ? 0
                : (int)Math.Round(Temperature);

        /// <summary>True when the tray should show a real CPU temperature.</summary>
        public bool HasCpuTemperature => CpuStatus == CpuSensorStatus.Available && Temperature > 0;

        public TemperatureLevel Level
        {
            get
            {
                var s = Settings ?? new AppSettings();
                // When there's no real CPU reading, stay Cool so the tray icon
                // renders in its neutral color instead of flickering through
                // Warm/Hot/Critical on zero.
                if (!HasCpuTemperature)
                    return TemperatureLevel.Cool;

                // Guard against NaN and negative sentinel temps. Pattern matching
                // with NaN falls through every branch (NaN comparisons are false),
                // which used to silently classify as Critical.
                if (float.IsNaN(Temperature) || float.IsInfinity(Temperature) || Temperature <= 0)
                    return TemperatureLevel.Cool;

                return s.CpuLimits.LevelOf(Temperature);
            }
        }

        public string DisplayText => HasCpuTemperature ? RoundedTemperature.ToString() : "--";

        /// <summary>The CPU's name and temperature, or why there is none.</summary>
        public string CpuTooltipText => HasCpuTemperature
            ? $"{CpuName}: {TemperatureFormat.Text(RoundedTemperature)}"
            : CpuStatus switch
            {
                CpuSensorStatus.DriverMissing     => $"{CpuName}: no sensor (PawnIO required)",
                CpuSensorStatus.ElevationRequired => $"{CpuName}: requires Administrator (PawnIO)",
                CpuSensorStatus.NotDetected       => "CPU not detected",
                _                                 => $"{CpuName}: --",
            };

        public string TooltipText
        {
            get
            {
                var parts = new List<string> { CpuTooltipText };

                var gpu = AllTemps.FirstOrDefault(h => h.Type.Contains("Gpu"));
                if (gpu?.MaxTemp != null)
                    parts.Add($"GPU: {TemperatureFormat.Text(gpu.MaxTemp.Value)}");

                return string.Join(" | ", parts);
            }
        }

        public string DetailedText
        {
            get
            {
                var lines = new List<string>();
                
                foreach (var hw in AllTemps.Where(h => h.Sensors.Any()))
                {
                    lines.Add($"\n{hw.Icon} {hw.Name}");
                    lines.Add(new string('─', 35));
                    
                    // Sort sensors: cores first (by number), then others
                    var sortedSensors = hw.Sensors
                        .OrderBy(s => !s.Name.Contains("Core", StringComparison.OrdinalIgnoreCase))
                        .ThenBy(s => HotCPU.Helpers.StringHelper.ExtractNumber(s.Name))
                        .ThenBy(s => s.Name);

                    foreach (var sensor in sortedSensors)
                    {
                        // Use correct unit and formatting
                        string val = sensor.Unit == "°C" || sensor.Unit == "%" || sensor.Unit == "RPM" 
                             ? sensor.RoundedValue.ToString() 
                             : sensor.Value.ToString("F1");

                        lines.Add(sensor.Unit == TemperatureFormat.CelsiusUnit
                            ? $"  {sensor.Name}: {TemperatureFormat.Text(sensor.Value)}"
                            : $"  {sensor.Name}: {val}{sensor.Unit}");
                    }
                }

                return lines.Any() ? string.Join("\n", lines) : "No temperature sensors found.";
            }
        }

        public List<CoreTemp> CoreTemps => AllTemps
            .Where(h => h.Type == "Cpu")
            .SelectMany(h => h.Sensors
                .Where(s => s.Type == "Temperature")
                .Select(s => new CoreTemp(s.Name, s.Value)))
            .ToList();
    }

    internal record CoreTemp(string Name, float Temperature)
    {
        public int RoundedTemp => (int)Math.Round(Temperature);
    }

    public enum TemperatureLevel { Cool, Warm, Hot, Critical }
}
