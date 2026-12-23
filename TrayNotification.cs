using System;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>Shows a Windows notification without its sound, which NotifyIcon itself cannot do.</summary>
    internal static class TrayNotification
    {
        /// <returns>False when Windows only accepted the version with sound.</returns>
        public static bool ShowSilent(NotifyIcon icon, string title, string text, ToolTipIcon kind)
        {
            if (TryGetIdentity(icon, out var window, out uint id))
            {
                var data = new NOTIFYICONDATA
                {
                    cbSize = Marshal.SizeOf<NOTIFYICONDATA>(),
                    hWnd = window,
                    uID = id,
                    uFlags = NIF_INFO,
                    szTip = string.Empty,
                    szInfo = Limit(text, 255),
                    szInfoTitle = Limit(title, 63),
                    dwInfoFlags = (int)kind | NIIF_NOSOUND,
                };
                if (Shell_NotifyIcon(NIM_MODIFY, ref data)) return true;
            }
            icon.ShowBalloonTip(8000, Limit(title, 63), Limit(text, 255), kind);
            return false;
        }

        /// <summary>The window and number Windows knows the icon by; NotifyIcon keeps them private.</summary>
        internal static bool TryGetIdentity(NotifyIcon icon, out IntPtr window, out uint id)
        {
            const BindingFlags flags = BindingFlags.Instance | BindingFlags.NonPublic;
            window = (typeof(NotifyIcon).GetField("_window", flags)?.GetValue(icon) as NativeWindow)?.Handle ?? IntPtr.Zero;
            object? number = typeof(NotifyIcon).GetField("_id", flags)?.GetValue(icon);
            id = number is null ? 0 : Convert.ToUInt32(number);
            return window != IntPtr.Zero && number is not null;
        }

        private static string Limit(string text, int length) =>
            text.Length <= length ? text : text.Substring(0, length - 1) + "…";

        private const int NIM_MODIFY = 1;
        private const int NIF_INFO = 0x10;
        private const int NIIF_NOSOUND = 0x10;

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct NOTIFYICONDATA
        {
            public int cbSize;
            public IntPtr hWnd;
            public uint uID;
            public int uFlags;
            public int uCallbackMessage;
            public IntPtr hIcon;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string szTip;
            public int dwState;
            public int dwStateMask;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string szInfo;
            public int uTimeoutOrVersion;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string szInfoTitle;
            public int dwInfoFlags;
            public Guid guidItem;
            public IntPtr hBalloonIcon;
        }

        [DllImport("shell32.dll", EntryPoint = "Shell_NotifyIconW", CharSet = CharSet.Unicode)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool Shell_NotifyIcon(int message, ref NOTIFYICONDATA data);
    }
}
