using System;
using System.Runtime.InteropServices;

namespace HotCPU.Helpers
{
    /// <summary>
    /// Chooses how windows created while it is in use follow the display scaling. The code that
    /// handles a window's clicks runs in the mode of that window.
    /// </summary>
    internal sealed class ScalingScope : IDisposable
    {
        internal const nint SystemAware = -2;       // DPI_AWARENESS_CONTEXT_SYSTEM_AWARE
        internal const nint PerMonitorAware = -4;   // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2

        private readonly nint _previous;

        private ScalingScope(nint mode) => _previous = SetThreadDpiAwarenessContext(mode);

        /// <summary>
        /// The window keeps the scaling of the main monitor. On a monitor with another scaling,
        /// Windows enlarges or shrinks the finished picture. For windows full of controls: Windows
        /// Forms can resize those itself, but it does so for only part of the fonts and loses the
        /// positions on right-to-left pages.
        /// </summary>
        public static ScalingScope MainMonitor() => new(SystemAware);

        /// <summary>The app's normal mode, which the desktop widgets need: they scale themselves.</summary>
        public static ScalingScope EachMonitor() => new(PerMonitorAware);

        public void Dispose()
        {
            if (_previous != 0) SetThreadDpiAwarenessContext(_previous);
        }

        [DllImport("user32.dll")]
        private static extern nint SetThreadDpiAwarenessContext(nint context);
    }
}
