using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32.SafeHandles;

namespace HotCPU
{
    /// <summary>A mouse or keyboard interface. The names are the ones its maker put into the device.</summary>
    internal sealed record InputDevice(string Path, bool IsKeyboard, string Maker, string Product);

    /// <summary>
    /// Finds the models of connected mice and keyboards. Only wired devices and those with a
    /// receiver of their own say what they are.
    /// </summary>
    internal static class InputDeviceReader
    {
        /// <summary>
        /// Models of the mice or the keyboards, without the ones that only give a general name.
        /// </summary>
        internal static List<string> Models(IEnumerable<InputDevice> devices, bool keyboards) => devices
            // Bluetooth devices carry a name their owner can change ("Anna's mouse"), and have no
            // USB path. Built-in keyboards and touchpads have none either.
            .Where(d => Regex.IsMatch(d.Path, @"^\\\\\?\\hid#vid_[0-9a-f]{4}&pid_[0-9a-f]{4}", RegexOptions.IgnoreCase))
            // A gaming mouse is also a keyboard to Windows, for its macro keys, and the other way
            // around. The first interface of a device is what it really is.
            .GroupBy(d => Regex.Match(d.Path, "vid_[0-9a-f]{4}&pid_[0-9a-f]{4}", RegexOptions.IgnoreCase).Value.ToUpperInvariant())
            .Select(g => g.OrderBy(d => d.Path, StringComparer.OrdinalIgnoreCase).First())
            .Where(d => d.IsKeyboard == keyboards)
            .Select(ModelName)
            .Where(n => n.Length > 0)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .ToList();

        private static string ModelName(InputDevice device)
        {
            string maker = device.Maker.Trim(), product = device.Product.Trim();
            // A receiver does not say which mouse or keyboard is behind it.
            if (Regex.IsMatch(product, @"receiver|dongle|cordless device|virtual|bluetooth", RegexOptions.IgnoreCase)) return "";
            string special = Regex.Replace(product, @"\b(usb|hid|2\.4g(hz)?|compliant|composite|standard|generic|wired|wireless|optical|gaming|mouse|keyboard|input|device)\b|[\W_]", "", RegexOptions.IgnoreCase);
            if (special.Length == 0) return "";
            return product.StartsWith(maker, StringComparison.OrdinalIgnoreCase) ? product : $"{maker} {product}";
        }

        internal static List<InputDevice> ReadDevices()
        {
            uint size = (uint)Marshal.SizeOf<RAWINPUTDEVICELIST>(), count = 0;
            if (GetRawInputDeviceList(null, ref count, size) != 0 || count == 0) return new();
            var list = new RAWINPUTDEVICELIST[count];
            uint found = GetRawInputDeviceList(list, ref count, size);
            if (found == uint.MaxValue) return new();

            var result = new List<InputDevice>();
            foreach (var entry in list.Take((int)found).Where(e => e.Type is TypeMouse or TypeKeyboard))
            {
                var path = new StringBuilder(512);
                uint length = (uint)path.Capacity;
                if (GetRawInputDeviceInfoW(entry.Device, RIDI_DEVICENAME, path, ref length) is 0 or uint.MaxValue) continue;
                // No read or write access, so nothing that is typed can be seen.
                using var device = CreateFileW(path.ToString(), 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero);
                if (device.IsInvalid) continue;
                result.Add(new InputDevice(path.ToString(), entry.Type == TypeKeyboard,
                    Text(device, HidD_GetManufacturerString), Text(device, HidD_GetProductString)));
            }
            return result;
        }

        private delegate bool ReadText(SafeFileHandle device, byte[] buffer, int size);

        private static string Text(SafeFileHandle device, ReadText read)
        {
            var buffer = new byte[254]; // USB texts have at most 126 characters.
            if (!read(device, buffer, buffer.Length)) return "";
            string text = Encoding.Unicode.GetString(buffer);
            int end = text.IndexOf('\0');
            return end < 0 ? text : text[..end];
        }

        private const uint TypeMouse = 0, TypeKeyboard = 1, RIDI_DEVICENAME = 0x20000007;

        [StructLayout(LayoutKind.Sequential)]
        private struct RAWINPUTDEVICELIST
        {
            public IntPtr Device;
            public uint Type;
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern uint GetRawInputDeviceList([Out] RAWINPUTDEVICELIST[]? list, ref uint count, uint size);

        [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern uint GetRawInputDeviceInfoW(IntPtr device, uint command, StringBuilder data, ref uint size);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);

        [DllImport("hid.dll")]
        [return: MarshalAs(UnmanagedType.U1)]
        private static extern bool HidD_GetManufacturerString(SafeFileHandle device, byte[] buffer, int size);

        [DllImport("hid.dll")]
        [return: MarshalAs(UnmanagedType.U1)]
        private static extern bool HidD_GetProductString(SafeFileHandle device, byte[] buffer, int size);
    }
}
