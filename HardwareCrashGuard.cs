using System;
using System.Collections.Generic;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Linq;
using System.Text;

namespace HotCPU
{
    /// <summary>
    /// Remembers which hardware HotCPU was reading when the process died, so
    /// the next start can skip it.
    ///
    /// Some GPU vendor libraries (nvml.dll, atiadlxx.dll, NvAPI) crash with an
    /// access violation on certain driver versions. A native access violation
    /// cannot be caught in .NET, so the app just disappears, and it crashes
    /// again on every start. Store crash reports showed this was the largest
    /// group of HotCPU crashes.
    ///
    /// Before each risky call the current stage (for example "GpuNvidia" or
    /// "Open") is written to a small memory-mapped file, and it is cleared
    /// afterwards. Memory-mapped pages are flushed by Windows even when the
    /// process is killed, so after a crash the file still names the stage.
    /// On the next start that stage is added to a block list, and
    /// TemperatureService leaves it out. The block list is reset when the app
    /// version changes, so an update (or new drivers) gets a fresh chance.
    /// </summary>
    internal sealed class HardwareCrashGuard : IDisposable
    {
        /// <summary>Stage name used while LibreHardwareMonitor opens the hardware.</summary>
        public const string OpenStage = "Open";

        /// <summary>Block-list entry: GPU enumeration is turned off.</summary>
        public const string OpenWithoutGpu = "Open:Gpu";

        /// <summary>Block-list entry: everything except CPU and motherboard is turned off.</summary>
        public const string OpenMinimal = "Open:Minimal";

        private const int StageBytes = 64;

        private readonly string _blockListPath;
        private readonly string _version;
        private readonly HashSet<string> _blocked = new(StringComparer.OrdinalIgnoreCase);
        private readonly MemoryMappedFile? _map;
        private readonly MemoryMappedViewAccessor? _view;
        private string _current = "";

        /// <summary>The stage the previous run crashed in, or null after a clean exit.</summary>
        public string? CrashedStage { get; }

        public IReadOnlyCollection<string> Blocked => _blocked;

        public HardwareCrashGuard(string directory, string version)
        {
            _version = version;
            _blockListPath = Path.Combine(directory, "hardware-blocklist.txt");
            string stagePath = Path.Combine(directory, "hardware-stage.bin");

            try
            {
                Directory.CreateDirectory(directory);
                LoadBlockList();

                CrashedStage = ReadStage(stagePath);
                if (!string.IsNullOrEmpty(CrashedStage))
                {
                    RecordCrash(CrashedStage);
                    SaveBlockList();
                }

                _map = MemoryMappedFile.CreateFromFile(
                    stagePath, FileMode.OpenOrCreate, null, StageBytes, MemoryMappedFileAccess.ReadWrite);
                _view = _map.CreateViewAccessor(0, StageBytes);
                WriteStage("");
            }
            catch (Exception ex)
            {
                // The guard is a safety net: if it cannot work (read-only
                // folder, file locked by a second instance), run without it.
                DebugLog.Error("CrashGuard", "Crash guard unavailable", ex);
                _view?.Dispose();
                _map?.Dispose();
                _view = null;
                _map = null;
            }
        }

        public static HardwareCrashGuard CreateDefault()
        {
            string dir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HotCPU");
            string version = typeof(HardwareCrashGuard).Assembly.GetName().Version?.ToString() ?? "0";
            return new HardwareCrashGuard(dir, version);
        }

        public bool IsBlocked(string stage) => _blocked.Contains(stage);

        /// <summary>Marks the start of a risky native call.</summary>
        public void Enter(string stage)
        {
            if (stage == _current) return;
            _current = stage;
            WriteStage(stage);
        }

        /// <summary>Marks the end of the risky native call.</summary>
        public void Exit() => Enter("");

        /// <summary>
        /// Turns a crash stage into block-list entries. A crash while opening
        /// the hardware first turns GPUs off (their vendor libraries are the
        /// usual cause), and on a second crash keeps only CPU and motherboard.
        /// </summary>
        internal void RecordCrash(string stage)
        {
            if (string.Equals(stage, OpenStage, StringComparison.OrdinalIgnoreCase))
            {
                if (_blocked.Add(OpenWithoutGpu))
                    DebugLog.Warn("CrashGuard", "Previous run crashed while opening hardware; GPU monitoring turned off");
                else if (_blocked.Add(OpenMinimal))
                    DebugLog.Warn("CrashGuard", "Previous run crashed again while opening hardware; only CPU and motherboard stay on");
            }
            else if (_blocked.Add(stage))
            {
                DebugLog.Warn("CrashGuard", $"Previous run crashed while reading {stage}; it will be skipped");
            }
        }

        private void WriteStage(string stage)
        {
            if (_view == null) return;
            try
            {
                var bytes = new byte[StageBytes];
                Encoding.ASCII.GetBytes(stage, 0, Math.Min(stage.Length, StageBytes - 1), bytes, 0);
                _view.WriteArray(0, bytes, 0, StageBytes);
            }
            catch
            {
                // Never let the guard itself break a poll.
            }
        }

        private static string? ReadStage(string path)
        {
            if (!File.Exists(path)) return null;
            var bytes = File.ReadAllBytes(path);
            int end = Array.IndexOf(bytes, (byte)0);
            if (end < 0) end = bytes.Length;
            string stage = Encoding.ASCII.GetString(bytes, 0, end).Trim();
            return stage.Length == 0 ? null : stage;
        }

        private void LoadBlockList()
        {
            if (!File.Exists(_blockListPath)) return;
            var lines = File.ReadAllLines(_blockListPath);
            // First line is the app version the list was written for. A new
            // version starts with an empty list.
            if (lines.Length == 0 || lines[0].Trim() != _version) return;
            foreach (var line in lines.Skip(1))
            {
                var entry = line.Trim();
                if (entry.Length > 0) _blocked.Add(entry);
            }
        }

        private void SaveBlockList()
        {
            try
            {
                File.WriteAllLines(_blockListPath, new[] { _version }.Concat(_blocked.OrderBy(s => s)));
            }
            catch (Exception ex)
            {
                DebugLog.Error("CrashGuard", "Could not save hardware block list", ex);
            }
        }

        public void Dispose()
        {
            // A clean shutdown is not a crash.
            WriteStage("");
            try { _view?.Flush(); } catch { }
            _view?.Dispose();
            _map?.Dispose();
        }
    }
}
