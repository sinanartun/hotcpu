using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Microsoft.Win32;

namespace HotCPU.Helpers
{
    /// <summary>A monitor that is part of the active desktop right now.</summary>
    /// <param name="Id">Stable id for the same monitor model across reboots and ports
    /// ("AOC-2402"); identical models get a suffix from their device path.</param>
    /// <param name="Name">EDID friendly name ("CU34G2XP"), or "Monitor N".</param>
    internal sealed record ConnectedMonitor(string Id, string Name, int Width, int Height);

    /// <summary>
    /// Enumerates the monitors on the active desktop through the Win32 Display
    /// Configuration API (no extra dependency). Results are cached and
    /// invalidated on <see cref="SystemEvents.DisplaySettingsChanged"/>; any
    /// failure yields an empty list.
    /// </summary>
    internal static class MonitorInfoProvider
    {
        private static readonly object _lock = new();
        private static IReadOnlyList<ConnectedMonitor>? _cache;
        private static bool _subscribed;

        /// <summary>Connected monitors (cached until the display layout changes).</summary>
        public static IReadOnlyList<ConnectedMonitor> GetConnected()
        {
            lock (_lock)
            {
                EnsureSubscribedLocked();
                return _cache ??= Enumerate();
            }
        }

        /// <summary>Re-enumerates now and returns the fresh list.</summary>
        public static IReadOnlyList<ConnectedMonitor> Refresh()
        {
            lock (_lock)
            {
                EnsureSubscribedLocked();
                _cache = Enumerate();
                return _cache;
            }
        }

        public static IReadOnlyCollection<string> GetConnectedIds() =>
            GetConnected().Select(m => m.Id).ToArray();

        /// <summary>Unsubscribes from system events. Called on application exit.</summary>
        public static void Shutdown()
        {
            lock (_lock)
            {
                if (!_subscribed) return;
                try { SystemEvents.DisplaySettingsChanged -= OnDisplaySettingsChanged; } catch { }
                try { Application.ApplicationExit -= OnApplicationExit; } catch { }
                _subscribed = false;
                _cache = null;
            }
        }

        /// <summary>
        /// Typical draw for a newly seen monitor: 45 W for ultrawide (aspect ≥ 2.0)
        /// or 4K-class (height ≥ 2160) panels, otherwise 30 W.
        /// </summary>
        public static int GetDefaultWatts(int width, int height)
        {
            if (height >= 2160) return 45;
            if (width > 0 && height > 0 && (double)width / height >= 2.0) return 45;
            return 30;
        }

        /// <summary>
        /// Decodes the EDID PnP manufacturer id as reported by
        /// DISPLAYCONFIG_TARGET_DEVICE_NAME (EDID bytes 8-9 read little-endian,
        /// so the big-endian EDID word is byte-swapped first).
        /// </summary>
        internal static string DecodePnpManufacturer(ushort edidManufactureId)
        {
            int v = ((edidManufactureId & 0xFF) << 8) | (edidManufactureId >> 8);
            char[] letters =
            {
                (char)('A' - 1 + ((v >> 10) & 0x1F)),
                (char)('A' - 1 + ((v >> 5) & 0x1F)),
                (char)('A' - 1 + (v & 0x1F)),
            };
            foreach (char c in letters)
            {
                if (c < 'A' || c > 'Z')
                    return edidManufactureId.ToString("X4");
            }
            return new string(letters);
        }

        /// <summary>Builds ids and disambiguates identical models by device path.</summary>
        internal static List<ConnectedMonitor> BuildMonitors(IEnumerable<RawMonitor> raw)
        {
            var list = raw.ToList();
            var baseIds = list.Select(BaseId).ToList();
            var result = new List<ConnectedMonitor>(list.Count);
            for (int i = 0; i < list.Count; i++)
            {
                string id = baseIds[i];
                if (baseIds.Count(b => b == id) > 1)
                    id += "-" + StableHash(InstancePart(list[i].DevicePath)).ToString("X8");

                string name = (list[i].FriendlyName ?? string.Empty).Trim();
                if (name.Length == 0) name = $"Monitor {i + 1}";
                result.Add(new ConnectedMonitor(id, name, list[i].Width, list[i].Height));
            }
            return result;
        }

