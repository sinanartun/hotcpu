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
    /// Persistent, draggable desktop gadget displaying live wall power draw,
    /// accumulated session energy (kWh), and estimated electricity cost, styled
    /// with the active <see cref="AppTheme"/>.
    /// </summary>
    internal sealed class CostWidgetForm : WidgetWindow, IDesktopWidget
    {
        private readonly AppSettings _settings;
        private readonly SessionPowerTracker _tracker;
        private SessionPowerSnapshot _snapshot;

        private const int BaseCornerRadius = 16;
        private const int BaseWidth = 276;
        private const int BaseHeight = 268;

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

        private readonly Font _fontHeader;
        private readonly Font _fontHero;
        private readonly Font _fontPill;
        private readonly Font _fontLabel;
        private readonly Font _fontValue;
        private readonly Font _fontTileValue;
        private readonly Font _fontTileValueCompact;
        private readonly Font _fontSmall;

        private readonly ContextMenuStrip _menu;
        private readonly ToolStripMenuItem _topMostItem;
        private readonly ToolStripMenuItem _lockItem;
        private readonly Dictionary<string, ToolStripMenuItem> _themeItems = new(StringComparer.OrdinalIgnoreCase);
        private readonly Dictionary<DesktopWidgetStyle, ToolStripMenuItem> _styleItems = new();

        private readonly System.Windows.Forms.Timer _animTimer;
        // Visual-only animated value for the power progress bar; text stays crisp.
        private float? _targetPowerBar;
        private float? _displayPowerBar;

        private bool _dragging;
        private bool _menuHovered;
        private bool _fullscreenSuspended;

        /// <summary>True while hidden because a fullscreen app is active.</summary>
        public bool IsFullscreenSuspended => _fullscreenSuspended;
        public bool IsDragging => _dragging;

        /// <summary>The user dragged the widget to a new spot, now in <see cref="SavedLocation"/>.</summary>
        public event Action<IArrangeableWidget>? Dropped;

        public WidgetSlot Slot => WidgetSlot.Cost;
        public Size BaseSize => WidgetLayout.Scale(MetricWidgetStyleRenderer.GetBaseSize(
            DesktopWidgetForm.ParseStyle(_settings.WidgetStyle), new Size(BaseWidth, BaseHeight)), WidgetScale);
        public Point? SavedLocation
        {
            get => _settings.CostWidgetX is int x && _settings.CostWidgetY is int y ? new Point(x, y) : null;
            set { _settings.CostWidgetX = value?.X; _settings.CostWidgetY = value?.Y; }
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

        public event Action? ThemeChanged;
        public event Action? HiddenByUser;

        /// <summary>Names of the devices whose power is added up, one per line.</summary>
        public string Devices { get; set; } = "";
        public event Action? WidgetOptionsChanged;

        public CostWidgetForm(AppSettings settings, SessionPowerTracker tracker)
        {
            _settings = settings;
            _tracker = tracker;
            _snapshot = _tracker.GetSnapshot();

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

            _fontHeader    = new Font("Segoe UI Semibold", 9.0f, FontStyle.Bold);
            _fontHero      = new Font("Segoe UI", 22f, FontStyle.Bold);
            _fontPill      = new Font("Segoe UI Semibold", 8.5f, FontStyle.Bold);
            _fontLabel     = new Font("Segoe UI", 8.0f, FontStyle.Regular);
            _fontValue     = new Font("Segoe UI Semibold", 9.5f, FontStyle.Bold);
            _fontTileValue = new Font("Segoe UI Semibold", 10.5f, FontStyle.Bold);
            _fontTileValueCompact = new Font("Segoe UI Semibold", 9f, FontStyle.Bold);
            _fontSmall     = new Font("Segoe UI", 7.5f, FontStyle.Regular);

            _menu = new ContextMenuStrip { RightToLeft = RtlLayout.Direction };

            var resetItem = new ToolStripMenuItem(LocalizationService.GetString("Widget_ResetSession"));
            resetItem.Click += (_, _) =>
            {
                _tracker.Reset();
                _snapshot = _tracker.GetSnapshot();
                Invalidate();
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
                _settings.ShowCostWidget = false;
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

            _menu.Items.Add(resetItem);
            _menu.Items.Add(new ToolStripSeparator());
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

        protected override string HoverText => Devices;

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
            SetClickThrough(_settings.WidgetClickThrough);
            _topMostItem.Checked = _settings.WidgetTopMost;
            _lockItem.Checked = _settings.WidgetLocked;
            ApplyStyleSize();
            _snapshot = _tracker.GetSnapshot();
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
            else if (_settings.ShowCostWidget && !Visible)
            {
                _displayPowerBar = _targetPowerBar;
                Show();
                Invalidate();
            }
        }

        public void UpdateSnapshot(SessionPowerSnapshot snapshot)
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
            float incomingWatts = (float)snapshot.CurrentWallWatts;

            if (!_settings.EnableWidgetAnimations || _fullscreenSuspended)
            {
                _targetPowerBar = _displayPowerBar = incomingWatts;
                _animTimer.Stop();
                if (Visible && !_fullscreenSuspended)
                    Invalidate();
                return;
            }

            _targetPowerBar = incomingWatts;
            if (!_displayPowerBar.HasValue)
                _displayPowerBar = incomingWatts;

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

            bool moving = DesktopWidgetForm.SmoothStep(ref _displayPowerBar, _targetPowerBar, 0.16f, 0.4f);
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
                float powerPct = _displayPowerBar ?? (float)Math.Clamp(_snapshot.CurrentWallWatts / 600.0 * 100.0, 0, 100);
                double totalPc = Math.Max(1.0, _snapshot.CurrentWallWatts);
                float gpuSharePct = (float)Math.Clamp((_snapshot.GpuWatts / totalPc) * 100.0, 0, 100);
                string cur = _snapshot.CurrencySymbol;
                string costStr = SessionPowerTracker.WithCurrency(_snapshot.SessionCost.ToString(_snapshot.SessionCost < 0.10 ? "0.000" : "0.00", CultureInfo.InvariantCulture), cur);
                string wallStr = $"{Math.Round(_snapshot.CurrentWallWatts):0} W";
                string kwhStr = $"{_snapshot.SessionKwh.ToString("0.000", CultureInfo.InvariantCulture)} kWh";
                string perHourStr = LocalizationService.Format("Widget_PerHour", SessionPowerTracker.WithCurrency(_snapshot.HourlyCost.ToString("0.00", CultureInfo.InvariantCulture), cur));
                var data = new MetricWidgetData(
                    Title: LocalizationService.Upper("Widget_CostShort"),
                    Command: "cost",
                    Subtitle: $"{wallStr} · {_snapshot.SessionDuration:hh\\:mm\\:ss}",
                    HeroValue: costStr,
                    BadgeText: wallStr,
                    AccentColor: theme.PowerChart,
                    SecondaryColor: theme.Accent,
                    PrimaryPercent: powerPct,
                    SecondaryPercent: gpuSharePct,
                    Stat1Label: LocalizationService.Upper("Widget_Wall"),
                    Stat1Value: wallStr,
                    Stat2Label: LocalizationService.Upper("Widget_Energy"),
                    Stat2Value: kwhStr,
                    Stat3Label: LocalizationService.Upper("Widget_Rate"),
                    Stat3Value: perHourStr,
                    PrimaryHistory: _snapshot.WallPowerHistory);
                MetricWidgetStyleRenderer.Paint(g, style, theme, data, new SizeF(ViewWidth, ViewHeight), k, GetMenuButtonRect(), _menuHovered);
                return;
            }

            var fullRect = new RectangleF(0, 0, ViewWidth, ViewHeight);

            // 1. Background gradient
            Color bgTop = theme.HasGradient
                ? theme.GradientStart!.Value
                : (theme.IsDark ? Blend(theme.Surface, theme.Header, 0.55f) : theme.Surface);
            Color bgBottom = theme.HasGradient
                ? theme.GradientEnd!.Value
                : theme.Header;

            using (var bgBrush = new LinearGradientBrush(fullRect, bgTop, bgBottom, 135f))
                g.FillRectangle(bgBrush, fullRect);

            // Subtle ambient accent glow at top-right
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

            // Inner 1px border
            MetricWidgetStyleRenderer.DrawFrame(g, theme, new SizeF(ViewWidth, ViewHeight));

            float pad = 14 * k;
            float contentW = ViewWidth - (pad * 2);
            float y = pad;

            // 2. Header row: bolt icon + SESSION COST + session timer
            DrawBoltGlyph(g, pad, y + 1 * k, 13 * k, theme.Accent);
            using (var titleBrush = new SolidBrush(theme.Text))
                g.DrawString(DesktopWidgetForm.TruncateToWidth(g, LocalizationService.Upper("Widget_SessionCost"), _fontHeader, contentW - 84 * k), _fontHeader, titleBrush, pad + 16 * k, y);

            string durationText = SessionPowerTracker.FormatDuration(_snapshot.SessionDuration);
            var durSize = g.MeasureString(durationText, _fontSmall);
            using (var dimBrush = new SolidBrush(theme.DimText))
                g.DrawString(durationText, _fontSmall, dimBrush, ViewWidth - pad - 22 * k - durSize.Width, y + 2 * k);

            y += 18 * k;

            string sourceSub = _snapshot.IsEstimated
                ? LocalizationService.Format("Widget_EstWallDraw", _snapshot.PsuEfficiencyPercent)
                : LocalizationService.GetString("Widget_DirectPsu");
            using (var subBrush = new SolidBrush(theme.DimText))
                g.DrawString(sourceSub, _fontSmall, subBrush, pad, y);

            y += 18 * k;

            // 3. Hero Cost + Hourly Rate Pill
            string costText = SessionPowerTracker.FormatCost(_snapshot.SessionCost, _snapshot.CurrencySymbol);
            string ratePill = LocalizationService.Format("Widget_PerHour", SessionPowerTracker.FormatCost(_snapshot.HourlyCost, _snapshot.CurrencySymbol));
            var pillTextSize = g.MeasureString(ratePill, _fontPill);
            float pillW = pillTextSize.Width + 14 * k;
            float pillH = 22 * k;
            var pillRect = new RectangleF(ViewWidth - pad - pillW, y + 3 * k, pillW, pillH);
            var (pillBgCol, pillBorderCol, pillTextCol) = ThemeHelper.GetReadableBadgeColors(theme.Accent, theme, bgTop);
            using (var pillPath = CreateRoundedRect(pillRect, 4 * k))
            using (var pillFill = new SolidBrush(pillBgCol))
            using (var pillPen = new Pen(pillBorderCol, 1f))
            {
                g.FillPath(pillFill, pillPath);
                g.DrawPath(pillPen, pillPath);
            }
            using (var pillBrush = new SolidBrush(pillTextCol))
            using (var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
            {
                g.DrawString(ratePill, _fontPill, pillBrush, pillRect, sf);
            }

            // Projected daily cost at the session's average draw, right-aligned under the pill.
            string dailyText = "≈ " + LocalizationService.Format("Widget_PerDay", SessionPowerTracker.FormatCost(_snapshot.DailyCost, _snapshot.CurrencySymbol));

            // The amount gives way to the pill and the daily cost when it is long.
            float heroX = pad - 2 * k;
            float heroRight = Math.Min(pillRect.X, pillRect.Right - 2 * k - g.MeasureString(dailyText, _fontSmall).Width);
            using (var heroBrush = new SolidBrush(theme.Text))
            using (var smaller = MetricWidgetStyleRenderer.SmallerFontToFit(g, costText, _fontHero, heroRight - heroX))
            {
                var heroFont = smaller ?? _fontHero;
                float drop = (_fontHero.GetHeight(g) - heroFont.GetHeight(g)) / 2f;
                g.DrawString(costText, heroFont, heroBrush, heroX, y + drop);
            }

            var dailyRect = new RectangleF(pad, pillRect.Bottom + 2 * k, pillRect.Right - 2 * k - pad, 14 * k);
            using (var dailyBrush = new SolidBrush(theme.DimText))
            using (var sf = new StringFormat(StringFormatFlags.NoWrap) { Alignment = StringAlignment.Far, LineAlignment = StringAlignment.Near })
            {
                g.DrawString(dailyText, _fontSmall, dailyBrush, dailyRect, sf);
            }

            y += 42 * k;

            // 4. Live Wall Power + Session kWh + animated bar
            using (var lblBrush = new SolidBrush(theme.DimText))
                g.DrawString(LocalizationService.GetString("Widget_WallPower"), _fontLabel, lblBrush, pad, y);

            string powerRight = $"{Math.Round(_snapshot.CurrentWallWatts):0} W  ·  {_snapshot.SessionKwh:F3} kWh";
            var prSize = g.MeasureString(powerRight, _fontValue);
            using (var valBrush = new SolidBrush(theme.Text))
                g.DrawString(powerRight, _fontValue, valBrush, ViewWidth - pad - prSize.Width, y - 1 * k);

            y += 18 * k;

            float barH = 7 * k;
            var trackRect = new RectangleF(pad, y, contentW, barH);
            using (var trackPath = CreateRoundedRect(trackRect, barH / 2f))
            using (var trackBrush = new SolidBrush(theme.IsDark ? Color.FromArgb(40, 255, 255, 255) : Color.FromArgb(26, 0, 0, 0)))
            {
                g.FillPath(trackBrush, trackPath);
            }

            double barMax = Math.Max(600.0, _snapshot.PeakWallWatts * 1.15);
            float animatedWatts = _displayPowerBar ?? (float)_snapshot.CurrentWallWatts;
            float frac = Math.Clamp((float)(animatedWatts / barMax), 0f, 1f);
            float fillW = Math.Max(frac > 0.01f ? barH : 0f, contentW * frac);
            if (fillW > 0.5f)
            {
                var fillRect = new RectangleF(pad, y, fillW, barH);
                using var fillPath = CreateRoundedRect(fillRect, barH / 2f);
                using var fillBrush = new LinearGradientBrush(
                    trackRect,
                    theme.Accent,
                    Blend(theme.Accent, Color.White, theme.IsDark ? 0.25f : 0.05f),
                    0f);
                g.FillPath(fillBrush, fillPath);
            }

            y += 16 * k;

            // 5. Breakdown tiles: CPU / GPU / System (+ Display: enabled, connected monitors)
            bool showDisplay = _snapshot.MonitorWatts > 0;
            int tileCount = showDisplay ? 4 : 3;
            float gap = 6 * k;
            float tileW = (contentW - gap * (tileCount - 1)) / tileCount;
            float tileH = 44 * k;
            DrawBreakdownTile(g, new RectangleF(pad, y, tileW, tileH), "CPU", $"{Math.Round(_snapshot.CpuWatts):0} W", theme, k);
            DrawBreakdownTile(g, new RectangleF(pad + tileW + gap, y, tileW, tileH), "GPU", $"{Math.Round(_snapshot.GpuWatts):0} W", theme, k);
            DrawBreakdownTile(g, new RectangleF(pad + (tileW + gap) * 2, y, tileW, tileH), LocalizationService.GetString("Widget_System"), $"{Math.Round(_snapshot.OverheadWatts):0} W", theme, k);
            if (showDisplay)
                DrawBreakdownTile(g, new RectangleF(pad + (tileW + gap) * 3, y, tileW, tileH), LocalizationService.GetString("Widget_Display"), $"{Math.Round(_snapshot.MonitorWatts):0} W", theme, k);

            y += tileH + 10 * k;

            // 6. Power History sparkline card
            float sparkH = Math.Max(42 * k, ViewHeight - y - pad);
            var sparkCard = new RectangleF(pad, y, contentW, sparkH);
            Color tileBg = theme.IsDark ? Color.FromArgb(28, 255, 255, 255) : Color.FromArgb(14, 0, 0, 0);
            Color tileBorder = theme.IsDark ? Color.FromArgb(26, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0);
            using (var cardPath = CreateRoundedRect(sparkCard, 10 * k))
            using (var cardFill = new SolidBrush(tileBg))
            using (var cardPen = new Pen(tileBorder, 1f))
            {
                g.FillPath(cardFill, cardPath);
                g.DrawPath(cardPen, cardPath);
            }

            using (var dimBrush = new SolidBrush(theme.DimText))
            {
                g.DrawString(LocalizationService.GetString("Widget_PowerTrend"), _fontSmall, dimBrush, sparkCard.X + 8 * k, sparkCard.Y + 5 * k);
                string peakText = LocalizationService.Format("Widget_Peak", $"{Math.Round(_snapshot.PeakWallWatts):0} W");
                var pkSize = g.MeasureString(peakText, _fontSmall);
                g.DrawString(peakText, _fontSmall, dimBrush, sparkCard.Right - 8 * k - pkSize.Width, sparkCard.Y + 5 * k);
            }

            var graphRect = new RectangleF(
                sparkCard.X + 8 * k,
                sparkCard.Y + 20 * k,
                sparkCard.Width - 16 * k,
                Math.Max(10 * k, sparkCard.Height - 26 * k));
            DrawSparkline(g, graphRect, _snapshot.WallPowerHistory, theme.Accent, k);

            // 7. Top-right three-dot menu button
            DrawMenuButton(g, theme, k);
        }

        private void DrawBreakdownTile(Graphics g, RectangleF rect, string label, string value, AppTheme theme, float k)
        {
            Color bg = theme.IsDark ? Color.FromArgb(28, 255, 255, 255) : Color.FromArgb(14, 0, 0, 0);
            Color border = theme.IsDark ? Color.FromArgb(26, 255, 255, 255) : Color.FromArgb(28, 0, 0, 0);

            using (var path = CreateRoundedRect(rect, 9 * k))
            using (var fill = new SolidBrush(bg))
            using (var pen = new Pen(border, 1f))
            {
                g.FillPath(fill, path);
                g.DrawPath(pen, path);
            }

            using var lblBrush = new SolidBrush(theme.DimText);
            using var valBrush = new SolidBrush(theme.Text);
            g.DrawString(DesktopWidgetForm.TruncateToWidth(g, label, _fontSmall, rect.Width - 9 * k), _fontSmall, lblBrush, rect.X + 8 * k, rect.Y + 5 * k);
            // Narrow (4-tile) layouts fall back to a slightly smaller value font when "1000 W"-style text would clip.
            var valueFont = g.MeasureString(value, _fontTileValue).Width > rect.Width - 10 * k ? _fontTileValueCompact : _fontTileValue;
            g.DrawString(value, valueFont, valBrush, rect.X + 8 * k, rect.Y + 19 * k);
        }

        private static void DrawSparkline(Graphics g, RectangleF rect, float[] samples, Color accent, float k)
        {
            if (samples == null || samples.Length < 2)
                return;

            float min = float.MaxValue;
            float max = float.MinValue;
            foreach (float v in samples)
            {
                if (v < min) min = v;
                if (v > max) max = v;
            }
            if (max - min < 20f)
            {
                min = Math.Max(0f, min - 10f);
                max = min + 40f;
            }

            var pts = new PointF[samples.Length];
            float stepX = rect.Width / Math.Max(1, samples.Length - 1);
            for (int i = 0; i < samples.Length; i++)
            {
                float norm = Math.Clamp((samples[i] - min) / (max - min), 0f, 1f);
                pts[i] = new PointF(
                    rect.X + i * stepX,
                    rect.Bottom - (norm * rect.Height));
            }

            using (var areaPath = new GraphicsPath())
            {
                areaPath.AddLines(pts);
                areaPath.AddLine(pts[^1].X, rect.Bottom, pts[0].X, rect.Bottom);
                areaPath.CloseFigure();
                using var fill = new LinearGradientBrush(
                    rect,
                    Color.FromArgb(85, accent),
                    Color.FromArgb(0, accent),
                    90f);
                g.FillPath(fill, areaPath);
            }

            using var linePen = new Pen(accent, 1.7f * k) { LineJoin = LineJoin.Round };
            g.DrawLines(linePen, pts);
        }

        private void DrawMenuButton(Graphics g, AppTheme theme, float k)
        {
            var rect = GetMenuButtonRect();
            if (_menuHovered)
            {
                using var bgPath = CreateRoundedRect(rect, 5 * k);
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

        private static void DrawBoltGlyph(Graphics g, float x, float y, float size, Color color)
        {
            var pts = new[]
            {
                new PointF(x + size * 0.58f, y),
                new PointF(x + size * 0.16f, y + size * 0.54f),
                new PointF(x + size * 0.48f, y + size * 0.54f),
                new PointF(x + size * 0.36f, y + size),
                new PointF(x + size * 0.84f, y + size * 0.42f),
                new PointF(x + size * 0.52f, y + size * 0.42f),
            };
            using var brush = new SolidBrush(color);
            g.FillPolygon(brush, pts);
        }

        private static GraphicsPath CreateRoundedRect(RectangleF rect, float radius)
        {
            var path = new GraphicsPath();
            float d = Math.Min(radius * 2f, Math.Min(rect.Width, rect.Height));
            if (d <= 0.5f)
            {
                path.AddRectangle(rect);
                return path;
            }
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
                _fontLabel.Dispose();
                _fontValue.Dispose();
                _fontTileValue.Dispose();
                _fontTileValueCompact.Dispose();
                _fontSmall.Dispose();
            }
            base.Dispose(disposing);
        }
    }
}
