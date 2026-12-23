using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>What the tray needs from a desktop widget, whatever it shows.</summary>
    internal interface IDesktopWidget : IArrangeableWidget, IDisposable
    {
        event Action? ThemeChanged;
        event Action? HiddenByUser;
        event Action? WidgetOptionsChanged;
        event Action<IArrangeableWidget>? Dropped;
        event DpiChangedEventHandler? DpiChanged;

        bool Visible { get; }
        bool IsFullscreenSuspended { get; }
        void Show();
        void Hide();
        /// <summary>Hides the widget for a while without turning it off in the settings.</summary>
        void SetFullscreenSuspended(bool suspended);
        void SyncOptionsFromSettings();
        void RefreshTheme();
    }

    /// <summary>
    /// Window behaviour shared by the desktop widgets: it never takes the focus,
    /// can let clicks through, and names the device it shows on hover.
    /// </summary>
    internal abstract class WidgetWindow : Form
    {
        private const int WS_EX_TRANSPARENT = 0x00000020;
        private const int WS_EX_TOOLWINDOW = 0x00000080; // not in Alt+Tab or the taskbar
        private const int WS_EX_LAYERED = 0x00080000;
        private const int WS_EX_NOACTIVATE = 0x08000000;
        private const uint LWA_ALPHA = 2;

        // ShowAlways: the widgets are never the active window.
        private readonly ToolTip _hoverTip = new() { ShowAlways = true, InitialDelay = 500, AutoPopDelay = 12_000 };
        private bool _clickThrough;

        /// <summary>The device behind the values. Asked for each time the mouse enters.</summary>
        protected abstract string HoverText { get; }

        /// <summary>
        /// Lets clicks reach the window behind. Call after setting the opacity:
        /// Windows only passes clicks through layered windows, and an opaque
        /// form is not layered by itself.
        /// </summary>
        protected void SetClickThrough(bool enabled)
        {
            if (_clickThrough != enabled)
            {
                _clickThrough = enabled;
                if (IsHandleCreated) UpdateStyles();
            }
            ApplyLayerOpacity();
        }

        private void ApplyLayerOpacity()
        {
            if (_clickThrough && IsHandleCreated)
                SetLayeredWindowAttributes(Handle, 0, (byte)Math.Round(Opacity * 255), LWA_ALPHA);
        }

        protected override bool ShowWithoutActivation => true;

        protected override CreateParams CreateParams
        {
            get
            {
                var cp = base.CreateParams;
                cp.ExStyle |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
                if (_clickThrough) cp.ExStyle |= WS_EX_TRANSPARENT | WS_EX_LAYERED;
                return cp;
            }
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            ApplyLayerOpacity();
        }

        protected override void OnMouseEnter(EventArgs e)
        {
            string text = HoverText;
            if (_hoverTip.GetToolTip(this) != text) _hoverTip.SetToolTip(this, text);
            base.OnMouseEnter(e);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) _hoverTip.Dispose();
            base.Dispose(disposing);
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool SetLayeredWindowAttributes(IntPtr hwnd, uint colorKey, byte alpha, uint flags);
    }
}