        internal readonly record struct RawMonitor(
            string? FriendlyName, bool EdidIdsValid, ushort ManufactureId, ushort ProductCodeId,
            string? DevicePath, int Width, int Height, double RefreshHz = 0, bool IsVirtual = false, bool IsNameForced = false);

        /// <summary>The active monitors as they are now, for the hardware details of a benchmark score.</summary>
        internal static List<RawMonitor> ReadModels() => QueryActiveMonitors();

        private static string BaseId(RawMonitor m)
        {
            if (m.EdidIdsValid && m.ManufactureId != 0)
                return $"{DecodePnpManufacturer(m.ManufactureId)}-{m.ProductCodeId:X4}";
            // No EDID ids: fall back to the hardware id segment of the path ("DISPLAY#AOC2402#...").
            string[] parts = (m.DevicePath ?? string.Empty).Split('#');
            if (parts.Length > 1 && parts[1].Length > 0)
                return parts[1].ToUpperInvariant();
            return "MON-" + StableHash(m.DevicePath ?? m.FriendlyName ?? string.Empty).ToString("X8");
        }

        private static string InstancePart(string? devicePath)
        {
            string[] parts = (devicePath ?? string.Empty).Split('#');
            return parts.Length > 2 ? parts[2] : devicePath ?? string.Empty;
        }

        // FNV-1a: string.GetHashCode is randomized per process, so it can't be persisted.
        internal static uint StableHash(string text)
        {
            uint hash = 2166136261;
            foreach (char c in text.ToUpperInvariant())
            {
                hash ^= c;
                hash *= 16777619;
            }
            return hash;
        }

        private static void EnsureSubscribedLocked()
        {
            if (_subscribed) return;
            try
            {
                SystemEvents.DisplaySettingsChanged += OnDisplaySettingsChanged;
                Application.ApplicationExit += OnApplicationExit;
                _subscribed = true;
            }
            catch { /* without the event the cache is refreshed when Settings opens */ }
        }

        private static void OnDisplaySettingsChanged(object? sender, EventArgs e)
        {
            lock (_lock) { _cache = null; }
        }

        private static void OnApplicationExit(object? sender, EventArgs e) => Shutdown();

        private static IReadOnlyList<ConnectedMonitor> Enumerate()
        {
            try
            {
                return BuildMonitors(QueryActiveMonitors());
            }
            catch (Exception ex)
            {
                try { DebugLog.Warn("Monitors", $"Enumeration failed: {ex.Message}"); } catch { }
                return Array.Empty<ConnectedMonitor>();
            }
        }

        private static List<RawMonitor> QueryActiveMonitors()
        {
            var result = new List<RawMonitor>();
            DISPLAYCONFIG_PATH_INFO[] paths;
            DISPLAYCONFIG_MODE_INFO[] modes;
            int err;
            int attempts = 0;
            do
            {
                err = GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, out uint pathCount, out uint modeCount);
                if (err != ERROR_SUCCESS) return result;
                paths = new DISPLAYCONFIG_PATH_INFO[pathCount];
                modes = new DISPLAYCONFIG_MODE_INFO[modeCount];
                err = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, ref pathCount, paths, ref modeCount, modes, IntPtr.Zero);
                if (err == ERROR_SUCCESS)
                {
                    Array.Resize(ref paths, (int)pathCount);
                    Array.Resize(ref modes, (int)modeCount);
                }
            } while (err == ERROR_INSUFFICIENT_BUFFER && ++attempts < 4);
            if (err != ERROR_SUCCESS) return result;

