using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    internal enum DesktopWidgetKind
    {
        Cpu,
        Gpu,
    }

    internal enum DesktopWidgetStyle
    {
        Bento,
        Compact,
        Gauge,
        Minimal,
        Terminal,
        Editorial,
        Nothing,
        IStat,
        Cockpit,
        Pillar,
        SciFi,
        AnalogVu,
        Histogram,
        WideBanner,
        RingMatrix,
    }

    internal sealed record WidgetMetrics(
        string Title,
        string ModelName,
        float? TemperatureC,
        float? UsagePercent,
        float? ClockMhz,
        float? PowerWatts,
        float[] UsageHistory);

    /// <summary>
    /// A sleek, persistent, draggable desktop gadget card showing live CPU or
    /// GPU telemetry (model, temperature pill, usage bar, clock, power, and
    /// live sparkline) styled with the active <see cref="AppTheme"/>.
    /// </summary>
    internal sealed class DesktopWidgetForm : WidgetWindow, IDesktopWidget
    {
        private readonly DesktopWidgetKind _kind;
        private readonly AppSettings _settings;
        private TemperatureReading? _reading;

        private const int BaseCornerRadius = 16;

        internal static readonly IReadOnlyList<(DesktopWidgetStyle Style, string Id)> StyleCatalog = new[]
        {
            (DesktopWidgetStyle.Bento,      "Bento"),
            (DesktopWidgetStyle.Gauge,      "Gauge"),
            (DesktopWidgetStyle.Cockpit,    "Cockpit"),
            (DesktopWidgetStyle.RingMatrix, "RingMatrix"),
            (DesktopWidgetStyle.AnalogVu,   "AnalogVu"),
            (DesktopWidgetStyle.Histogram,  "Histogram"),
            (DesktopWidgetStyle.IStat,      "IStat"),
            (DesktopWidgetStyle.Nothing,    "Nothing"),
            (DesktopWidgetStyle.Editorial,  "Editorial"),
            (DesktopWidgetStyle.SciFi,      "SciFi"),
            (DesktopWidgetStyle.Terminal,   "Terminal"),
            (DesktopWidgetStyle.WideBanner, "WideBanner"),
            (DesktopWidgetStyle.Pillar,     "Pillar"),
            (DesktopWidgetStyle.Compact,    "Compact"),
            (DesktopWidgetStyle.Minimal,    "Minimal"),
        };

        internal static DesktopWidgetStyle ParseStyle(string? style) => (style ?? "Bento").Trim().ToLowerInvariant() switch
        {
            "compact"    => DesktopWidgetStyle.Compact,
            "gauge"      => DesktopWidgetStyle.Gauge,
            "minimal"    => DesktopWidgetStyle.Minimal,
            "terminal"   => DesktopWidgetStyle.Terminal,
            "editorial"  => DesktopWidgetStyle.Editorial,
            "nothing"    => DesktopWidgetStyle.Nothing,
            "istat"      => DesktopWidgetStyle.IStat,
            "cockpit"    => DesktopWidgetStyle.Cockpit,
            "pillar"     => DesktopWidgetStyle.Pillar,
            "scifi"      => DesktopWidgetStyle.SciFi,
            "analogvu"   => DesktopWidgetStyle.AnalogVu,
            "histogram"  => DesktopWidgetStyle.Histogram,
            "widebanner" => DesktopWidgetStyle.WideBanner,
            "ringmatrix" => DesktopWidgetStyle.RingMatrix,
            _            => DesktopWidgetStyle.Bento,
        };

        internal static Size GetBaseSizeForStyle(DesktopWidgetStyle style) => style switch
        {
            DesktopWidgetStyle.Compact    => new Size(288, 102),
            DesktopWidgetStyle.Gauge      => new Size(242, 266),
            DesktopWidgetStyle.Minimal    => new Size(194, 74),
            DesktopWidgetStyle.Terminal   => new Size(276, 232),
            DesktopWidgetStyle.Editorial  => new Size(286, 224),
            DesktopWidgetStyle.Nothing    => new Size(262, 236),
            DesktopWidgetStyle.IStat      => new Size(276, 226),
            DesktopWidgetStyle.Cockpit    => new Size(308, 184),
            DesktopWidgetStyle.Pillar     => new Size(118, 294),
            DesktopWidgetStyle.SciFi      => new Size(292, 218),
            DesktopWidgetStyle.AnalogVu   => new Size(296, 198),
            DesktopWidgetStyle.Histogram  => new Size(298, 210),
            DesktopWidgetStyle.WideBanner => new Size(408, 92),
            DesktopWidgetStyle.RingMatrix => new Size(264, 246),
            _                             => new Size(272, 326),
        };

        [DllImport("dwmapi.dll", PreserveSig = true)]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

        private const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;
        private const int DWMWCP_ROUND = 2;

        private float DpiScale => DeviceDpi / 96f;
        // Previews in Settings always show the styles at 100%.
        private bool _isPreview;
        public float WidgetScale => _isPreview ? 1f : _settings.WidgetScale;

        // Painting works in 100% coordinates and a transform enlarges it, so text
        // and shapes are drawn sharp in the final size and keep their proportions.
        private float ViewWidth => Width / WidgetScale;
        private float ViewHeight => Height / WidgetScale;

        private readonly Font _fontHeader;
        private readonly Font _fontLabel;
        private readonly Font _fontModel;
        private readonly Font _fontBigValue;
        private readonly Font _fontHeroTemp;
        private readonly Font _fontEditorialHero;
        private readonly Font _fontMono;
        private readonly Font _fontMonoBold;
        private readonly Font _fontUnit;
        private readonly Font _fontSmall;
        private readonly ContextMenuStrip _menu;
        private readonly ToolStripMenuItem _topMostItem;
        private readonly ToolStripMenuItem _lockItem;
        private readonly Dictionary<DesktopWidgetStyle, ToolStripMenuItem> _styleItems = new();
        private readonly Dictionary<string, ToolStripMenuItem> _themeItems = new(StringComparer.OrdinalIgnoreCase);

        private readonly System.Windows.Forms.Timer _animTimer;
        // Visual-only animated values (used for gauge arcs, progress bars, and dot-matrix).
        // Text readouts always display the crisp real _target* values with no jitter.
        private float? _targetTemp, _displayTemp;
        private float? _targetUsage, _displayUsage;
        private float? _targetClock;
        private float? _targetPower;
        private string _modelName = LocalizationService.GetString("Widget_Loading");
        private float[] _usageHistory = Array.Empty<float>();

        private bool _pressed;
        private bool _dragging;
        private bool _menuHovered;
        private bool _fullscreenSuspended;

        /// <summary>True while hidden because a fullscreen app is active.</summary>
        public bool IsFullscreenSuspended => _fullscreenSuspended;
        public bool IsDragging => _dragging;

        /// <summary>The user dragged the widget to a new spot, now in <see cref="SavedLocation"/>.</summary>
        public event Action<IArrangeableWidget>? Dropped;

        public WidgetSlot Slot => _kind == DesktopWidgetKind.Cpu ? WidgetSlot.Cpu : WidgetSlot.Gpu;
        public Size BaseSize => WidgetLayout.Scale(GetBaseSizeForStyle(ParseStyle(_settings.WidgetStyle)), WidgetScale);
        public Point? SavedLocation
        {
            get
            {
                var (x, y) = _kind == DesktopWidgetKind.Cpu
                    ? (_settings.CpuWidgetX, _settings.CpuWidgetY)
                    : (_settings.GpuWidgetX, _settings.GpuWidgetY);
                return x is int px && y is int py ? new Point(px, py) : null;
            }
            set
            {
                if (_kind == DesktopWidgetKind.Cpu)
                    (_settings.CpuWidgetX, _settings.CpuWidgetY) = (value?.X, value?.Y);
                else
                    (_settings.GpuWidgetX, _settings.GpuWidgetY) = (value?.X, value?.Y);
            }
        }

        public void PlaceAt(Point location)
        {
            Location = location;
            // The size depends on the monitor's scale, which is only known once
            // the window exists there.
            _ = Handle;
            ApplyStyleSize();
            Location = location;
        }

        private Point _dragStartCursor;
        private Point _dragStartForm;

        private RectangleF GetMenuButtonRect()
        {
            float k = DpiScale;
            float size = 20 * k;
            return new RectangleF(ViewWidth - size - 6 * k, 6 * k, size, size);
        }

        /// <summary>The menu button in window pixels, for the mouse.</summary>
        private RectangleF GetMenuButtonHitRect()
        {
            var r = GetMenuButtonRect();
            float s = WidgetScale;
            return new RectangleF(r.X * s, r.Y * s, r.Width * s, r.Height * s);
        }

        public event Action? ThemeChanged;
        public event Action? HiddenByUser;
        public event Action? WidgetOptionsChanged;

        public DesktopWidgetForm(DesktopWidgetKind kind, AppSettings settings)
        {
            _kind = kind;
            _settings = settings;

            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.Manual;
            ShowInTaskbar = false;
            TopMost = _settings.WidgetTopMost;
            Opacity = _settings.WidgetOpacity;
            SetClickThrough(_settings.WidgetClickThrough);
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw,
                true);

            Size = WidgetLayout.Scale(BaseSize, DpiScale);

            _fontHeader   = new Font("Segoe UI Semibold", 9.5f, FontStyle.Bold);
            _fontLabel    = new Font("Segoe UI", 8.25f, FontStyle.Regular);
            _fontModel    = new Font("Segoe UI", 8.75f, FontStyle.Regular);
            _fontBigValue = new Font("Segoe UI", 14.5f, FontStyle.Bold);
            _fontHeroTemp      = new Font("Segoe UI", 22f, FontStyle.Bold);
            _fontEditorialHero = new Font("Segoe UI", 30f, FontStyle.Bold);
            _fontMono          = new Font("Consolas", 9f, FontStyle.Regular);
            _fontMonoBold      = new Font("Consolas", 9.5f, FontStyle.Bold);
            _fontUnit          = new Font("Segoe UI", 8.5f, FontStyle.Regular);
            _fontSmall    = new Font("Segoe UI", 7.5f, FontStyle.Regular);

            _menu = new ContextMenuStrip { RightToLeft = RtlLayout.Direction };
            _topMostItem = new ToolStripMenuItem(LocalizationService.GetString("Widget_AlwaysOnTop"))
            {
                CheckOnClick = true,
                Checked = _settings.WidgetTopMost,
            };
            _topMostItem.Click += (_, _) =>
            {
                _settings.WidgetTopMost = _topMostItem.Checked;
                _settings.Save();
                TopMost = _settings.WidgetTopMost;
                WidgetOptionsChanged?.Invoke();
            };

            _lockItem = new ToolStripMenuItem(LocalizationService.GetString("Widget_LockPosition"))
            {
                CheckOnClick = true,
                Checked = _settings.WidgetLocked,
            };
            _lockItem.Click += (_, _) =>
            {
                _settings.WidgetLocked = _lockItem.Checked;
                _settings.Save();
                WidgetOptionsChanged?.Invoke();
            };

            var themeMenu = new ToolStripMenuItem(LocalizationService.GetString("Widget_Theme"));
            string activeThemeId = (_settings.ThemeMode ?? ThemeHelper.AutoThemeId).Trim();
            foreach (var themeId in ThemeHelper.SelectableThemeIds)
            {
                var capturedId = themeId;
                var item = new ToolStripMenuItem(ThemeHelper.GetLocalizedLabel(capturedId))
                {
                    Checked = string.Equals(capturedId, activeThemeId, StringComparison.OrdinalIgnoreCase),
                };
                item.Click += (_, _) =>
                {
                    _settings.ThemeMode = capturedId;
                    _settings.Save();
                    RefreshTheme();
                    ThemeChanged?.Invoke();
                };
                _themeItems[capturedId] = item;
                themeMenu.DropDownItems.Add(item);
            }

            var hideItem = new ToolStripMenuItem(LocalizationService.GetString("Widget_Hide"));
            hideItem.Click += (_, _) =>
            {
                if (_kind == DesktopWidgetKind.Cpu) _settings.ShowCpuWidget = false;
                else _settings.ShowGpuWidget = false;
                _settings.Save();
                Hide();
                HiddenByUser?.Invoke();
            };

            var styleMenu = new ToolStripMenuItem(LocalizationService.GetString("Widget_Style"));
            var currentStyle = ParseStyle(_settings.WidgetStyle);
            foreach (var (style, id) in StyleCatalog)
            {
                var capturedStyle = style;
                var capturedId = id;
                var item = new ToolStripMenuItem(LocalizationService.GetString("Widget_Style_" + capturedId))
                {
                    Checked = capturedStyle == currentStyle,
                };
                item.Click += (_, _) =>
                {
                    _settings.WidgetStyle = capturedId;
                    _settings.Save();
                    ApplyStyleSize();
                    WidgetOptionsChanged?.Invoke();
                };
                _styleItems[capturedStyle] = item;
                styleMenu.DropDownItems.Add(item);
            }

            _menu.Items.Add(styleMenu);
            _menu.Items.Add(themeMenu);
            _menu.Items.Add(new ToolStripSeparator());
            _menu.Items.Add(_topMostItem);
            _menu.Items.Add(_lockItem);
            _menu.Items.Add(new ToolStripSeparator());
            _menu.Items.Add(hideItem);
            ThemeHelper.ApplyMenuTheme(_menu, _settings);
            ContextMenuStrip = _menu;

            Cursor = Cursors.Default;

            _animTimer = new System.Windows.Forms.Timer { Interval = 16 };
            _animTimer.Tick += OnAnimationTick;

            MouseDown += OnWidgetMouseDown;
            MouseMove += OnWidgetMouseMove;
            MouseUp += OnWidgetMouseUp;
            MouseLeave += (_, _) =>
            {
                if (_menuHovered)
                {
                    _menuHovered = false;
                    Invalidate();
                }
                if (!_dragging) Cursor = Cursors.Default;
            };

            ApplyRoundedRegion();
            RestorePosition();
        }

        /// <summary>The CPU widget without a temperature was clicked.</summary>
        public event Action? DriverSetupRequested;

        private bool NeedsDriverSetup => _kind == DesktopWidgetKind.Cpu
            && _reading?.CpuStatus is CpuSensorStatus.DriverMissing or CpuSensorStatus.ElevationRequired;

        protected override string HoverText => NeedsDriverSetup
            ? _modelName + "\n" + Localization.LocalizationService.GetString("Setup_WidgetHint")
            : _modelName;

        public void SyncOptionsFromSettings()
        {
            if (IsDisposed) return;
            TopMost = _settings.WidgetTopMost;
            Opacity = _settings.WidgetOpacity;
            SetClickThrough(_settings.WidgetClickThrough);
            _topMostItem.Checked = _settings.WidgetTopMost;
            _lockItem.Checked = _settings.WidgetLocked;
            ApplyStyleSize();
            RefreshTheme();
        }

        private void ApplyStyleSize()
        {
            var style = ParseStyle(_settings.WidgetStyle);
            foreach (var (s, item) in _styleItems)
                item.Checked = s == style;

            var targetSize = WidgetLayout.Scale(BaseSize, DpiScale);
            if (Size != targetSize)
            {
                Size = targetSize;
                Location = ClampToWorkingArea(Location);
                ApplyRoundedRegion();
            }
            Invalidate();
        }

        public void RefreshTheme()
        {
            if (IsDisposed) return;
            string activeThemeId = (_settings.ThemeMode ?? ThemeHelper.AutoThemeId).Trim();
            foreach (var (id, item) in _themeItems)
                item.Checked = string.Equals(id, activeThemeId, StringComparison.OrdinalIgnoreCase);
            ThemeHelper.ApplyMenuTheme(_menu, _settings);
            Invalidate();
        }

        public void SetFullscreenSuspended(bool suspended)
        {
            if (IsDisposed) return;
            if (_fullscreenSuspended == suspended) return;
            _fullscreenSuspended = suspended;

            if (suspended)
            {
                _animTimer.Stop();
                if (Visible) Hide();
            }
            else
            {
                bool shouldShow = _kind == DesktopWidgetKind.Cpu
                    ? _settings.ShowCpuWidget
                    : _settings.ShowGpuWidget;
                if (shouldShow && !Visible)
                {
                    // Snap visuals to latest reading on resume.
                    _displayTemp = _targetTemp;
                    _displayUsage = _targetUsage;
                    Show();
                    Invalidate();
                }
            }
        }

        public void UpdateData(TemperatureReading reading)
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(() => UpdateData(reading)); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException) { }
                return;
            }

            _reading = reading;
            var raw = ExtractWidgetMetrics(reading, _kind);
            _modelName = raw.ModelName;
            _usageHistory = raw.UsageHistory;

            if (!_settings.EnableWidgetAnimations || _fullscreenSuspended)
            {
                _targetTemp = _displayTemp = raw.TemperatureC;
                _targetUsage = _displayUsage = raw.UsagePercent;
                _targetClock = raw.ClockMhz;
                _targetPower = raw.PowerWatts;
                _animTimer.Stop();
                if (Visible && !_fullscreenSuspended)
                    Invalidate();
                return;
            }

            SetTarget(ref _targetTemp, ref _displayTemp, raw.TemperatureC);
            SetTarget(ref _targetUsage, ref _displayUsage, raw.UsagePercent);
            _targetClock = raw.ClockMhz;
            _targetPower = raw.PowerWatts;

            if (Visible)
            {
                if (!_animTimer.Enabled)
                    _animTimer.Start();
                Invalidate();
            }
        }

        private static void SetTarget(ref float? target, ref float? display, float? incoming)
        {
            target = incoming;
            if (!incoming.HasValue)
            {
                display = null;
            }
            else if (!display.HasValue)
            {
                // Snap on first valid reading so we don't animate from 0 at startup.
                display = incoming;
            }
        }

        internal static bool SmoothStep(ref float? display, float? target, float factor, float epsilon)
        {
            if (!target.HasValue)
            {
                display = null;
                return false;
            }
            if (!display.HasValue)
            {
                display = target;
                return false;
            }

            float diff = target.Value - display.Value;
            if (Math.Abs(diff) <= epsilon)
            {
                display = target;
                return false;
            }

            display = display.Value + (diff * factor);
            return true;
        }

        private void OnAnimationTick(object? sender, EventArgs e)
        {
            if (IsDisposed || !Visible)
            {
                _animTimer.Stop();
                return;
            }

            // Exponential ease-out (~60 FPS) for visual gauges/bars only.
            const float factor = 0.16f;
            bool moving = false;
            moving |= SmoothStep(ref _displayTemp,  _targetTemp,  factor, 0.08f);
            moving |= SmoothStep(ref _displayUsage, _targetUsage, factor, 0.15f);

            Invalidate();

            if (!moving)
                _animTimer.Stop();
        }

        private void RestorePosition()
        {
            var area = Screen.PrimaryScreen?.WorkingArea ?? new Rectangle(0, 0, 1920, 1080);
            Location = SavedLocation is Point saved
                ? ClampToWorkingArea(saved)
                : WidgetLayout.DefaultLocation(Slot, area, Size, DpiScale, WidgetScale);
        }

        private Point ClampToWorkingArea(Point pt)
        {
            var screen = Screen.FromPoint(pt);
            var area = screen.WorkingArea;
            int x = Math.Clamp(pt.X, area.Left, Math.Max(area.Left, area.Right - Width));
            int y = Math.Clamp(pt.Y, area.Top, Math.Max(area.Top, area.Bottom - Height));
            return new Point(x, y);
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            ApplyRoundedRegion();
        }

        private void ApplyRoundedRegion()
        {
            // Prefer native Windows 11 DWM rounded corners (anti-aliased + soft
            // drop shadow). Fall back to GDI Region on older Windows 10 builds.
            try
            {
                if (IsHandleCreated)
                {
                    int pref = DWMWCP_ROUND;
                    if (DwmSetWindowAttribute(Handle, DWMWA_WINDOW_CORNER_PREFERENCE, ref pref, sizeof(int)) == 0)
                    {
                        Region?.Dispose();
                        Region = null;
                        return;
                    }
                }
            }
            catch { /* Windows 10 fallback below */ }

            using var path = CreateRoundedRect(new RectangleF(0, 0, Width, Height), BaseCornerRadius * DpiScale * WidgetScale);
            Region?.Dispose();
            Region = new Region(path);
        }

        private void OnWidgetMouseDown(object? sender, MouseEventArgs e)
        {
            if (e.Button != MouseButtons.Left) return;

            var menuRect = GetMenuButtonHitRect();
            if (menuRect.Contains(e.Location))
            {
                _menu.Show(this, new Point((int)menuRect.Right, (int)menuRect.Bottom), ToolStripDropDownDirection.BelowLeft);
                return;
            }

            _pressed = true;
            _dragStartCursor = Cursor.Position;
            _dragStartForm = Location;
            if (!_settings.WidgetLocked)
            {
                _dragging = true;
                Cursor = Cursors.SizeAll;
            }
        }

        private void OnWidgetMouseMove(object? sender, MouseEventArgs e)
        {
            if (_dragging)
            {
                var cur = Cursor.Position;
                Location = new Point(
                    _dragStartForm.X + (cur.X - _dragStartCursor.X),
                    _dragStartForm.Y + (cur.Y - _dragStartCursor.Y));
                return;
            }

            bool overMenu = GetMenuButtonHitRect().Contains(e.Location);
            if (overMenu != _menuHovered)
            {
                _menuHovered = overMenu;
                Invalidate();
            }
            Cursor = overMenu || NeedsDriverSetup ? Cursors.Hand : Cursors.Default;
        }

        private void OnWidgetMouseUp(object? sender, MouseEventArgs e)
        {
            bool clicked = _pressed && e.Button == MouseButtons.Left && Location == _dragStartForm
                && Math.Abs(Cursor.Position.X - _dragStartCursor.X) <= SystemInformation.DragSize.Width
                && Math.Abs(Cursor.Position.Y - _dragStartCursor.Y) <= SystemInformation.DragSize.Height;
            if (e.Button == MouseButtons.Left) _pressed = false;
            if (clicked && NeedsDriverSetup) DriverSetupRequested?.Invoke();

            if (!_dragging) return;
            _dragging = false;
            Cursor = GetMenuButtonHitRect().Contains(e.Location) ? Cursors.Hand : Cursors.Default;
            if (Location == _dragStartForm) return; // A click, not a drag.
            Location = ClampToWorkingArea(Location);
            SavedLocation = Location;
            _settings.Save();
            Dropped?.Invoke(this);
        }

        /// <summary>
        /// Renders a pixel-accurate offscreen bitmap of this widget for a
        /// specific style (without mutating settings or showing a window).
        /// </summary>
        internal Bitmap RenderPreviewBitmapForStyle(DesktopWidgetStyle style, TemperatureReading? liveReading)
        {
            string prevStyle = _settings.WidgetStyle;
            _settings.WidgetStyle = style.ToString();
            try
            {
                return RenderPreviewBitmap(liveReading);
            }
            finally
            {
                _settings.WidgetStyle = prevStyle;
            }
        }

        /// <summary>
        /// Renders a pixel-accurate offscreen bitmap of this widget (without
        /// showing a window) for live previews inside Settings.
        /// </summary>
        internal Bitmap RenderPreviewBitmap(TemperatureReading? liveReading)
        {
            _isPreview = true;
            ApplyStyleSize();
            var sample = liveReading != null && liveReading.AllTemps.Count > 0
                ? liveReading
                : CreateSampleReading();

            var raw = ExtractWidgetMetrics(sample, _kind);
            _reading = sample;
            _modelName = raw.ModelName;
            _usageHistory = raw.UsageHistory.Length >= 2
                ? raw.UsageHistory
                : new float[] { 22, 28, 35, 31, 42, 48, 39, 44, 52, 46, 38, 36, 41, 45, 39, 37 };
            _targetTemp = _displayTemp = raw.TemperatureC ?? 68f;
            _targetUsage = _displayUsage = raw.UsagePercent ?? 38.6f;
            _targetClock = raw.ClockMhz ?? 5420f;
            _targetPower = raw.PowerWatts ?? 118.4f;

            var bmp = new Bitmap(Math.Max(1, Width), Math.Max(1, Height), System.Drawing.Imaging.PixelFormat.Format32bppArgb);
            using var g = Graphics.FromImage(bmp);
            RenderToGraphics(g, drawMenuButton: false);
            return bmp;
        }

        private TemperatureReading CreateSampleReading()
        {
            var history = new float[] { 22, 28, 35, 31, 42, 48, 39, 44, 52, 46, 38, 36, 41, 45, 39, 37 };
            var hw = new HardwareTemps("AMD Ryzen 9 9950X3D", "🔲", "Cpu");
            hw.Sensors.Add(new SensorTemp("CPU Total", 38.6f, "Load", "%", history, "sample_load"));
            hw.Sensors.Add(new SensorTemp("Cores (Average)", 5420f, "Clock", "MHz", new[] { 5420f }, "sample_clock"));
            hw.Sensors.Add(new SensorTemp("Package", 118.4f, "Power", "W", new[] { 118.4f }, "sample_power"));
            return new TemperatureReading(68f, "AMD Ryzen 9 9950X3D", _settings, new List<HardwareTemps> { hw }, CpuSensorStatus.Available);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            RenderToGraphics(e.Graphics, drawMenuButton: true);
        }

        private void RenderToGraphics(Graphics g, bool drawMenuButton)
        {
            g.ScaleTransform(WidgetScale, WidgetScale);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

            var theme = ThemeHelper.GetTheme(_settings);
            float k = DpiScale;
            var fullRect = new RectangleF(0, 0, ViewWidth, ViewHeight);

            // 1. Rich background (diagonal gradient for gradient themes, subtle
            // depth gradient for solid dark/light themes)
            Color bgTop = theme.HasGradient
                ? theme.GradientStart!.Value
                : (theme.IsDark ? Blend(theme.Surface, theme.Header, 0.55f) : theme.Surface);
            Color bgBottom = theme.HasGradient
                ? theme.GradientEnd!.Value
                : theme.Header;

            using (var bgBrush = new LinearGradientBrush(fullRect, bgTop, bgBottom, 135f))
                g.FillRectangle(bgBrush, fullRect);

            // Subtle ambient studio glow at top-right using theme accent
            using (var glowPath = new GraphicsPath())
            {
                float glowSize = ViewWidth * 0.95f;
                glowPath.AddEllipse(ViewWidth - glowSize * 0.55f, -glowSize * 0.45f, glowSize, glowSize);
                using var glowBrush = new PathGradientBrush(glowPath)
                {
                    CenterColor = Color.FromArgb(theme.IsDark ? 34 : 20, theme.Accent),
                    SurroundColors = new[] { Color.FromArgb(0, theme.Accent) },
                };
                g.FillPath(glowBrush, glowPath);
            }

            // Crisp 1px inner glass sheen border
            MetricWidgetStyleRenderer.DrawFrame(g, theme, new SizeF(ViewWidth, ViewHeight));

            var metrics = _reading != null
                ? new WidgetMetrics(
                    Title: _kind == DesktopWidgetKind.Cpu ? "CPU" : "GPU",
                    ModelName: _modelName,
                    TemperatureC: _targetTemp,
                    UsagePercent: _targetUsage,
                    ClockMhz: _targetClock,
                    PowerWatts: _targetPower,
                    UsageHistory: _usageHistory)
                : new WidgetMetrics(_kind == DesktopWidgetKind.Cpu ? "CPU" : "GPU", LocalizationService.GetString("Widget_Loading"), null, null, null, null, Array.Empty<float>());

            switch (ParseStyle(_settings.WidgetStyle))
            {
                case DesktopWidgetStyle.Compact:
                    PaintCompact(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Gauge:
                    PaintGauge(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Minimal:
                    PaintMinimal(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Terminal:
                    PaintTerminal(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Editorial:
                    PaintEditorial(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Nothing:
                    PaintNothing(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.IStat:
                    PaintIStat(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Cockpit:
                    PaintCockpit(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Pillar:
                    PaintPillar(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.SciFi:
                    PaintSciFi(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.AnalogVu:
                    PaintAnalogVu(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.Histogram:
                    PaintHistogram(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.WideBanner:
                    PaintWideBanner(g, theme, metrics, k);
                    break;
                case DesktopWidgetStyle.RingMatrix:
                    PaintRingMatrix(g, theme, metrics, k);
                    break;
                default:
                    PaintBento(g, theme, metrics, k);
                    break;
            }

            // Subtle 3-dot settings trigger (top-right corner)
            if (drawMenuButton)
                DrawMenuButton(g, theme, k);
        }

        private void PaintSciFi(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float pad = 12 * k;
            float contentW = ViewWidth - pad * 2;

            // Subtle tech grid lines
            using (var gridPen = new Pen(Color.FromArgb(theme.IsDark ? 18 : 14, theme.Accent), 1f))
            {
                float step = 18 * k;
                for (float gx = step; gx < ViewWidth; gx += step) g.DrawLine(gridPen, gx, 0, gx, ViewHeight);
                for (float gy = step; gy < ViewHeight; gy += step) g.DrawLine(gridPen, 0, gy, ViewWidth, gy);
            }

            // Glowing HUD corner L-brackets
            float bLen = 14 * k;
            using (var hudPen = new Pen(theme.Accent, 2f * k))
            {
                g.DrawLines(hudPen, new[] { new PointF(pad, pad + bLen), new PointF(pad, pad), new PointF(pad + bLen, pad) });
                g.DrawLines(hudPen, new[] { new PointF(ViewWidth - pad - bLen, ViewHeight - pad), new PointF(ViewWidth - pad, ViewHeight - pad), new PointF(ViewWidth - pad, ViewHeight - pad - bLen) });
                g.DrawLines(hudPen, new[] { new PointF(pad, ViewHeight - pad - bLen), new PointF(pad, ViewHeight - pad), new PointF(pad + bLen, ViewHeight - pad) });
            }

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var tempBrush = new SolidBrush(theme.TempChart);

            float y = pad + 4 * k;
            g.DrawString(TruncateToWidth(g, $"SYS // {LocalizationService.Format("Widget_Telemetry", metrics.Title).ToUpper(LocalizationService.CurrentCulture)}", _fontMonoBold, contentW - 26 * k), _fontMonoBold, accentBrush, pad + 6 * k, y);
            y += 18 * k;
            g.DrawString(TruncateToWidth(g, metrics.ModelName.ToUpperInvariant(), _fontSmall, contentW - 14 * k), _fontSmall, dimBrush, pad + 6 * k, y);
            y += 18 * k;

            // Hero telemetry row: TEMP | LOAD | FREQ | PWR
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--";
            string loadStr = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--";
            string freqStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2}G" : $"{Math.Round(metrics.ClockMhz.Value)}M")
                : "--";
            string pwrStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0}W" : "--";

            float colW = (contentW - 12 * k) / 4f;
            float cx = pad + 6 * k;
            DrawHudCell(g, cx, y, TruncateToWidth(g, LocalizationService.Upper("Widget_TempShort"), _fontSmall, colW), tempStr, tempBrush, dimBrush);
            DrawHudCell(g, cx + colW, y, TruncateToWidth(g, LocalizationService.Upper("Widget_LoadShort"), _fontSmall, colW), loadStr, accentBrush, dimBrush);
            DrawHudCell(g, cx + colW * 2, y, TruncateToWidth(g, LocalizationService.Upper("Widget_FreqShort"), _fontSmall, colW), freqStr, textBrush, dimBrush);
            DrawHudCell(g, cx + colW * 3, y, TruncateToWidth(g, LocalizationService.Upper("Widget_PowerShort"), _fontSmall, colW), pwrStr, textBrush, dimBrush);
            y += 42 * k;

            // Segmented HUD bar (animated load)
            const int segs = 16;
            float animUsage = Math.Clamp(_displayUsage ?? metrics.UsagePercent ?? 0f, 0f, 100f);
            int lit = (int)Math.Round(animUsage / 100f * segs);
            float segGap = 3 * k;
            float segW = (contentW - 12 * k - segGap * (segs - 1)) / segs;
            float segH = 7 * k;
            for (int i = 0; i < segs; i++)
            {
                Color c = i < lit
                    ? (i >= 13 ? theme.TempChart : theme.Accent)
                    : (theme.IsDark ? Color.FromArgb(38, 255, 255, 255) : Color.FromArgb(26, 0, 0, 0));
                using var sb = new SolidBrush(c);
                g.FillRectangle(sb, cx + i * (segW + segGap), y, segW, segH);
            }
            y += 16 * k;

            // Live waveform
            float waveH = Math.Max(36 * k, ViewHeight - y - pad - 12 * k);
            DrawBottomSparkline(g, cx, y, contentW - 12 * k, waveH, metrics.UsageHistory, theme);
        }

        private void DrawHudCell(Graphics g, float x, float y, string label, string value, Brush valBrush, Brush dimBrush)
        {
            g.DrawString(label, _fontSmall, dimBrush, x, y);
            g.DrawString(value, _fontMonoBold, valBrush, x, y + 14 * DpiScale);
        }

        private void PaintAnalogVu(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 16 * k;
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);

            // Top label
            g.DrawString(LocalizationService.Format("Widget_AnalogMeter", metrics.Title).ToUpper(LocalizationService.CurrentCulture), _fontSmall, dimBrush, padX, 11 * k);

            // Semicircular VU dial (180° arc: 180° left to 360° right)
            float dialW = 204 * k;
            float dialH = 204 * k;
            float dx = (ViewWidth - dialW) / 2f;
            float dy = 34 * k;
            var arcRect = new RectangleF(dx, dy, dialW, dialH);
            float cx = dx + dialW / 2f;
            float cy = dy + dialH / 2f;
            float outerR = dialW / 2f;

            // Color-coded scale zones: Cool (180..275), Warm (275..320), Hot/Danger (320..360)
            using (var pCool = new Pen(Color.FromArgb(170, theme.ClockChart), 5 * k))
                g.DrawArc(pCool, arcRect, 180f, 95f);
            using (var pWarm = new Pen(Color.FromArgb(185, theme.PowerChart), 5 * k))
                g.DrawArc(pWarm, arcRect, 275f, 45f);
            using (var pHot = new Pen(Color.FromArgb(220, theme.TempChart), 6 * k))
                g.DrawArc(pHot, arcRect, 320f, 40f);

            // Dial tick marks (every 10°C from 20°C to 100°C -> 9 ticks)
            for (int i = 0; i <= 8; i++)
            {
                double deg = 180.0 + (i * 180.0 / 8.0);
                double rad = deg * Math.PI / 180.0;
                float r1 = outerR - 6 * k;
                float r2 = outerR - (i % 2 == 0 ? 15 * k : 11 * k);
                using var tickPen = new Pen(i >= 6 ? theme.TempChart : theme.DimText, i % 2 == 0 ? 1.6f * k : 1f * k);
                g.DrawLine(tickPen,
                    cx + (float)(Math.Cos(rad) * r1), cy + (float)(Math.Sin(rad) * r1),
                    cx + (float)(Math.Cos(rad) * r2), cy + (float)(Math.Sin(rad) * r2));
            }

            // Smoothly animated physical needle based on _displayTemp (20°C..100°C)
            float animTemp = _displayTemp ?? metrics.TemperatureC ?? 20f;
            float norm = Math.Clamp((animTemp - 20f) / 80f, 0f, 1f);
            double needleDeg = 180.0 + (norm * 180.0);
            double needleRad = needleDeg * Math.PI / 180.0;
            float needleLen = outerR - 14 * k;
            float tipX = cx + (float)(Math.Cos(needleRad) * needleLen);
            float tipY = cy + (float)(Math.Sin(needleRad) * needleLen);

            using (var shadowPen = new Pen(Color.FromArgb(80, 0, 0, 0), 3.5f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                g.DrawLine(shadowPen, cx, cy + 2 * k, tipX, tipY + 2 * k);
            using (var needlePen = new Pen(theme.Accent, 2.4f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                g.DrawLine(needlePen, cx, cy, tipX, tipY);

            // Center pivot hub
            float hubR = 6 * k;
            using (var hubBrush = new SolidBrush(theme.Text))
                g.FillEllipse(hubBrush, cx - hubR, cy - hubR, hubR * 2, hubR * 2);
            using (var hubCore = new SolidBrush(theme.Accent))
                g.FillEllipse(hubCore, cx - hubR * 0.45f, cy - hubR * 0.45f, hubR * 0.9f, hubR * 0.9f);

            // Digital readout centered inside dial (cleanly above the pivot hub)
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--" + TemperatureFormat.Unit;
            var ts = g.MeasureString(tempStr, _fontBigValue);
            g.DrawString(tempStr, _fontBigValue, textBrush, cx - ts.Width / 2f, cy - 48 * k);

            // Bottom telemetry bar
            float footY = ViewHeight - 30 * k;
            using (var divPen = new Pen(theme.IsDark ? Color.FromArgb(40, 255, 255, 255) : theme.Border, 1f))
                g.DrawLine(divPen, padX, footY - 6 * k, ViewWidth - padX, footY - 6 * k);

            string loadStr = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--%";
            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "-- GHz";
            string powerStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0} W" : "-- W";
            string footer = $"{LocalizationService.Upper("Widget_LoadShort")} {loadStr}   ·   {clockStr}   ·   {powerStr}";
            var fs = g.MeasureString(footer, _fontSmall);
            g.DrawString(footer, _fontSmall, dimBrush, (ViewWidth - fs.Width) / 2f, footY);
        }

        private void PaintHistogram(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 16 * k;
            float contentW = ViewWidth - padX * 2;
            float y = 13 * k;

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);
            using var loadBrush = new SolidBrush(theme.LoadChart);

            // Top row: live green dot + "PROCESSOR // CPU" + Clock pill
            g.FillEllipse(loadBrush, padX, y + 4 * k, 6.5f * k, 6.5f * k);
            g.DrawString($"{metrics.Title} // {LocalizationService.Upper("Widget_Activity")}", _fontSmall, dimBrush, padX + 11 * k, y + 1 * k);

            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "-- GHz";
            var cs = g.MeasureString(clockStr, _fontSmall);
            var pillRect = new RectangleF(ViewWidth - padX - 20 * k - (cs.Width + 12 * k), y - 1 * k, cs.Width + 12 * k, 18 * k);
            using (var pp = CreateRoundedRect(pillRect, 9 * k))
            using (var pb = new SolidBrush(Color.FromArgb(42, theme.ClockChart)))
            using (var ppen = new Pen(Color.FromArgb(120, theme.ClockChart), 1f))
            {
                g.FillPath(pb, pp);
                g.DrawPath(ppen, pp);
                var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
                g.DrawString(clockStr, _fontSmall, textBrush, pillRect, sf);
            }

            y += 24 * k;

            // Hero row: Big Load % on left, Temp + Power on right
            string loadVal = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--%";
            g.DrawString(loadVal, _fontHeroTemp, textBrush, padX - 1 * k, y);
            g.DrawString(TruncateToWidth(g, metrics.ModelName, _fontSmall, contentW * 0.58f), _fontSmall, dimBrush, padX, y + 36 * k);

            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--" + TemperatureFormat.Unit;
            var ts = g.MeasureString(tempStr, _fontBigValue);
            g.DrawString(tempStr, _fontBigValue, accentBrush, ViewWidth - padX - ts.Width, y + 4 * k);

            string pwrStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F1} W" : "-- W";
            var ps = g.MeasureString(pwrStr, _fontSmall);
            g.DrawString(pwrStr, _fontSmall, dimBrush, ViewWidth - padX - ps.Width, y + 34 * k);

            y += 58 * k;

            // 24-bar vertical histogram from UsageHistory
            const int barCount = 24;
            float histH = Math.Max(46 * k, ViewHeight - y - 14 * k);
            float barGap = 3 * k;
            float barW = (contentW - barGap * (barCount - 1)) / barCount;
            var history = metrics.UsageHistory ?? Array.Empty<float>();

            for (int i = 0; i < barCount; i++)
            {
                int histIdx = history.Length - barCount + i;
                float val = (histIdx >= 0 && histIdx < history.Length) ? Math.Clamp(history[histIdx], 0f, 100f) : 0f;
                if (i == barCount - 1 && _displayUsage.HasValue)
                    val = Math.Clamp(_displayUsage.Value, 0f, 100f);

                float bx = padX + i * (barW + barGap);
                // Faint track
                using (var track = new SolidBrush(theme.IsDark ? Color.FromArgb(26, 255, 255, 255) : Color.FromArgb(18, 0, 0, 0)))
                    g.FillRectangle(track, bx, y, barW, histH);

                if (val > 0.5f)
                {
                    float bh = Math.Max(3 * k, histH * (val / 100f));
                    bool isLatest = i == barCount - 1;
                    Color col = isLatest ? theme.Accent : Color.FromArgb(150 + (int)(i * 4), theme.ClockChart);
                    using var barBrush = new SolidBrush(col);
                    var bRect = new RectangleF(bx, y + histH - bh, barW, bh);
                    using var bp = CreateRoundedRect(bRect, 2 * k);
                    g.FillPath(barBrush, bp);
                }
            }
        }

        private void PaintWideBanner(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 14 * k;
            float usableW = ViewWidth - padX * 2 - 18 * k;
            float colW = usableW / 4f;
            float yTop = 14 * k;

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);
            using var tempBrush = new SolidBrush(theme.TempChart);
            using var loadBrush = new SolidBrush(theme.LoadChart);

            // 4 equal columns separated by vertical hairlines
            using (var divPen = new Pen(theme.IsDark ? Color.FromArgb(38, 255, 255, 255) : theme.Border, 1f))
            {
                for (int i = 1; i < 4; i++)
                {
                    float dx = padX + colW * i;
                    g.DrawLine(divPen, dx, 14 * k, dx, ViewHeight - 14 * k);
                }
            }

            // Col 1: Title + Hero Temp
            g.DrawString(TruncateToWidth(g, $"{metrics.Title} {LocalizationService.Upper("Widget_TempShort")}", _fontSmall, colW), _fontSmall, accentBrush, padX, yTop);
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--" + TemperatureFormat.Unit;
            g.DrawString(tempStr, _fontBigValue, textBrush, padX, yTop + 17 * k);
            float tempPct = Math.Clamp(((_displayTemp ?? metrics.TemperatureC ?? 25f) - 25f) / 75f, 0f, 1f);
            DrawThinMiniBar(g, padX, ViewHeight - 16 * k, colW - 14 * k, 4 * k, tempPct, theme.TempChart, theme);

            // Col 2: Load %
            float c2 = padX + colW + 10 * k;
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_Load"), _fontSmall, colW - 8 * k), _fontSmall, dimBrush, c2, yTop);
            string loadStr = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F1}%" : "--%";
            g.DrawString(loadStr, _fontBigValue, textBrush, c2, yTop + 17 * k);
            float loadPct = Math.Clamp((_displayUsage ?? metrics.UsagePercent ?? 0f) / 100f, 0f, 1f);
            DrawThinMiniBar(g, c2, ViewHeight - 16 * k, colW - 18 * k, 4 * k, loadPct, theme.LoadChart, theme);

            // Col 3: Clock
            float c3 = padX + colW * 2 + 10 * k;
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_Clock"), _fontSmall, colW - 8 * k), _fontSmall, dimBrush, c3, yTop);
            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2}" : $"{Math.Round(metrics.ClockMhz.Value)}")
                : "--";
            string clockUnit = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value >= 1000f ? "GHz" : "MHz";
            g.DrawString(clockStr, _fontBigValue, textBrush, c3, yTop + 17 * k);
            g.DrawString(clockUnit, _fontSmall, dimBrush, c3, ViewHeight - 20 * k);

            // Col 4: Power
            float c4 = padX + colW * 3 + 10 * k;
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_Power"), _fontSmall, colW - 12 * k), _fontSmall, dimBrush, c4, yTop);
            string powerStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0}W" : "--W";
            g.DrawString(powerStr, _fontBigValue, textBrush, c4, yTop + 17 * k);
            g.DrawString(TruncateToWidth(g, metrics.ModelName, _fontSmall, colW - 12 * k), _fontSmall, dimBrush, c4, ViewHeight - 20 * k);
        }

        private static void DrawThinMiniBar(Graphics g, float x, float y, float w, float h, float pct, Color fillCol, AppTheme theme)
        {
            var track = new RectangleF(x, y, w, h);
            using (var tp = CreateRoundedRect(track, h / 2f))
            using (var tb = new SolidBrush(theme.IsDark ? Color.FromArgb(40, 255, 255, 255) : Color.FromArgb(24, 0, 0, 0)))
                g.FillPath(tb, tp);
            if (pct > 0.01f)
            {
                var fill = new RectangleF(x, y, Math.Clamp(w * pct, h, w), h);
                using var fp = CreateRoundedRect(fill, h / 2f);
                using var fb = new SolidBrush(fillCol);
                g.FillPath(fb, fp);
            }
        }

        private void PaintRingMatrix(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 14 * k;
            float y = 11 * k;

            using var dimBrush = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);

            DrawChipIcon(g, padX, y + 1 * k, 12 * k, theme.Accent);
            g.DrawString($"{metrics.Title}  ·  {TruncateToWidth(g, metrics.ModelName, _fontSmall, ViewWidth - padX * 2 - 58 * k)}", _fontSmall, dimBrush, padX + 17 * k, y);

            Color cardSurface = theme.HasGradient
                ? Color.FromArgb(95, 6, 14, 18)
                : (theme.IsDark ? Color.FromArgb(140, theme.Surface) : Color.FromArgb(215, Color.White));
            Color cardRim = theme.IsDark ? Color.FromArgb(34, 255, 255, 255) : Color.FromArgb(120, theme.Border);

            float gap = 10 * k;
            float topY = 32 * k;
            float tileW = (ViewWidth - padX * 2 - gap) / 2f;
            float tileH = (ViewHeight - topY - padX - gap) / 2f;

            float tempPct = Math.Clamp(((_displayTemp ?? metrics.TemperatureC ?? 25f) - 25f) / 75f, 0.03f, 1f);
            float loadPct = Math.Clamp((_displayUsage ?? metrics.UsagePercent ?? 0f) / 100f, 0.02f, 1f);
            float boost = _settings.CpuBoostClock > 0 ? _settings.CpuBoostClock : 5500f;
            float clkPct = metrics.ClockMhz.HasValue ? Math.Clamp(metrics.ClockMhz.Value / boost, 0.02f, 1f) : 0f;
            float tdp = (_settings.CpuTdp > 0 ? _settings.CpuTdp : 125f) * 1.4f;
            float pwrPct = metrics.PowerWatts.HasValue ? Math.Clamp(metrics.PowerWatts.Value / tdp, 0.02f, 1f) : 0f;

            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Number(metrics.TemperatureC.Value) + "°" : "--";
            string loadStr = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--";
            string clkStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F1}G" : $"{Math.Round(metrics.ClockMhz.Value)}")
                : "--";
            string pwrStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0}W" : "--";

            DrawRingTile(g, new RectangleF(padX, topY, tileW, tileH), tempPct, tempStr, LocalizationService.Upper("Widget_TempShort"), theme.TempChart, cardSurface, cardRim, theme, k);
            DrawRingTile(g, new RectangleF(padX + tileW + gap, topY, tileW, tileH), loadPct, loadStr, LocalizationService.Upper("Widget_Load"), theme.LoadChart, cardSurface, cardRim, theme, k);
            DrawRingTile(g, new RectangleF(padX, topY + tileH + gap, tileW, tileH), clkPct, clkStr, LocalizationService.Upper("Widget_Clock"), theme.ClockChart, cardSurface, cardRim, theme, k);
            DrawRingTile(g, new RectangleF(padX + tileW + gap, topY + tileH + gap, tileW, tileH), pwrPct, pwrStr, LocalizationService.Upper("Widget_Power"), theme.PowerChart, cardSurface, cardRim, theme, k);
        }

        private void DrawRingTile(Graphics g, RectangleF tile, float pct, string val, string label, Color ringColor, Color surface, Color rim, AppTheme theme, float k)
        {
            DrawFrostedCard(g, tile, 11 * k, surface, rim);

            float ringD = Math.Min(tile.Width, tile.Height) - 30 * k;
            float rx = tile.X + (tile.Width - ringD) / 2f;
            float ry = tile.Y + 8 * k;
            float stroke = 5.5f * k;
            var ringRect = new RectangleF(rx, ry, ringD, ringD);

            using (var track = new Pen(theme.IsDark ? Color.FromArgb(44, 255, 255, 255) : Color.FromArgb(26, 0, 0, 0), stroke))
                g.DrawEllipse(track, ringRect);

            if (pct > 0f)
            {
                using var active = new Pen(ringColor, stroke) { StartCap = LineCap.Round, EndCap = LineCap.Round };
                g.DrawArc(active, ringRect, -90f, 360f * pct);
            }

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            g.DrawString(val, _fontHeader, textBrush, ringRect, sf);

            var ls = g.MeasureString(label, _fontSmall);
            g.DrawString(label, _fontSmall, dimBrush, tile.X + (tile.Width - ls.Width) / 2f, tile.Bottom - ls.Height - 4 * k);
        }

        private void PaintNothing(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 16 * k;
            float contentW = ViewWidth - padX * 2;
            float y = 13 * k;

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);
            using var redDotBrush = new SolidBrush(Color.FromArgb(255, 224, 46, 46)); // iconic Nothing OS red dot

            // Subtle background dot-matrix pattern (upper half)
            using (var bgDot = new SolidBrush(theme.IsDark ? Color.FromArgb(20, 255, 255, 255) : Color.FromArgb(18, 0, 0, 0)))
            {
                float step = 10 * k;
                for (float gy = 10 * k; gy < ViewHeight - 10 * k; gy += step)
                    for (float gx = 10 * k; gx < ViewWidth - 10 * k; gx += step)
                        g.FillEllipse(bgDot, gx, gy, 1.6f * k, 1.6f * k);
            }

            // Header: red live dot + monospaced "[ CPU ]" tag
            g.FillEllipse(redDotBrush, padX, y + 4 * k, 7 * k, 7 * k);
            g.DrawString($"{metrics.Title} // {LocalizationService.Upper("Widget_Live")}", _fontMonoBold, textBrush, padX + 12 * k, y);
            y += 20 * k;
            g.DrawString(TruncateToWidth(g, metrics.ModelName, _fontMono, contentW), _fontMono, dimBrush, padX, y);
            y += 22 * k;

            // Dotted divider
            using (var dotPen = new Pen(theme.IsDark ? Color.FromArgb(70, 255, 255, 255) : theme.Border, 1f) { DashStyle = DashStyle.Dot })
                g.DrawLine(dotPen, padX, y, ViewWidth - padX, y);
            y += 10 * k;

            // Left: Big retro-tech temperature + Right: 10x5 LED equalizer for utilization
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Number(metrics.TemperatureC.Value) + "°" : "--°";
            g.DrawString(tempStr, _fontEditorialHero, textBrush, padX - 2 * k, y);

            // Animated vertical LED dot columns (8 columns x 6 rows)
            const int cols = 8;
            const int rows = 6;
            float d = 4.6f * k;
            float gap = 3.8f * k;
            float eqW = cols * d + (cols - 1) * gap;
            float eqX = ViewWidth - padX - eqW;
            float eqY = y + 4 * k;
            float animUsage = Math.Clamp(_displayUsage ?? metrics.UsagePercent ?? 0f, 0f, 100f);
            float animTemp = Math.Clamp(((_displayTemp ?? metrics.TemperatureC ?? 30f) - 25f) / 75f * 100f, 0f, 100f);

            for (int c = 0; c < cols; c++)
            {
                // Left 4 columns show temperature level, right 4 columns show load level
                float pct = c < 4 ? animTemp : animUsage;
                int litRows = (int)Math.Round((pct / 100f) * rows);
                for (int r = 0; r < rows; r++)
                {
                    int fromBottom = rows - 1 - r;
                    bool lit = fromBottom < litRows;
                    Color dotCol = lit
                        ? (c < 4 ? (fromBottom >= 4 ? Color.FromArgb(255, 224, 46, 46) : theme.Text) : theme.Accent)
                        : (theme.IsDark ? Color.FromArgb(40, 255, 255, 255) : Color.FromArgb(30, 0, 0, 0));
                    using var b = new SolidBrush(dotCol);
                    g.FillEllipse(b, eqX + c * (d + gap), eqY + r * (d + gap), d, d);
                }
            }

            y += 62 * k;

            using (var dotPen = new Pen(theme.IsDark ? Color.FromArgb(70, 255, 255, 255) : theme.Border, 1f) { DashStyle = DashStyle.Dot })
                g.DrawLine(dotPen, padX, y, ViewWidth - padX, y);
            y += 10 * k;

            // Bottom 3 monospace pill stats
            string loadStr = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--%";
            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2}G" : $"{Math.Round(metrics.ClockMhz.Value)}M")
                : "--";
            string powerStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0}W" : "--";

            float colW = contentW / 3f;
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_LoadShort"), _fontSmall, colW), _fontSmall, dimBrush, padX, y);
            g.DrawString(loadStr, _fontMonoBold, accentBrush, padX, y + 14 * k);

            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_FreqShort"), _fontSmall, colW), _fontSmall, dimBrush, padX + colW, y);
            g.DrawString(clockStr, _fontMonoBold, textBrush, padX + colW, y + 14 * k);

            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_PowerShort"), _fontSmall, colW), _fontSmall, dimBrush, padX + colW * 2, y);
            g.DrawString(powerStr, _fontMonoBold, textBrush, padX + colW * 2, y + 14 * k);
        }

        private void PaintIStat(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 15 * k;
            float contentW = ViewWidth - padX * 2;
            float y = 12 * k;

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);

            // Header
            DrawChipIcon(g, padX, y + 1 * k, 13 * k, theme.Accent);
            string title = $"{metrics.Title}  ·  {TruncateToWidth(g, metrics.ModelName, _fontSmall, contentW - 60 * k)}";
            g.DrawString(title, _fontHeader, textBrush, padX + 18 * k, y - 1 * k);
            y += 24 * k;

            // 4 crisp iStat-style stacked bar rows: Temp, Load, Clock, Power
            float tempPct = Math.Clamp(((_displayTemp ?? metrics.TemperatureC ?? 0f) - 20f) / 80f, 0f, 1f);
            float loadPct = Math.Clamp((_displayUsage ?? metrics.UsagePercent ?? 0f) / 100f, 0f, 1f);
            float clockMax = _settings.CpuBoostClock > 0 ? _settings.CpuBoostClock : 5500f;
            float clockPct = metrics.ClockMhz.HasValue ? Math.Clamp(metrics.ClockMhz.Value / clockMax, 0f, 1f) : 0f;
            float tdpMax = (_settings.CpuTdp > 0 ? _settings.CpuTdp : 125f) * 1.4f;
            float powerPct = metrics.PowerWatts.HasValue ? Math.Clamp(metrics.PowerWatts.Value / tdpMax, 0f, 1f) : 0f;

            string tempTxt = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--" + TemperatureFormat.Unit;
            string loadTxt = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F1}%" : "--%";
            string clockTxt = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "--";
            string powerTxt = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F1} W" : "--";

            DrawIStatBarRow(g, padX, y, contentW, LocalizationService.GetString("Widget_Temperature"), tempTxt, tempPct, theme.TempChart, theme, k);
            y += 32 * k;
            DrawIStatBarRow(g, padX, y, contentW, LocalizationService.GetString("Widget_Utilization"), loadTxt, loadPct, theme.LoadChart, theme, k);
            y += 32 * k;
            DrawIStatBarRow(g, padX, y, contentW, LocalizationService.GetString("Widget_ClockSpeed"), clockTxt, clockPct, theme.ClockChart, theme, k);
            y += 32 * k;
            DrawIStatBarRow(g, padX, y, contentW, LocalizationService.GetString("Widget_PackagePower"), powerTxt, powerPct, theme.PowerChart, theme, k);
            y += 36 * k;

            // Compact bottom sparkline
            float sparkH = Math.Max(22 * k, ViewHeight - y - 10 * k);
            DrawBottomSparkline(g, padX, y, contentW, sparkH, metrics.UsageHistory, theme);
        }

        private void DrawIStatBarRow(Graphics g, float x, float y, float w, string label, string value, float pct, Color barColor, AppTheme theme, float k)
        {
            using var dimBrush = new SolidBrush(theme.DimText);
            using var textBrush = new SolidBrush(theme.Text);

            g.DrawString(label, _fontLabel, dimBrush, x, y);
            var valSize = g.MeasureString(value, _fontHeader);
            g.DrawString(value, _fontHeader, textBrush, x + w - valSize.Width, y - 1 * k);

            float barY = y + 18 * k;
            float barH = 5.5f * k;
            var track = new RectangleF(x, barY, w, barH);
            using (var tp = CreateRoundedRect(track, barH / 2f))
            using (var tb = new SolidBrush(theme.IsDark ? Color.FromArgb(42, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0)))
                g.FillPath(tb, tp);

            if (pct > 0.01f)
            {
                float fillW = Math.Clamp(w * pct, barH, w);
                var fill = new RectangleF(x, barY, fillW, barH);
                using var fp = CreateRoundedRect(fill, barH / 2f);
                using var fb = new SolidBrush(barColor);
                g.FillPath(fb, fp);
            }
        }

        private void PaintCockpit(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 14 * k;
            float y = 10 * k;

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);

            // Compact header
            string header = $"{metrics.Title}  ·  {TruncateToWidth(g, metrics.ModelName, _fontSmall, ViewWidth - padX * 2 - 58 * k)}";
            g.DrawString(header, _fontSmall, dimBrush, padX, y);

            // Dual side-by-side 220° tachometer dials: Left = Temp, Right = Load
            float dialSize = 102 * k;
            float dialY = 30 * k;
            float leftX = padX + 12 * k;
            float rightX = ViewWidth - padX - dialSize - 12 * k;

            float tempNorm = (_displayTemp ?? metrics.TemperatureC) is float t
                ? Math.Clamp((t - 25f) / 75f, 0.03f, 1f)
                : 0f;
            float loadNorm = (_displayUsage ?? metrics.UsagePercent) is float u
                ? Math.Clamp(u / 100f, 0.02f, 1f)
                : 0f;

            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--";
            string loadStr = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--";

            DrawMiniDial(g, leftX, dialY, dialSize, tempNorm, tempStr, LocalizationService.Upper("Widget_TempShort"), theme.ClockChart, theme.TempChart, theme, k);
            DrawMiniDial(g, rightX, dialY, dialSize, loadNorm, loadStr, LocalizationService.Upper("Widget_Load"), theme.ClockChart, theme.LoadChart, theme, k);

            // Bottom frosted pill bar: Clock · Power
            Color cardSurface = theme.HasGradient
                ? Color.FromArgb(95, 6, 14, 18)
                : (theme.IsDark ? Color.FromArgb(140, theme.Surface) : Color.FromArgb(215, Color.White));
            Color cardRim = theme.IsDark ? Color.FromArgb(34, 255, 255, 255) : Color.FromArgb(120, theme.Border);

            var pill = new RectangleF(padX, ViewHeight - 40 * k, ViewWidth - padX * 2, 28 * k);
            DrawFrostedCard(g, pill, 14 * k, cardSurface, cardRim);

            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "-- GHz";
            string powerStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F1} W" : "-- W";
            string footer = $"⚡ {clockStr}    ·    {powerStr}";
            var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            g.DrawString(footer, _fontLabel, textBrush, pill, sf);
        }

        private void DrawMiniDial(Graphics g, float x, float y, float size, float norm, string value, string sub, Color startCol, Color endCol, AppTheme theme, float k)
        {
            float stroke = 8.5f * k;
            var rect = new RectangleF(x, y, size, size);

            using (var trackPen = new Pen(theme.IsDark ? Color.FromArgb(46, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0), stroke)
            {
                StartCap = LineCap.Round,
                EndCap = LineCap.Round,
            })
            {
                g.DrawArc(trackPen, rect, 160f, 220f);
            }

            if (norm > 0f)
            {
                using var grad = new LinearGradientBrush(rect, startCol, endCol, 0f);
                using var activePen = new Pen(grad, stroke) { StartCap = LineCap.Round, EndCap = LineCap.Round };
                g.DrawArc(activePen, rect, 160f, 220f * norm);
            }

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            var vs = g.MeasureString(value, _fontBigValue);
            g.DrawString(value, _fontBigValue, textBrush, x + (size - vs.Width) / 2f, y + size * 0.34f);

            var ss = g.MeasureString(sub, _fontSmall);
            g.DrawString(sub, _fontSmall, dimBrush, x + (size - ss.Width) / 2f, y + size * 0.66f);
        }

        private void PaintPillar(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 12 * k;
            float y = 12 * k;

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);

            // Top: Title + Hero Temp
            g.DrawString(metrics.Title, _fontHeader, accentBrush, padX, y);
            y += 22 * k;

            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Number(metrics.TemperatureC.Value) + "°" : "--°";
            var ts = g.MeasureString(tempStr, _fontHeroTemp);
            g.DrawString(tempStr, _fontHeroTemp, textBrush, (ViewWidth - ts.Width) / 2f, y);
            y += 42 * k;

            // Twin vertical glowing equalizer pillars: Left = Temp, Right = Load
            float pillarH = 128 * k;
            float pillarW = 24 * k;
            float gap = 16 * k;
            float startX = (ViewWidth - (pillarW * 2 + gap)) / 2f;

            float tempPct = Math.Clamp(((_displayTemp ?? metrics.TemperatureC ?? 25f) - 25f) / 75f, 0.04f, 1f);
            float loadPct = Math.Clamp((_displayUsage ?? metrics.UsagePercent ?? 0f) / 100f, 0.02f, 1f);

            DrawVerticalPillarBar(g, startX, y, pillarW, pillarH, tempPct, theme.TempChart, TemperatureFormat.Unit, theme, k);
            DrawVerticalPillarBar(g, startX + pillarW + gap, y, pillarW, pillarH, loadPct, theme.LoadChart, "%", theme, k);

            y += pillarH + 22 * k;

            // Stacked crisp footer stats
            string loadStr = metrics.UsagePercent.HasValue ? LocalizationService.Format("Widget_LoadPercent", $"{metrics.UsagePercent.Value:F0}%") : "--%";
            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "-- GHz";
            string powerStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0} W" : "-- W";

            var ls = g.MeasureString(loadStr, _fontLabel);
            g.DrawString(loadStr, _fontLabel, textBrush, (ViewWidth - ls.Width) / 2f, y);
            y += 18 * k;
            var cs = g.MeasureString(clockStr, _fontSmall);
            g.DrawString(clockStr, _fontSmall, dimBrush, (ViewWidth - cs.Width) / 2f, y);
            y += 15 * k;
            var ps = g.MeasureString(powerStr, _fontSmall);
            g.DrawString(powerStr, _fontSmall, dimBrush, (ViewWidth - ps.Width) / 2f, y);
        }

        private void DrawVerticalPillarBar(Graphics g, float x, float y, float w, float h, float pct, Color fillCol, string tag, AppTheme theme, float k)
        {
            var track = new RectangleF(x, y, w, h);
            using (var tp = CreateRoundedRect(track, w / 2f))
            using (var tb = new SolidBrush(theme.IsDark ? Color.FromArgb(44, 255, 255, 255) : Color.FromArgb(26, 0, 0, 0)))
                g.FillPath(tb, tp);

            float fillH = Math.Clamp(h * pct, w, h);
            var fill = new RectangleF(x, y + (h - fillH), w, fillH);
            using (var fp = CreateRoundedRect(fill, w / 2f))
            using (var fg = new LinearGradientBrush(fill, fillCol, Color.FromArgb(145, fillCol), LinearGradientMode.Vertical))
                g.FillPath(fg, fp);

            using var dimBrush = new SolidBrush(theme.DimText);
            var ts = g.MeasureString(tag, _fontSmall);
            g.DrawString(tag, _fontSmall, dimBrush, x + (w - ts.Width) / 2f, y + h + 4 * k);
        }

        private void DrawMenuButton(Graphics g, AppTheme theme, float k)
        {
            var rect = GetMenuButtonRect();
            if (_menuHovered)
            {
                using var hoverPath = CreateRoundedRect(rect, 6 * k);
                using var hoverBg = new SolidBrush(theme.IsDark ? Color.FromArgb(45, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0));
                g.FillPath(hoverBg, hoverPath);
            }

            float dotD = 2.6f * k;
            float cx = rect.X + (rect.Width - dotD) / 2f;
            float cy = rect.Y + (rect.Height - dotD) / 2f;
            float step = 4.6f * k;
            Color dotColor = _menuHovered
                ? theme.Text
                : Color.FromArgb(theme.IsDark ? 150 : 140, theme.DimText);
            using var dotBrush = new SolidBrush(dotColor);
            g.FillEllipse(dotBrush, cx, cy - step, dotD, dotD);
            g.FillEllipse(dotBrush, cx, cy, dotD, dotD);
            g.FillEllipse(dotBrush, cx, cy + step, dotD, dotD);
        }

        private void PaintTerminal(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 14 * k;
            float contentW = ViewWidth - padX * 2;
            float y = 12 * k;

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var loadBrush = new SolidBrush(theme.LoadChart);
            using var tempBrush = new SolidBrush(theme.TempChart);

            // Terminal prompt header: "● btop :: CPU"
            g.DrawString($"$ hotcpu --{metrics.Title.ToLowerInvariant()}", _fontMonoBold, accentBrush, padX, y);
            y += 18 * k;
            g.DrawString(TruncateToWidth(g, metrics.ModelName, _fontMono, contentW), _fontMono, dimBrush, padX, y);
            y += 18 * k;

            // Hairline rule
            using (var rulePen = new Pen(Color.FromArgb(80, theme.Border), 1f))
                g.DrawLine(rulePen, padX, y, ViewWidth - padX, y);
            y += 8 * k;

            string tempVal = metrics.TemperatureC.HasValue ? $"{TemperatureFormat.Number(metrics.TemperatureC.Value),3}{TemperatureFormat.Unit}" : " --" + TemperatureFormat.Unit;
            float usage = Math.Clamp(metrics.UsagePercent ?? 0f, 0f, 100f);
            string loadVal = metrics.UsagePercent.HasValue ? $"{usage,5:F1}%" : "  --%";
            string clockVal = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f,5:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value),4} MHz")
                : "   -- GHz";
            string powerVal = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value,5:F1} W" : "   -- W";

            // Key-value monospace rows
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_TempShort"), _fontMono, 52 * k), _fontMono, dimBrush, padX, y);
            g.DrawString(tempVal, _fontMonoBold, tempBrush, padX + 52 * k, y);
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_LoadShort"), _fontMono, 50 * k), _fontMono, dimBrush, padX + 126 * k, y);
            g.DrawString(loadVal, _fontMonoBold, loadBrush, padX + 174 * k, y);
            y += 19 * k;

            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_FreqShort"), _fontMono, 48 * k), _fontMono, dimBrush, padX, y);
            g.DrawString(clockVal, _fontMonoBold, textBrush, padX + 46 * k, y);
            g.DrawString(TruncateToWidth(g, LocalizationService.Upper("Widget_PowerShort"), _fontMono, 38 * k), _fontMono, dimBrush, padX + 134 * k, y);
            g.DrawString(powerVal, _fontMonoBold, textBrush, padX + 170 * k, y);
            y += 22 * k;

            // ASCII-inspired segmented block bar (20 blocks, smoothly animated)
            const int blocks = 20;
            float animUsage = Math.Clamp(_displayUsage ?? usage, 0f, 100f);
            int filled = (int)Math.Round(animUsage / 100f * blocks);
            float blockGap = 2.5f * k;
            float blockW = (contentW - (blockGap * (blocks - 1))) / blocks;
            float blockH = 9 * k;
            for (int i = 0; i < blocks; i++)
            {
                float bx = padX + i * (blockW + blockGap);
                var bRect = new RectangleF(bx, y, blockW, blockH);
                Color bColor = i < filled
                    ? (i > 15 ? theme.TempChart : theme.LoadChart)
                    : (theme.IsDark ? Color.FromArgb(42, 255, 255, 255) : Color.FromArgb(30, 0, 0, 0));
                using var bb = new SolidBrush(bColor);
                g.FillRectangle(bb, bRect);
            }
            y += 18 * k;

            // Bottom sparkline
            float sparkH = Math.Max(34 * k, ViewHeight - y - 14 * k);
            DrawBottomSparkline(g, padX, y, contentW, sparkH, metrics.UsageHistory, theme);
        }

        private void PaintEditorial(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 18 * k;
            float y = 14 * k;

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);

            // Top micro label + model
            g.DrawString(LocalizationService.Format("Widget_Telemetry", metrics.Title), _fontLabel, dimBrush, padX, y);
            y += 16 * k;
            g.DrawString(TruncateToWidth(g, metrics.ModelName, _fontSmall, ViewWidth - padX * 2), _fontSmall, dimBrush, padX, y);
            y += 20 * k;

            // Oversized editorial hero temperature + circular accent unit badge
            string tempNum = metrics.TemperatureC.HasValue ? TemperatureFormat.Number(metrics.TemperatureC.Value) : "--";
            var numSize = g.MeasureString(tempNum, _fontEditorialHero);
            g.DrawString(tempNum, _fontEditorialHero, textBrush, padX - 2 * k, y);

            float badgeD = 26 * k;
            var badgeRect = new RectangleF(padX + numSize.Width + 2 * k, y + 6 * k, badgeD, badgeD);
            g.FillEllipse(accentBrush, badgeRect);
            Color badgeText = ((0.299 * theme.Accent.R + 0.587 * theme.Accent.G + 0.114 * theme.Accent.B) > 150)
                ? Color.FromArgb(20, 20, 20)
                : Color.White;
            using (var btBrush = new SolidBrush(badgeText))
            {
                var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
                g.DrawString(TemperatureFormat.Unit, _fontHeader, btBrush, badgeRect, sf);
            }

            // Right side: 6x5 Dot-Matrix Utilization Grid (Swiss/Fintech style)
            const int cols = 6;
            const int rows = 5;
            float dotD = 5.5f * k;
            float dotGap = 4.5f * k;
            float gridW = cols * dotD + (cols - 1) * dotGap;
            float gx = ViewWidth - padX - gridW;
            float gy = y + 6 * k;
            float usage = Math.Clamp(metrics.UsagePercent ?? 0f, 0f, 100f);
            float animUsage = Math.Clamp(_displayUsage ?? usage, 0f, 100f);
            int litDots = (int)Math.Round(animUsage / 100f * (cols * rows));
            int dotIndex = 0;
            for (int r = 0; r < rows; r++)
            {
                for (int c = 0; c < cols; c++)
                {
                    bool lit = dotIndex < litDots;
                    Color dc = lit
                        ? theme.Text
                        : (theme.IsDark ? Color.FromArgb(52, 255, 255, 255) : Color.FromArgb(40, 0, 0, 0));
                    using var db = new SolidBrush(dc);
                    g.FillEllipse(db, gx + c * (dotD + dotGap), gy + r * (dotD + dotGap), dotD, dotD);
                    dotIndex++;
                }
            }

            y += 66 * k;

            // Hairline editorial divider
            using (var divPen = new Pen(theme.IsDark ? Color.FromArgb(48, 255, 255, 255) : theme.Border, 1f))
                g.DrawLine(divPen, padX, y, ViewWidth - padX, y);
            y += 12 * k;

            // 3-column crisp Swiss footer: Load | Clock | Power
            float colW = (ViewWidth - padX * 2) / 3f;
            string loadStr = metrics.UsagePercent.HasValue ? $"{usage:F1}%" : "--%";
            string clockStr = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "--";
            string powerStr = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F1} W" : "--";

            g.DrawString(TruncateToWidth(g, LocalizationService.GetString("Widget_Load"), _fontSmall, colW), _fontSmall, dimBrush, padX, y);
            g.DrawString(loadStr, _fontHeader, textBrush, padX, y + 16 * k);

            g.DrawString(TruncateToWidth(g, LocalizationService.GetString("Widget_Clock"), _fontSmall, colW), _fontSmall, dimBrush, padX + colW, y);
            g.DrawString(clockStr, _fontHeader, textBrush, padX + colW, y + 16 * k);

            g.DrawString(TruncateToWidth(g, LocalizationService.GetString("Widget_Power"), _fontSmall, colW), _fontSmall, dimBrush, padX + colW * 2, y);
            g.DrawString(powerStr, _fontHeader, textBrush, padX + colW * 2, y + 16 * k);
        }

        private void PaintCompact(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 14 * k;
            float y = 11 * k;

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var tempBrush = new SolidBrush(theme.TempChart);

            // Left top: icon + title + short model
            float iconBox = 13 * k;
            DrawChipIcon(g, padX, y + 1 * k, iconBox, theme.Accent);
            g.DrawString(metrics.Title, _fontHeader, accentBrush, padX + iconBox + 5 * k, y);

            // Right top: big hero temperature (leave room for top-right 3-dot button)
            float rightEdge = ViewWidth - padX - 20 * k;
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--" + TemperatureFormat.Unit;
            var tempSize = g.MeasureString(tempStr, _fontHeroTemp);
            g.DrawString(tempStr, _fontHeroTemp, textBrush, rightEdge - tempSize.Width + 2 * k, 6 * k);

            // Status dot next to temperature
            float dotSize = 7 * k;
            float dotX = rightEdge - tempSize.Width - dotSize - 4 * k;
            float dotY = 6 * k + (tempSize.Height - dotSize) / 2f;
            using (var dotGlow = new SolidBrush(Color.FromArgb(75, theme.TempChart)))
                g.FillEllipse(dotGlow, dotX - 2 * k, dotY - 2 * k, dotSize + 4 * k, dotSize + 4 * k);
            g.FillEllipse(tempBrush, dotX, dotY, dotSize, dotSize);

            // Model subtitle on left
            float maxModelW = Math.Max(60 * k, dotX - padX - 8 * k);
            g.DrawString(TruncateToWidth(g, metrics.ModelName, _fontSmall, maxModelW), _fontSmall, dimBrush, padX, y + 20 * k);

            // Bottom telemetry line + mini sparkline
            string usagePart = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--%";
            string clockPart = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "-- GHz";
            string powerPart = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0} W" : "-- W";
            string summary = $"{usagePart}  ·  {clockPart}  ·  {powerPart}";
            g.DrawString(summary, _fontLabel, dimBrush, padX, ViewHeight - 24 * k);

            // Mini sparkline across middle-bottom right
            float sparkX = padX;
            float sparkY = 48 * k;
            float sparkW = ViewWidth - padX * 2;
            float sparkH = 24 * k;
            DrawBottomSparkline(g, sparkX, sparkY, sparkW, sparkH, metrics.UsageHistory, theme);
        }

        private void PaintGauge(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 16 * k;
            float y = 12 * k;

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);

            // Header centered
            string header = $"{metrics.Title}  ·  {TruncateToWidth(g, metrics.ModelName, _fontSmall, ViewWidth - padX * 2 - 44 * k)}";
            var hdrSize = g.MeasureString(header, _fontSmall);
            g.DrawString(header, _fontSmall, dimBrush, (ViewWidth - hdrSize.Width) / 2f, y);

            // 270° Circular Radial Arc Gauge
            float gaugeSize = 148 * k;
            float gx = (ViewWidth - gaugeSize) / 2f;
            float gy = 34 * k;
            float stroke = 11 * k;
            var arcRect = new RectangleF(gx, gy, gaugeSize, gaugeSize);

            // Track arc
            using (var trackPen = new Pen(theme.IsDark ? Color.FromArgb(48, 255, 255, 255) : Color.FromArgb(32, 0, 0, 0), stroke)
            {
                StartCap = LineCap.Round,
                EndCap = LineCap.Round,
            })
            {
                g.DrawArc(trackPen, arcRect, 135f, 270f);
            }

            // Active temperature arc (mapped 25°C..100°C, smoothly animated)
            float? animTemp = _displayTemp ?? metrics.TemperatureC;
            float tempNorm = animTemp.HasValue
                ? Math.Clamp((animTemp.Value - 25f) / 75f, 0.04f, 1f)
                : 0f;
            if (tempNorm > 0f)
            {
                using var arcBrush = new LinearGradientBrush(arcRect, theme.ClockChart, theme.TempChart, 45f);
                using var activePen = new Pen(arcBrush, stroke)
                {
                    StartCap = LineCap.Round,
                    EndCap = LineCap.Round,
                };
                g.DrawArc(activePen, arcRect, 135f, 270f * tempNorm);
            }

            // Inner subtle utilization arc (smoothly animated)
            float innerInset = 17 * k;
            var innerRect = RectangleF.Inflate(arcRect, -innerInset, -innerInset);
            float? animUsageVal = _displayUsage ?? metrics.UsagePercent;
            float usageNorm = animUsageVal.HasValue ? Math.Clamp(animUsageVal.Value / 100f, 0f, 1f) : 0f;
            using (var innerTrack = new Pen(theme.IsDark ? Color.FromArgb(28, 255, 255, 255) : Color.FromArgb(22, 0, 0, 0), 4 * k)
            {
                StartCap = LineCap.Round,
                EndCap = LineCap.Round,
            })
            {
                g.DrawArc(innerTrack, innerRect, 135f, 270f);
            }
            if (usageNorm > 0.01f)
            {
                using var innerActive = new Pen(theme.LoadChart, 4 * k) { StartCap = LineCap.Round, EndCap = LineCap.Round };
                g.DrawArc(innerActive, innerRect, 135f, 270f * usageNorm);
            }

            // Center temperature readout
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Text(metrics.TemperatureC.Value) : "--" + TemperatureFormat.Unit;
            var ts = g.MeasureString(tempStr, _fontHeroTemp);
            g.DrawString(tempStr, _fontHeroTemp, textBrush, (ViewWidth - ts.Width) / 2f, gy + gaugeSize * 0.34f);

            string loadStr = metrics.UsagePercent.HasValue ? LocalizationService.Format("Widget_LoadPercent", $"{metrics.UsagePercent.Value:F0}%") : LocalizationService.Format("Widget_LoadPercent", "--%");
            var ls = g.MeasureString(loadStr, _fontLabel);
            g.DrawString(loadStr, _fontLabel, accentBrush, (ViewWidth - ls.Width) / 2f, gy + gaugeSize * 0.62f);

            // Bottom 2-column stats (Clock & Power)
            Color cardSurface = theme.HasGradient
                ? Color.FromArgb(95, 6, 14, 18)
                : (theme.IsDark ? Color.FromArgb(140, theme.Surface) : Color.FromArgb(215, Color.White));
            Color cardRim = theme.IsDark ? Color.FromArgb(34, 255, 255, 255) : Color.FromArgb(120, theme.Border);

            float statsY = ViewHeight - 64 * k;
            float statsH = 50 * k;
            float gap = 8 * k;
            float halfW = (ViewWidth - padX * 2 - gap) / 2f;

            var leftCard = new RectangleF(padX, statsY, halfW, statsH);
            DrawFrostedCard(g, leftCard, 10 * k, cardSurface, cardRim);
            g.DrawString(LocalizationService.GetString("Widget_Clock"), _fontSmall, dimBrush, leftCard.X + 10 * k, leftCard.Y + 6 * k);
            string clockVal = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : "--";
            g.DrawString(clockVal, _fontHeader, textBrush, leftCard.X + 10 * k, leftCard.Y + 23 * k);

            var rightCard = new RectangleF(padX + halfW + gap, statsY, halfW, statsH);
            DrawFrostedCard(g, rightCard, 10 * k, cardSurface, cardRim);
            g.DrawString(LocalizationService.GetString("Widget_Power"), _fontSmall, dimBrush, rightCard.X + 10 * k, rightCard.Y + 6 * k);
            string powerVal = metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F1} W" : "--";
            g.DrawString(powerVal, _fontHeader, textBrush, rightCard.X + 10 * k, rightCard.Y + 23 * k);
        }

        private void PaintMinimal(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {
            float padX = 14 * k;
            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var tempBrush = new SolidBrush(theme.TempChart);

            // Left: bold hero temperature with glowing dot
            string tempStr = metrics.TemperatureC.HasValue ? TemperatureFormat.Number(metrics.TemperatureC.Value) + "°" : "--°";
            var ts = g.MeasureString(tempStr, _fontHeroTemp);
            g.DrawString(tempStr, _fontHeroTemp, textBrush, padX, (ViewHeight - ts.Height) / 2f);

            // Vertical divider
            float divX = padX + ts.Width + 8 * k;
            using (var divPen = new Pen(theme.IsDark ? Color.FromArgb(45, 255, 255, 255) : theme.Border, 1f))
                g.DrawLine(divPen, divX, 14 * k, divX, ViewHeight - 14 * k);

            // Right stacked stats: "CPU  38%" + "5.42 GHz"
            float rx = divX + 10 * k;
            string usagePart = metrics.UsagePercent.HasValue ? $"{metrics.UsagePercent.Value:F0}%" : "--%";
            g.DrawString(metrics.Title, _fontHeader, accentBrush, rx, 15 * k);
            var titleW = g.MeasureString(metrics.Title, _fontHeader).Width;
            g.DrawString(usagePart, _fontHeader, textBrush, rx + titleW + 4 * k, 15 * k);

            string sub = metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0
                ? (metrics.ClockMhz.Value >= 1000f ? $"{metrics.ClockMhz.Value / 1000f:F2} GHz" : $"{Math.Round(metrics.ClockMhz.Value)} MHz")
                : (metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0 ? $"{metrics.PowerWatts.Value:F0} W" : "--");
            g.DrawString(sub, _fontLabel, dimBrush, rx, 39 * k);

            // Small colored accent dot bottom-right (keeps top-right clear for 3-dot menu)
            float dot = 6 * k;
            g.FillEllipse(tempBrush, ViewWidth - 14 * k, ViewHeight - 16 * k, dot, dot);
        }

        private void PaintBento(Graphics g, AppTheme theme, WidgetMetrics metrics, float k)
        {

            float padX = 16 * k;
            float contentW = ViewWidth - (padX * 2);
            float y = 14 * k;

            Color cardSurface = theme.HasGradient
                ? Color.FromArgb(95, 6, 14, 18)
                : (theme.IsDark ? Color.FromArgb(140, theme.Surface) : Color.FromArgb(215, Color.White));
            Color cardRim = theme.IsDark
                ? Color.FromArgb(34, 255, 255, 255)
                : Color.FromArgb(120, theme.Border);

            using var accentBrush = new SolidBrush(theme.Accent);
            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush = new SolidBrush(theme.DimText);
            using var tempBrush = new SolidBrush(theme.TempChart);
            using var loadBrush = new SolidBrush(theme.LoadChart);
            using var clockBrush = new SolidBrush(theme.ClockChart);
            using var powerBrush = new SolidBrush(theme.PowerChart);

            // 2. Top Header: Vector Chip Icon + Title + Model on left, Hero Temp Pill on right
            float iconBox = 14 * k;
            DrawChipIcon(g, padX, y + 1 * k, iconBox, theme.Accent);
            g.DrawString(metrics.Title, _fontHeader, accentBrush, padX + iconBox + 6 * k, y);

            // Hero Temperature Pill (top-right): frosted badge + colored status
            // dot + crisp high-contrast text (avoids low-contrast red-on-brown).
            string tempStr = metrics.TemperatureC.HasValue
                ? TemperatureFormat.Text(metrics.TemperatureC.Value)
                : "--" + TemperatureFormat.Unit;
            var tempSize = g.MeasureString(tempStr, _fontHeader);
            float dotSize = 6.5f * k;
            float dotGap = 5 * k;
            float pillPadX = 9 * k;
            float pillW = pillPadX * 2 + dotSize + dotGap + tempSize.Width;
            float pillH = 24 * k;
            var pillRect = new RectangleF(ViewWidth - padX - 18 * k - pillW, y - 2 * k, pillW, pillH);
            using (var pillPath = CreateRoundedRect(pillRect, pillH / 2f))
            using (var pillBg = new SolidBrush(theme.IsDark ? Color.FromArgb(185, 16, 18, 22) : Color.FromArgb(235, Color.White)))
            using (var pillBorder = new Pen(Color.FromArgb(theme.IsDark ? 175 : 150, theme.TempChart), 1.2f))
            {
                g.FillPath(pillBg, pillPath);
                g.DrawPath(pillBorder, pillPath);

                float dotX = pillRect.X + pillPadX;
                float dotY = pillRect.Y + (pillH - dotSize) / 2f;
                using (var dotGlow = new SolidBrush(Color.FromArgb(75, theme.TempChart)))
                    g.FillEllipse(dotGlow, dotX - 2 * k, dotY - 2 * k, dotSize + 4 * k, dotSize + 4 * k);
                g.FillEllipse(tempBrush, dotX, dotY, dotSize, dotSize);

                var textRect = new RectangleF(dotX + dotSize + dotGap - 1 * k, pillRect.Y, tempSize.Width + 2 * k, pillH);
                var sf = new StringFormat { Alignment = StringAlignment.Near, LineAlignment = StringAlignment.Center };
                g.DrawString(tempStr, _fontHeader, textBrush, textRect, sf);
            }

            y += 20 * k;
            string modelText = TruncateToWidth(g, metrics.ModelName, _fontModel, contentW - pillW - 6 * k);
            g.DrawString(modelText, _fontModel, dimBrush, padX, y);
            y += 24 * k;

            // 3. Usage Bento Card (Header + Right-aligned % + Gradient Progress Bar)
            float usageCardH = 54 * k;
            var usageCard = new RectangleF(padX, y, contentW, usageCardH);
            DrawFrostedCard(g, usageCard, 10 * k, cardSurface, cardRim);

            float innerPad = 11 * k;
            float usage = Math.Clamp(metrics.UsagePercent ?? 0f, 0f, 100f);
            string usageText = metrics.UsagePercent.HasValue ? $"{usage:F1}%" : "--%";

            g.DrawString(_kind == DesktopWidgetKind.Cpu ? LocalizationService.GetString("Widget_Utilization") : LocalizationService.GetString("Widget_GpuLoad"), _fontLabel, dimBrush, usageCard.X + innerPad, usageCard.Y + 9 * k);
            var uSize = g.MeasureString(usageText, _fontHeader);
            g.DrawString(usageText, _fontHeader, textBrush, usageCard.Right - innerPad - uSize.Width, usageCard.Y + 7 * k);

            float barX = usageCard.X + innerPad;
            float barY = usageCard.Y + 32 * k;
            float barW = usageCard.Width - (innerPad * 2);
            float barH = 8 * k;
            var trackRect = new RectangleF(barX, barY, barW, barH);
            using (var trackPath = CreateRoundedRect(trackRect, barH / 2f))
            using (var trackBrush = new SolidBrush(theme.IsDark ? Color.FromArgb(45, 255, 255, 255) : Color.FromArgb(30, 0, 0, 0)))
                g.FillPath(trackBrush, trackPath);

            float animUsage = Math.Clamp(_displayUsage ?? usage, 0f, 100f);
            if (metrics.UsagePercent.HasValue && animUsage > 0.2f)
            {
                float fillW = Math.Clamp(barW * (animUsage / 100f), barH, barW);
                var fillRect = new RectangleF(barX, barY, fillW, barH);
                using var fillPath = CreateRoundedRect(fillRect, barH / 2f);
                using var fillGrad = new LinearGradientBrush(
                    fillRect,
                    theme.ClockChart,
                    theme.LoadChart,
                    LinearGradientMode.Horizontal);
                g.FillPath(fillGrad, fillPath);
            }

            y += usageCardH + 10 * k;

            // 4. Two-Column Bento Cards: Clock (left) + Power (right)
            float gap = 10 * k;
            float halfW = (contentW - gap) / 2f;
            float metricCardH = 64 * k;

            var clockCard = new RectangleF(padX, y, halfW, metricCardH);
            DrawFrostedCard(g, clockCard, 10 * k, cardSurface, cardRim);
            DrawGaugeIcon(g, clockCard.X + innerPad, clockCard.Y + 10 * k, 11 * k, theme.ClockChart);
            g.DrawString(LocalizationService.GetString("Widget_Clock"), _fontLabel, dimBrush, clockCard.X + innerPad + 15 * k, clockCard.Y + 8 * k);
            if (metrics.ClockMhz.HasValue && metrics.ClockMhz.Value > 0)
            {
                if (metrics.ClockMhz.Value >= 1000f)
                    DrawValueWithUnit(g, (metrics.ClockMhz.Value / 1000f).ToString("F2"), "GHz", clockCard.X + innerPad, clockCard.Y + 28 * k, textBrush, dimBrush);
                else
                    DrawValueWithUnit(g, Math.Round(metrics.ClockMhz.Value).ToString(), "MHz", clockCard.X + innerPad, clockCard.Y + 28 * k, textBrush, dimBrush);
            }
            else
            {
                DrawValueWithUnit(g, "--", "GHz", clockCard.X + innerPad, clockCard.Y + 28 * k, textBrush, dimBrush);
            }

            var powerCard = new RectangleF(padX + halfW + gap, y, halfW, metricCardH);
            DrawFrostedCard(g, powerCard, 10 * k, cardSurface, cardRim);
            DrawBoltIcon(g, powerCard.X + innerPad, powerCard.Y + 9 * k, 11 * k, theme.PowerChart);
            g.DrawString(LocalizationService.GetString("Widget_Power"), _fontLabel, dimBrush, powerCard.X + innerPad + 14 * k, powerCard.Y + 8 * k);
            if (metrics.PowerWatts.HasValue && metrics.PowerWatts.Value > 0)
                DrawValueWithUnit(g, metrics.PowerWatts.Value.ToString("F1"), "W", powerCard.X + innerPad, powerCard.Y + 28 * k, textBrush, dimBrush);
            else
                DrawValueWithUnit(g, "--", "W", powerCard.X + innerPad, powerCard.Y + 28 * k, textBrush, dimBrush);

            y += metricCardH + 10 * k;

            // 5. Bottom Live History Card (smooth spline curve + frosted frame)
            float graphCardH = Math.Max(78 * k, ViewHeight - y - 14 * k);
            var graphCard = new RectangleF(padX, y, contentW, graphCardH);
            DrawFrostedCard(g, graphCard, 10 * k, cardSurface, cardRim);

            g.DrawString(LocalizationService.GetString("Widget_Activity"), _fontSmall, dimBrush, graphCard.X + innerPad, graphCard.Y + 7 * k);
            var label100 = g.MeasureString("100%", _fontSmall);
            g.DrawString("100%", _fontSmall, dimBrush, graphCard.Right - innerPad - label100.Width, graphCard.Y + 7 * k);

            float plotX = graphCard.X + innerPad;
            float plotY = graphCard.Y + 23 * k;
            float plotW = graphCard.Width - (innerPad * 2);
            float plotH = Math.Max(26 * k, graphCard.Height - 36 * k);
            DrawBottomSparkline(g, plotX, plotY, plotW, plotH, metrics.UsageHistory, theme);
        }

        private static void DrawFrostedCard(Graphics g, RectangleF rect, float radius, Color fill, Color border)
        {
            using var path = CreateRoundedRect(rect, radius);
            using var bg = new SolidBrush(fill);
            using var pen = new Pen(border, 1f);
            g.FillPath(bg, path);
            g.DrawPath(pen, path);
        }

        private static Color Blend(Color a, Color b, float t)
        {
            return Color.FromArgb(
                255,
                (int)(a.R + (b.R - a.R) * t),
                (int)(a.G + (b.G - a.G) * t),
                (int)(a.B + (b.B - a.B) * t));
        }

        private static void DrawChipIcon(Graphics g, float x, float y, float size, Color color)
        {
            using var pen = new Pen(color, Math.Max(1.2f, size * 0.11f));
            float inset = size * 0.22f;
            g.DrawRectangle(pen, x + inset, y + inset, size - inset * 2, size - inset * 2);
            float p1 = size * 0.35f;
            float p2 = size * 0.65f;
            // Top & bottom pins
            g.DrawLine(pen, x + p1, y, x + p1, y + inset);
            g.DrawLine(pen, x + p2, y, x + p2, y + inset);
            g.DrawLine(pen, x + p1, y + size - inset, x + p1, y + size);
            g.DrawLine(pen, x + p2, y + size - inset, x + p2, y + size);
            // Left & right pins
            g.DrawLine(pen, x, y + p1, x + inset, y + p1);
            g.DrawLine(pen, x, y + p2, x + inset, y + p2);
            g.DrawLine(pen, x + size - inset, y + p1, x + size, y + p1);
            g.DrawLine(pen, x + size - inset, y + p2, x + size, y + p2);
        }

        private static void DrawGaugeIcon(Graphics g, float x, float y, float size, Color color)
        {
            using var pen = new Pen(color, Math.Max(1.2f, size * 0.13f)) { StartCap = LineCap.Round, EndCap = LineCap.Round };
            g.DrawArc(pen, x, y, size, size, 150, 240);
            g.DrawLine(pen, x + size * 0.5f, y + size * 0.55f, x + size * 0.78f, y + size * 0.28f);
        }

        private static void DrawBoltIcon(Graphics g, float x, float y, float size, Color color)
        {
            var pts = new[]
            {
                new PointF(x + size * 0.58f, y),
                new PointF(x + size * 0.16f, y + size * 0.54f),
                new PointF(x + size * 0.48f, y + size * 0.54f),
                new PointF(x + size * 0.38f, y + size),
                new PointF(x + size * 0.84f, y + size * 0.44f),
                new PointF(x + size * 0.52f, y + size * 0.44f),
            };
            using var brush = new SolidBrush(color);
            g.FillPolygon(brush, pts);
        }

        private void DrawValueWithUnit(Graphics g, string value, string unit, float x, float y, Brush valueBrush, Brush unitBrush)
        {
            var valSize = g.MeasureString(value, _fontBigValue);
            g.DrawString(value, _fontBigValue, valueBrush, x, y);
            float unitY = y + valSize.Height - g.MeasureString(unit, _fontUnit).Height - (2.5f * DpiScale);
            g.DrawString(unit, _fontUnit, unitBrush, x + valSize.Width - (3 * DpiScale), unitY);
        }

        private void DrawBottomSparkline(Graphics g, float x, float y, float w, float h, float[] history, AppTheme theme)
        {
            float k = DpiScale;

            using (var gridPen = new Pen(Color.FromArgb(45, theme.DimText), 1f) { DashStyle = DashStyle.Dot })
            {
                g.DrawLine(gridPen, x, y, x + w, y);
                g.DrawLine(gridPen, x, y + h * 0.5f, x + w, y + h * 0.5f);
                g.DrawLine(gridPen, x, y + h, x + w, y + h);
            }

            if (history == null || history.Length < 2)
                return;

            int maxPoints = TemperatureService.MAX_HISTORY;
            float stepX = w / (Math.Max(maxPoints, 2) - 1);
            int missing = Math.Max(0, maxPoints - history.Length);

            var pts = new PointF[history.Length];
            for (int i = 0; i < history.Length; i++)
            {
                float v = Math.Clamp(history[i], 0f, 100f);
                float px = x + (missing + i) * stepX;
                float py = y + h - ((v / 100f) * h);
                pts[i] = new PointF(px, py);
            }

            // Smooth spline curve + soft translucent gradient fill
            using (var areaPath = new GraphicsPath())
            {
                areaPath.AddLine(pts[0].X, y + h, pts[0].X, pts[0].Y);
                if (pts.Length >= 3)
                    areaPath.AddCurve(pts, 0.35f);
                else
                    areaPath.AddLines(pts);
                areaPath.AddLine(pts[^1].X, pts[^1].Y, pts[^1].X, y + h);
                areaPath.CloseFigure();

                using var fillBrush = new LinearGradientBrush(
                    new RectangleF(x, y, w, Math.Max(1f, h)),
                    Color.FromArgb(95, theme.ClockChart),
                    Color.FromArgb(8, theme.ClockChart),
                    LinearGradientMode.Vertical);
                g.FillPath(fillBrush, areaPath);
            }

            using (var linePen = new Pen(theme.ClockChart, 2f * k) { LineJoin = LineJoin.Round, StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                if (pts.Length >= 3)
                    g.DrawCurve(linePen, pts, 0.35f);
                else
                    g.DrawLines(linePen, pts);
            }

            // Glowing live endpoint dot
            var tip = pts[^1];
            float dotR = 3f * k;
            using (var glowBrush = new SolidBrush(Color.FromArgb(85, theme.ClockChart)))
                g.FillEllipse(glowBrush, tip.X - dotR * 2f, tip.Y - dotR * 2f, dotR * 4f, dotR * 4f);
            using (var dotBrush = new SolidBrush(Color.White))
                g.FillEllipse(dotBrush, tip.X - dotR * 0.65f, tip.Y - dotR * 0.65f, dotR * 1.3f, dotR * 1.3f);
            using (var ringPen = new Pen(theme.ClockChart, 1.5f * k))
                g.DrawEllipse(ringPen, tip.X - dotR, tip.Y - dotR, dotR * 2f, dotR * 2f);
        }

        internal static WidgetMetrics ExtractWidgetMetrics(TemperatureReading reading, DesktopWidgetKind kind)
        {
            if (kind == DesktopWidgetKind.Cpu)
            {
                var cpuHw = reading.AllTemps.FirstOrDefault(h =>
                    string.Equals(h.Type, "Cpu", StringComparison.OrdinalIgnoreCase));

                string model = !string.IsNullOrWhiteSpace(reading.CpuName)
                    ? reading.CpuName
                    : (cpuHw?.Name ?? "CPU");

                float? temp = reading.HasCpuTemperature ? reading.Temperature : null;
                var sensors = cpuHw?.Sensors ?? new List<SensorTemp>();

                var loadSensor =
                    sensors.FirstOrDefault(s => s.Type == "Load" && s.Name.Contains("Total", StringComparison.OrdinalIgnoreCase))
                    ?? sensors.FirstOrDefault(s => s.Type == "Load" && s.Name.Contains("Core Max", StringComparison.OrdinalIgnoreCase))
                    ?? sensors.FirstOrDefault(s => s.Type == "Load");

                var clockSensor =
                    sensors.FirstOrDefault(s => s.Type == "Clock" && s.Name.Contains("Average", StringComparison.OrdinalIgnoreCase) && !s.Name.Contains("Effective", StringComparison.OrdinalIgnoreCase) && s.Value > 0)
                    ?? sensors.Where(s => s.Type == "Clock" && s.Value > 0).OrderByDescending(s => s.Value).FirstOrDefault();

                var powerSensor =
                    sensors.FirstOrDefault(s => s.Type == "Power" && s.Name.Contains("Package", StringComparison.OrdinalIgnoreCase) && s.Value > 0)
                    ?? sensors.Where(s => s.Type == "Power" && s.Value > 0).OrderByDescending(s => s.Value).FirstOrDefault();

                return new WidgetMetrics(
                    Title: "CPU",
                    ModelName: model,
                    TemperatureC: temp,
                    UsagePercent: loadSensor?.Value,
                    ClockMhz: clockSensor?.Value,
                    PowerWatts: powerSensor?.Value,
                    UsageHistory: loadSensor?.History ?? Array.Empty<float>());
            }
            else
            {
                var gpuHw = reading.AllTemps.FirstOrDefault(h =>
                    h.Type.Contains("Gpu", StringComparison.OrdinalIgnoreCase));

                string model = gpuHw?.Name ?? "GPU";
                var sensors = gpuHw?.Sensors ?? new List<SensorTemp>();

                var loadSensor =
                    sensors.FirstOrDefault(s => s.Type == "Load" && s.Name.Contains("Core", StringComparison.OrdinalIgnoreCase))
                    ?? sensors.FirstOrDefault(s => s.Type == "Load");

                var clockSensor =
                    sensors.FirstOrDefault(s => s.Type == "Clock" && s.Name.Contains("Core", StringComparison.OrdinalIgnoreCase) && s.Value > 0)
                    ?? sensors.Where(s => s.Type == "Clock" && s.Value > 0).OrderByDescending(s => s.Value).FirstOrDefault();

                var powerSensor =
                    sensors.FirstOrDefault(s => s.Type == "Power" && s.Value > 0);

                return new WidgetMetrics(
                    Title: "GPU",
                    ModelName: model,
                    TemperatureC: gpuHw?.MaxTemp,
                    UsagePercent: loadSensor?.Value,
                    ClockMhz: clockSensor?.Value,
                    PowerWatts: powerSensor?.Value,
                    UsageHistory: loadSensor?.History ?? Array.Empty<float>());
            }
        }

        internal static string TruncateToWidth(Graphics g, string text, Font font, float maxWidth)
        {
            if (string.IsNullOrEmpty(text)) return string.Empty;
            if (g.MeasureString(text, font).Width <= maxWidth) return text;
            for (int len = text.Length - 1; len > 1; len--)
            {
                string candidate = text.Substring(0, len).TrimEnd() + "…";
                if (g.MeasureString(candidate, font).Width <= maxWidth)
                    return candidate;
            }
            return text;
        }

        private static GraphicsPath CreateRoundedRect(RectangleF rect, float radius)
        {
            float d = Math.Min(radius * 2f, Math.Min(rect.Width, rect.Height));
            var path = new GraphicsPath();
            if (d <= 0.5f)
            {
                path.AddRectangle(rect);
                path.CloseFigure();
                return path;
            }

            path.AddArc(rect.X, rect.Y, d, d, 180, 90);
            path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
            path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
            path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                _animTimer.Stop();
                _animTimer.Dispose();
                _fontHeader.Dispose();
                _fontLabel.Dispose();
                _fontModel.Dispose();
                _fontBigValue.Dispose();
                _fontHeroTemp.Dispose();
                _fontEditorialHero.Dispose();
                _fontMono.Dispose();
                _fontMonoBold.Dispose();
                _fontUnit.Dispose();
                _fontSmall.Dispose();
                _menu.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
