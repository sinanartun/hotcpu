using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace HotCPU
{
    /// <summary>One reading of a disk. The byte counters run since Windows started.</summary>
    internal sealed record DiskSample(
        string Id, string Name, string Volumes, bool IsSystem, double? TemperatureC,
        long UsedBytes, long TotalBytes, long BytesRead, long BytesWritten);

    /// <summary>Model of a disk, for the hardware details of a benchmark score.</summary>
    internal sealed record DiskModel(string Name, string Serial, int Bus, long Bytes, bool IsSystem)
    {
        // STORAGE_BUS_TYPE
        public const int BusRaid = 8, BusSpaces = 16;

        /// <summary>Not FireWire (4), USB (7), iSCSI (9), an SD card (12) or a virtual disk (14, 15).</summary>
        public bool IsInternal => Bus is not (4 or 7 or 9 or 12 or 14 or 15);
    }

    /// <summary>A disk as the widget shows it. Speeds are in bytes per second.</summary>
    internal sealed record DiskSnapshot(
        string Id, string Name, string Volumes, bool IsSystem, double? TemperatureC,
        long UsedBytes, long TotalBytes, double ReadSpeed, double WriteSpeed, double PeakSpeed,
        float[] ReadHistory, float[] WriteHistory)
    {
        /// <summary>Null when Windows sees no volume on the disk.</summary>
        public double? UsedPercent => TotalBytes > 0 ? 100.0 * UsedBytes / TotalBytes : null;
        public long FreeBytes => Math.Max(0, TotalBytes - UsedBytes);
        public string Label => Volumes.Length == 0 ? Name : $"{Name} ({Volumes})";
    }

    /// <summary>Turns disk samples into speeds and keeps their history.</summary>
    internal sealed class DiskTracker
    {
        private const int MaxHistorySamples = 40;
        // Longer ago (widget hidden, PC asleep): an average over that time says nothing about now.
        private const double MaxGapSeconds = 30;

        private sealed class State
        {
            public long Read, Written;
            public double Peak;
            public readonly Queue<float> Reads = new(), Writes = new();
        }

        private readonly Dictionary<string, State> _states = new();
        private DateTime? _lastUtc;

        public IReadOnlyList<DiskSnapshot> Record(IReadOnlyList<DiskSample> samples, DateTime utcNow)
        {
            double seconds = _lastUtc is DateTime last ? (utcNow - last).TotalSeconds : 0;
            bool comparable = seconds is > 0 and <= MaxGapSeconds;
            _lastUtc = utcNow;

            var result = new List<DiskSnapshot>();
            foreach (var s in samples)
            {
                double read = 0, write = 0;
                if (!_states.TryGetValue(s.Id, out var state))
                    _states[s.Id] = state = new State();
                else if (comparable)
                {
                    read = Math.Max(0, s.BytesRead - state.Read) / seconds;
                    write = Math.Max(0, s.BytesWritten - state.Written) / seconds;
                    Push(state.Reads, read);
                    Push(state.Writes, write);
                }
                state.Read = s.BytesRead;
                state.Written = s.BytesWritten;
                state.Peak = Math.Max(state.Peak, read + write);
                result.Add(new DiskSnapshot(
                    s.Id, s.Name, s.Volumes, s.IsSystem, s.TemperatureC, s.UsedBytes, s.TotalBytes,
                    read, write, state.Peak, state.Reads.ToArray(), state.Writes.ToArray()));
            }
            foreach (var gone in _states.Keys.Except(samples.Select(s => s.Id)).ToList())
                _states.Remove(gone);
            return result;
        }

        private static void Push(Queue<float> queue, double value)
        {
            queue.Enqueue((float)value);
            while (queue.Count > MaxHistorySamples) queue.Dequeue();
        }

        /// <summary>The chosen disk, or the Windows disk when none is chosen or it is not connected.</summary>
        public static DiskSnapshot? Select(IReadOnlyList<DiskSnapshot> disks, string? chosenId) =>
            disks.FirstOrDefault(d => d.Id == chosenId)
            ?? disks.FirstOrDefault(d => d.IsSystem)
            ?? disks.FirstOrDefault();
    }

    /// <summary>
    /// Reads the disks through Windows itself. Unlike LibreHardwareMonitor's
    /// storage sensors this needs no Administrator rights.
    /// </summary>
    internal sealed class DiskMonitor
    {
        private const int MaxDisks = 32;
        private readonly DiskTracker _tracker = new();
        private int _busy;

        /// <summary>
        /// Reads all disks in the background and hands over the result on that
        /// thread. Skipped while the last read is still waiting for a slow disk.
        /// </summary>
        public void Poll(TemperatureReading? reading, Action<IReadOnlyList<DiskSnapshot>> done)
        {
            if (Interlocked.Exchange(ref _busy, 1) == 1) return;
            System.Threading.Tasks.Task.Run(() =>
            {
                try
                {
                    var samples = ReadDisks()
                        .Select(s => s.TemperatureC is null ? s with { TemperatureC = FindTemperature(reading, s.Name) } : s)
                        .ToList();
                    done(_tracker.Record(samples, DateTime.UtcNow));
                }
                catch (Exception ex) { DebugLog.Error("Disk", "Reading the disks failed", ex); }
                finally { Volatile.Write(ref _busy, 0); }
            });
        }

        /// <summary>
        /// Many SATA disks only report their temperature to LibreHardwareMonitor.
        /// Two disks of one model cannot be told apart there, so those get none.
        /// </summary>
        internal static double? FindTemperature(TemperatureReading? reading, string diskName)
        {
            var matches = reading?.AllTemps
                .Where(h => h.Type == "Storage" && string.Equals(h.Name.Trim(), diskName, StringComparison.OrdinalIgnoreCase))
                .ToList();
            if (matches is not { Count: 1 }) return null;
            var sensor = matches[0].Sensors.FirstOrDefault(s => s.Type == "Temperature" && s.Value > 0);
            return sensor?.Value;
        }

        internal static List<DiskSample> ReadDisks()
        {
            var volumes = ReadVolumes();
            string systemRoot = Path.GetPathRoot(Environment.SystemDirectory) ?? @"C:\";
            var result = new List<DiskSample>();
            var ids = new HashSet<string>();
            for (int i = 0; i < MaxDisks; i++)
            {
                using var disk = Open($@"\\.\PhysicalDrive{i}");
                if (disk.IsInvalid) continue;
                if (Query(disk, IOCTL_DISK_PERFORMANCE, null, 88) is not { } perf) continue;

                var mine = volumes.Where(v => v.Disk == i).ToList();
                var (name, serial, removable, _) = ReadIdentity(disk);
                if (removable && mine.Count == 0) continue; // An empty card reader.
                if (name.Length == 0) name = $"Disk {i}";

                string id = $"{name}|{serial}";
                if (!ids.Add(id)) ids.Add(id += $"|{i}");
                result.Add(new DiskSample(
                    id, name, string.Join(" ", mine.Select(v => v.Root.TrimEnd('\\'))),
                    mine.Any(v => string.Equals(v.Root, systemRoot, StringComparison.OrdinalIgnoreCase)),
                    ReadTemperature(disk), mine.Sum(v => v.Used), mine.Sum(v => v.Total),
                    BitConverter.ToInt64(perf, 0), BitConverter.ToInt64(perf, 8)));
            }
            return result;
        }

        /// <summary>The models of all connected disks.</summary>
        internal static List<DiskModel> ReadModels()
        {
            string systemRoot = Path.GetPathRoot(Environment.SystemDirectory) ?? @"C:\";
            var systemDisks = ReadVolumes()
                .Where(v => string.Equals(v.Root, systemRoot, StringComparison.OrdinalIgnoreCase))
                .Select(v => v.Disk).ToList();
            var result = new List<DiskModel>();
            for (int i = 0; i < MaxDisks; i++)
            {
                using var disk = Open($@"\\.\PhysicalDrive{i}");
                if (disk.IsInvalid) continue;
                var (name, serial, removable, bus) = ReadIdentity(disk);
                if (removable || name.Length == 0) continue;
                // DISK_GEOMETRY_EX: the size follows the 24 bytes of DISK_GEOMETRY.
                long bytes = Query(disk, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, null, 256) is { } g ? BitConverter.ToInt64(g, 24) : 0;
                result.Add(new DiskModel(name, serial, bus, bytes, systemDisks.Contains(i)));
            }
            return result;
        }

        private sealed record Volume(string Root, int Disk, long Used, long Total);

        private static List<Volume> ReadVolumes()
        {
            var result = new List<Volume>();
            foreach (var drive in DriveInfo.GetDrives())
            {
                try
                {
                    if (drive.DriveType is not (DriveType.Fixed or DriveType.Removable) || !drive.IsReady) continue;
                    using var volume = Open($@"\\.\{drive.Name.TrimEnd('\\')}");
                    if (volume.IsInvalid) continue;
                    // STORAGE_DEVICE_NUMBER: type, disk number, partition number.
                    if (Query(volume, IOCTL_STORAGE_GET_DEVICE_NUMBER, null, 12) is not { } number) continue;
                    result.Add(new Volume(drive.Name, BitConverter.ToInt32(number, 4), drive.TotalSize - drive.TotalFreeSpace, drive.TotalSize));
                }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
            }
            return result;
        }

        private static (string Name, string Serial, bool Removable, int Bus) ReadIdentity(SafeFileHandle disk)
        {
            // STORAGE_DEVICE_DESCRIPTOR: texts are given as offsets from its start.
            if (Query(disk, IOCTL_STORAGE_QUERY_PROPERTY, PropertyQuery(StorageDeviceProperty), 1024) is not { } d)
                return ("", "", false, 0);
            string vendor = Text(d, 12), product = Text(d, 16);
            return ($"{vendor} {product}".Trim(), Text(d, 24), d[10] != 0, BitConverter.ToInt32(d, 28));
        }

        private static string Text(byte[] data, int offsetField)
        {
            int start = BitConverter.ToInt32(data, offsetField);
            if (start <= 0 || start >= data.Length) return "";
            int end = Array.IndexOf(data, (byte)0, start);
            return Encoding.ASCII.GetString(data, start, (end < 0 ? data.Length : end) - start).Trim();
        }

        private static double? ReadTemperature(SafeFileHandle disk)
        {
            foreach (int property in new[] { StorageDeviceTemperatureProperty, StorageAdapterTemperatureProperty })
            {
                if (Query(disk, IOCTL_STORAGE_QUERY_PROPERTY, PropertyQuery(property), 1024) is { } d && ParseTemperature(d) is double t)
                    return t;
            }
            return null;
        }

        /// <summary>First sensor of a STORAGE_TEMPERATURE_DATA_DESCRIPTOR, in °C.</summary>
        internal static double? ParseTemperature(byte[] descriptor)
        {
            if (descriptor.Length < 28 || BitConverter.ToInt16(descriptor, 12) < 1) return null;
            short celsius = BitConverter.ToInt16(descriptor, 26);
            return celsius is > 0 and < 150 ? celsius : null; // 0 and 0x8000 mean "not reported"
        }

        private static byte[] PropertyQuery(int property)
        {
            var query = new byte[12];
            BitConverter.GetBytes(property).CopyTo(query, 0);
            return query;
        }

        private static byte[]? Query(SafeFileHandle device, uint code, byte[]? input, int outputSize)
        {
            var output = new byte[outputSize];
            return DeviceIoControl(device, code, input, input?.Length ?? 0, output, output.Length, out int returned, IntPtr.Zero) && returned > 0
                ? output
                : null;
        }

        /// <summary>Opens a device for questions only: no read or write access, so any user may.</summary>
        private static SafeFileHandle Open(string path) =>
            CreateFileW(path, 0, FILE_SHARE_READ_WRITE, IntPtr.Zero, OPEN_EXISTING, 0, IntPtr.Zero);

        private const uint FILE_SHARE_READ_WRITE = 3;
        private const uint OPEN_EXISTING = 3;
        private const uint IOCTL_DISK_PERFORMANCE = 0x00070020;
        private const uint IOCTL_DISK_GET_DRIVE_GEOMETRY_EX = 0x000700A0;
        private const uint IOCTL_STORAGE_QUERY_PROPERTY = 0x002D1400;
        private const uint IOCTL_STORAGE_GET_DEVICE_NUMBER = 0x002D1080;
        private const int StorageDeviceProperty = 0;
        private const int StorageAdapterTemperatureProperty = 51;
        private const int StorageDeviceTemperatureProperty = 52;

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool DeviceIoControl(SafeFileHandle device, uint code, byte[]? input, int inputSize, byte[] output, int outputSize, out int returned, IntPtr overlapped);
    }
}