            var seenPaths = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var path in paths)
            {
                var name = new DISPLAYCONFIG_TARGET_DEVICE_NAME();
                name.header.type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
                name.header.size = (uint)Marshal.SizeOf<DISPLAYCONFIG_TARGET_DEVICE_NAME>();
                name.header.adapterId = path.targetInfo.adapterId;
                name.header.id = path.targetInfo.id;
                if (DisplayConfigGetDeviceInfo(ref name) != ERROR_SUCCESS)
                    continue;

                string devicePath = name.monitorDevicePath ?? string.Empty;
                if (devicePath.Length > 0 && !seenPaths.Add(devicePath))
                    continue;

                int width = 0, height = 0;
                uint idx = path.sourceInfo.modeInfoIdx;
                if (idx < modes.Length && modes[idx].infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
                {
                    width = (int)modes[idx].sourceWidth;
                    height = (int)modes[idx].sourceHeight;
                }

                var refresh = path.targetInfo.refreshRate;
                result.Add(new RawMonitor(
                    name.monitorFriendlyDeviceName,
                    (name.flags & DISPLAYCONFIG_TARGET_EDID_IDS_VALID) != 0,
                    name.edidManufactureId,
                    name.edidProductCodeId,
                    devicePath,
                    width,
                    height,
                    refresh.Denominator > 0 ? (double)refresh.Numerator / refresh.Denominator : 0,
                    name.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL,
                    (name.flags & DISPLAYCONFIG_TARGET_NAME_FORCED) != 0));
            }
            return result;
        }

        #region Win32

        private const int ERROR_SUCCESS = 0;
        private const int ERROR_INSUFFICIENT_BUFFER = 122;
        private const uint QDC_ONLY_ACTIVE_PATHS = 0x00000002;
        private const int DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME = 2;
        private const uint DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE = 1;
        // Bit 2 of DISPLAYCONFIG_TARGET_DEVICE_NAME_FLAGS (bit 0: friendlyNameFromEdid, bit 1: friendlyNameForced).
        private const uint DISPLAYCONFIG_TARGET_EDID_IDS_VALID = 0x4;
        private const uint DISPLAYCONFIG_TARGET_NAME_FORCED = 0x2;
        private const uint DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL = 17;

        [StructLayout(LayoutKind.Sequential)]
        private struct LUID
        {
            public uint LowPart;
            public int HighPart;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct DISPLAYCONFIG_PATH_SOURCE_INFO
        {
            public LUID adapterId;
            public uint id;
            public uint modeInfoIdx;
            public uint statusFlags;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct DISPLAYCONFIG_RATIONAL
        {
            public uint Numerator;
            public uint Denominator;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct DISPLAYCONFIG_PATH_TARGET_INFO
        {
            public LUID adapterId;
            public uint id;
            public uint modeInfoIdx;
            public uint outputTechnology;
            public uint rotation;
            public uint scaling;
            public DISPLAYCONFIG_RATIONAL refreshRate;
            public uint scanLineOrdering;
            public int targetAvailable;
            public uint statusFlags;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct DISPLAYCONFIG_PATH_INFO
        {
            public DISPLAYCONFIG_PATH_SOURCE_INFO sourceInfo;
            public DISPLAYCONFIG_PATH_TARGET_INFO targetInfo;
            public uint flags;
        }

        // Only the header and the source-mode fields of the union are read.
        [StructLayout(LayoutKind.Explicit, Size = 64)]
        private struct DISPLAYCONFIG_MODE_INFO
        {
            [FieldOffset(0)] public uint infoType;
            [FieldOffset(4)] public uint id;
            [FieldOffset(8)] public LUID adapterId;
            [FieldOffset(16)] public uint sourceWidth;
            [FieldOffset(20)] public uint sourceHeight;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct DISPLAYCONFIG_DEVICE_INFO_HEADER
        {
            public int type;
            public uint size;
            public LUID adapterId;
            public uint id;
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct DISPLAYCONFIG_TARGET_DEVICE_NAME
        {
            public DISPLAYCONFIG_DEVICE_INFO_HEADER header;
            public uint flags;
            public uint outputTechnology;
            public ushort edidManufactureId;
            public ushort edidProductCodeId;
            public uint connectorInstance;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)]
            public string monitorFriendlyDeviceName;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
            public string monitorDevicePath;
        }

        [DllImport("user32.dll")]
        private static extern int GetDisplayConfigBufferSizes(uint flags, out uint numPathArrayElements, out uint numModeInfoArrayElements);

        [DllImport("user32.dll")]
        private static extern int QueryDisplayConfig(
            uint flags,
            ref uint numPathArrayElements,
            [Out] DISPLAYCONFIG_PATH_INFO[] pathArray,
            ref uint numModeInfoArrayElements,
            [Out] DISPLAYCONFIG_MODE_INFO[] modeInfoArray,
            IntPtr currentTopologyId);

        [DllImport("user32.dll")]
        private static extern int DisplayConfigGetDeviceInfo(ref DISPLAYCONFIG_TARGET_DEVICE_NAME requestPacket);

        #endregion
    }
}
