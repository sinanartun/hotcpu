using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    /// <summary>
    /// Persistent, draggable desktop gadget for one disk: temperature, how full
    /// it is, and its read and write speed.
    /// </summary>
    internal sealed class DiskWidgetForm : WidgetWindow, IDesktopWidget
    {
        private readonly AppSettings _settings;
        private IReadOnlyList<DiskSnapshot> _disks = Array.Empty<DiskSnapshot>();

        private const int BaseCornerRadius = 10;
        internal static readonly Size BentoSize = new(276, 262);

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

        private readonly ContextMenuStrip _menu;
        private readonly ToolStripMenuItem _diskMenu;
        private readonly ToolStripMenuItem _topMostItem;
        private readonly ToolStripMenuItem _lockItem;
        private readonly Dictionary<string, ToolStripMenuItem> _themeItems = new(StringComparer.OrdinalIgnoreCase);
        private readonly Dictionary<DesktopWidgetStyle, ToolStripMenuItem> _styleItems = new();

        private bool _dragging;
        private bool _menuHovered;
        private bool _fullscreenSuspended;
        private Point _dragStartCursor;
        private Point _dragStartForm;

        public bool IsFullscreenSuspended => _fullscreenSuspended;
        public bool IsDragging => _dragging;

        /// <summary>The user dragged the widget to a new spot, now in <see cref="SavedLocation"/>.</summary>
        public event Action<IArrangeableWidget>? Dropped;

        public WidgetSlot Slot => WidgetSlot.Disk;
        public Size BaseSize => WidgetLayout.Scale(MetricWidgetStyleRenderer.GetBaseSize(
            DesktopWidgetForm.ParseStyle(_settings.WidgetStyle), BentoSize), WidgetScale);
        public Point? SavedLocation
        {
            get => _settings.DiskWidgetX is int x && _settings.DiskWidgetY is int y ? new Point(x, y) : null;
            set { _settings.DiskWidgetX = value?.X; _settings.DiskWidgetY = value?.Y; }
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

        public DiskWidgetForm(AppSettings settings)
        {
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

            _menu = new ContextMenuStrip { RightToLeft = RtlLayout.Direction };

            _diskMenu = new ToolStripMenuItem(LocalizationService.GetString("Widget_DiskChoice"));
            _menu.Opening += (_, _) => FillDiskMenu();
            FillDiskMenu();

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
                _settings.ShowDiskWidget = false;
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

            _menu.Items.Add(_diskMenu);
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

        protected override string HoverText => Disk is not { } disk
            ? LocalizationService.GetString("Widget_Reading")
            : disk.TemperatureC is null
                ? disk.Label + "\n" + LocalizationService.GetString("Widget_DiskNoTemp")
                : disk.Label;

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
                if (Visible) Hide();
            }
            else if (_settings.ShowDiskWidget && !Visible)
            {
                Show();
                Invalidate();
            }
        }

        private DiskSnapshot? Disk => DiskTracker.Select(_disks, _settings.DiskWidgetDiskId);

        /// <summary>Call on the UI thread.</summary>
        public void UpdateDisks(IReadOnlyList<DiskSnapshot> disks)
        {
            if (IsDisposed) return;
            _disks = disks;
            if (Visible && !_fullscreenSuspended)
                Invalidate();
        }

        private void FillDiskMenu()
        {
            _diskMenu.DropDownItems.Clear();
            void Add(string text, string? id)
            {
                var item = new ToolStripMenuItem(text.Replace("&", "&&")) { Checked = _settings.DiskWidgetDiskId == id };
                item.Click += (_, _) =>
                {
                    _settings.DiskWidgetDiskId = id;
                    _settings.Save();
                    Invalidate();
                };
                _diskMenu.DropDownItems.Add(item);
            }
            Add(LocalizationService.GetString("Widget_DiskAuto"), null);
            foreach (var disk in _disks) Add(disk.Label, disk.Id);
            ThemeHelper.ApplyMenuTheme(_menu, _settings);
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

        private static string Temperature(DiskSnapshot? disk) =>
            disk?.TemperatureC is double celsius ? TemperatureFormat.Text(celsius) : "--";

        private static string Speed(double? bytesPerSecond) =>
            bytesPerSecond is double speed ? StringHelper.FormatBytesPerSecond((float)speed) : "--";

        private static string Used(DiskSnapshot? disk) => disk?.UsedPercent is double percent ? $"{percent:0}%" : "--";

        private static string Free(DiskSnapshot? disk) => disk is { TotalBytes: > 0 } ? StringHelper.FormatDiskSize(disk.FreeBytes) : "--";

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.ScaleTransform(WidgetScale, WidgetScale);
            var theme = ThemeHelper.GetTheme(_settings);
            float k = DpiScale;
            var size = new SizeF(ViewWidth, ViewHeight);
            var style = DesktopWidgetForm.ParseStyle(_settings.WidgetStyle);
            var disk = Disk;

            if (style == DesktopWidgetStyle.Bento)
            {
                PaintBento(g, theme, disk, size, k);
                return;
            }

            double speed = (disk?.ReadSpeed ?? 0) + (disk?.WriteSpeed ?? 0);
            // Styles that do not show the fill level elsewhere, or draw a dial
            // for the third value, get the free space instead of read and write.
            bool freeAsThird = style is DesktopWidgetStyle.Cockpit or DesktopWidgetStyle.RingMatrix;
            string free = LocalizationService.GetString("Widget_Free") + " " + LocalizationService.KeepTogether(Free(disk));
            var data = new MetricWidgetData(
                Title: LocalizationService.Upper("Widget_DiskShort"),
                Command: "disk",
                Subtitle: disk?.Name ?? LocalizationService.GetString("Widget_Reading"),
                HeroValue: Used(disk),
                BadgeText: style == DesktopWidgetStyle.Minimal ? $"{Temperature(disk)} · {Speed(disk is null ? null : speed)}" : free,
                AccentColor: theme.LoadChart,
                SecondaryColor: theme.Accent,
                PrimaryPercent: (float)(disk?.UsedPercent ?? 0),
                SecondaryPercent: disk is { PeakSpeed: > 0 } ? (float)(100 * speed / disk.PeakSpeed) : 0,
                Stat1Label: LocalizationService.GetString("Widget_TempShort"),
                Stat1Value: Temperature(disk),
                Stat2Label: LocalizationService.Upper("Widget_Speed"),
                Stat2Value: Speed(disk is null ? null : speed),
                Stat3Label: freeAsThird
                    ? LocalizationService.Upper("Widget_Free")
                    : $"{LocalizationService.Upper("Widget_Read")} · {LocalizationService.Upper("Widget_Write")}",
                Stat3Value: freeAsThird ? Free(disk) : $"{Speed(disk?.ReadSpeed)} · {Speed(disk?.WriteSpeed)}",
                PrimaryHistory: disk?.ReadHistory ?? Array.Empty<float>(),
                SecondaryHistory: disk?.WriteHistory,
                Stat1Percent: (float)Math.Clamp(disk?.TemperatureC ?? 0, 0, 100));
            MetricWidgetStyleRenderer.Paint(g, style, theme, data, size, k, GetMenuButtonRect(), _menuHovered);
        }

        private void PaintBento(Graphics g, AppTheme theme, DiskSnapshot? disk, SizeF size, float k)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

            Color top = theme.GradientStart ?? theme.Surface, bottom = theme.GradientEnd ?? theme.Header;
            using (var background = new LinearGradientBrush(new RectangleF(PointF.Empty, size), top, bottom, 135f))
                g.FillRectangle(background, new RectangleF(PointF.Empty, size));
            MetricWidgetStyleRenderer.DrawFrame(g, theme, size);

            float pad = 14 * k, gap = 8 * k, width = size.Width - pad * 2;
            using var titleFont = new Font("Segoe UI Semibold", 9f, FontStyle.Bold);
            using var smallFont = new Font("Segoe UI", 7.8f);
            using var heroFont = new Font("Segoe UI", 16f, FontStyle.Bold);
            using (var bar = new SolidBrush(theme.Accent))
                g.FillRectangle(bar, pad, pad + 3 * k, 4 * k, 12 * k);
            MetricWidgetStyleRenderer.DrawLeftText(g, LocalizationService.Upper("Widget_DiskShort"), titleFont, theme.Text,
                new RectangleF(pad + 10 * k, pad, width - 34 * k, 18 * k));
            MetricWidgetStyleRenderer.DrawLeftText(g, disk?.Label ?? LocalizationService.GetString("Widget_Reading"), smallFont, theme.DimText,
                new RectangleF(pad, pad + 19 * k, width, 16 * k));

            // How full: the percentage, the space left and a bar.
            float y = pad + 40 * k;
            var fill = new RectangleF(pad, y, width, 60 * k);
            MetricWidgetStyleRenderer.FillRounded(g, MetricWidgetStyleRenderer.CardBg(theme), fill, 5 * k);
            MetricWidgetStyleRenderer.DrawRounded(g, theme.Border, fill, 5 * k, 1f);
            var line = new RectangleF(fill.X + 8 * k, fill.Y + 5 * k, fill.Width - 16 * k, 32 * k);
            MetricWidgetStyleRenderer.DrawLeftText(g, Used(disk), heroFont, theme.Text, line with { Width = line.Width * 0.36f });
            string space = disk is { TotalBytes: > 0 }
                ? $"{LocalizationService.GetString("Widget_Free")} {LocalizationService.KeepTogether($"{Free(disk)} / {StringHelper.FormatDiskSize(disk.TotalBytes)}")}"
                : "--";
            MetricWidgetStyleRenderer.DrawRightText(g, space, smallFont, theme.DimText,
                new RectangleF(line.X + line.Width * 0.34f, line.Y, line.Width * 0.66f, line.Height));
            MetricWidgetStyleRenderer.DrawProgressBar(g, theme,
                new RectangleF(line.X, fill.Bottom - 15 * k, line.Width, 7 * k), (float)(disk?.UsedPercent ?? 0), theme.LoadChart);
            y = fill.Bottom + gap;

            // Speeds are longer than temperatures: "184.0 MB/s".
            float left = pad, small = (width - gap * 2) * 0.24f, wide = (width - gap * 2) * 0.38f;
            void Tile(float tileWidth, string label, string value)
            {
                MetricWidgetStyleRenderer.DrawStatTile(g, theme, new RectangleF(left, y, tileWidth, 42 * k), label, value, theme.Text, k);
                left += tileWidth + gap;
            }
            Tile(small, LocalizationService.GetString("Widget_TempShort"), Temperature(disk));
            Tile(wide, LocalizationService.Upper("Widget_Read"), Speed(disk?.ReadSpeed));
            Tile(wide, LocalizationService.Upper("Widget_Write"), Speed(disk?.WriteSpeed));
            y += 42 * k + gap;

            MetricWidgetStyleRenderer.DrawSparklineBox(g, theme, new RectangleF(pad, y, width, size.Height - y - pad),
                disk?.ReadHistory ?? Array.Empty<float>(), disk?.WriteHistory, theme.LoadChart, theme.Accent, k);
            MetricWidgetStyleRenderer.DrawMenuButton(g, theme, GetMenuButtonRect(), _menuHovered, k);
        }

        private static GraphicsPath CreateRoundedRect(RectangleF rect, float radius)
        {
            var path = new GraphicsPath();
            float d = Math.Min(radius * 2f, Math.Min(rect.Width, rect.Height));
            path.AddArc(rect.X, rect.Y, d, d, 180, 90);
            path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
            path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
            path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) _menu.Dispose();
            base.Dispose(disposing);
        }
    }
}
