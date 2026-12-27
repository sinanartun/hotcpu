using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Linq;
using System.Text;
using System.Threading;

namespace HotCPU
{
    /// <summary>
    /// Remembers which hardware HotCPU was reading when the process died, so
    /// the next start can skip it.
    ///
    /// Some hardware libraries crash with an access violation. .NET cannot
    /// catch that, so the app just disappears, possibly on every start.
    /// Graphics cards, the usual cause, are read in their own process (see
    /// <see cref="GpuSensorProcess"/>); this guard covers everything else.
    ///
    /// Before each risky call the current stage (for example "Storage" or
    /// "Open") is written to a small memory-mapped file, and it is cleared
    /// afterwards. Memory-mapped pages are flushed by Windows even when the
    /// process is killed, so after a crash the file still names the stage.
    ///
    /// The file looks the same when the process was ended from outside (Task
    /// Manager, a Store update), so one such ending is only remembered. The
    /// stage is blocked, and TemperatureService leaves it out, when the next
    /// run ends in the same stage. The list is reset when the app version
    /// changes, and the user can clear it from the tray menu.
    /// </summary>
    internal sealed class HardwareCrashGuard : IDisposable
    {
        /// <summary>Stage name used while LibreHardwareMonitor opens the hardware.</summary>
        public const string OpenStage = "Open";

        /// <summary>Block-list entry: everything except CPU and motherboard is turned off.</summary>
        public const string OpenMinimal = "Open:Minimal";

        private const int StageBytes = 64;
        private const string SuspectPrefix = "suspect:";

        /// <summary>
        /// How long a start waits for a stage file that is in use. After a
        /// restart the old copy can hold it a moment longer, while its last
        /// sensor poll ends; an antivirus scan can hold it too.
        /// </summary>
        private static readonly TimeSpan BusyFileWait = TimeSpan.FromSeconds(3);

        private readonly string _blockListPath;
        private readonly string _version;
        private readonly HashSet<string> _blocked = new(StringComparer.OrdinalIgnoreCase);
        private readonly MemoryMappedFile? _map;
        private readonly MemoryMappedViewAccessor? _view;
        private readonly object _stageLock = new();
        private string? _suspect;
        private string _current = "";
        private bool _disarmed;

        /// <summary>The stage the previous run ended in, or null after a clean exit.</summary>
        public string? CrashedStage { get; }

        public IReadOnlyCollection<string> Blocked => _blocked;

        public HardwareCrashGuard(string directory, string version)
            : this(directory, version, BusyFileWait)
        {
        }

        internal HardwareCrashGuard(string directory, string version, TimeSpan busyFileWait)
        {
            _version = version;
            _blockListPath = Path.Combine(directory, "hardware-blocklist.txt");
            string stagePath = Path.Combine(directory, "hardware-stage.bin");

            try
            {
                Directory.CreateDirectory(directory);
                LoadBlockList();

                _map = OpenStageFile(stagePath, busyFileWait);
                _view = _map.CreateViewAccessor(0, StageBytes);

                CrashedStage = ReadStage(_view);
                if (!string.IsNullOrEmpty(CrashedStage))
                {
                    RecordCrash(CrashedStage);
                    SaveBlockList();
                }

                WriteStage("");
            }
            catch (Exception ex)
            {
                // The guard is a safety net: if it cannot work (read-only
                // folder, file still in use after the wait), run without it.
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
            lock (_stageLock)
            {
                if (_disarmed || stage == _current) return;
                _current = stage;
                WriteStage(stage);
            }
        }

        /// <summary>Marks the end of the risky native call.</summary>
        public void Exit() => Enter("");

        /// <summary>
        /// The process is about to end on purpose (exit, Windows shutdown).
        /// From here on, being ended in the middle of a call is not a crash.
        /// </summary>
        public void Disarm()
        {
            lock (_stageLock)
            {
                if (_disarmed) return;
                _disarmed = true;
                WriteStage("");
                try { _view?.Flush(); } catch { }
                if (_suspect != null)
                {
                    _suspect = null;
                    SaveBlockList();
                }
            }
        }

        /// <summary>Gives all skipped hardware another chance.</summary>
        public void ClearBlocked()
        {
            lock (_stageLock)
            {
                _blocked.Clear();
                _suspect = null;
                SaveBlockList();
            }
        }

        /// <summary>
        /// Handles a run that ended inside <paramref name="stage"/>: the first
        /// time it is only remembered, the second time in a row it is blocked.
        /// </summary>
        internal void RecordCrash(string stage)
        {
            if (!string.Equals(stage, _suspect, StringComparison.OrdinalIgnoreCase))
            {
                _suspect = stage;
                DebugLog.Warn("CrashGuard", $"Previous run ended during '{stage}'; it will be skipped if that happens again");
                return;
            }

            _suspect = null;
            bool open = string.Equals(stage, OpenStage, StringComparison.OrdinalIgnoreCase);
            if (_blocked.Add(open ? OpenMinimal : stage))
            {
                DebugLog.Warn("CrashGuard", open
                    ? "Two runs in a row ended while opening hardware; only CPU, motherboard and GPU stay on"
                    : $"Two runs in a row ended while reading {stage}; it will be skipped");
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

        /// <summary>Opens the stage file, and tries again for a while when another process is using it.</summary>
        private static MemoryMappedFile OpenStageFile(string path, TimeSpan busyFileWait)
        {
            var clock = Stopwatch.StartNew();
            while (true)
            {
                try
                {
                    var map = MemoryMappedFile.CreateFromFile(
                        path, FileMode.OpenOrCreate, null, StageBytes, MemoryMappedFileAccess.ReadWrite);
                    if (clock.ElapsedMilliseconds >= 100)
                        DebugLog.Info("CrashGuard", $"Stage file was in use; opened after {clock.ElapsedMilliseconds} ms");
                    return map;
                }
                catch (IOException ex) when (IsInUse(ex) && clock.Elapsed < busyFileWait)
                {
                    Thread.Sleep(100);
                }
            }
        }

        private static bool IsInUse(IOException ex)
        {
            const int sharingViolation = unchecked((int)0x80070020);
            const int lockViolation = unchecked((int)0x80070021);
            return ex.HResult is sharingViolation or lockViolation;
        }

        private static string? ReadStage(MemoryMappedViewAccessor view)
        {
            var bytes = new byte[StageBytes];
            view.ReadArray(0, bytes, 0, StageBytes);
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
                if (entry.StartsWith(SuspectPrefix, StringComparison.Ordinal))
                    _suspect = entry.Substring(SuspectPrefix.Length);
                else if (entry.Length > 0)
                    _blocked.Add(entry);
            }
        }

        private void SaveBlockList()
        {
            try
            {
                var lines = new List<string> { _version };
                lines.AddRange(_blocked.OrderBy(s => s));
                if (_suspect != null) lines.Add(SuspectPrefix + _suspect);
                File.WriteAllLines(_blockListPath, lines);
            }
            catch (Exception ex)
            {
                DebugLog.Error("CrashGuard", "Could not save hardware block list", ex);
            }
        }

        public void Dispose()
        {
            // A clean shutdown is not a crash.
            Disarm();
            _view?.Dispose();
            _map?.Dispose();
        }
    }
}
