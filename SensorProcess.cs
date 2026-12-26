using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;

namespace HotCPU
{
    /// <summary>One device as sent from a worker process to HotCPU.</summary>
    internal sealed record WorkerHardware(string Name, string Icon, string Type, List<WorkerSensor> Sensors);

    internal sealed record WorkerSensor(string Name, float Value, string Type, string Unit, string Id);

    /// <summary>
    /// Reads sensors in a separate process. HotCPU has two of them: one for the
    /// graphics cards and one for the parts in <see cref="SystemParts"/>.
    ///
    /// The GPU vendor libraries (atiadlxx.dll, nvml.dll) can crash with an
    /// access violation, for example while a graphics driver is being updated:
    /// the driver then removes shared memory that LibreHardwareMonitor still
    /// reads. .NET cannot catch that, so it would end HotCPU. Here it only ends
    /// the worker (rust/sensors, or <see cref="GpuSensorWorker"/> when that was not
    /// built), which is started again after
    /// a short pause. A worker that hangs in a driver call is ended the same way.
    ///
    /// Protocol: one request line on stdin, one JSON line on stdout. The worker
    /// exits when stdin closes, so it never outlives HotCPU.
    /// </summary>
    internal sealed class SensorProcess : IDisposable
    {
        /// <summary>What the second process reads. The order is the one in which it answers.</summary>
        internal const string SystemParts = "motherboard cpu memory controllers storage network psu battery";

        /// <summary>This many failures within <see cref="FailureWindow"/> turn the readings off.</summary>
        internal const int MaxFailures = 5;

        /// <summary>
        /// The same for <see cref="SystemParts"/>. LibreHardwareMonitor can take over
        /// there, so it does before the longer pauses leave the CPU without a temperature.
        /// </summary>
        internal const int MaxSystemFailures = 3;

        internal static readonly TimeSpan FailureWindow = TimeSpan.FromMinutes(10);

        private static readonly TimeSpan[] RestartDelays =
        {
            TimeSpan.FromSeconds(2), TimeSpan.FromSeconds(5), TimeSpan.FromSeconds(15), TimeSpan.FromSeconds(45),
        };

        // Loading the vendor libraries can take several seconds, so the first
        // answer of a worker gets more time.
        private static readonly TimeSpan FirstAnswerTimeout = TimeSpan.FromSeconds(60);
        private static readonly TimeSpan AnswerTimeout = TimeSpan.FromSeconds(20);

        // A worker started in the middle of a driver update may not find the
        // card at all. It is replaced after this time (doubling up to the max).
        private static readonly TimeSpan MissingRecycle = TimeSpan.FromSeconds(60);
        private static readonly TimeSpan MissingRecycleMax = TimeSpan.FromMinutes(10);

        private readonly object _gate = new();
        private readonly string _name;
        private readonly bool _replaceWhenMissing;
        private readonly int _maxFailures;
        private readonly Func<ProcessStartInfo> _startInfo;
        private readonly Func<DateTime> _now;
        private readonly AutoResetEvent _answered = new(false);
        private readonly Queue<DateTime> _failures = new();
        private readonly HashSet<string> _seen = new(StringComparer.Ordinal);

        private Process? _process;
        private DateTime _startedAt;
        private DateTime _nextStart = DateTime.MinValue;
        private DateTime _requestedAt;
        private bool _pending;
        private bool _hasAnswered;
        private TimeSpan _recycleAfter = MissingRecycle;
        private List<WorkerHardware>? _latest;
        private bool _latestIsNew;
        private bool _gaveUp;
        private bool _disposed;

        /// <param name="name">For the log.</param>
        /// <param name="replaceWhenMissing">
        /// Start the worker again when a device disappears. Right for graphics
        /// cards; disks and network connections come and go by themselves.
        /// </param>
        internal SensorProcess(string name, bool replaceWhenMissing, Func<ProcessStartInfo> startInfo, Func<DateTime>? now = null, int maxFailures = MaxFailures)
        {
            _name = name;
            _replaceWhenMissing = replaceWhenMissing;
            _maxFailures = maxFailures;
            _startInfo = startInfo;
            _now = now ?? (() => DateTime.UtcNow);
        }

