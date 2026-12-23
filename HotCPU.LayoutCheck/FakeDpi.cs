using System.Runtime.InteropServices;

namespace HotCPU.LayoutCheck
{
    /// <summary>
    /// Makes this process believe that every monitor uses another display scaling, so a layout can
    /// be checked at 150% on a 100% monitor. It replaces the Windows functions that report the DPI,
    /// in the memory of this process only; no Windows setting changes.
    /// Install before anything of Windows Forms or GDI+ runs.
    /// </summary>
    internal static unsafe class FakeDpi
    {
        private static uint _dpi = 96;

        public static void Install(uint dpi)
        {
            _dpi = dpi;
            NativeLibrary.Load("uxtheme.dll");
            NativeLibrary.Load("shcore.dll");
            Replace("user32.dll", "GetDpiForWindow", (delegate* unmanaged<IntPtr, uint>)&DpiForWindow);
            Replace("user32.dll", "GetDpiForSystem", (delegate* unmanaged<uint>)&DpiForSystem);
            // Windows answers these two for the scaling the session started with.
            Replace("user32.dll", "SystemParametersInfoW", (delegate* unmanaged<uint, uint, void*, uint, int>)&SystemParameters);
            Replace("user32.dll", "GetSystemMetrics", (delegate* unmanaged<int, int>)&SystemMetrics);
            // The real title bar keeps its own size, so the frame around the client area does too.
            Replace("user32.dll", "AdjustWindowRectExForDpi", (delegate* unmanaged<int*, uint, int, uint, uint, int>)&AdjustWindowRect);
            Replace("shcore.dll", "GetDpiForMonitor", (delegate* unmanaged<IntPtr, int, uint*, uint*, int>)&DpiForMonitor);
            Replace("gdi32.dll", "GetDeviceCaps", (delegate* unmanaged<IntPtr, int, int>)&DeviceCaps);
            Replace("uxtheme.dll", "OpenThemeData", (delegate* unmanaged<IntPtr, char*, IntPtr>)&OpenTheme);
        }

        private static void Replace(string library, string function, void* replacement)
        {
            var target = (byte*)NativeLibrary.GetExport(NativeLibrary.Load(library), function);
            const int size = 12;
            if (!VirtualProtect(target, size, 0x40, out uint old))
                throw new InvalidOperationException($"Cannot replace {function}.");
            target[0] = 0x48; target[1] = 0xB8;            // mov rax, replacement
            *(void**)(target + 2) = replacement;
            target[10] = 0xFF; target[11] = 0xE0;          // jmp rax
            VirtualProtect(target, size, old, out _);
            FlushInstructionCache(-1, target, size);
        }

        [UnmanagedCallersOnly] private static uint DpiForWindow(IntPtr window) => _dpi;
        [UnmanagedCallersOnly] private static uint DpiForSystem() => _dpi;
        [UnmanagedCallersOnly] private static int SystemMetrics(int index) => GetSystemMetricsForDpi(index, _dpi);

        [UnmanagedCallersOnly]
        private static int SystemParameters(uint action, uint parameter, void* value, uint update)
        {
            const uint GetNonClientMetrics = 0x29, GetIconTitleFont = 0x1F;
            return action is GetNonClientMetrics or GetIconTitleFont
                ? SystemParametersInfoForDpi(action, parameter, value, update, _dpi)
                : NtUserSystemParametersInfo(action, parameter, value, update);
        }

        [UnmanagedCallersOnly]
        private static int DpiForMonitor(IntPtr monitor, int type, uint* x, uint* y)
        {
            *x = *y = _dpi;
            return 0;
        }

        [UnmanagedCallersOnly]
        private static int DeviceCaps(IntPtr dc, int index)
        {
            const int LogPixelsX = 88, LogPixelsY = 90;
            return index is LogPixelsX or LogPixelsY ? (int)_dpi : NtGdiGetDeviceCaps(dc, index);
        }

        [UnmanagedCallersOnly]
        private static int AdjustWindowRect(int* rect, uint style, int menu, uint exStyle, uint dpi) =>
            AdjustWindowRectEx(rect, style, menu, exStyle);

        [UnmanagedCallersOnly]
        private static IntPtr OpenTheme(IntPtr window, char* classes) => OpenThemeDataForDpi(window, classes, _dpi);

        [DllImport("kernel32.dll")] private static extern bool VirtualProtect(void* address, nuint size, uint protect, out uint old);
        [DllImport("kernel32.dll")] private static extern bool FlushInstructionCache(nint process, void* address, nuint size);
        [DllImport("user32.dll")] private static extern int GetSystemMetricsForDpi(int index, uint dpi);
        [DllImport("user32.dll")] private static extern int SystemParametersInfoForDpi(uint action, uint parameter, void* value, uint update, uint dpi);
        [DllImport("win32u.dll")] private static extern int NtUserSystemParametersInfo(uint action, uint parameter, void* value, uint update);
        [DllImport("user32.dll")] private static extern int AdjustWindowRectEx(int* rect, uint style, int menu, uint exStyle);
        [DllImport("win32u.dll")] private static extern int NtGdiGetDeviceCaps(IntPtr dc, int index);
        [DllImport("uxtheme.dll")] private static extern IntPtr OpenThemeDataForDpi(IntPtr window, char* classes, uint dpi);
    }
}
