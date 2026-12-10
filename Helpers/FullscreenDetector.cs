using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

namespace HotCPU.Helpers
{
    /// <summary>
    /// Detects whether a fullscreen game, video player, or presentation is
    /// currently active so HotCPU can automatically pause widget animations
    /// and hide desktop widgets without interfering with fullscreen apps.
    /// </summary>
    internal static class FullscreenDetector
    {
        private enum QUERY_USER_NOTIFICATION_STATE
        {
            QUNS_NOT_PRESENT = 1,
            QUNS_BUSY = 2,
            QUNS_RUNNING_D3D_FULL_SCREEN = 3,
            QUNS_PRESENTATION_MODE = 4,
            QUNS_ACCEPTS_NOTIFICATIONS = 5,
            QUNS_QUIET_TIME = 6,
            QUNS_APP = 7,
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct RECT
        {
            public int Left, Top, Right, Bottom;
        }

        [DllImport("shell32.dll")]
        private static extern int SHQueryUserNotificationState(out QUERY_USER_NOTIFICATION_STATE pquns);

        [DllImport("user32.dll")]
        private static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll")]
        private static extern IntPtr GetDesktopWindow();

        [DllImport("user32.dll")]
        private static extern IntPtr GetShellWindow();

        [DllImport("user32.dll")]
        private static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

        [DllImport("user32.dll", EntryPoint = "GetWindowLongW")]
        private static extern int GetWindowLong(IntPtr hWnd, int nIndex);

        private const int GWL_STYLE = -16;
        private const int WS_CAPTION = 0x00C00000;

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);

        public static bool IsFullscreenAppActive()
        {
            try
            {
                // 1. Official Shell API catches exclusive D3D/Vulkan/OpenGL
                //    fullscreen games and presentation mode reliably.
                if (SHQueryUserNotificationState(out var state) == 0)
                {
                    if (state is QUERY_USER_NOTIFICATION_STATE.QUNS_RUNNING_D3D_FULL_SCREEN
                        or QUERY_USER_NOTIFICATION_STATE.QUNS_PRESENTATION_MODE
                        or QUERY_USER_NOTIFICATION_STATE.QUNS_BUSY)
                    {
                        return true;
                    }
                }
            }
            catch { /* fall through to foreground bounds check */ }

            // 2. Fallback check for borderless fullscreen games and browser
            //    fullscreen video (YouTube/Netflix/etc.).
            try
            {
                IntPtr fg = GetForegroundWindow();
                if (fg == IntPtr.Zero || fg == GetDesktopWindow() || fg == GetShellWindow())
                    return false;

                GetWindowThreadProcessId(fg, out uint pid);
                if (pid == (uint)Environment.ProcessId)
                    return false;

                var cls = new StringBuilder(64);
                if (GetClassName(fg, cls, cls.Capacity) > 0)
                {
                    string className = cls.ToString();
                    if (className is "Progman" or "WorkerW" or "Shell_TrayWnd" or "Shell_SecondaryTrayWnd")
                        return false;
                }

                // A normal maximized window keeps its title bar style; with an
                // auto-hide taskbar it covers the whole screen too, so it must
                // not count as fullscreen. Borderless games and browser
                // fullscreen video drop WS_CAPTION.
                if (HasCaption(GetWindowLong(fg, GWL_STYLE)))
                    return false;

                if (!GetWindowRect(fg, out var r))
                    return false;

                var windowRect = Rectangle.FromLTRB(r.Left, r.Top, r.Right, r.Bottom);
                var screen = Screen.FromHandle(fg);
                return IsWindowCoveringScreen(windowRect, screen.Bounds);
            }
            catch
            {
                return false;
            }
        }

        internal static bool HasCaption(int style) => (style & WS_CAPTION) == WS_CAPTION;

        internal static bool IsWindowCoveringScreen(Rectangle windowRect, Rectangle screenBounds)
        {
            if (windowRect.Width <= 0 || windowRect.Height <= 0) return false;
            return windowRect.Left <= screenBounds.Left
                && windowRect.Top <= screenBounds.Top
                && windowRect.Right >= screenBounds.Right
                && windowRect.Bottom >= screenBounds.Bottom;
        }
    }
}
