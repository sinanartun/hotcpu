using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    /// <summary>
    /// Persistent, draggable desktop gadget displaying live RAM utilization,
    /// used/available GB, and a live usage trend sparkline.
    /// </summary>
    internal sealed class RamWidgetForm : Form, IArrangeableWidget
    {
        private readonly AppSettings _settings;
        private RamSnapshot _snapshot = new(0, 0, 0, 0, Array.Empty<float>());

        private const int BaseCornerRadius = 10;
        private const int BaseWidth = 276;
        private const int BaseHeight = 236;

        [DllImport("dwmapi.dll", PreserveSig = true)]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

        private const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;
        private const int DWMWCP_ROUND = 2;

        private float DpiScale => DeviceDpi / 96f;
        public float WidgetScale => _settings.WidgetScale;

        // Painting works in 100% coordinates and a transform enlarges it, so text
        // and shapes are drawn sharp in the final size and keep their proportions.
        private float ViewWidth => Width / WidgetScale;
        private float ViewHeight => Height / WidgetScale;

        private readonly Font _fontHeader = new("Segoe UI Semibold", 9.0f, FontStyle.Bold);
        private readonly Font _fontHero = new("Segoe UI", 22f, FontStyle.Bold);
        private readonly Font _fontPill = new("Segoe UI Semibold", 8.5f, FontStyle.Bold);
        private readonly Font _fontTileValue = new("Segoe UI Semibold", 10.5f, FontStyle.Bold);
        private readonly Font _fontSmall = new("Segoe UI", 7.8f, FontStyle.Regular);

        private readonly ContextMenuStrip _menu;
        private readonly ToolStripMenuItem _topMostItem;
        private readonly ToolStripMenuItem _lockItem;
        private readonly Dictionary<string, ToolStripMenuItem> _themeItems = new(StringComparer.OrdinalIgnoreCase);
        private readonly Dictionary<DesktopWidgetStyle, ToolStripMenuItem> _styleItems = new();

        private readonly System.Windows.Forms.Timer _animTimer;
        private float? _targetPct;
        private float? _displayPct;

        private bool _dragging;
        private bool _menuHovered;
        private bool _fullscreenSuspended;
        private Point _dragStartCursor;
        private Point _dragStartForm;

        public bool IsFullscreenSuspended => _fullscreenSuspended;
        public bool IsDragging => _dragging;

        /// <summary>The user dragged the widget to a new spot, now in <see cref="SavedLocation"/>.</summary>
        public event Action<IArrangeableWidget>? Dropped;

        public WidgetSlot Slot => WidgetSlot.Ram;
        public Size BaseSize => WidgetLayout.Scale(MetricWidgetStyleRenderer.GetBaseSize(
            DesktopWidgetForm.ParseStyle(_settings.WidgetStyle), new Size(BaseWidth, BaseHeight)), WidgetScale);
        public Point? SavedLocation
        {
            get => _settings.RamWidgetX is int x && _settings.RamWidgetY is int y ? new Point(x, y) : null;
            set { _settings.RamWidgetX = value?.X; _settings.RamWidgetY = value?.Y; }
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


        public event Action? ThemeChanged;
        public event Action? HiddenByUser;
        public event Action? WidgetOptionsChanged;

        public RamWidgetForm(AppSettings settings)
        {
            _settings = settings;

            FormBorderStyle = FormBorderStyle.None;
            StartPosition = FormStartPosition.Manual;
            ShowInTaskbar = false;
            TopMost = _settings.WidgetTopMost;
            Opacity = _settings.WidgetOpacity;
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw,
                true);

            Size = WidgetLayout.Scale(BaseSize, DpiScale);

            _menu = new ContextMenuStrip { RightToLeft = RtlLayout.Direction };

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

            var hideItem = new ToolStripMenuItem(LocalizationService.GetString("Widget_Hide"));
            hideItem.Click += (_, _) =>
            {
                _settings.ShowRamWidget = false;
                _settings.Save();
                Hide();
                HiddenByUser?.Invoke();
            };

            var styleMenu = new ToolStripMenuItem(LocalizationService.GetString("Widget_Style"));
            var currentStyle = DesktopWidgetForm.ParseStyle(_settings.WidgetStyle);
            foreach (var (style, id) in DesktopWidgetForm.StyleCatalog)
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

            ApplyStyleSize();
            ApplyRoundedRegion();
            RestorePosition();
        }

        protected override bool ShowWithoutActivation => true;

        protected override CreateParams CreateParams
        {
            get
            {
                const int WS_EX_TOOLWINDOW = 0x00000080;
                const int WS_EX_NOACTIVATE = 0x08000000;
                var cp = base.CreateParams;
                cp.ExStyle |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
                return cp;
            }
        }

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

        private void ApplyStyleSize()
        {
            var style = DesktopWidgetForm.ParseStyle(_settings.WidgetStyle);
            foreach (var (s, item) in _styleItems)
                item.Checked = s == style;

            var target = WidgetLayout.Scale(BaseSize, DpiScale);
            if (Size != target)
            {
                Size = target;
                ApplyRoundedRegion();
                Location = ClampToWorkingArea(Location);
            }
            Invalidate();
        }

        public void SyncOptionsFromSettings()
        {
            if (IsDisposed) return;
            TopMost = _settings.WidgetTopMost;
            Opacity = _settings.WidgetOpacity;
            _topMostItem.Checked = _settings.WidgetTopMost;
            _lockItem.Checked = _settings.WidgetLocked;
            ApplyStyleSize();
            RefreshTheme();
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
            else if (_settings.ShowRamWidget && !Visible)
            {
                _displayPct = _targetPct;
                Show();
                Invalidate();
            }
        }

        public void UpdateSnapshot(RamSnapshot snapshot)
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(() => UpdateSnapshot(snapshot)); }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException) { }
                return;
            }

            _snapshot = snapshot;
            float incoming = (float)snapshot.UsagePercent;

            if (!_settings.EnableWidgetAnimations || _fullscreenSuspended)
            {
                _targetPct = _displayPct = incoming;
                _animTimer.Stop();
                if (Visible && !_fullscreenSuspended)
                    Invalidate();
                return;
            }

            _targetPct = incoming;
            if (!_displayPct.HasValue)
                _displayPct = incoming;

            if (Visible)
            {
                if (!_animTimer.Enabled)
                    _animTimer.Start();
                Invalidate();
            }
        }

        private void OnAnimationTick(object? sender, EventArgs e)
        {
            if (IsDisposed || !Visible)
            {
                _animTimer.Stop();
                return;
            }

            bool moving = DesktopWidgetForm.SmoothStep(ref _displayPct, _targetPct, 0.16f, 0.15f);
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
            catch { }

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
            if (!_settings.WidgetLocked)
            {
                _dragging = true;
                _dragStartCursor = Cursor.Position;
                _dragStartForm = Location;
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
            Cursor = overMenu ? Cursors.Hand : Cursors.Default;
        }

        private void OnWidgetMouseUp(object? sender, MouseEventArgs e)
        {
            if (!_dragging) return;
            _dragging = false;
            Cursor = GetMenuButtonHitRect().Contains(e.Location) ? Cursors.Hand : Cursors.Default;
            if (Location == _dragStartForm) return; // A click, not a drag.
            Location = ClampToWorkingArea(Location);
            SavedLocation = Location;
            _settings.Save();
            Dropped?.Invoke(this);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.ScaleTransform(WidgetScale, WidgetScale);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

            var theme = ThemeHelper.GetTheme(_settings);
            float k = DpiScale;

            var style = DesktopWidgetForm.ParseStyle(_settings.WidgetStyle);
            if (style != DesktopWidgetStyle.Bento)
            {
                float pct = _displayPct ?? (float)_snapshot.UsagePercent;
                Color loadColor = pct >= 85f ? theme.TempChart : (pct >= 70f ? theme.WarningText : theme.Accent);
                string usedStr = $"{_snapshot.UsedGb.ToString("0.0", CultureInfo.InvariantCulture)} GB";
                string freeStr = $"{_snapshot.AvailableGb.ToString("0.0", CultureInfo.InvariantCulture)} GB";
                string totStr = $"{_snapshot.TotalGb.ToString("0.0", CultureInfo.InvariantCulture)} GB";
                var data = new MetricWidgetData(
                    Title: "RAM",
                    Command: "ram",
                    Subtitle: $"{usedStr} / {totStr}",
                    HeroValue: $"{Math.Round(pct):0}%",
                    BadgeText: $"{_snapshot.UsedGb.ToString("0.0", CultureInfo.InvariantCulture)}/{_snapshot.TotalGb.ToString("0", CultureInfo.InvariantCulture)} GB",
                    AccentColor: loadColor,
                    SecondaryColor: theme.ClockChart,
                    PrimaryPercent: pct,
                    SecondaryPercent: Math.Clamp(100f - pct, 0f, 100f),
                    Stat1Label: LocalizationService.Upper("Widget_InUse"),
                    Stat1Value: usedStr,
                    Stat2Label: LocalizationService.Upper("Widget_Free"),
                    Stat2Value: freeStr,
                    Stat3Label: LocalizationService.Upper("Widget_Total"),
                    Stat3Value: totStr,
                    PrimaryHistory: _snapshot.UsageHistory);
                MetricWidgetStyleRenderer.Paint(g, style, theme, data, new SizeF(ViewWidth, ViewHeight), k, GetMenuButtonRect(), _menuHovered);
                return;
            }

            var fullRect = new RectangleF(0, 0, ViewWidth, ViewHeight);

            Color bgTop = theme.HasGradient
                ? theme.GradientStart!.Value
                : (theme.IsDark ? Blend(theme.Surface, theme.Header, 0.55f) : theme.Surface);
            Color bgBottom = theme.HasGradient ? theme.GradientEnd!.Value : theme.Header;

            using (var bgBrush = new LinearGradientBrush(fullRect, bgTop, bgBottom, 135f))
                g.FillRectangle(bgBrush, fullRect);

            MetricWidgetStyleRenderer.DrawFrame(g, theme, new SizeF(ViewWidth, ViewHeight));

            float pad = 14 * k;
            float contentW = ViewWidth - (pad * 2);
            float y = pad;

            // Header
            using (var accentBrush = new SolidBrush(theme.Accent))
                g.FillRectangle(accentBrush, pad, y + 3 * k, 4 * k, 12 * k);
            using (var titleBrush = new SolidBrush(theme.Text))
                g.DrawString($"{LocalizationService.Upper("Widget_Memory")} · RAM", _fontHeader, titleBrush, pad + 10 * k, y);

            y += 22 * k;

            // Hero Usage % + Total Pill
            string pctText = $"{Math.Round(_snapshot.UsagePercent):0}%";
            using (var heroBrush = new SolidBrush(theme.Text))
                g.DrawString(pctText, _fontHero, heroBrush, pad - 2 * k, y);

            string capPill = _snapshot.TotalGb > 0
                ? $"{_snapshot.UsedGb.ToString("0.0", CultureInfo.InvariantCulture)} / {_snapshot.TotalGb.ToString("0.0", CultureInfo.InvariantCulture)} GB"
                : LocalizationService.GetString("Widget_Reading");
            var pillSz = g.MeasureString(capPill, _fontPill);
            float pillW = pillSz.Width + 14 * k;
            float pillH = 22 * k;
            var pillRect = new RectangleF(ViewWidth - pad - pillW, y + 8 * k, pillW, pillH);
            var (pBg, pBorder, pText) = ThemeHelper.GetReadableBadgeColors(theme.Accent, theme, bgTop);
            using (var path = CreateRoundedRect(pillRect, 4 * k))
            using (var fill = new SolidBrush(pBg))
            using (var pen = new Pen(pBorder, 1f))
            {
                g.FillPath(fill, path);
                g.DrawPath(pen, path);
            }
            using (var tb = new SolidBrush(pText))
            using (var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
                g.DrawString(capPill, _fontPill, tb, pillRect, sf);

            y += 42 * k;

            // Smooth animated usage bar
            float barH = 7 * k;
            var trackRect = new RectangleF(pad, y, contentW, barH);
            using (var trackPath = CreateRoundedRect(trackRect, 3 * k))
            using (var trackBrush = new SolidBrush(theme.IsDark ? Color.FromArgb(40, 255, 255, 255) : Color.FromArgb(26, 0, 0, 0)))
                g.FillPath(trackBrush, trackPath);

            float animPct = Math.Clamp((_displayPct ?? (float)_snapshot.UsagePercent) / 100f, 0f, 1f);
            float fillW = contentW * animPct;
            if (fillW > 1f)
            {
                using var fillPath = CreateRoundedRect(new RectangleF(pad, y, fillW, barH), 3 * k);
                using var fillBrush = new LinearGradientBrush(trackRect, theme.Accent, theme.LoadChart, 0f);
                g.FillPath(fillBrush, fillPath);
            }

            y += 16 * k;

            // Two tiles: In Use / Available
            float gap = 8 * k;
            float tileW = (contentW - gap) / 2f;
            float tileH = 44 * k;
            DrawTile(g, new RectangleF(pad, y, tileW, tileH), LocalizationService.GetString("Widget_InUse"), $"{_snapshot.UsedGb.ToString("0.0", CultureInfo.InvariantCulture)} GB", theme, k);
            DrawTile(g, new RectangleF(pad + tileW + gap, y, tileW, tileH), LocalizationService.GetString("Widget_Available"), $"{_snapshot.AvailableGb.ToString("0.0", CultureInfo.InvariantCulture)} GB", theme, k);

            y += tileH + 10 * k;

            // Trend sparkline
            float sparkH = Math.Max(42 * k, ViewHeight - y - pad);
            var sparkCard = new RectangleF(pad, y, contentW, sparkH);
            Color tileBg = theme.IsDark ? Color.FromArgb(28, 255, 255, 255) : Color.FromArgb(14, 0, 0, 0);
            Color tileBorder = theme.IsDark ? Color.FromArgb(26, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0);
            using (var cardPath = CreateRoundedRect(sparkCard, 5 * k))
            using (var fill = new SolidBrush(tileBg))
            using (var pen = new Pen(tileBorder, 1f))
            {
                g.FillPath(fill, cardPath);
                g.DrawPath(pen, cardPath);
            }

            using (var dimBrush = new SolidBrush(theme.DimText))
                g.DrawString(LocalizationService.GetString("Widget_MemoryTrend"), _fontSmall, dimBrush, sparkCard.X + 8 * k, sparkCard.Y + 4 * k);

            var graphRect = new RectangleF(
                sparkCard.X + 8 * k,
                sparkCard.Y + 18 * k,
                sparkCard.Width - 16 * k,
                Math.Max(10 * k, sparkCard.Height - 24 * k));
            DrawSparkline(g, graphRect, _snapshot.UsageHistory, theme.Accent, k);

            DrawMenuButton(g, theme, k);
        }

        private void DrawTile(Graphics g, RectangleF rect, string label, string value, AppTheme theme, float k)
        {
            Color bg = theme.IsDark ? Color.FromArgb(28, 255, 255, 255) : Color.FromArgb(14, 0, 0, 0);
            Color border = theme.IsDark ? Color.FromArgb(26, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0);
            using (var path = CreateRoundedRect(rect, 5 * k))
            using (var fill = new SolidBrush(bg))
            using (var pen = new Pen(border, 1f))
            {
                g.FillPath(fill, path);
                g.DrawPath(pen, path);
            }
            using var lb = new SolidBrush(theme.DimText);
            using var vb = new SolidBrush(theme.Text);
            g.DrawString(label, _fontSmall, lb, rect.X + 8 * k, rect.Y + 5 * k);
            g.DrawString(value, _fontTileValue, vb, rect.X + 8 * k, rect.Y + 19 * k);
        }

        private static void DrawSparkline(Graphics g, RectangleF rect, float[] samples, Color accent, float k)
        {
            if (samples == null || samples.Length < 2) return;
            var pts = new PointF[samples.Length];
            float stepX = rect.Width / Math.Max(1, samples.Length - 1);
            for (int i = 0; i < samples.Length; i++)
            {
                float norm = Math.Clamp(samples[i] / 100f, 0f, 1f);
                pts[i] = new PointF(rect.X + i * stepX, rect.Bottom - norm * rect.Height);
            }
            using (var area = new GraphicsPath())
            {
                area.AddLines(pts);
                area.AddLine(pts[^1].X, rect.Bottom, pts[0].X, rect.Bottom);
                area.CloseFigure();
                using var fill = new LinearGradientBrush(rect, Color.FromArgb(80, accent), Color.FromArgb(0, accent), 90f);
                g.FillPath(fill, area);
            }
            using var pen = new Pen(accent, 1.7f * k) { LineJoin = LineJoin.Round };
            g.DrawLines(pen, pts);
        }

        private void DrawMenuButton(Graphics g, AppTheme theme, float k)
        {
            var rect = GetMenuButtonRect();
            if (_menuHovered)
            {
                using var bgPath = CreateRoundedRect(rect, 4 * k);
                using var bg = new SolidBrush(theme.IsDark ? Color.FromArgb(42, 255, 255, 255) : Color.FromArgb(26, 0, 0, 0));
                g.FillPath(bg, bgPath);
            }
            float dotR = 1.45f * k;
            float cx = rect.X + rect.Width / 2f;
            float cy = rect.Y + rect.Height / 2f;
            float spacing = 4.2f * k;
            using var dotBrush = new SolidBrush(_menuHovered ? theme.Text : theme.DimText);
            g.FillEllipse(dotBrush, cx - dotR, cy - spacing - dotR, dotR * 2, dotR * 2);
            g.FillEllipse(dotBrush, cx - dotR, cy - dotR, dotR * 2, dotR * 2);
            g.FillEllipse(dotBrush, cx - dotR, cy + spacing - dotR, dotR * 2, dotR * 2);
        }

        private static GraphicsPath CreateRoundedRect(RectangleF rect, float radius)
        {
            var path = new GraphicsPath();
            float d = Math.Min(radius * 2f, Math.Min(rect.Width, rect.Height));
            if (d <= 0.5f) { path.AddRectangle(rect); return path; }
            path.AddArc(rect.X, rect.Y, d, d, 180, 90);
            path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
            path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
            path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        private static Color Blend(Color a, Color b, float t)
        {
            t = Math.Clamp(t, 0f, 1f);
            return Color.FromArgb(
                (int)Math.Round(a.R + (b.R - a.R) * t),
                (int)Math.Round(a.G + (b.G - a.G) * t),
                (int)Math.Round(a.B + (b.B - a.B) * t));
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                _animTimer.Stop();
                _animTimer.Dispose();
                _menu.Dispose();
                _fontHeader.Dispose();
                _fontHero.Dispose();
                _fontPill.Dispose();
                _fontTileValue.Dispose();
                _fontSmall.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
