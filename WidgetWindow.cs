using System;
using System.Drawing;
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

        // With a long refresh interval the next reading can be a minute away.
        private readonly System.Windows.Forms.Timer _paintRetry = new() { Interval = 1000 };
        private bool _paintFailed;

        protected WidgetWindow()
        {
            _paintRetry.Tick += (_, _) =>
            {
                _paintRetry.Stop();
                Invalidate();
            };
        }

        /// <summary>Draws the widget. May throw: the widget is then drawn again a moment later.</summary>
        protected abstract void PaintWidget(Graphics g);

        /// <summary>
        /// GDI+ can fail for a moment, for example when Windows runs out of memory. An exception
        /// that leaves this method makes Windows Forms draw a red cross instead of the widget
        /// until the app restarts, so none may.
        /// </summary>
        protected sealed override void OnPaint(PaintEventArgs e)
        {
            try
            {
                PaintWidget(e.Graphics);
                if (!_paintFailed) return;
                _paintFailed = false;
                DebugLog.Info("Widget", $"{GetType().Name} is drawn again");
            }
            catch (Exception ex)
            {
                OnPaintFailed(ex);
            }
        }

        protected sealed override void OnPaintBackground(PaintEventArgs e)
        {
            try { base.OnPaintBackground(e); }
            catch (Exception ex) { OnPaintFailed(ex); }
        }

        private void OnPaintFailed(Exception ex)
        {
            // Animations paint 60 times a second: log the first failure only.
            if (!_paintFailed) DebugLog.Error("Widget", $"Drawing {GetType().Name} failed; trying again\n{ex}", ex);
            _paintFailed = true;
            try { _paintRetry.Start(); }
            catch (Exception) { } // No timer either; the next reading draws the widget.
        }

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
            if (disposing)
            {
                _hoverTip.Dispose();
                _paintRetry.Dispose();
            }
            base.Dispose(disposing);
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool SetLayeredWindowAttributes(IntPtr hwnd, uint colorKey, byte alpha, uint flags);
    }
}