        public static SensorProcess ForGpus() =>
            new("GPU", replaceWhenMissing: true, () => GpuStartInfo(AppContext.BaseDirectory));

        /// <summary>Null when the Rust worker is missing; LibreHardwareMonitor then reads these parts.</summary>
        public static SensorProcess? ForSystem() => ForSystem(AppContext.BaseDirectory);

        internal static SensorProcess? ForSystem(string appFolder)
        {
            string worker = RustWorker(appFolder);
            return System.IO.File.Exists(worker)
                ? new("system", replaceWhenMissing: false, () => new() { FileName = worker, Arguments = SystemParts }, maxFailures: MaxSystemFailures)
                : null;
        }

        /// <summary>True when the worker kept failing and its readings are off until <see cref="Retry"/>.</summary>
        public bool GaveUp { get { lock (_gate) return _gaveUp; } }

        private static string RustWorker(string appFolder) =>
            System.IO.Path.Combine(appFolder, "sensors", "hotcpu-sensors.exe");

        /// <summary>The Rust worker next to the app, or this program itself where it is missing.</summary>
        internal static ProcessStartInfo GpuStartInfo(string appFolder)
        {
            string rust = RustWorker(appFolder);
            return System.IO.File.Exists(rust)
                ? new() { FileName = rust, Arguments = "gpu" }
                : new()
                {
                    FileName = Environment.ProcessPath ?? System.Windows.Forms.Application.ExecutablePath,
                    Arguments = Program.GpuWorkerArg,
                };
        }

        /// <summary>
        /// Asks the worker for new values and waits up to <paramref name="wait"/>
        /// for them. Returns the newest known values (<c>IsNew</c> is false when
        /// they were returned before), or an empty list when there are none.
        /// </summary>
        public (IReadOnlyList<WorkerHardware> Hardware, bool IsNew) Read(TimeSpan wait)
        {
            bool waitForAnswer;
            lock (_gate)
            {
                if (_disposed || _gaveUp) return (Array.Empty<WorkerHardware>(), false);
                EnsureRunning();
                if (_process != null && !_pending) SendRequest();
                waitForAnswer = _pending;
            }

            if (waitForAnswer) _answered.WaitOne(wait);

            lock (_gate)
            {
                if (_disposed || _latest == null) return (Array.Empty<WorkerHardware>(), false);
                bool isNew = _latestIsNew;
                _latestIsNew = false;
                return (_latest, isNew);
            }
        }

        /// <summary>Forgets earlier failures and starts the worker again on the next read.</summary>
        public void Retry()
        {
            lock (_gate)
            {
                _failures.Clear();
                _gaveUp = false;
                _nextStart = DateTime.MinValue;
            }
        }

        /// <summary>Starts the worker again on the next read, so that it opens the drivers anew.</summary>
        public void Restart()
        {
            lock (_gate)
            {
                StopWorker(kill: false);
                _nextStart = DateTime.MinValue;
            }
        }

        // Caller holds _gate.
        private void EnsureRunning()
        {
            var now = _now();
            if (_process != null)
            {
                if (HasExited(_process))
                {
                    OnFailure($"worker ended unexpectedly (exit code {ExitCodeText(_process)})");
                }
                else if (_pending && now - _requestedAt > (_hasAnswered ? AnswerTimeout : FirstAnswerTimeout))
                {
                    OnFailure("worker stopped answering");
                }
                else if (!_pending && _hasAnswered && IsDeviceMissing() && now - _startedAt > _recycleAfter)
                {
                    DebugLog.Info("Sensors", $"A device is missing; restarting the {_name} worker to look for it again");
                    _recycleAfter = _recycleAfter * 2 > MissingRecycleMax ? MissingRecycleMax : _recycleAfter * 2;
                    StopWorker(kill: false);
                }
            }

            if (_process == null && !_gaveUp && now >= _nextStart)
                StartWorker();
        }

