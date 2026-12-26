using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;

namespace HotCPU
{
    /// <summary>One GPU as sent from the worker process to HotCPU.</summary>
    internal sealed record GpuHardwareData(string Name, string Icon, string Type, List<GpuSensorData> Sensors);

    internal sealed record GpuSensorData(string Name, float Value, string Type, string Unit, string Id);

    /// <summary>
    /// Reads the graphics cards in a separate process.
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
    internal sealed class GpuSensorProcess : IDisposable
    {
        /// <summary>This many failures within <see cref="FailureWindow"/> turn GPU readings off.</summary>
        internal const int MaxFailures = 5;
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
        private static readonly TimeSpan MissingGpuRecycle = TimeSpan.FromSeconds(60);
        private static readonly TimeSpan MissingGpuRecycleMax = TimeSpan.FromMinutes(10);

        private readonly object _gate = new();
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
        private TimeSpan _recycleAfter = MissingGpuRecycle;
        private List<GpuHardwareData>? _latest;
        private bool _latestIsNew;
        private bool _gaveUp;
        private bool _disposed;

        public GpuSensorProcess() : this(DefaultStartInfo) { }

        internal GpuSensorProcess(Func<ProcessStartInfo> startInfo, Func<DateTime>? now = null)
        {
            _startInfo = startInfo;
            _now = now ?? (() => DateTime.UtcNow);
        }

        /// <summary>True when the worker kept failing and GPU readings are off until <see cref="Retry"/>.</summary>
        public bool GaveUp { get { lock (_gate) return _gaveUp; } }

        private static ProcessStartInfo DefaultStartInfo() => StartInfoFor(AppContext.BaseDirectory);

        /// <summary>The Rust worker next to the app, or this program itself where it is missing.</summary>
        internal static ProcessStartInfo StartInfoFor(string appFolder)
        {
            string rust = System.IO.Path.Combine(appFolder, "sensors", "hotcpu-sensors.exe");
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
        public (IReadOnlyList<GpuHardwareData> Hardware, bool IsNew) Read(TimeSpan wait)
        {
            bool waitForAnswer;
            lock (_gate)
            {
                if (_disposed || _gaveUp) return (Array.Empty<GpuHardwareData>(), false);
                EnsureRunning();
                if (_process != null && !_pending) SendRequest();
                waitForAnswer = _pending;
            }

            if (waitForAnswer) _answered.WaitOne(wait);

            lock (_gate)
            {
                if (_disposed || _latest == null) return (Array.Empty<GpuHardwareData>(), false);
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
                else if (!_pending && _hasAnswered && IsGpuMissing() && now - _startedAt > _recycleAfter)
                {
                    DebugLog.Info("Gpu", "A graphics card is missing; restarting the GPU worker to look for it again");
                    _recycleAfter = _recycleAfter * 2 > MissingGpuRecycleMax ? MissingGpuRecycleMax : _recycleAfter * 2;
                    StopWorker(kill: false);
                }
            }

            if (_process == null && !_gaveUp && now >= _nextStart)
                StartWorker();
        }

        private bool IsGpuMissing()
        {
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
                DebugLog.Error("Gpu", "Could not start the GPU worker", ex);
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
            List<GpuHardwareData>? data = null;
            if (line != null)
            {
                try { data = JsonSerializer.Deserialize<List<GpuHardwareData>>(line); }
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
                    if (!IsGpuMissing()) _recycleAfter = MissingGpuRecycle;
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

            if (_failures.Count >= MaxFailures)
            {
                _gaveUp = true;
                DebugLog.Warn("Gpu", $"GPU {reason}; {_failures.Count} failures in a short time, GPU readings turned off");
                return;
            }

            var delay = RestartDelays[Math.Min(_failures.Count, RestartDelays.Length) - 1];
            _nextStart = now + delay;
            DebugLog.Warn("Gpu", $"GPU {reason}; restarting it in {delay.TotalSeconds:0} s");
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