        private bool IsDeviceMissing()
        {
            if (!_replaceWhenMissing) return false;
            var present = _latest?.Select(h => h.Name).ToHashSet() ?? new HashSet<string>();
            return _seen.Any(name => !present.Contains(name));
        }

        private void StartWorker()
        {
            Process? process = null;
            try
            {
                var psi = _startInfo();
                psi.UseShellExecute = false;
                psi.CreateNoWindow = true;
                psi.RedirectStandardInput = true;
                psi.RedirectStandardOutput = true;
                psi.StandardOutputEncoding = Encoding.UTF8;

                process = new Process { StartInfo = psi };
                var started = process;
                process.OutputDataReceived += (_, e) => OnOutput(started, e.Data);

                _pending = false;
                _hasAnswered = false;
                _startedAt = _now();
                process.Start();
                process.BeginOutputReadLine();
                _process = process;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Sensors", $"Could not start the {_name} worker", ex);
                _process = process;
                OnFailure("worker did not start");
            }
        }

        private void SendRequest()
        {
            try
            {
                _answered.Reset();
                _process!.StandardInput.WriteLine("read");
                _process.StandardInput.Flush();
                _pending = true;
                _requestedAt = _now();
            }
            catch (Exception)
            {
                // The pipe is broken because the worker just ended. The next
                // read notices the exit and restarts it.
            }
        }

        private void OnOutput(Process sender, string? line)
        {
            // Null means the pipe closed: wake the reader, so a crash does not
            // cost the full wait.
            List<WorkerHardware>? data = null;
            if (line != null)
            {
                try { data = JsonSerializer.Deserialize<List<WorkerHardware>>(line); }
                catch (JsonException) { return; } // not one of our answers
                if (data == null) return;
            }

            lock (_gate)
            {
                if (_disposed || !ReferenceEquals(sender, _process)) return;
                if (data != null)
                {
                    _latest = data;
                    _latestIsNew = true;
                    _pending = false;
                    _hasAnswered = true;
                    foreach (var hw in data) _seen.Add(hw.Name);
                    if (!IsDeviceMissing()) _recycleAfter = MissingRecycle;
                }
                else
                {
                    _latest = null;
                }
                _answered.Set();
            }
        }

        private void OnFailure(string reason)
        {
            StopWorker(kill: true);

            var now = _now();
            _failures.Enqueue(now);
            while (_failures.Count > 0 && now - _failures.Peek() > FailureWindow) _failures.Dequeue();

            if (_failures.Count >= _maxFailures)
            {
                _gaveUp = true;
                DebugLog.Warn("Sensors", $"{_name} {reason}; {_failures.Count} failures in a short time, not started again");
                return;
            }

            var delay = RestartDelays[Math.Min(_failures.Count, RestartDelays.Length) - 1];
            _nextStart = now + delay;
            DebugLog.Warn("Sensors", $"{_name} {reason}; restarting it in {delay.TotalSeconds:0} s");
        }

        private void StopWorker(bool kill)
        {
            var process = _process;
            _process = null;
            _pending = false;
            _latest = null;
            _latestIsNew = false;
            if (process == null) return;

            // A closed stdin makes the worker release the drivers and exit.
            try { process.StandardInput.Close(); } catch { }
            if (kill)
            {
                try { if (!process.HasExited) process.Kill(); } catch { }
            }
            try { process.Dispose(); } catch { }
        }

        private static bool HasExited(Process process)
        {
            try { return process.HasExited; }
            catch { return true; }
        }

        private static string ExitCodeText(Process process)
        {
            try { return $"0x{process.ExitCode:X8}"; }
            catch { return "unknown"; }
        }

        public void Dispose()
        {
            lock (_gate)
            {
                if (_disposed) return;
                _disposed = true;
                StopWorker(kill: false);
                _answered.Set();
            }
        }
    }
}
