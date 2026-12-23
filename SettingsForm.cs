using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Windows.Forms;
using HotCPU.Localization;

namespace HotCPU
{
    internal class SettingsForm : Form
    {
        [DllImport("dwmapi.dll", PreserveSig = true)]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

        private const int DWMWA_USE_IMMERSIVE_DARK_MODE = 20;
        private const int DWMWA_CAPTION_COLOR = 35;
        private const int DWMWA_TEXT_COLOR = 36;

        private readonly AppSettings _settings;
        private readonly Action _onSettingsChanged;

        // Chrome & Navigation
        private Panel _sidebarPanel = null!;
        private Panel _bottomBar = null!;
        private Label _brandTitleLabel = null!;
        private Label _brandVersionLabel = null!;
        private Button? _activeNavButton;

        // Content Panels
        private Panel _contentPanel = null!;
        private Panel _panelGeneral = null!;
        private Panel _panelColors = null!;
        private Panel _panelTray = null!;
        private Panel _panelLogging = null!;
        private Panel _panelBenchmark = null!;
        private Panel _panelWidgets = null!;
        
        // Nav Buttons
        private Button _btnGeneral = null!;
        private Button _btnColors = null!;
        private Button _btnTray = null!;
        private Button _btnWidgets = null!;
        private Button _btnLogging = null!;
        private Button _btnBenchmark = null!;

        // Desktop Widget Controls
        private CheckBox _chkShowCpuWidget = null!;
        private CheckBox _chkShowGpuWidget = null!;
        private CheckBox _chkShowCostWidget = null!;
        private CheckBox _chkShowRamWidget = null!;
        private CheckBox _chkShowNetworkWidget = null!;
        private CheckBox _chkShowDiskWidget = null!;
        private CheckBox _chkClickThrough = null!;
        private HotkeyBox _hotkeyBox = null!;
        private Label _hotkeyMessage = null!;
        private readonly Func<HotkeyCombo, bool>? _isHotkeyAvailable;
        private TextBox _txtElectricityRate = null!;
        private ComboBox _cmbCurrency = null!;
        private ComboBox _cmbPsuEfficiency = null!;
        private NumericUpDown _numSystemOverhead = null!;
        private Button _btnRefreshMonitors = null!;
        private Panel _monitorListPanel = null!;
        private readonly List<MonitorRow> _monitorRows = new();
        private sealed record MonitorRow(Helpers.ConnectedMonitor Monitor, CheckBox Enabled, NumericUpDown Watts);
        private sealed record CurrencyOption(string Symbol, string Label)
        {
            public override string ToString() => Label;
        }
        private static readonly CurrencyOption[] CurrencyOptions =
        {
            new("$",   "$  USD"),
            new("€",   "€  EUR"),
            new("₺",   "₺  TRY"),
            new("£",   "£  GBP"),
            new("¥",   "¥  JPY / CNY"),
            new("₹",   "₹  INR"),
            new("₩",   "₩  KRW"),
            new("CHF", "CHF  Swiss"),
            new("C$",  "C$  CAD"),
            new("A$",  "A$  AUD"),
            new("R$",  "R$  BRL"),
            new("zł",  "zł  PLN"),
            new("kr",  "kr  SEK/NOK/DKK"),
            new("Kč",  "Kč  CZK"),
            new("Ft",  "Ft  HUF"),
            new("₽",   "₽  RUB"),
            new("₴",   "₴  UAH"),
            new("₪",   "₪  ILS"),
            new("฿",   "฿  THB"),
            new("₱",   "₱  PHP"),
            new("₫",   "₫  VND"),
            new("Rp",  "Rp  IDR"),
            new("RM",  "RM  MYR"),
            new("MX$", "MX$  MXN"),
            new("S$",  "S$  SGD"),
            new("HK$", "HK$  HKD"),
            new("NT$", "NT$  TWD"),
            new("NZ$", "NZ$  NZD"),
            new("R",   "R  ZAR"),
            new("AED", "AED  UAE"),
            new("SAR", "SAR  Saudi"),
        };
        private static readonly (string Label, int Percent)[] PsuEfficiencyPresets =
        {
            ("80+ Bronze (85%)",   85),
            ("80+ Silver (88%)",   88),
            ("80+ Gold (89%)",     89),
            ("80+ Platinum (91%)", 91),
            ("80+ Titanium (93%)", 93),
        };
        private string _selectedWidgetStyleId = "Bento";
        private CheckBox _chkWidgetTopMost = null!;
        private CheckBox _chkWidgetLocked = null!;
        private CheckBox _chkWidgetAnimations = null!;
        private CheckBox _chkPauseInFullscreen = null!;
        private ThemedSlider _widgetOpacityTrack = null!;
        private Label _widgetOpacityValueLabel = null!;
        private ThemedSlider _widgetScaleTrack = null!;
        private Label _widgetScaleValueLabel = null!;
        private Button _btnResetWidgetPos = null!;
        private Panel _styleGalleryBorder = null!;
        private FlowLayoutPanel _styleGalleryFlow = null!;
        private readonly Dictionary<string, Panel> _styleCards = new(StringComparer.OrdinalIgnoreCase);
        private readonly Dictionary<string, Bitmap> _styleThumbnails = new(StringComparer.OrdinalIgnoreCase);
        private Panel _themeGalleryBorder = null!;
        private FlowLayoutPanel _themeGalleryFlow = null!;
        private readonly Dictionary<string, Panel> _themeCards = new(StringComparer.OrdinalIgnoreCase);
        private string _selectedThemeId = Helpers.ThemeHelper.AutoThemeId;
        private DesktopWidgetForm? _previewWidget;

        // Snapshot for live preview revert if the user cancels without saving
        private string _origThemeMode;
        private string _origWidgetStyle;
        private double _origWidgetOpacity;
        private int _origWidgetScalePercent;
        private bool _saved;

        // Original Fields
        private CheckedListBox _traySensorsCheckList = null!;
        private readonly List<HardwareTemps> _availableHardware;

        // Logging Controls
        private Button _btnBrowseLog = null!;
        private CheckBox _chkEnableLogging = null!;
        private TextBox _txtLogPath = null!;
        private NumericUpDown _numLogInterval = null!;
        private ComboBox _cmbLogFormat = null!;
        private CheckedListBox _logSensorsCheckList = null!;
        private CheckBox _chkLogAvg = null!;
        private CheckBox _chkLogMin = null!;
        private CheckBox _chkLogMax = null!;

        // Controls
        private TextBox _refreshIntervalNum = null!;
        private Panel _panelTemperature = null!;
        private Button _btnTemperature = null!;
        private ComboBox _temperatureUnitCombo = null!;
        private LimitEditor _cpuLimits = null!;
        private LimitEditor _gpuLimits = null!;
        private CheckBox _alertCheck = null!;
        private NumericUpDown _alertSecondsNum = null!;
        private CheckBox _alertSoundCheck = null!;
        private Button _alertTestButton = null!;
        private readonly Action<bool>? _showTestAlert;
        private bool _origUseFahrenheit;
        private CheckBox _startWithWindowsCheck = null!;
        private CheckBox _showTrayTempCheck = null!;
        private BenchmarkDashboardControl _benchmarkDashboard = null!;
        private ComboBox _fontSizeCombo = null!;
        private ComboBox _fontFamilyCombo = null!;
        private List<string> _allFontFamilies = new();
        private Button _fontSizeMinusButton = null!;
        private Button _fontSizePlusButton = null!;
        private Button _lightTextColorBtn = null!;
        private Button _darkTextColorBtn = null!;
        private CheckBox _useGradientCheck = null!;
        private Button _coolColorBtn = null!;
        private Button _warmColorBtn = null!;
        private Button _hotColorBtn = null!;
        private Button _criticalColorBtn = null!;
        private Button _saveButton = null!;
        private Button _cancelButton = null!;
        private ComboBox _languageCombo = null!;
        private Label _languageInfoLabel = null!;
        private List<LanguageOption> _languageOptions = new();
        private int _initialLanguageIndex = -1;
        private bool _languageWarningShown = false;
        private bool _isLoadingSettings = false;
        private static readonly int[] FontSizes = { 10, 12, 13, 14, 15, 16 };

        // Live Updates
        private readonly TemperatureService? _tempService;
        /// <summary>Set only when there is no CPU temperature and the setup may help.</summary>
        private readonly Action? _openDriverSetup;
        private System.Windows.Forms.Timer? _refreshTimer;

        public SettingsForm(AppSettings settings, Action onSettingsChanged, List<HardwareTemps> availableHardware, TemperatureService? tempService = null, Action<bool>? showTestAlert = null, Func<HotkeyCombo, bool>? isHotkeyAvailable = null, Action? openDriverSetup = null)
        {
            _openDriverSetup = openDriverSetup;
            _isHotkeyAvailable = isHotkeyAvailable;
            _showTestAlert = showTestAlert;
            _settings = settings;
            _onSettingsChanged = onSettingsChanged;
            _availableHardware = availableHardware;
            _tempService = tempService;

            RememberPreviewValues();
            
            // We can keep double buffering for smoothness, but no need for heavy composition if no bg image
            SetStyle(ControlStyles.DoubleBuffer | 
                     ControlStyles.UserPaint | 
                     ControlStyles.AllPaintingInWmPaint, true);
            UpdateStyles();

            InitializeComponent();
            ApplyTheme();
            LoadSettings();
            InitializeStartupState(); // Async check

            // Live Update Timer
            if (_tempService != null)
            {
                _refreshTimer = new System.Windows.Forms.Timer { Interval = 1000 };
                _refreshTimer.Tick += OnRefreshTimerTick;
                _refreshTimer.Start();
            }
        }

        [System.Diagnostics.CodeAnalysis.MemberNotNull(nameof(_origThemeMode), nameof(_origWidgetStyle))]
        private void RememberPreviewValues()
        {
            _origThemeMode = _settings.ThemeMode;
            _origWidgetStyle = _settings.WidgetStyle;
            _origWidgetOpacity = _settings.WidgetOpacity;
            _origWidgetScalePercent = _settings.WidgetScalePercent;
            _origUseFahrenheit = _settings.UseFahrenheit;
        }

        private void OnRefreshTimerTick(object? sender, EventArgs e)
        {
            if (_tempService == null) return;
            var reading = _tempService.CurrentReading;
            if (reading == null) return;

            var allSensors = reading.AllTemps
                .SelectMany(t => t.Sensors)
                .DistinctBy(s => s.Identifier)
                .ToDictionary(s => s.Identifier);

            // Update Logging List
            for (int i = 0; i < _logSensorsCheckList.Items.Count; i++)
            {
                if (_logSensorsCheckList.Items[i] is SensorItem item && allSensors.TryGetValue(item.Id, out var sensor))
                {
                    item.UpdateFromSensor(sensor);
                }
            }
            _logSensorsCheckList.Invalidate();

            // Keep tray list samples fresh too (same SensorItem type).
            for (int i = 0; i < _traySensorsCheckList.Items.Count; i++)
            {
                if (_traySensorsCheckList.Items[i] is SensorItem item && allSensors.TryGetValue(item.Id, out var sensor))
                {
                    item.UpdateFromSensor(sensor);
                }
            }
        }

        private async void InitializeStartupState()
        {
            try
            {
                // Check actual system state mostly for Store apps, but also Registry
                bool enabled = await StartupManager.IsStartupEnabledAsync();
                _startWithWindowsCheck.Checked = enabled;
            }
            catch { }
        }

        private void HandleStartupResult(StartupChangeResult result, bool requestedEnable)
        {
            // Only bother the user when they asked to turn auto-start ON and it didn't take.
            if (!requestedEnable || result == StartupChangeResult.Success) return;

            string message = result switch
            {
                StartupChangeResult.DisabledByUser => S("Startup_BlockedByUser"),
                StartupChangeResult.DisabledByPolicy => S("Startup_BlockedByPolicy"),
                _ => S("Startup_Failed"),
            };

            RtlLayout.ShowMessage(message, S("SettingsForm_General_StartWithWindows"), MessageBoxButtons.OK, MessageBoxIcon.Warning, owner: this);
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            ApplyDwmTitleBar(Helpers.ThemeHelper.GetTheme(_settings));
        }

        private void ApplyDwmTitleBar(Helpers.AppTheme theme)
        {
            if (!IsHandleCreated) return;
            try
            {
                int dark = theme.IsDark ? 1 : 0;
                DwmSetWindowAttribute(Handle, DWMWA_USE_IMMERSIVE_DARK_MODE, ref dark, sizeof(int));

                // COLORREF is 0x00BBGGRR
                Color caption = theme.HasGradient ? theme.GradientStart!.Value : theme.NavBackground;
                int captionRef = caption.R | (caption.G << 8) | (caption.B << 16);
                DwmSetWindowAttribute(Handle, DWMWA_CAPTION_COLOR, ref captionRef, sizeof(int));

                int textRef = theme.Text.R | (theme.Text.G << 8) | (theme.Text.B << 16);
                DwmSetWindowAttribute(Handle, DWMWA_TEXT_COLOR, ref textRef, sizeof(int));
            }
            catch { /* Pre-Windows 11 or unsupported DWM attribute */ }
        }

        private static Color GetContrastTextColor(Color bg)
        {
            double luminance = (0.299 * bg.R) + (0.587 * bg.G) + (0.114 * bg.B);
            return luminance > 155 ? Color.FromArgb(20, 20, 20) : Color.White;
        }

        private void InitializeComponent()
        {
            Text = S("SettingsForm_Title");
            // Every size below is in 96-DPI pixels and is scaled to the monitor's
            // DPI by ResumeLayout at the end. Windows Forms scales only once, and
            // only the controls that are in the window by then. So the layout has
            // to stay suspended until every page is built and added: otherwise the
            // empty window is scaled and the pages keep their 100% layout under
            // 150% text.
            SuspendLayout();
            AutoScaleDimensions = new SizeF(96F, 96F);
            AutoScaleMode = AutoScaleMode.Dpi;
            ClientSize = new Size(780, 580);
            FormBorderStyle = FormBorderStyle.Sizable;
            MinimumSize = new Size(640, 440);
            MaximizeBox = false;
            MinimizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            RightToLeft = RtlLayout.Direction;
            RightToLeftLayout = LocalizationService.IsRightToLeft; // mirrors the title bar only

            // Modern Windows 11 2-column layout: Left Sidebar | Content + Bottom Bar
            var root = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 2,
                RowCount = 2,
                Padding = Padding.Empty,
                Margin = Padding.Empty,
            };
            root.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 196f)); // sidebar
            root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f));  // content
            root.RowStyles.Add(new RowStyle(SizeType.Percent, 100f));        // main area
            root.RowStyles.Add(new RowStyle(SizeType.Absolute, 60f));        // bottom bar
            Controls.Add(root);

            // === Left Sidebar Navigation ===
            _sidebarPanel = new Panel
            {
                Dock = DockStyle.Fill,
                Padding = new Padding(10, 14, 10, 12),
                Margin = Padding.Empty,
            };
            _sidebarPanel.Paint += (s, e) =>
            {
                var theme = Helpers.ThemeHelper.GetTheme(_settings);
                using var pen = new Pen(theme.Border, 1f);
                int edge = LocalizationService.IsRightToLeft ? 0 : _sidebarPanel.Width - 1;
                e.Graphics.DrawLine(pen, edge, 0, edge, _sidebarPanel.Height);
            };
            root.Controls.Add(_sidebarPanel, 0, 0);
            root.SetRowSpan(_sidebarPanel, 2);

            var brandPanel = new Panel
            {
                Dock = DockStyle.Top,
                Height = 52,
                Padding = new Padding(8, 2, 4, 8),
                BackColor = Color.Transparent,
            };
            _brandTitleLabel = new Label
            {
                Text = "HotCPU",
                Font = new Font("Segoe UI Semibold", 13f, FontStyle.Bold),
                AutoSize = true,
                Location = new Point(8, 2),
                BackColor = Color.Transparent,
            };
            string ver = typeof(SettingsForm).Assembly.GetName().Version?.ToString(3) ?? "1.0";
            _brandVersionLabel = new Label
            {
                Text = $"v{ver}",
                Font = new Font("Segoe UI", 8.25f, FontStyle.Regular),
                AutoSize = true,
                Location = new Point(9, 27),
                BackColor = Color.Transparent,
            };
            brandPanel.Controls.Add(_brandTitleLabel);
            brandPanel.Controls.Add(_brandVersionLabel);

            var navPanel = new FlowLayoutPanel
            {
                Dock = DockStyle.Fill,
                FlowDirection = FlowDirection.TopDown,
                WrapContents = false,
                Padding = new Padding(0, 6, 0, 0),
                Margin = Padding.Empty,
                BackColor = Color.Transparent,
            };
            _sidebarPanel.Controls.Add(navPanel);
            _sidebarPanel.Controls.Add(brandPanel);

            // === Content Panel ===
            _contentPanel = new BufferedPanel
            {
                Dock = DockStyle.Fill,
                BackColor = Color.Transparent,
                Padding = new Padding(12, 8, 12, 8),
                Margin = Padding.Empty,
            };
            _contentPanel.Paint += (s, e) =>
            {
                var theme = Helpers.ThemeHelper.GetTheme(_settings);
                var rect = _contentPanel.ClientRectangle;
                if (rect.Width <= 0 || rect.Height <= 0) return;

                if (theme.HasGradient)
                {
                    using var brush = new LinearGradientBrush(rect, theme.GradientStart!.Value, theme.GradientEnd!.Value, 135f);
                    e.Graphics.FillRectangle(brush, rect);
                }
                else
                {
                    using var brush = new SolidBrush(theme.Background);
                    e.Graphics.FillRectangle(brush, rect);
                }
            };
            root.Controls.Add(_contentPanel, 1, 0);

            // === Bottom button bar ===
            _bottomBar = new Panel
            {
                Dock = DockStyle.Fill,
                Padding = new Padding(16, 10, 18, 10),
                Margin = Padding.Empty,
            };
            _bottomBar.Paint += (s, e) =>
            {
                var theme = Helpers.ThemeHelper.GetTheme(_settings);
                using var pen = new Pen(theme.Border, 1f);
                e.Graphics.DrawLine(pen, 0, 0, _bottomBar.Width, 0);
            };
            root.Controls.Add(_bottomBar, 1, 1);

            // Create Content Views
            _panelGeneral = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildGeneralPanel(_panelGeneral);

            _panelColors = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildColorsPanel(_panelColors);

            _panelTemperature = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildTemperaturePanel(_panelTemperature);

            _panelTray = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildTrayPanel(_panelTray);

            _panelWidgets = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildWidgetsPanel(_panelWidgets);

            _panelLogging = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildLoggingPanel(_panelLogging);

            _panelBenchmark = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildBenchmarkPanel(_panelBenchmark);

            // Replace clunky Win32 white-bordered inputs (TextBox, NumericUpDown,
            // CheckedListBox) with sleek Fluent themed borders across all tabs.
            WrapModernInputs(_panelGeneral);
            WrapModernInputs(_panelColors);
            WrapModernInputs(_panelTemperature);
            WrapModernInputs(_panelTray);
            WrapModernInputs(_panelWidgets);
            WrapModernInputs(_panelLogging);
            WrapModernInputs(_panelBenchmark);

            _btnGeneral   = CreateNavButton("SettingsForm_Tab_General",   "⚙",  navPanel, _panelGeneral);
            _btnTemperature = CreateNavButton("SettingsForm_Tab_Temperature", "🌡", navPanel, _panelTemperature);
            _btnColors    = CreateNavButton("SettingsForm_Tab_Colors",    "🎨", navPanel, _panelColors);
            _btnTray      = CreateNavButton("SettingsForm_Tab_Tray",      "🖥", navPanel, _panelTray);
            _btnWidgets   = CreateNavButton("SettingsForm_Tab_Widgets",   "🧩", navPanel, _panelWidgets);
            _btnLogging   = CreateNavButton("SettingsForm_Tab_Logging",   "📝", navPanel, _panelLogging);
            _btnBenchmark = CreateNavButton("SettingsForm_Tab_Benchmark", "⚡", navPanel, _panelBenchmark);

            // All pages stay in the window and only one is visible, so scaling reaches them all.
            foreach (var panel in Pages)
            {
                panel.Visible = false;
                _contentPanel.Controls.Add(panel);
            }

            // Default View
            ShowPanel(_panelGeneral);

            // Bottom Buttons
            var buttonFlow = new FlowLayoutPanel
            {
                Dock = DockStyle.Fill,
                FlowDirection = FlowDirection.RightToLeft,
                WrapContents = false,
                Margin = Padding.Empty,
                Padding = Padding.Empty,
                BackColor = Color.Transparent,
            };
            _bottomBar.Controls.Add(buttonFlow);

            _saveButton = new Button
            {
                Text = S("Common_Save"),
                MinimumSize = new Size(96, 32),
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                Padding = new Padding(12, 0, 12, 0),
                Margin = new Padding(10, 0, 0, 0),
                FlatStyle = FlatStyle.Flat,
                Font = BoldUiFont,
                Cursor = Cursors.Hand,
            };
            _saveButton.FlatAppearance.BorderSize = 0;
            _saveButton.Click += SaveButton_Click;
            buttonFlow.Controls.Add(_saveButton);

            _cancelButton = new Button
            {
                Text = S("Common_Cancel"),
                MinimumSize = new Size(90, 32),
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                Padding = new Padding(10, 0, 10, 0),
                Margin = new Padding(10, 0, 0, 0),
                FlatStyle = FlatStyle.Flat,
                Font = RegularUiFont,
                Cursor = Cursors.Hand,
            };
            _cancelButton.Click += (s, e) => Close();
            buttonFlow.Controls.Add(_cancelButton);

            CancelButton = _cancelButton;

            foreach (var panel in new[] { _panelGeneral, _panelTemperature, _panelColors, _panelTray, _panelLogging, _panelBenchmark })
                panel.AutoScroll = true;

            ResumeLayout(false);
            PerformLayout();
        }

        protected override void OnLoad(EventArgs e)
        {
            base.OnLoad(e);

            // After DPI scaling the window may be taller or wider than the
            // screen (small laptops at 150%+). Shrink it to fit and center it;
            // the tab pages scroll.
            var area = Screen.FromControl(this).WorkingArea;
            int w = Math.Min(Width, area.Width);
            int h = Math.Min(Height, area.Height);
            if (w != Width || h != Height)
            {
                Size = new Size(w, h);
                Location = new Point(area.Left + (area.Width - w) / 2, area.Top + (area.Height - h) / 2);
            }

            if (LocalizationService.IsRightToLeft)
            {
                // Mirrored controls keep their distance to the right edge, so a narrower
                // window would push them out on the left, where nothing scrolls.
                MinimumSize = new Size(Width, MinimumSize.Height);
                RtlLayout.MirrorChildren(_sidebarPanel);
                _canMirrorPages = true;
                if (_currentPage != null)
                    MirrorPageOnce(_currentPage);
            }
        }

        private bool _canMirrorPages;
        private readonly HashSet<Control> _mirroredPages = new();

        private void MirrorPageOnce(Control page)
        {
            if (!_canMirrorPages || !_mirroredPages.Add(page)) return;
            page.PerformLayout();
            // Laying out in between would move the controls that are already mirrored.
            page.SuspendLayout();
            RtlLayout.MirrorChildren(page);
            page.ResumeLayout();
        }

        private Button CreateNavButton(string resourceKey, string icon, Panel parent, Panel targetPanel)
            => CreateNavButtonLiteral(S(resourceKey), icon, parent, targetPanel);

        private Button CreateNavButtonLiteral(string label, string icon, Panel parent, Panel targetPanel)
        {
            var btn = new Button
            {
                Text = $"  {icon}   {label}",
                Size = new Size(174, 40),
                Font = NavRegularFont,
                FlatStyle = FlatStyle.Flat,
                TextAlign = ContentAlignment.MiddleLeft,
                Padding = new Padding(6, 0, 4, 0),
                Cursor = Cursors.Hand,
                Margin = new Padding(0, 2, 0, 2),
                TabStop = false,
            };
            btn.FlatAppearance.BorderSize = 0;
            btn.Paint += (s, e) =>
            {
                if (s is Button b && b == _activeNavButton)
                {
                    var theme = Helpers.ThemeHelper.GetTheme(_settings);
                    using var pillBrush = new SolidBrush(theme.Accent);
                    e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                    int barH = b.Height - Px(16);
                    int barY = (b.Height - barH) / 2;
                    e.Graphics.FillRectangle(pillBrush, LocalizationService.IsRightToLeft ? b.Width - Px(5) : Px(2), barY, Px(3), barH);
                }
            };
            btn.Click += (s, e) => ShowPanel(targetPanel);
            parent.Controls.Add(btn);
            return btn;
        }

        private sealed record ThemeOption(string Id, string DisplayName)
        {
            public override string ToString() => DisplayName;
        }

        private string GetLocalizedThemeName(string themeId) => themeId switch
        {
            "Auto"  => S("SettingsForm_General_Theme_Auto"),
            "Light" => S("SettingsForm_General_Theme_Light"),
            "Dark"  => S("SettingsForm_General_Theme_Dark"),
            _       => Helpers.ThemeHelper.GetDisplayLabel(themeId),
        };

        private void SelectThemeInCombo(string? themeId)
        {
            _selectedThemeId = string.IsNullOrWhiteSpace(themeId)
                ? Helpers.ThemeHelper.AutoThemeId
                : themeId.Trim();
            foreach (var card in _themeCards.Values)
                card.Invalidate();
        }

        private string GetSelectedThemeId() => _selectedThemeId;

        internal void RefreshTheme()
        {
            if (IsDisposed) return;
            _isLoadingSettings = true;
            try
            {
                SelectThemeInCombo(_settings.ThemeMode);
            }
            finally
            {
                _isLoadingSettings = false;
            }
            ApplyTheme();
        }

        private void ApplyTheme()
        {
            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            Color bgColor = theme.Background;
            Color surfaceColor = theme.Surface;
            Color textColor = theme.Text;
            Color navColor = theme.NavBackground;
            Color borderColor = theme.Border;

            ApplyDwmTitleBar(theme);

            BackColor = bgColor;
            ForeColor = textColor;

            _sidebarPanel.BackColor = navColor;
            _sidebarPanel.Invalidate();
            _brandTitleLabel.ForeColor = theme.Accent;
            _brandVersionLabel.ForeColor = theme.DimText;

            _bottomBar.BackColor = theme.Header;
            _bottomBar.Invalidate();

            // Sync Left Sidebar Nav Buttons
            ResetNavButtons();
            if (_currentPage == _panelGeneral) HighlightButton(_btnGeneral);
            else if (_currentPage == _panelTemperature) HighlightButton(_btnTemperature);
            else if (_currentPage == _panelColors) HighlightButton(_btnColors);
            else if (_currentPage == _panelTray) HighlightButton(_btnTray);
            else if (_currentPage == _panelWidgets) HighlightButton(_btnWidgets);
            else if (_currentPage == _panelLogging) HighlightButton(_btnLogging);
            else if (_currentPage == _panelBenchmark) HighlightButton(_btnBenchmark);

            // Update All Content Panels (visible and hidden)
            _contentPanel.Invalidate();
            foreach (var p in Pages)
            {
                Helpers.ThemeHelper.ApplyScrollBarTheme(p, theme.IsDark);
                UpdateControlTheme(p, surfaceColor, textColor, borderColor);
            }

            // Primary Accent Save Button + Subtle Secondary Cancel Button
            _saveButton.BackColor = theme.Accent;
            _saveButton.ForeColor = GetContrastTextColor(theme.Accent);
            _saveButton.FlatStyle = FlatStyle.Flat;
            _saveButton.FlatAppearance.BorderSize = 0;
            _saveButton.FlatAppearance.MouseOverBackColor = ControlPaint.Light(theme.Accent, 0.12f);

            _cancelButton.BackColor = surfaceColor;
            _cancelButton.ForeColor = textColor;
            _cancelButton.FlatStyle = FlatStyle.Flat;
            _cancelButton.FlatAppearance.BorderColor = borderColor;
            _cancelButton.FlatAppearance.MouseOverBackColor = theme.Selection;

            if (_themeGalleryBorder != null)
                _themeGalleryBorder.BackColor = theme.Border;
            if (_themeGalleryFlow != null)
            {
                _themeGalleryFlow.BackColor = theme.Header;
                Helpers.ThemeHelper.ApplyScrollBarTheme(_themeGalleryFlow, theme.IsDark);
            }
            foreach (var card in _themeCards.Values)
                card.Invalidate();

            _hotkeyMessage.ForeColor = HotkeyMessageColor(_hotkeyMessage.Tag != null);
            RefreshWidgetPreview();
        }

        private void RefreshWidgetPreview()
        {
            if (_styleGalleryFlow == null || _styleGalleryFlow.IsDisposed) return;
            try
            {
                var theme = Helpers.ThemeHelper.GetTheme(_settings);
                if (_styleGalleryBorder != null)
                    _styleGalleryBorder.BackColor = theme.Border;
                _styleGalleryFlow.BackColor = theme.Header;
                Helpers.ThemeHelper.ApplyScrollBarTheme(_styleGalleryFlow, theme.IsDark);

                _previewWidget ??= new DesktopWidgetForm(DesktopWidgetKind.Cpu, _settings);
                var reading = _tempService?.CurrentReading;

                foreach (var (style, id) in DesktopWidgetForm.StyleCatalog)
                {
                    if (_styleThumbnails.TryGetValue(id, out var oldBmp))
                        oldBmp.Dispose();
                    _styleThumbnails[id] = _previewWidget.RenderPreviewBitmapForStyle(style, reading);
                }

                foreach (var card in _styleCards.Values)
                    card.Invalidate();
            }
            catch { /* preview is cosmetic */ }
        }

        private static IEnumerable<T> FindAllControls<T>(Control root) where T : Control
        {
            foreach (Control c in root.Controls)
            {
                if (c is T match)
                    yield return match;
                foreach (var nested in FindAllControls<T>(c))
                    yield return nested;
            }
        }

        private void WrapModernInputs(Control container)
        {
            // Snapshot children since we replace inputs with themed wrapper Panels.
            var children = container.Controls.Cast<Control>().ToList();
            foreach (var c in children)
            {
                if (c is BenchmarkDashboardControl)
                    continue;

                if (c is Panel p && p.Tag as string is "ModernInputWrapper" or "ModernListWrapper")
                    continue;

                if (c is TextBox tb)
                {
                    int targetH = Math.Max(28, AtFullSize(tb.Height) + 6);
                    var wrapper = new InputFrame(tb, sideSpace: 8)
                    {
                        Tag = "ModernInputWrapper",
                        Location = new Point(tb.Left, tb.Top - 2),
                        Size = new Size(tb.Width, targetH),
                        Anchor = tb.Anchor,
                        Margin = tb.Margin,
                        Cursor = Cursors.IBeam,
                    };

                    var tlp = container as TableLayoutPanel;
                    TableLayoutPanelCellPosition cell = tlp != null ? tlp.GetPositionFromControl(tb) : default;
                    int idx = container.Controls.GetChildIndex(tb);
                    container.Controls.Remove(tb);

                    tb.BorderStyle = BorderStyle.None;
                    tb.Dock = DockStyle.None;
                    wrapper.Controls.Add(tb);
                    wrapper.Click += (_, _) => tb.Focus();
                    tb.GotFocus += (_, _) => wrapper.Invalidate();
                    tb.LostFocus += (_, _) => wrapper.Invalidate();
                    wrapper.Paint += (s, e) =>
                    {
                        var theme = Helpers.ThemeHelper.GetTheme(_settings);
                        var r = wrapper.ClientRectangle;
                        using var borderPen = new Pen(tb.Focused ? theme.Accent : theme.Border, 1f);
                        e.Graphics.DrawRectangle(borderPen, 0, 0, r.Width - 1, r.Height - 1);
                        if (tb.Focused)
                        {
                            using var accentBrush = new SolidBrush(theme.Accent);
                            e.Graphics.FillRectangle(accentBrush, 1, r.Height - 2, r.Width - 2, 2);
                        }
                    };

                    if (tlp != null)
                    {
                        tlp.Controls.Add(wrapper, cell.Column, cell.Row);
                    }
                    else
                    {
                        container.Controls.Add(wrapper);
                        container.Controls.SetChildIndex(wrapper, idx);
                    }
                }
                else if (c is NumericUpDown num)
                {
                    int targetH = Math.Max(28, AtFullSize(num.Height) + 6);
                    var wrapper = new InputFrame(num, sideSpace: 5)
                    {
                        Tag = "ModernInputWrapper",
                        Location = new Point(num.Left, num.Top - 2),
                        Size = new Size(num.Width, targetH),
                        Anchor = num.Anchor,
                        Margin = num.Margin,
                    };

                    int idx = container.Controls.GetChildIndex(num);
                    container.Controls.Remove(num);

                    num.BorderStyle = BorderStyle.None;
                    num.Dock = DockStyle.None;
                    wrapper.Controls.Add(num);
                    num.GotFocus += (_, _) => wrapper.Invalidate();
                    num.LostFocus += (_, _) => wrapper.Invalidate();
                    wrapper.Paint += (s, e) =>
                    {
                        var theme = Helpers.ThemeHelper.GetTheme(_settings);
                        var r = wrapper.ClientRectangle;
                        using var borderPen = new Pen(num.Focused ? theme.Accent : theme.Border, 1f);
                        e.Graphics.DrawRectangle(borderPen, 0, 0, r.Width - 1, r.Height - 1);
                        if (num.Focused)
                        {
                            using var accentBrush = new SolidBrush(theme.Accent);
                            e.Graphics.FillRectangle(accentBrush, 1, r.Height - 2, r.Width - 2, 2);
                        }
                    };

                    container.Controls.Add(wrapper);
                    container.Controls.SetChildIndex(wrapper, idx);
                }
                else if (c is CheckedListBox clb)
                {
                    var wrapper = new Panel
                    {
                        Tag = "ModernListWrapper",
                        Location = clb.Location,
                        Size = clb.Size,
                        Anchor = clb.Anchor,
                        Dock = clb.Dock,
                        Margin = clb.Margin,
                        Padding = new Padding(1),
                    };

                    int idx = container.Controls.GetChildIndex(clb);
                    container.Controls.Remove(clb);

                    clb.BorderStyle = BorderStyle.None;
                    clb.Dock = DockStyle.Fill;

                    wrapper.Controls.Add(clb);
                    container.Controls.Add(wrapper);
                    container.Controls.SetChildIndex(wrapper, idx);
                }
                else if (c.HasChildren)
                {
                    WrapModernInputs(c);
                }
            }
        }

        private void UpdateControlTheme(Control parent, Color surfaceColor, Color textColor, Color borderColor)
        {
            foreach (Control c in parent.Controls)
            {
                if (c is BenchmarkDashboardControl bdc)
                {
                    bdc.ApplyTheme();
                    continue;
                }
                else if (c is Panel wp && wp.Tag as string == "ModernInputWrapper")
                {
                    wp.BackColor = surfaceColor;
                    wp.Invalidate();
                    UpdateControlTheme(wp, surfaceColor, textColor, borderColor);
                }
                else if (c is Panel lp && lp.Tag as string == "ModernListWrapper")
                {
                    lp.BackColor = borderColor;
                    UpdateControlTheme(lp, surfaceColor, textColor, borderColor);
                }
                else if (c is Panel or TableLayoutPanel or FlowLayoutPanel)
                {
                    if (c is ScrollableControl sc && sc.AutoScroll)
                        Helpers.ThemeHelper.ApplyScrollBarTheme(sc, Helpers.ThemeHelper.GetTheme(_settings).IsDark);
                    UpdateControlTheme(c, surfaceColor, textColor, borderColor);
                }
                else if (c is Label || c is CheckBox || c is GroupBox)
                {
                    c.ForeColor = textColor;
                    if (c is GroupBox gb) UpdateControlTheme(gb, surfaceColor, textColor, borderColor);
                }
                else if (c is Button btn)
                {
                    // Preserve color swatch BackColor, but keep its border themed.
                    if (IsColorButton(btn))
                    {
                        btn.FlatStyle = FlatStyle.Flat;
                        btn.FlatAppearance.BorderSize = 1;
                        btn.FlatAppearance.BorderColor = borderColor;
                        continue;
                    }

                    // Small buttons (like +/-)
                    btn.BackColor = surfaceColor;
                    btn.ForeColor = textColor;
                    btn.FlatStyle = FlatStyle.Flat;
                    btn.FlatAppearance.BorderColor = borderColor;
                }
                else if (c is TextBox || c is NumericUpDown || c is ComboBox || c is ListBox)
                {
                    c.BackColor = surfaceColor;
                    c.ForeColor = textColor;
                    if (c is ThemedComboBox tcb)
                    {
                        tcb.Invalidate();
                    }
                    else if (c is ListBox lb)
                    {
                        Helpers.ThemeHelper.ApplyScrollBarTheme(lb, Helpers.ThemeHelper.GetTheme(_settings).IsDark);
                        if (lb is not CheckedListBox)
                            lb.BorderStyle = BorderStyle.FixedSingle;
                    }
                }
                else if (c is GradientThresholdSlider slider)
                {
                    slider.BackColor = surfaceColor;
                    slider.ForeColor = textColor;
                }
                else if (c is ThemedSlider ts)
                {
                    ts.Invalidate();
                }
            }
        }

        private bool IsColorButton(Button btn)
        {
            return btn == _coolColorBtn
                || btn == _warmColorBtn
                || btn == _hotColorBtn
                || btn == _criticalColorBtn
                || btn == _lightTextColorBtn
                || btn == _darkTextColorBtn;
        }

        private System.Windows.Forms.Timer _repeatTimer = null!;
        private int _repeatStep;

        private void StepInterval(int step)
        {
            if (TryParseSeconds(_refreshIntervalNum.Text, out decimal currentVal))
            {
                decimal newValue = currentVal + (step * 0.1M);
                newValue = Math.Clamp(newValue, 0.1M, 60.0M);
                _refreshIntervalNum.Text = newValue.ToString("0.0", CultureInfo.InvariantCulture);
            }
            else
            {
                _refreshIntervalNum.Text = "1.0";
            }
        }

        private void StartRepeat(int step)
        {
            _repeatStep = step;
            StepInterval(_repeatStep); // Immediate first step
            
            if (_repeatTimer == null)
            {
                _repeatTimer = new System.Windows.Forms.Timer { Interval = 40 }; // 40ms repeat rate (Fast)
                _repeatTimer.Tick += (s, e) => StepInterval(_repeatStep);
            }
            _repeatTimer.Start();
        }

        private void StopRepeat()
        {
            _repeatTimer?.Stop();
        }

        /// <summary>Width of a check box with this text at 100% scaling.</summary>
        private int CheckW(string text)
        {
            using var box = new CheckBox { Text = text.Replace("&", "&&"), Font = RegularUiFont, UseVisualStyleBackColor = true };
            return AtFullSize(box.GetPreferredSize(Size.Empty).Width);
        }

        private Panel[] Pages => new[] { _panelGeneral, _panelTemperature, _panelColors, _panelTray, _panelWidgets, _panelLogging, _panelBenchmark };
        private Panel? _currentPage;

        private void ShowPanel(Panel panel)
        {
            _currentPage = panel;
            panel.Visible = true;
            foreach (var other in Pages)
                if (other != panel) other.Visible = false;
            MirrorPageOnce(panel);
            Helpers.ThemeHelper.ApplyScrollBarTheme(panel, Helpers.ThemeHelper.GetTheme(_settings).IsDark);
            
            // Validate visual state of buttons
            ResetNavButtons();
            if (panel == _panelGeneral) HighlightButton(_btnGeneral);
            else if (panel == _panelTemperature) HighlightButton(_btnTemperature);
            else if (panel == _panelColors) HighlightButton(_btnColors);
            else if (panel == _panelTray) HighlightButton(_btnTray);
            else if (panel == _panelWidgets) HighlightButton(_btnWidgets);
            else if (panel == _panelLogging) HighlightButton(_btnLogging);
            else if (panel == _panelBenchmark) HighlightButton(_btnBenchmark);

            // Refresh last score when user opens the Benchmark tab.
            if (panel == _panelBenchmark)
                RefreshBenchmarkStatus();
        }

        private void ResetNavButtons()
        {
            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            _activeNavButton = null;

            foreach (var btn in new[] { _btnGeneral, _btnTemperature, _btnColors, _btnTray, _btnWidgets, _btnLogging, _btnBenchmark })
            {
                btn.BackColor = theme.NavBackground;
                btn.ForeColor = theme.DimText;
                btn.Font = NavRegularFont;
                btn.FlatAppearance.MouseOverBackColor = theme.Surface;
                btn.Invalidate();
            }
        }

        private void HighlightButton(Button btn)
        {
            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            _activeNavButton = btn;
            btn.BackColor = theme.Surface;
            btn.ForeColor = theme.Text;
            btn.Font = NavBoldFont;
            btn.FlatAppearance.MouseOverBackColor = theme.Surface;
            btn.Invalidate();
        }

        private void BuildGeneralPanel(Panel page)
        {
            int y = 20;
            int x = 20;

            AddLabel(page, S("SettingsForm_General_RefreshInterval"), x, y);
            
            _refreshIntervalNum = new TextBox
            {
                Location = new Point(170, y - 3),
                Width = 110,
                Text = "1.0",
                TextAlign = HorizontalAlignment.Right,
                BorderStyle = BorderStyle.FixedSingle,
            };
            // Basic validation to allow only numbers and decimal point
            _refreshIntervalNum.KeyPress += (s, e) =>
            {
                if (!char.IsControl(e.KeyChar) && !char.IsDigit(e.KeyChar) && (e.KeyChar != '.') && (e.KeyChar != ','))
                {
                    e.Handled = true;
                }
                // Convert comma to dot? Or handle culture? Using InvariantCulture for logic, so let's stick to dot visual if possible or allow system.
            };
            // Validate on leave
            _refreshIntervalNum.Leave += (s, e) =>
            {
                if (TryParseSeconds(_refreshIntervalNum.Text, out decimal val))
                {
                    val = Math.Clamp(val, 0.1M, 60.0M);
                    _refreshIntervalNum.Text = val.ToString("0.0", CultureInfo.InvariantCulture);
                }
                else
                {
                    _refreshIntervalNum.Text = "1.0";
                }
            };
            page.Controls.Add(_refreshIntervalNum);
            
            // Interval Buttons
            int btnX = 170 + 110 + 6;
            int btnSize = 24;
            
            var btnIntervalMinus = new Button
            {
                Text = "-",
                Size = new Size(btnSize, btnSize),
                Location = new Point(btnX, y - 3),
                UseVisualStyleBackColor = true
            };
            btnIntervalMinus.MouseDown += (s, e) => StartRepeat(-1);
            btnIntervalMinus.MouseUp += (s, e) => StopRepeat();
            btnIntervalMinus.MouseLeave += (s, e) => StopRepeat();
            page.Controls.Add(btnIntervalMinus);

            var btnIntervalPlus = new Button
            {
                Text = "+",
                Size = new Size(btnSize, btnSize),
                Location = new Point(btnX + btnSize + 4, y - 3),
                UseVisualStyleBackColor = true
            };
            btnIntervalPlus.MouseDown += (s, e) => StartRepeat(1);
            btnIntervalPlus.MouseUp += (s, e) => StopRepeat();
            btnIntervalPlus.MouseLeave += (s, e) => StopRepeat();
            page.Controls.Add(btnIntervalPlus);

            y += 40;


            // Thresholds moved to Colors tab
            
            AddLabel(page, S("SettingsForm_General_FontSize"), x, y);
            _fontSizeCombo = CreateComboBox(page, 170, y - 3, 110);
            _fontSizeCombo.Items.AddRange(FontSizes.Select(s => s.ToString()).Cast<object>().ToArray());
            _fontSizeCombo.SelectedIndexChanged += (s, e) => ApplyFontSizeImmediate();

            int fontButtonsX = 170 + 110 + 6;
            int fontButtonsY = y - 3;
            int fontButtonSize = 24;

            _fontSizeMinusButton = new Button
            {
                Text = "-",
                Size = new Size(fontButtonSize, fontButtonSize),
                Location = new Point(fontButtonsX, fontButtonsY),
                UseVisualStyleBackColor = true
            };
            _fontSizeMinusButton.Click += (s, e) => StepFontSize(-1);
            page.Controls.Add(_fontSizeMinusButton);

            _fontSizePlusButton = new Button
            {
                Text = "+",
                Size = new Size(fontButtonSize, fontButtonSize),
                Location = new Point(fontButtonsX + fontButtonSize + 4, fontButtonsY),
                UseVisualStyleBackColor = true
            };
            _fontSizePlusButton.Click += (s, e) => StepFontSize(1);
            page.Controls.Add(_fontSizePlusButton);
            y += 40;

            // Tray Font Family
            AddLabel(page, S("SettingsForm_General_TrayFont"), x, y);
            _fontFamilyCombo = CreateComboBox(page, 170, y - 3, 220);
            _fontFamilyCombo.DrawMode = DrawMode.OwnerDrawFixed;
            _fontFamilyCombo.DropDownStyle = ComboBoxStyle.DropDown; 
            _fontFamilyCombo.AutoCompleteMode = AutoCompleteMode.None; // Disable standard auto-complete
            _fontFamilyCombo.DropDownWidth = 250; 
            // Room for the sample, which is drawn 2 points larger than the name.
            _fontFamilyCombo.FontChanged += (_, _) => _fontFamilyCombo.ItemHeight = _fontFamilyCombo.Font.Height + Px(5);
            _fontFamilyCombo.ItemHeight = _fontFamilyCombo.Font.Height + Px(5);
            _fontFamilyCombo.MaxDropDownItems = 15; 
            _fontFamilyCombo.DrawItem -= OnDrawComboItem; 
            _fontFamilyCombo.DrawItem += OnDrawFontFamilyItem;
            _fontFamilyCombo.TextUpdate += OnFontFamilyTextUpdate; // Handle typing
            
            // Validate input on leave
            _fontFamilyCombo.Leave += (s, e) => {
                if (!_allFontFamilies.Contains(_fontFamilyCombo.Text, StringComparer.OrdinalIgnoreCase))
                {
                    if (_fontFamilyCombo.Items.Count > 0)
                        _fontFamilyCombo.SelectedIndex = 0; // Or restore prev
                    else
                        _fontFamilyCombo.Text = _settings.TrayFontFamily;
                }
            };
            
            // Populate with system fonts
            var installedFonts = new System.Drawing.Text.InstalledFontCollection();
            _allFontFamilies = installedFonts.Families.Select(f => f.Name).ToList();
            _fontFamilyCombo.Items.AddRange(_allFontFamilies.ToArray());

            // Set current selection
            if (_fontFamilyCombo.Items.Contains(_settings.TrayFontFamily))
            {
                _fontFamilyCombo.SelectedItem = _settings.TrayFontFamily;
            }
            else if (_fontFamilyCombo.Items.Contains("Segoe UI"))
            {
                _fontFamilyCombo.SelectedItem = "Segoe UI";
            }
            else if (_fontFamilyCombo.Items.Count > 0)
            {
                _fontFamilyCombo.SelectedIndex = 0;
            }
            
            y += 40;

            AddLabel(page, S("SettingsForm_General_Theme"), x, y);
            y += 22;

            // Visual 12-theme thumbnail gallery (matches the Widgets style gallery)
            _themeGalleryBorder = new Panel
            {
                Location = new Point(x, y),
                Size = new Size(520, 148),
                Padding = new Padding(1),
            };
            _themeGalleryFlow = new FlowLayoutPanel
            {
                Dock = DockStyle.Fill,
                AutoScroll = true,
                HorizontalScroll = { Enabled = false, Visible = false },
                FlowDirection = FlowDirection.LeftToRight,
                WrapContents = true,
                Padding = new Padding(6, 6, 4, 6),
            };
            _themeGalleryBorder.Controls.Add(_themeGalleryFlow);
            page.Controls.Add(_themeGalleryBorder);

            void FitThemeGallery()
            {
                int availW = Math.Max(Px(260), page.ClientSize.Width - Px(x * 2));
                _themeGalleryBorder.Width = availW;
                if (_mirroredPages.Contains(page))
                    _themeGalleryBorder.Left = page.ClientSize.Width - Px(x) - availW;
                FitCards(_themeCards.Values, availW, 96);
            }
            page.Resize += (_, _) => FitThemeGallery();
            page.Layout += (_, _) => FitThemeGallery();

            foreach (var themeId in Helpers.ThemeHelper.SelectableThemeIds)
            {
                var capturedId = themeId;
                var capturedName = GetLocalizedThemeName(themeId);
                bool hovered = false;

                var card = new BufferedPanel
                {
                    Size = new Size(116, 60),
                    Margin = new Padding(4),
                    Cursor = Cursors.Hand,
                    BackColor = Color.Transparent,
                };
                card.MouseEnter += (_, _) => { hovered = true; card.Invalidate(); };
                card.MouseLeave += (_, _) => { hovered = false; card.Invalidate(); };
                card.Click += (_, _) =>
                {
                    SelectThemeInCombo(capturedId);
                    if (!_isLoadingSettings)
                    {
                        _settings.ThemeMode = capturedId;
                        ApplyTheme();
                        _onSettingsChanged();
                    }
                };
                card.Paint += (s, e) =>
                {
                    var g = e.Graphics;
                    g.SmoothingMode = SmoothingMode.AntiAlias;

                    var activeTheme = Helpers.ThemeHelper.GetTheme(_settings);
                    var previewTheme = Helpers.ThemeHelper.GetThemeById(capturedId);
                    bool selected = string.Equals(_selectedThemeId, capturedId, StringComparison.OrdinalIgnoreCase);

                    var r = new Rectangle(1, 1, card.Width - 3, card.Height - 3);
                    var previewRect = new Rectangle(r.X, r.Y, r.Width, Px(34));
                    var footerRect = new Rectangle(r.X, r.Y + previewRect.Height, r.Width, r.Height - previewRect.Height);

                    // Top visual preview banner
                    if (string.Equals(capturedId, Helpers.ThemeHelper.AutoThemeId, StringComparison.OrdinalIgnoreCase))
                    {
                        // Split Light / Dark preview for Auto
                        using var lightBr = new SolidBrush(Helpers.ThemeHelper.LightTheme.Header);
                        using var darkBr = new SolidBrush(Helpers.ThemeHelper.DarkTheme.Header);
                        g.FillRectangle(lightBr, previewRect.X, previewRect.Y, previewRect.Width / 2, previewRect.Height);
                        g.FillRectangle(darkBr, previewRect.X + previewRect.Width / 2, previewRect.Y, previewRect.Width - (previewRect.Width / 2), previewRect.Height);
                    }
                    else if (previewTheme.HasGradient)
                    {
                        using var grad = new LinearGradientBrush(
                            previewRect,
                            previewTheme.GradientStart!.Value,
                            previewTheme.GradientEnd!.Value,
                            135f);
                        g.FillRectangle(grad, previewRect);
                    }
                    else
                    {
                        using var bg = new SolidBrush(previewTheme.Header);
                        g.FillRectangle(bg, previewRect);
                    }

                    // Mini palette accent dots inside the preview banner
                    var dots = new[] { previewTheme.Accent, previewTheme.TempChart, previewTheme.LoadChart, previewTheme.ClockChart };
                    int dotD = Px(8);
                    int dotGap = Px(5);
                    int totalDotW = dots.Length * dotD + (dots.Length - 1) * dotGap;
                    int dx = previewRect.X + (previewRect.Width - totalDotW) / 2;
                    int dy = previewRect.Y + (previewRect.Height - dotD) / 2;
                    for (int i = 0; i < dots.Length; i++)
                    {
                        using var db = new SolidBrush(dots[i]);
                        g.FillEllipse(db, dx + i * (dotD + dotGap), dy, dotD, dotD);
                    }

                    // Bottom label bar
                    Color footBg = selected
                        ? Color.FromArgb(activeTheme.IsDark ? 55 : 35, activeTheme.Accent)
                        : (hovered ? activeTheme.Selection : activeTheme.Surface);
                    using (var fb = new SolidBrush(footBg))
                        g.FillRectangle(fb, footerRect);

                    TextRenderer.DrawText(
                        g,
                        RtlLayout.InReadingOrder(capturedName),
                        selected ? BoldUiFont : RegularUiFont,
                        footerRect,
                        selected ? activeTheme.Accent : activeTheme.Text,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);

                    // Selection / border frame
                    using var borderPen = new Pen(selected ? activeTheme.Accent : activeTheme.Border, selected ? 2f : 1f);
                    g.DrawRectangle(borderPen, r);
                };

                _themeCards[capturedId] = card;
                _themeGalleryFlow.Controls.Add(card);
            }

            y += 156;

            // Compact side-by-side Tray Text Color swatches
            AddLabel(page, S("SettingsForm_General_TextColorLight"), x, y);
            _lightTextColorBtn = CreateColorButton(page, 170, y - 3, Color.Black);
            string darkText = S("SettingsForm_General_TextColorDark");
            AddLabel(page, darkText, 272, y);
            _darkTextColorBtn = CreateColorButton(page, Math.Max(422, 272 + TextW(darkText) + 4), y - 3, Color.White);
            y += 34;

            AddLabel(page, S("SettingsForm_General_Language"), x, y);
            _languageCombo = CreateComboBox(page, 170, y - 3, 200);
            PopulateLanguageCombo();
            _languageCombo.SelectedIndexChanged += OnLanguageChanged;
            y += 30;

            _languageInfoLabel = new Label
            {
                Text = S("SettingsForm_General_LanguageRestart"),
                Location = new Point(x + 5, y),
                AutoSize = true,
                ForeColor = Color.DimGray
            };
            page.Controls.Add(_languageInfoLabel);
            y += 20;

            _startWithWindowsCheck = new CheckBox
            {
                Text = S("SettingsForm_General_StartWithWindows"),
                Location = new Point(x, y),
                AutoSize = true,
                UseVisualStyleBackColor = true
            };
            page.Controls.Add(_startWithWindowsCheck);
            y += 25;

            _showTrayTempCheck = new CheckBox
            {
                Text = S("SettingsForm_General_ShowTrayTemperature"),
                Location = new Point(x, y),
                AutoSize = true,
                UseVisualStyleBackColor = true
            };
            page.Controls.Add(_showTrayTempCheck);
            y += 34;

            page.Controls.Add(new Label { Text = S("SettingsForm_Backup_Title"), Font = BoldUiFont, Location = new Point(x, y), AutoSize = true });
            y += 24;
            Button AddBackupButton(string text, int left, Action action)
            {
                var button = new Button
                {
                    Text = text,
                    Location = new Point(left, y),
                    Size = new Size(Math.Max(130, TextW(text) + 20), 28),
                    Cursor = Cursors.Hand,
                };
                button.Click += (_, _) => action();
                page.Controls.Add(button);
                return button;
            }
            var saveBackup = AddBackupButton(S("SettingsForm_Backup_Save"), x, SaveBackup);
            AddBackupButton(S("SettingsForm_Backup_Load"), saveBackup.Right + 10, LoadBackup);
            y += 28;
            page.Controls.Add(new Label { Location = new Point(x, y), Size = new Size(1, 14) }); // Space at the end when scrolling.
        }

        private void BuildBenchmarkPanel(Panel page)
        {
            _benchmarkDashboard = new BenchmarkDashboardControl(_settings, _tempService);
            page.Controls.Add(_benchmarkDashboard);
        }

        private void RefreshBenchmarkStatus()
        {
            _benchmarkDashboard?.RefreshStatus();
        }

        private void BuildColorsPanel(Panel page)
        {
            int y = 20;
            int x = 20;

            _useGradientCheck = new CheckBox
            {
                Text = S("SettingsForm_Colors_UseGradients"),
                Location = new Point(x, y),
                AutoSize = true,
                UseVisualStyleBackColor = true
            };
            _useGradientCheck.CheckedChanged += (s, e) => UpdateColorButtonsEnabled();
            page.Controls.Add(_useGradientCheck);
            y += 40;

            const int colWidth = 120;
            int col1 = x;
            int col2 = x + colWidth + 20;
            int col3 = x + (colWidth + 20) * 2;
            int col4 = x + (colWidth + 20) * 3;
            y += 20;

            // === Color Pickers Row ===
            
            // Cool Color
            AddLabel(page, S("SettingsForm_Colors_Cool"), col1, y - 20);
            _coolColorBtn = CreateColorButton(page, col1, y, Color.White);
            _coolColorBtn.Width = 100;

            // Warm Color
            AddLabel(page, S("SettingsForm_Colors_Warm"), col2, y - 20);
            _warmColorBtn = CreateColorButton(page, col2, y, Color.Orange);
            _warmColorBtn.Width = 100;

            // Hot Color
            AddLabel(page, S("SettingsForm_Colors_Hot"), col3, y - 20);
            _hotColorBtn = CreateColorButton(page, col3, y, Color.OrangeRed);
            _hotColorBtn.Width = 100;
            
            // Critical Color
            AddLabel(page, S("SettingsForm_Colors_Critical"), col4, y - 20);
            _criticalColorBtn = CreateColorButton(page, col4, y, Color.Red);
            _criticalColorBtn.Width = 100;

            y += 50;

            // The limit sliders on the Temperature page show the same colors.
            foreach (var button in new[] { _coolColorBtn, _warmColorBtn, _hotColorBtn, _criticalColorBtn })
                button.BackColorChanged += (_, _) => UpdateLimitColors();
        }

        private void UpdateLimitColors()
        {
            foreach (var editor in new[] { _cpuLimits, _gpuLimits })
                editor.SetColors(_coolColorBtn.BackColor, _warmColorBtn.BackColor, _hotColorBtn.BackColor, _criticalColorBtn.BackColor);
        }

        private void BuildTemperaturePanel(Panel page)
        {
            const int x = 20;
            int y = 20;

            if (_openDriverSetup != null)
            {
                page.Controls.Add(new Label { Text = S("Tray_Balloon_SensorTitle"), Font = BoldUiFont, Location = new Point(x, y), AutoSize = true });
                y += 26;
                string setupText = S("Setup_Title") + "...";
                var setupButton = new Button
                {
                    Text = setupText,
                    Location = new Point(x, y),
                    Size = new Size(Math.Max(130, TextW(setupText) + 24), 28),
                    Cursor = Cursors.Hand,
                };
                setupButton.Click += (_, _) => _openDriverSetup();
                page.Controls.Add(setupButton);
                y += 44;
            }

            string unitText = S("SettingsForm_Temp_Unit");
            AddLabel(page, unitText, x, y);
            _temperatureUnitCombo = CreateComboBox(page, Math.Max(170, x + TextW(unitText) + 8), y - 3, 150);
            _temperatureUnitCombo.Items.AddRange(new object[] { "Celsius (°C)", "Fahrenheit (°F)" });
            _temperatureUnitCombo.SelectedIndexChanged += (_, _) =>
            {
                if (_isLoadingSettings) return;
                _settings.UseFahrenheit = _temperatureUnitCombo.SelectedIndex == 1;
                TemperatureFormat.Apply(_settings);
                ShowTemperatureUnit();
                RefreshWidgetPreview();
                _onSettingsChanged();
            };
            y += 42;

            _cpuLimits = new LimitEditor(page, S("SettingsForm_Temp_CpuLimits"), BoldUiFont, x, y);
            y += LimitEditor.Height + 14;
            _gpuLimits = new LimitEditor(page, S("SettingsForm_Temp_GpuLimits"), BoldUiFont, x, y);
            y += LimitEditor.Height + 18;

            page.Controls.Add(new Label { Text = S("SettingsForm_Temp_Alert"), Font = BoldUiFont, Location = new Point(x, y), AutoSize = true });
            y += 26;

            CheckBox AddCheck(string key)
            {
                var box = new CheckBox { Text = S(key), Location = new Point(x, y), AutoSize = true, UseVisualStyleBackColor = true };
                page.Controls.Add(box);
                y += 28;
                return box;
            }

            _alertCheck = AddCheck("SettingsForm_Temp_AlertEnable");
            _alertCheck.CheckedChanged += (_, _) => UpdateAlertInputsEnabled();

            string secondsText = S("SettingsForm_Temp_AlertSeconds");
            AddLabel(page, secondsText, x, y + 3);
            int secondsLeft = x + TextW(secondsText) + 8;
            _alertSecondsNum = CreateNumericUpDown(page, secondsLeft, y + 1, AppSettings.MinAlertSeconds, AppSettings.MaxAlertSeconds);
            _alertSecondsNum.Increment = 5;
            y += 36;

            _alertSoundCheck = AddCheck("SettingsForm_Temp_AlertSound");

            string testText = S("SettingsForm_Temp_AlertTest");
            _alertTestButton = new Button
            {
                Text = testText,
                Location = new Point(x, y + 2),
                Size = new Size(Math.Max(130, TextW(testText) + 24), 28),
                Cursor = Cursors.Hand,
            };
            _alertTestButton.Click += (_, _) => _showTestAlert?.Invoke(_alertSoundCheck.Checked);
            page.Controls.Add(_alertTestButton);
        }

        private void UpdateAlertInputsEnabled()
        {
            _alertSecondsNum.Enabled = _alertSoundCheck.Enabled = _alertCheck.Checked;
            _alertTestButton.Enabled = _alertCheck.Checked && _showTestAlert != null;
        }

        private void ShowTemperatureUnit()
        {
            _cpuLimits.Fahrenheit = _gpuLimits.Fahrenheit = _settings.UseFahrenheit;
            _traySensorsCheckList.Invalidate();
            _logSensorsCheckList.Invalidate();
            _benchmarkDashboard.RefreshStatus();
        }

        /// <summary>
        /// One slider and three number boxes for the limits of a device. The
        /// slider holds the limits in °C; the boxes show them in the chosen unit.
        /// </summary>
        private sealed class LimitEditor
        {
            public const int Height = 128;

            private readonly GradientThresholdSlider _slider;
            private readonly NumericUpDown[] _boxes = new NumericUpDown[3];
            private readonly Label[] _labels = new Label[3];
            private readonly string[] _names = { S("SettingsForm_Colors_WarmAt"), S("SettingsForm_Colors_HotAt"), S("SettingsForm_Colors_CriticalAt") };
            private bool _fahrenheit;
            private bool _updating;

            public LimitEditor(Panel page, string title, Font titleFont, int x, int y)
            {
                page.Controls.Add(new Label { Text = title, Font = titleFont, Location = new Point(x, y), AutoSize = true });
                _slider = new GradientThresholdSlider { Location = new Point(x, y + 22), Size = new Size(500, 36) };
                page.Controls.Add(_slider);
                for (int i = 0; i < 3; i++)
                {
                    int index = i, left = x + i * 170;
                    _labels[i] = new Label { Location = new Point(left, y + 66), AutoSize = true };
                    page.Controls.Add(_labels[i]);
                    _boxes[i] = new NumericUpDown { Location = new Point(left, y + 90), Width = 90 };
                    _boxes[i].ValueChanged += (_, _) => OnBoxChanged(index);
                    page.Controls.Add(_boxes[i]);
                }
                _slider.ThresholdsChanged += (_, _) => ShowLimits();
                ShowLimits();
            }

            public TemperatureLimits Limits
            {
                get => _slider.Limits;
                set => _slider.SetLimits(value);
            }

            public bool Fahrenheit
            {
                set { _fahrenheit = value; ShowLimits(); }
            }

            public void SetColors(Color cool, Color warm, Color hot, Color critical)
            {
                (_slider.CoolColor, _slider.WarmColor, _slider.HotColor, _slider.CriticalColor) = (cool, warm, hot, critical);
                _slider.Invalidate();
            }

            private void ShowLimits()
            {
                _updating = true;
                var limits = new[] { Limits.Warm, Limits.Hot, Limits.Critical };
                string unit = _fahrenheit ? "°F" : TemperatureFormat.CelsiusUnit;
                for (int i = 0; i < 3; i++)
                {
                    decimal Shown(double celsius) => (decimal)Math.Round(TemperatureFormat.Convert(celsius, _fahrenheit));
                    decimal value = Shown(limits[i]);
                    // Set the range around the value first, so neither rejects the other.
                    _boxes[i].Minimum = Math.Min(value, Shown(AppSettings.MinThreshold));
                    _boxes[i].Maximum = Math.Max(value, Shown(AppSettings.MaxThreshold));
                    _boxes[i].Value = value;
                    _labels[i].Text = RtlLayout.InReadingOrder($"{_names[i]} ({unit})");
                }
                _updating = false;
            }

            private void OnBoxChanged(int index)
            {
                if (_updating) return;
                double celsius = TemperatureFormat.ToCelsius((double)_boxes[index].Value, _fahrenheit);
                var limits = Limits;
                Limits = index switch
                {
                    0 => limits with { Warm = celsius },
                    1 => limits with { Hot = celsius },
                    _ => limits with { Critical = celsius },
                };
            }
        }

        private void BuildTrayPanel(Panel page)
        {
            var label = new Label
            {
                Text = S("SettingsForm_Tray_Title"),
                Location = new Point(10, 10),
                AutoSize = true
            };
            page.Controls.Add(label);

            _traySensorsCheckList = new CheckedListBox
            {
                Location = new Point(10, 35),
                Size = new Size(540, 405),
                CheckOnClick = true
            };
            page.Controls.Add(_traySensorsCheckList);
        }

        /// <summary>
        /// Sizes 4 cards evenly across a gallery (minus padding and the vertical
        /// scrollbar) so there's no dead gap at the end of a row.
        /// </summary>
        private void FitCards(IEnumerable<Panel> cards, int galleryWidth, int minWidth)
        {
            int innerW = galleryWidth - 2 - SystemInformation.GetVerticalScrollBarWidthForDpi(DeviceDpi) - Px(16);
            int cardW = Math.Clamp((innerW - (4 * Px(8))) / 4, Px(minWidth), Px(148));
            foreach (var card in cards)
                card.Width = cardW;
        }

        private void SelectWidgetStyle(string styleId, bool notifyLive)
        {
            _selectedWidgetStyleId = DesktopWidgetForm.ParseStyle(styleId).ToString();
            foreach (var card in _styleCards.Values)
                card.Invalidate();

            if (notifyLive && !_isLoadingSettings)
            {
                _settings.WidgetStyle = _selectedWidgetStyleId;
                _onSettingsChanged();
            }
        }

        private void BuildWidgetsPanel(Panel page)
        {
            page.AutoScroll = false;
            page.HorizontalScroll.Enabled = false;
            page.HorizontalScroll.Visible = false;
            page.HorizontalScroll.Maximum = 0;
            page.AutoScroll = true;
            int x = 16;
            int y = 12;

            const int rightEdge = 540; // usable width of the page at its default size

            var title = new Label
            {
                Text = S("Widget_Desktop"),
                Font = BoldUiFont,
                Location = new Point(x, y),
                AutoSize = true,
            };
            page.Controls.Add(title);

            string cpuText = S("Widget_Cpu"), gpuText = S("Widget_Gpu"), costText = S("Widget_SessionCost");
            string ramText = S("Widget_Ram"), networkText = S("Widget_Network"), diskText = S("Widget_Disk");
            int firstCol = Math.Max(CheckW(cpuText), CheckW(ramText)) + 8;
            int secondCol = Math.Max(CheckW(gpuText), CheckW(networkText)) + 8;
            int col1 = Math.Max(165, x + TextW(title.Text, BoldUiFont) + 12);
            int col2 = Math.Max(275, col1 + firstCol);
            int col3 = Math.Max(385, col2 + secondCol);
            if (col3 + Math.Max(CheckW(costText), CheckW(diskText)) > rightEdge)
            {
                // Longer names: give the heading a line of its own.
                y += 24;
                col1 = x;
                col2 = Math.Max(180, col1 + firstCol);
                col3 = Math.Max(345, col2 + secondCol);
            }

            CheckBox AddCheck(string text, int left, int top)
            {
                var box = new CheckBox
                {
                    Text = text.Replace("&", "&&"),
                    Location = new Point(left, top),
                    AutoSize = true,
                    UseVisualStyleBackColor = true,
                };
                page.Controls.Add(box);
                return box;
            }

            _chkShowCpuWidget = AddCheck(cpuText, col1, y - 1);
            _chkShowGpuWidget = AddCheck(gpuText, col2, y - 1);
            _chkShowCostWidget = AddCheck(costText, col3, y - 1);
            y += 24;
            _chkShowRamWidget = AddCheck(ramText, col1, y - 1);
            _chkShowNetworkWidget = AddCheck(networkText, col2, y - 1);
            _chkShowDiskWidget = AddCheck(diskText, col3, y - 1);
            y += 26;

            var styleHeading = new Label
            {
                Text = S("SettingsForm_Widgets_ChooseStyle"),
                Location = new Point(x, y),
                AutoSize = true,
            };
            page.Controls.Add(styleHeading);
            y += 20;

            // Scrollable visual thumbnail gallery showing all 15 widget styles
            _styleGalleryBorder = new Panel
            {
                Location = new Point(x, y),
                Size = new Size(520, 192),
                Padding = new Padding(1),
            };
            _styleGalleryFlow = new FlowLayoutPanel
            {
                Dock = DockStyle.Fill,
                AutoScroll = true,
                HorizontalScroll = { Enabled = false, Visible = false },
                FlowDirection = FlowDirection.LeftToRight,
                WrapContents = true,
                Padding = new Padding(6, 6, 4, 6),
            };
            _styleGalleryBorder.Controls.Add(_styleGalleryFlow);
            page.Controls.Add(_styleGalleryBorder);

            void FitStyleGallery()
            {
                int availW = Math.Max(Px(260), page.ClientSize.Width - Px(x * 2));
                _styleGalleryBorder.Width = availW;
                if (_mirroredPages.Contains(page))
                    _styleGalleryBorder.Left = page.ClientSize.Width - Px(x) - availW;
                if (_monitorListPanel != null)
                    _monitorListPanel.MaximumSize = new Size(availW, 0);
                FitCards(_styleCards.Values, availW, 104);
            }
            page.Resize += (_, _) => FitStyleGallery();
            page.Layout += (_, _) => FitStyleGallery();

            foreach (var (_, id) in DesktopWidgetForm.StyleCatalog)
            {
                var capturedId = id;
                var capturedLabel = S("Widget_Style_" + id);
                bool hovered = false;

                var card = new BufferedPanel
                {
                    Size = new Size(116, 100),
                    Margin = new Padding(4),
                    Cursor = Cursors.Hand,
                    BackColor = Color.Transparent,
                };
                card.MouseEnter += (_, _) => { hovered = true; card.Invalidate(); };
                card.MouseLeave += (_, _) => { hovered = false; card.Invalidate(); };
                card.Click += (_, _) => SelectWidgetStyle(capturedId, notifyLive: true);
                card.Paint += (s, e) =>
                {
                    var g = e.Graphics;
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    g.InterpolationMode = InterpolationMode.HighQualityBicubic;

                    var theme = Helpers.ThemeHelper.GetTheme(_settings);
                    bool selected = string.Equals(_selectedWidgetStyleId, capturedId, StringComparison.OrdinalIgnoreCase);

                    var r = new Rectangle(1, 1, card.Width - 3, card.Height - 3);
                    Color bgCol = selected
                        ? Color.FromArgb(theme.IsDark ? 55 : 35, theme.Accent)
                        : (hovered ? theme.Selection : theme.Surface);
                    using (var bg = new SolidBrush(bgCol))
                        g.FillRectangle(bg, r);

                    // Miniature widget thumbnail
                    if (_styleThumbnails.TryGetValue(capturedId, out var thumb))
                    {
                        float availW = card.Width - Px(16);
                        float availH = card.Height - Px(30);
                        float scale = Math.Min(availW / thumb.Width, availH / thumb.Height);
                        int dw = Math.Max(1, (int)Math.Round(thumb.Width * scale));
                        int dh = Math.Max(1, (int)Math.Round(thumb.Height * scale));
                        int dx = (card.Width - dw) / 2;
                        int dy = Px(6) + (int)Math.Round((availH - dh) / 2f);
                        g.DrawImage(thumb, new Rectangle(dx, dy, dw, dh));
                    }

                    // Style label at bottom
                    var labelRect = new Rectangle(Px(4), card.Height - Px(22), card.Width - Px(8), Px(18));
                    TextRenderer.DrawText(
                        g,
                        RtlLayout.InReadingOrder(capturedLabel),
                        selected ? BoldUiFont : RegularUiFont,
                        labelRect,
                        selected ? theme.Accent : theme.Text,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);

                    // Selection / hover border
                    using var borderPen = new Pen(selected ? theme.Accent : theme.Border, selected ? 2f : 1f);
                    g.DrawRectangle(borderPen, r);
                };

                _styleCards[capturedId] = card;
                _styleGalleryFlow.Controls.Add(card);
            }

            y += 202;

            // Opacity + Reset Positions row, then the size row
            string opacityText = S("SettingsForm_Widgets_Opacity"), scaleText = S("SettingsForm_Widgets_Scale");
            int sliderLeft = Math.Max(84, x + Math.Max(TextW(opacityText), TextW(scaleText)) + 4);
            string resetText = S("SettingsForm_Widgets_ResetPositions");
            int resetWidth = Math.Clamp(TextW(resetText) + 16, 134, 190);
            AddLabel(page, opacityText, x, y + 3);
            _widgetOpacityTrack = new ThemedSlider(() => Helpers.ThemeHelper.GetTheme(_settings))
            {
                Location = new Point(sliderLeft, y - 2),
                Size = new Size(276 - sliderLeft, 28),
                Minimum = 50,
                Maximum = 100,
                Value = 94,
            };
            _widgetOpacityValueLabel = new Label
            {
                Text = "94%",
                Location = new Point(284, y + 3),
                AutoSize = true,
            };
            _widgetOpacityTrack.ValueChanged += (_, _) =>
            {
                _widgetOpacityValueLabel.Text = $"{_widgetOpacityTrack.Value}%";
                if (!_isLoadingSettings)
                {
                    _settings.WidgetOpacity = _widgetOpacityTrack.Value / 100.0;
                    _onSettingsChanged();
                }
            };
            page.Controls.Add(_widgetOpacityTrack);
            page.Controls.Add(_widgetOpacityValueLabel);

            _btnResetWidgetPos = new Button
            {
                Text = resetText,
                Location = new Point(Math.Min(372, rightEdge - resetWidth), y - 2),
                Size = new Size(resetWidth, 28),
                Cursor = Cursors.Hand,
            };
            _btnResetWidgetPos.Click += (_, _) =>
            {
                _settings.CpuWidgetX = null;
                _settings.CpuWidgetY = null;
                _settings.GpuWidgetX = null;
                _settings.GpuWidgetY = null;
                _settings.CostWidgetX = null;
                _settings.CostWidgetY = null;
                _settings.RamWidgetX = null;
                _settings.RamWidgetY = null;
                _settings.NetworkWidgetX = null;
                _settings.NetworkWidgetY = null;
                _settings.DiskWidgetX = null;
                _settings.DiskWidgetY = null;
                _settings.Save();
                _onSettingsChanged();
            };
            page.Controls.Add(_btnResetWidgetPos);
            y += 30;

            AddLabel(page, scaleText, x, y + 3);
            _widgetScaleTrack = new ThemedSlider(() => Helpers.ThemeHelper.GetTheme(_settings))
            {
                Location = new Point(sliderLeft, y - 2),
                Size = new Size(276 - sliderLeft, 28),
                Minimum = AppSettings.MinWidgetScale,
                Maximum = AppSettings.MaxWidgetScale,
                Step = 5,
                Value = 100,
            };
            _widgetScaleValueLabel = new Label
            {
                Text = "100%",
                Location = new Point(284, y + 3),
                AutoSize = true,
            };
            _widgetScaleTrack.ValueChanged += (_, _) =>
            {
                _widgetScaleValueLabel.Text = $"{_widgetScaleTrack.Value}%";
                if (!_isLoadingSettings)
                {
                    _settings.WidgetScalePercent = _widgetScaleTrack.Value;
                    _onSettingsChanged();
                }
            };
            page.Controls.Add(_widgetScaleTrack);
            page.Controls.Add(_widgetScaleValueLabel);
            y += 34;

            // Compact 2x2 behavior checkboxes
            string topMostText = S("Widget_AlwaysOnTop"), lockText = S("SettingsForm_Widgets_Lock");
            string animationText = S("SettingsForm_Widgets_Animations"), autoHideText = S("SettingsForm_Widgets_AutoHide");
            int behaviorCol = Math.Max(250, x + Math.Max(CheckW(topMostText), CheckW(animationText)) + 8);
            bool twoColumns = behaviorCol + Math.Max(CheckW(lockText), CheckW(autoHideText)) <= rightEdge;
            if (!twoColumns) behaviorCol = x;

            _chkWidgetTopMost = AddCheck(topMostText, x, y);
            if (!twoColumns) y += 24;
            _chkWidgetLocked = AddCheck(lockText, behaviorCol, y);
            y += 24;
            _chkWidgetAnimations = AddCheck(animationText, x, y);
            if (!twoColumns) y += 24;
            _chkPauseInFullscreen = AddCheck(autoHideText, behaviorCol, y);
            y += 24;
            _chkClickThrough = AddCheck(S("Widget_ClickThrough"), x, y);
            y += 22;
            y += AddNote(S("SettingsForm_Widgets_ClickThroughHint"), y).Height + 10;

            // Shortcut that hides or shows all widgets
            string hotkeyText = S("SettingsForm_Widgets_Hotkey"), clearText = S("SettingsForm_Widgets_HotkeyClear");
            const int hotkeyWidth = 150;
            int clearWidth = Math.Max(70, TextW(clearText) + 16);
            int hotkeyLeft = x + TextW(hotkeyText) + 8;
            if (hotkeyLeft + hotkeyWidth + 8 + clearWidth > rightEdge)
            {
                AddLabel(page, hotkeyText, x, y);
                y += 24;
                hotkeyLeft = x;
            }
            else
            {
                AddLabel(page, hotkeyText, x, y + 4);
            }
            _hotkeyBox = new HotkeyBox { Location = new Point(hotkeyLeft, y), Width = hotkeyWidth };
            _hotkeyBox.Captured += OnHotkeyCaptured;
            _hotkeyBox.Cleared += () => SetHotkey(null, null);
            page.Controls.Add(_hotkeyBox);
            var clearButton = new Button
            {
                Text = clearText,
                Location = new Point(hotkeyLeft + hotkeyWidth + 8, y - 2),
                Size = new Size(clearWidth, 28),
                Cursor = Cursors.Hand,
            };
            clearButton.Click += (_, _) => SetHotkey(null, null);
            page.Controls.Add(clearButton);
            y += 30;
            _hotkeyMessage = AddNote(S("Hotkey_NotAllowed"), y); // The longest message, for the height.
            y += _hotkeyMessage.Height + 10;

            Label AddNote(string text, int top)
            {
                var note = new Label
                {
                    Text = text,
                    Location = new Point(x, top),
                };
                page.Controls.Add(note);
                note.Size = new Size(rightEdge - x, WithSpareHeight(note.GetPreferredSize(new Size(Px(rightEdge - x), 0)).Height));
                return note;
            }

            // Session Cost / Power estimation settings
            var costHeading = new Label
            {
                Text = S("SettingsForm_Widgets_CostSettings"),
                Font = BoldUiFont,
                Location = new Point(x, y),
                AutoSize = true,
            };
            page.Controls.Add(costHeading);
            y += 24;

            string rateText = S("SettingsForm_Widgets_Rate"), currencyText = S("SettingsForm_Widgets_Currency");
            string overheadText = S("SettingsForm_Widgets_Overhead"), psuText = S("SettingsForm_Widgets_Psu");
            int rateLeft = Math.Max(x + 80, x + TextW(rateText) + 2);
            int currencyLabelLeft = rateLeft + 70;
            int currencyLeft = currencyLabelLeft + Math.Max(62, TextW(currencyText) + 2);
            int overheadLabelLeft = currencyLeft + 96 + 12;
            int overheadLeft = overheadLabelLeft + Math.Max(96, TextW(overheadText) + 2);
            int psuLeft = x + Math.Max(102, TextW(psuText) + 4);
            bool overheadOnFirstRow = overheadLeft + 66 <= rightEdge;
            int overheadY = y;
            if (!overheadOnFirstRow)
            {
                overheadY = y + 34;
                overheadLabelLeft = psuLeft + 196 + 12;
                overheadLeft = overheadLabelLeft + TextW(overheadText) + 2;
                if (overheadLeft + 66 > rightEdge)
                {
                    overheadY = y + 68;
                    overheadLabelLeft = x;
                    overheadLeft = psuLeft;
                }
            }

            AddLabel(page, rateText, x, y + 4);
            _txtElectricityRate = new TextBox
            {
                Location = new Point(rateLeft, y + 1),
                Width = 60,
                Text = "0.15",
            };
            page.Controls.Add(_txtElectricityRate);

            AddLabel(page, currencyText, currencyLabelLeft, y + 4);
            _cmbCurrency = CreateComboBox(page, currencyLeft, y, 96);
            _cmbCurrency.DropDownWidth = 148;
            _cmbCurrency.MaxDropDownItems = 12;
            foreach (var cur in CurrencyOptions)
                _cmbCurrency.Items.Add(cur);

            AddLabel(page, overheadText, overheadLabelLeft, overheadY + 4);
            _numSystemOverhead = new NumericUpDown
            {
                Location = new Point(overheadLeft, overheadY + 1),
                Width = 66,
                Minimum = 0,
                Maximum = 300,
                Increment = 5,
                Value = 40,
            };
            page.Controls.Add(_numSystemOverhead);
            y += 34;

            AddLabel(page, psuText, x, y + 4);
            _cmbPsuEfficiency = CreateComboBox(page, psuLeft, y, 196);
            foreach (var preset in PsuEfficiencyPresets)
                _cmbPsuEfficiency.Items.Add(preset.Label);
            y = Math.Max(y, overheadY) + 34;

            // Monitors plug into the wall directly, so they are added on top of the PSU estimate.
            // One row per connected monitor; rows are (re)built by RefreshMonitorRows.
            string monitorsText = S("SettingsForm_Widgets_Monitors");
            AddLabel(page, monitorsText, x, y + 4);
            _btnRefreshMonitors = new Button
            {
                Text = S("SettingsForm_Widgets_Refresh"),
                Location = new Point(x + Math.Max(102, TextW(monitorsText) + 4), y),
                Size = new Size(MonitorRefreshButtonWidth, 26),
                Cursor = Cursors.Hand,
            };
            _btnRefreshMonitors.Click += (_, _) => RefreshMonitorRows(Helpers.MonitorInfoProvider.Refresh());
            page.Controls.Add(_btnRefreshMonitors);
            y += 32;

            _monitorListPanel = new Panel
            {
                Location = new Point(x, y),
                Size = new Size(490, 0),
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                Padding = new Padding(0, 0, 0, 12),
            };
            page.Controls.Add(_monitorListPanel);
        }

        private const int MonitorRefreshButtonWidth = 104;

        /// <summary>
        /// Rebuilds the per-monitor rows for the connected monitors. Values being
        /// edited are kept for monitors that are still connected; monitors seen
        /// for the first time get a default entry (enabled, typical watts).
        /// </summary>
        private void RefreshMonitorRows(IReadOnlyList<Helpers.ConnectedMonitor> monitors)
        {
            var edited = _monitorRows.ToDictionary(
                r => r.Monitor.Id,
                r => (Enabled: r.Enabled.Checked, Watts: (int)r.Watts.Value),
                StringComparer.OrdinalIgnoreCase);
            _monitorRows.Clear();

            EnsureMonitorEntries(monitors);
            var saved = (_settings.Monitors ?? new List<MonitorPowerEntry>())
                .GroupBy(m => m.Id, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);

            // Controls created after the form's DPI scaling must be scaled by hand.
            float scale = DeviceDpi / 96f;

            var rows = new Panel
            {
                Location = Point.Empty,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
            };

            var dimLabels = new List<Label>();
            int y = 1;
            if (monitors.Count == 0)
            {
                var none = new Label { Text = S("SettingsForm_Widgets_NoMonitors"), Location = new Point(0, y + 4), AutoSize = true };
                rows.Controls.Add(none);
                dimLabels.Add(none);
                y += 28;
            }

            foreach (var monitor in monitors)
            {
                bool enabled = true;
                int watts = Helpers.MonitorInfoProvider.GetDefaultWatts(monitor.Width, monitor.Height);
                if (edited.TryGetValue(monitor.Id, out var e))
                {
                    enabled = e.Enabled;
                    watts = e.Watts;
                }
                else if (saved.TryGetValue(monitor.Id, out var entry))
                {
                    enabled = entry.Enabled;
                    watts = entry.Watts;
                }

                var chk = new CheckBox
                {
                    Text = RtlLayout.InReadingOrder(monitor.Width > 0 && monitor.Height > 0
                        ? $"{monitor.Name} ({monitor.Width}\u00D7{monitor.Height})"
                        : monitor.Name),
                    Location = new Point(0, y + 2),
                    Size = new Size(292, 24),
                    AutoEllipsis = true,
                    Checked = enabled,
                    UseVisualStyleBackColor = true,
                };
                rows.Controls.Add(chk);

                var num = new NumericUpDown
                {
                    Location = new Point(300, y + 1),
                    Width = 68,
                    Minimum = 0,
                    Maximum = 300,
                    Increment = 5,
                    Value = Math.Clamp(watts, 0, 300),
                    Enabled = enabled,
                };
                rows.Controls.Add(num);
                chk.CheckedChanged += (_, _) => num.Enabled = chk.Checked;

                var unit = new Label { Text = "W", Location = new Point(374, y + 4), AutoSize = true };
                rows.Controls.Add(unit);

                _monitorRows.Add(new MonitorRow(monitor, chk, num));
                y += 34;
            }

            var hint = new Label
            {
                Text = S("SettingsForm_Widgets_MonitorHint"),
                Location = new Point(0, y),
                AutoSize = true,
                MaximumSize = new Size(520, 0),
            };
            rows.Controls.Add(hint);
            dimLabels.Add(hint);

            WrapModernInputs(rows);
            if (Math.Abs(scale - 1f) > 0.01f)
                rows.Scale(new SizeF(scale, scale));

            _monitorListPanel.SuspendLayout();
            foreach (Control old in _monitorListPanel.Controls.Cast<Control>().ToList())
            {
                _monitorListPanel.Controls.Remove(old);
                old.Dispose();
            }
            _monitorListPanel.Controls.Add(rows);
            if (LocalizationService.IsRightToLeft)
            {
                // Fixed size first: an auto-sized panel measures its children from the left.
                var size = rows.PreferredSize;
                rows.AutoSize = false;
                rows.Size = size;
                RtlLayout.MirrorChildren(rows);
                rows.Tag = RtlLayout.MirroredTag;
            }
            _monitorListPanel.ResumeLayout(true);

            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            UpdateControlTheme(rows, theme.Surface, theme.Text, theme.Border);
            foreach (var label in dimLabels)
                label.ForeColor = theme.DimText;
        }

        /// <summary>
        /// Adds a default entry (enabled, typical watts) for each connected monitor
        /// that has none yet, so it is counted from now on.
        /// </summary>
        private void EnsureMonitorEntries(IReadOnlyList<Helpers.ConnectedMonitor> monitors)
        {
            var current = _settings.Monitors ?? new List<MonitorPowerEntry>();
            var missing = monitors
                .Where(m => !current.Any(e => string.Equals(e.Id, m.Id, StringComparison.OrdinalIgnoreCase)))
                .ToList();
            if (missing.Count == 0 && _settings.Monitors != null) return;

            // Replace the list instead of mutating it: the power tracker reads it from another thread.
            var updated = new List<MonitorPowerEntry>(current);
            foreach (var m in missing)
            {
                updated.Add(new MonitorPowerEntry
                {
                    Id = m.Id,
                    Name = m.Name,
                    Enabled = true,
                    Watts = Helpers.MonitorInfoProvider.GetDefaultWatts(m.Width, m.Height),
                });
            }
            _settings.Monitors = updated;
        }

        private void ApplyMonitorRowsToSettings()
        {
            var updated = new List<MonitorPowerEntry>();
            foreach (var entry in _settings.Monitors ?? new List<MonitorPowerEntry>())
            {
                updated.Add(new MonitorPowerEntry { Id = entry.Id, Name = entry.Name, Enabled = entry.Enabled, Watts = entry.Watts });
            }

            foreach (var row in _monitorRows)
            {
                var target = updated.FirstOrDefault(e => string.Equals(e.Id, row.Monitor.Id, StringComparison.OrdinalIgnoreCase));
                if (target == null)
                {
                    target = new MonitorPowerEntry { Id = row.Monitor.Id };
                    updated.Add(target);
                }
                target.Name = row.Monitor.Name;
                target.Enabled = row.Enabled.Checked;
                target.Watts = (int)row.Watts.Value;
            }

            // Disconnected monitors keep their entries; they are just not shown or counted.
            _settings.Monitors = updated;
        }

        private void SelectClosestPsuEfficiencyPreset(int percent)
        {
            int bestIdx = 3; // Default 80+ Platinum (91%)
            int bestDiff = int.MaxValue;
            for (int i = 0; i < PsuEfficiencyPresets.Length; i++)
            {
                int diff = Math.Abs(PsuEfficiencyPresets[i].Percent - percent);
                if (diff < bestDiff)
                {
                    bestDiff = diff;
                    bestIdx = i;
                }
            }
            _cmbPsuEfficiency.SelectedIndex = bestIdx;
        }

        private void ApplyCostWidgetInputsToSettings()
        {
            string rawRate = (_txtElectricityRate.Text ?? string.Empty).Trim().Replace(',', '.');
            if (double.TryParse(rawRate, NumberStyles.Float, CultureInfo.InvariantCulture, out double parsedRate) && parsedRate > 0)
            {
                _settings.ElectricityRatePerKwh = Math.Clamp(parsedRate, 0.0001, 1000.0);
            }

            if (_cmbCurrency.SelectedItem is CurrencyOption curOpt && !string.IsNullOrWhiteSpace(curOpt.Symbol))
                _settings.CurrencySymbol = curOpt.Symbol.Trim();
            else if (_cmbCurrency.SelectedItem is string sym && !string.IsNullOrWhiteSpace(sym))
                _settings.CurrencySymbol = sym.Trim();

            int psuIdx = _cmbPsuEfficiency.SelectedIndex;
            if (psuIdx >= 0 && psuIdx < PsuEfficiencyPresets.Length)
                _settings.PsuEfficiencyPercent = PsuEfficiencyPresets[psuIdx].Percent;

            _settings.BaseSystemOverheadWatts = (int)_numSystemOverhead.Value;
            ApplyMonitorRowsToSettings();
        }

        private void BuildLoggingPanel(Panel page)
        {
            int y = 20;
            int x = 20;

            _chkEnableLogging = new CheckBox
            {
                Text = S("SettingsForm_Logging_Enable"),
                Location = new Point(x, y),
                AutoSize = true,
                UseVisualStyleBackColor = true
            };
            page.Controls.Add(_chkEnableLogging);
            y += 40;

            AddLabel(page, S("SettingsForm_Logging_LogPath"), x, y);
            y += 25;
            _txtLogPath = new TextBox
            {
                Location = new Point(x, y),
                Width = 440,
                BorderStyle = BorderStyle.Fixed3D,
                RightToLeft = RightToLeft.No, // a path always reads left to right
            };
            page.Controls.Add(_txtLogPath);

            _btnBrowseLog = new Button
            {
                Text = "...",
                Location = new Point(x + 450, y - 2),
                Size = new Size(40, 24),
                UseVisualStyleBackColor = true
            };
            _btnBrowseLog.Click += (s, e) => 
            {
                using var dlg = new SaveFileDialog { Filter = S("SettingsForm_Logging_BrowseFilter") };
                if (dlg.ShowDialog() == DialogResult.OK)
                    _txtLogPath.Text = dlg.FileName;
            };
            page.Controls.Add(_btnBrowseLog);
            y += 40;

            AddLabel(page, S("SettingsForm_Logging_Interval"), x, y);
            _numLogInterval = CreateNumericUpDown(page, 150, y - 3, 1, 3600);
            y += 35;

            AddLabel(page, S("SettingsForm_Logging_Format"), x, y);
            _cmbLogFormat = CreateComboBox(page, 150, y - 3, 100);
            _cmbLogFormat.Items.AddRange(new object[]
            {
                S("SettingsForm_Logging_Format_Csv"),
                S("SettingsForm_Logging_Format_Json"),
                S("SettingsForm_Logging_Format_Txt")
            });
            y += 40;

            // Stats
            var grpStats = new GroupBox
            {
                Text = S("SettingsForm_Logging_Stats"),
                Location = new Point(x, y),
                Size = new Size(340, 50)
            };
            int statLeft = 10;
            CheckBox AddStat(string key)
            {
                var box = new CheckBox { Text = S(key), Location = new Point(statLeft, 20), UseVisualStyleBackColor = true };
                box.Size = new Size(CheckW(box.Text), 24);
                statLeft += Math.Max(60, box.Width + 8);
                return box;
            }
            _chkLogAvg = AddStat("SettingsForm_Logging_Stats_Avg");
            _chkLogMin = AddStat("SettingsForm_Logging_Stats_Min");
            _chkLogMax = AddStat("SettingsForm_Logging_Stats_Max");
            grpStats.Width = Math.Max(grpStats.Width, statLeft);
            grpStats.Controls.Add(_chkLogAvg);
            grpStats.Controls.Add(_chkLogMin);
            grpStats.Controls.Add(_chkLogMax);
            page.Controls.Add(grpStats);
            y += 60;

            // Sensors
            AddLabel(page, S("SettingsForm_Logging_SelectSensors"), x, y);
            
            var chkSelectAll = new CheckBox 
            { 
                Text = S("SettingsForm_SelectAll"), 
                Location = new Point(Math.Min(x + 400, 560 - CheckW(S("SettingsForm_SelectAll"))), y - 2),
                AutoSize = true,
                UseVisualStyleBackColor = true
            };
            page.Controls.Add(chkSelectAll);

            y += 25;
            _logSensorsCheckList = new CheckedListBox
            {
                Location = new Point(x, y),
                Size = new Size(540, 120),
                CheckOnClick = true
            };
            page.Controls.Add(_logSensorsCheckList);

            chkSelectAll.CheckedChanged += (s, e) =>
            {
                for (int i = 0; i < _logSensorsCheckList.Items.Count; i++)
                    _logSensorsCheckList.SetItemChecked(i, chkSelectAll.Checked);
            };
        }

        private void AddLabel(Panel page, string text, int x, int y)
        {
            var label = new Label { Text = text, Location = new Point(x, y), AutoSize = true };
            page.Controls.Add(label);
        }

        private sealed class ThemedComboBox : ComboBox
        {
            private readonly Func<Helpers.AppTheme> _getTheme;
            private const int WM_PAINT = 0x000F;

            public ThemedComboBox(Func<Helpers.AppTheme> getTheme)
            {
                _getTheme = getTheme;
            }

            protected override void WndProc(ref Message m)
            {
                base.WndProc(ref m);
                if (m.Msg == WM_PAINT)
                {
                    var theme = _getTheme();
                    using var g = Graphics.FromHwnd(Handle);
                    g.SmoothingMode = SmoothingMode.AntiAlias;

                    int dropW = SystemInformation.GetVerticalScrollBarWidthForDpi(DeviceDpi) + 2;
                    var arrowRect = new Rectangle(RightToLeft == RightToLeft.Yes ? 1 : Width - dropW - 1, 1, dropW, Height - 2);
                    using (var bg = new SolidBrush(theme.Surface))
                        g.FillRectangle(bg, arrowRect);

                    // Overpaint any bright Win32 inner border frame
                    using (var innerPen = new Pen(theme.Surface, 2f))
                        g.DrawRectangle(innerPen, 1, 1, Width - 3, Height - 3);

                    // Crisp 1px themed border (+ accent underline when focused)
                    Color borderColor = Focused ? theme.Accent : theme.Border;
                    using (var borderPen = new Pen(borderColor, 1f))
                        g.DrawRectangle(borderPen, 0, 0, Width - 1, Height - 1);

                    if (Focused)
                    {
                        using var accentBrush = new SolidBrush(theme.Accent);
                        g.FillRectangle(accentBrush, 1, Height - 2, Width - 2, 2);
                    }

                    // Crisp modern chevron
                    float cx = arrowRect.X + (arrowRect.Width / 2f);
                    float cy = Height / 2f;
                    float k = DeviceDpi / 96f;
                    using var chevPen = new Pen(Focused ? theme.Accent : theme.DimText, 1.5f * k)
                    {
                        StartCap = LineCap.Round,
                        EndCap = LineCap.Round,
                        LineJoin = LineJoin.Round,
                    };
                    g.DrawLines(chevPen, new[]
                    {
                        new PointF(cx - 3.5f * k, cy - 1.5f * k),
                        new PointF(cx, cy + 2f * k),
                        new PointF(cx + 3.5f * k, cy - 1.5f * k),
                    });
                }
            }
        }

        private ComboBox CreateComboBox(Panel parent, int x, int y, int width)
        {
            var cmb = new ThemedComboBox(() => Helpers.ThemeHelper.GetTheme(_settings))
            {
                Location = new Point(x, y),
                Width = width,
                DropDownStyle = ComboBoxStyle.DropDownList,
                FlatStyle = FlatStyle.Flat,
                DrawMode = DrawMode.OwnerDrawFixed // Enable custom drawing for all themes
            };
            cmb.DrawItem += OnDrawComboItem; // Handler for painting
            parent.Controls.Add(cmb);
            return cmb;
        }

        private void OnDrawComboItem(object? sender, DrawItemEventArgs e)
        {
            if (sender is not ComboBox cmb) return;
            if (e.Index < 0) return;

            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            Color backColor = theme.Surface;
            Color textColor = theme.Text;

            if ((e.State & DrawItemState.Selected) == DrawItemState.Selected)
            {
                backColor = theme.Selection;
                textColor = theme.Text;
            }

            using (var brush = new SolidBrush(backColor))
                e.Graphics.FillRectangle(brush, e.Bounds);

            string text = RtlLayout.InReadingOrder(cmb.Items[e.Index]?.ToString() ?? "");
            var textBounds = new Rectangle(e.Bounds.X + Px(4), e.Bounds.Y, Math.Max(1, e.Bounds.Width - Px(8)), e.Bounds.Height);
            var align = LocalizationService.IsRightToLeft ? TextFormatFlags.Right | TextFormatFlags.RightToLeft : TextFormatFlags.Left;
            TextRenderer.DrawText(e.Graphics, text, cmb.Font, textBounds, textColor, align | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);
        }

        private NumericUpDown CreateNumericUpDown(Panel page, int x, int y, int min, int max)
        {
            var num = new NumericUpDown
            {
                Location = new Point(x, y), Width = 80, Minimum = min, Maximum = max
            };
            page.Controls.Add(num);
            return num;
        }

        private Button CreateColorButton(Panel page, int x, int y, Color defaultColor)
        {
            var btn = new Button
            {
                Location = new Point(x, y),
                Size = new Size(80, 26),
                BackColor = defaultColor,
                FlatStyle = FlatStyle.Flat,
                Cursor = Cursors.Hand,
                Text = "",
            };
            btn.FlatAppearance.BorderSize = 1;
            btn.Click += (s, e) =>
            {
                using var dialog = new ColorDialog { Color = btn.BackColor };
                if (dialog.ShowDialog() == DialogResult.OK) btn.BackColor = dialog.Color;
            };
            page.Controls.Add(btn);
            return btn;
        }

        private void UpdateColorButtonsEnabled()
        {
            var enabled = _useGradientCheck.Checked;
            _coolColorBtn.Enabled = enabled;
            _warmColorBtn.Enabled = enabled;
            _hotColorBtn.Enabled = enabled;
            _criticalColorBtn.Enabled = enabled;
        }

        private void OnLanguageChanged(object? sender, EventArgs e)
        {
            // Only show warning once per session, and only if actually changed from initial
            if (!_languageWarningShown && 
                _initialLanguageIndex >= 0 && 
                _languageCombo.SelectedIndex != _initialLanguageIndex)
            {
                _languageWarningShown = true;
                var result = RtlLayout.ShowMessage(
                    S("SettingsForm_General_LanguageRestart") + "\n\n" + S("SettingsForm_General_RestartNow"),
                    "HotCPU",
                    MessageBoxButtons.YesNo,
                    MessageBoxIcon.Information);
                
                if (result == DialogResult.Yes)
                {
                    // Save settings first
                    SaveCurrentSettings();
                    _settings.Save();
                    
                    // Restart application. Prefer ProcessPath over
                    // Application.ExecutablePath (more reliable under MSIX).
                    try
                    {
                        var exe = Environment.ProcessPath;
                        if (string.IsNullOrEmpty(exe))
                            exe = Application.ExecutablePath;
                        var psi = new System.Diagnostics.ProcessStartInfo
                        {
                            FileName = exe,
                            // Tells the new instance to wait for this one to release
                            // the single-instance mutex instead of quitting.
                            Arguments = Program.RestartedArg,
                            UseShellExecute = true
                        };
                        System.Diagnostics.Process.Start(psi);
                    }
                    catch (Exception ex)
                    {
                        DebugLog.Error("Settings", "Restart after language change failed", ex);
                    }
                    Application.Exit();
                }
            }
        }
        
        /// <summary>
        /// Parse the refresh-interval box. Accepts both "1.5" and "1,5" so users on
        /// comma-decimal locales don't get "1,5" read as 15 seconds.
        /// </summary>
        internal static bool TryParseSeconds(string? text, out decimal seconds)
        {
            var normalized = (text ?? string.Empty).Trim().Replace(',', '.');
            return decimal.TryParse(normalized, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out seconds);
        }

        private void OnHotkeyCaptured(HotkeyCombo combo)
        {
            // A refused combination leaves the one that was set.
            string? problem = combo.Check() switch
            {
                HotkeyProblem.NotAllowed => S("Hotkey_NotAllowed"),
                HotkeyProblem.TypesCharacter => LocalizationService.Format("Hotkey_TypesCharacter", combo.ToString()),
                _ => _isHotkeyAvailable?.Invoke(combo) == false ? LocalizationService.Format("Hotkey_InUse", combo.ToString()) : null,
            };
            SetHotkey(problem == null ? combo : _hotkeyBox.Combo, problem);
        }

        private void SetHotkey(HotkeyCombo? combo, string? problem)
        {
            _hotkeyBox.Combo = combo;
            _hotkeyMessage.Text = problem ?? S("SettingsForm_Widgets_HotkeyPrompt");
            _hotkeyMessage.ForeColor = HotkeyMessageColor(problem != null);
            _hotkeyMessage.Tag = problem;
        }

        private Color HotkeyMessageColor(bool problem)
        {
            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            return problem ? Helpers.ThemeHelper.EnsureContrast(theme.WarningText, theme.Background, 4.5) : theme.DimText;
        }

        private void ShowSavedHotkey()
        {
            var combo = HotkeyCombo.Parse(_settings.WidgetHotkey);
            bool taken = combo is HotkeyCombo c && _isHotkeyAvailable?.Invoke(c) == false;
            SetHotkey(combo, taken ? LocalizationService.Format("Hotkey_InUse", combo.ToString()!) : null);
        }

        /// <summary>Click-through was switched in the tray menu while this window is open.</summary>
        internal void ShowClickThrough(bool enabled)
        {
            if (!IsDisposed) _chkClickThrough.Checked = enabled;
        }

        private void SaveBackup()
        {
            using var dialog = new SaveFileDialog
            {
                Filter = S("SettingsForm_Backup_Filter") + "|*.json",
                FileName = "HotCPU-settings.json",
            };
            if (dialog.ShowDialog(this) != DialogResult.OK) return;
            try
            {
                System.IO.File.WriteAllText(dialog.FileName, SettingsBackup.Export(_settings));
            }
            catch (Exception ex) when (ex is System.IO.IOException or UnauthorizedAccessException)
            {
                DebugLog.Error("Settings", "Saving the settings file failed", ex);
                RtlLayout.ShowMessage(S("SettingsForm_Backup_SaveFailed") + "\n\n" + ex.Message, "HotCPU", MessageBoxButtons.OK, MessageBoxIcon.Warning, owner: this);
            }
        }

        private void LoadBackup()
        {
            using var dialog = new OpenFileDialog { Filter = S("SettingsForm_Backup_Filter") + "|*.json" };
            if (dialog.ShowDialog(this) != DialogResult.OK) return;

            var imported = SettingsBackup.ImportFile(dialog.FileName, _settings);
            if (imported == null)
            {
                RtlLayout.ShowMessage(S("SettingsForm_Backup_Invalid"), "HotCPU", MessageBoxButtons.OK, MessageBoxIcon.Warning, owner: this);
                return;
            }
            if (RtlLayout.ShowMessage(S("SettingsForm_Backup_Confirm"), "HotCPU", MessageBoxButtons.YesNo, MessageBoxIcon.Question, owner: this) != DialogResult.Yes)
                return;
            ApplyImported(imported);
        }

        internal void ApplyImported(AppSettings imported)
        {
            SettingsBackup.CopyTo(imported, _settings);
            _settings.Save();
            RememberPreviewValues(); // Cancel must not bring the old ones back.

            // The restart question for a new language has to wait until every
            // input shows the loaded values, because it saves the inputs.
            int oldLanguage = _initialLanguageIndex;
            _languageWarningShown = true;
            LoadSettings();
            if (_fontFamilyCombo.Items.Contains(_settings.TrayFontFamily)) _fontFamilyCombo.SelectedItem = _settings.TrayFontFamily;
            ApplyTheme();
            _onSettingsChanged();
            _initialLanguageIndex = oldLanguage;
            _languageWarningShown = false;
            OnLanguageChanged(null, EventArgs.Empty);
        }

        private void ApplyTemperatureInputsToSettings()
        {
            _settings.UseFahrenheit = _temperatureUnitCombo.SelectedIndex == 1;
            _settings.CpuLimits = _cpuLimits.Limits;
            _settings.GpuLimits = _gpuLimits.Limits;
            _settings.TemperatureAlertEnabled = _alertCheck.Checked;
            _settings.TemperatureAlertSeconds = (int)_alertSecondsNum.Value;
            _settings.TemperatureAlertSound = _alertSoundCheck.Checked;
        }

        private void SaveCurrentSettings()
        {
            if (TryParseSeconds(_refreshIntervalNum.Text, out decimal refreshVal))
            {
                _settings.RefreshIntervalMs = (int)(refreshVal * 1000);
            }
            else
            {
                _settings.RefreshIntervalMs = 1000;
            }
            ApplyTemperatureInputsToSettings();
            if (_fontSizeCombo.SelectedIndex >= 0 && _fontSizeCombo.SelectedIndex < FontSizes.Length)
                _settings.FontSize = FontSizes[_fontSizeCombo.SelectedIndex];
            else
                _settings.FontSize = 14;

            _settings.ThemeMode = GetSelectedThemeId();
            _settings.ShowCpuWidget = _chkShowCpuWidget.Checked;
            _settings.ShowGpuWidget = _chkShowGpuWidget.Checked;
            _settings.ShowCostWidget = _chkShowCostWidget.Checked;
            _settings.ShowRamWidget = _chkShowRamWidget.Checked;
            _settings.ShowNetworkWidget = _chkShowNetworkWidget.Checked;
            _settings.ShowDiskWidget = _chkShowDiskWidget.Checked;
            _settings.WidgetClickThrough = _chkClickThrough.Checked;
            _settings.WidgetHotkey = _hotkeyBox.Combo?.ToString() ?? "";
            ApplyCostWidgetInputsToSettings();
            _settings.WidgetTopMost = _chkWidgetTopMost.Checked;
            _settings.WidgetLocked = _chkWidgetLocked.Checked;
            _settings.EnableWidgetAnimations = _chkWidgetAnimations.Checked;
            _settings.PauseWidgetsInFullscreen = _chkPauseInFullscreen.Checked;
            _settings.WidgetOpacity = _widgetOpacityTrack.Value / 100.0;
            _settings.WidgetScalePercent = _widgetScaleTrack.Value;
            _settings.WidgetStyle = _selectedWidgetStyleId;
            _settings.SetLightTextColor(_lightTextColorBtn.BackColor);
            _settings.SetDarkTextColor(_darkTextColorBtn.BackColor);
            if (_languageCombo.SelectedItem is LanguageOption selectedLanguage)
            {
                _settings.Language = selectedLanguage.CultureCode;
            }
        }

        private void PopulateLanguageCombo()
        {
            var options = new List<LanguageOption>
            {
                new LanguageOption(S("SettingsForm_General_LanguageAuto"), null)
            };

            foreach (var code in LocalizationService.SupportedCultures)
            {
                try
                {
                    var culture = CultureInfo.GetCultureInfo(code);
                    var displayName = $"{culture.EnglishName} [{culture.Name}]";
                    options.Add(new LanguageOption(displayName, culture.Name));
                }
                catch (CultureNotFoundException)
                {
                    // Skip any cultures not supported by the current framework/runtime.
                }
            }

            _languageOptions = options;
            _languageCombo.DataSource = _languageOptions;
            _languageCombo.DisplayMember = nameof(LanguageOption.DisplayName);
            _languageCombo.ValueMember = nameof(LanguageOption.CultureCode);
        }

        private void LoadSettings()
        {
            _isLoadingSettings = true;
            _isLoadingSettings = true;
            decimal intervalSeconds = _settings.RefreshIntervalMs / 1000.0M;
            intervalSeconds = Math.Clamp(intervalSeconds, 0.1M, 60.0M);
            _refreshIntervalNum.Text = intervalSeconds.ToString("0.0", CultureInfo.InvariantCulture);

            _temperatureUnitCombo.SelectedIndex = _settings.UseFahrenheit ? 1 : 0;
            _cpuLimits.Fahrenheit = _gpuLimits.Fahrenheit = _settings.UseFahrenheit;
            _cpuLimits.Limits = _settings.CpuLimits;
            _gpuLimits.Limits = _settings.GpuLimits;
            _alertCheck.Checked = _settings.TemperatureAlertEnabled;
            _alertSecondsNum.Value = _settings.TemperatureAlertSeconds;
            _alertSoundCheck.Checked = _settings.TemperatureAlertSound;
            UpdateAlertInputsEnabled();

            var fontIndex = Array.IndexOf(FontSizes, _settings.FontSize);
            _fontSizeCombo.SelectedIndex = fontIndex >= 0 ? fontIndex : Array.IndexOf(FontSizes, 14);

            SelectThemeInCombo(_settings.ThemeMode);
            _lightTextColorBtn.BackColor = _settings.GetLightTextColorValue();
            _darkTextColorBtn.BackColor = _settings.GetDarkTextColorValue();

            // Ensure combo is populated
            if (_languageCombo.Items.Count == 0)
            {
                PopulateLanguageCombo();
            }
            var languageValue = _settings.Language;
            var languageIndex = 0;
            if (!string.IsNullOrWhiteSpace(languageValue))
            {
                languageIndex = _languageOptions.FindIndex(option =>
                    string.Equals(option.CultureCode, languageValue, StringComparison.OrdinalIgnoreCase));
                if (languageIndex < 0)
                {
                    languageIndex = 0;
                }
            }
            if (_languageCombo.Items.Count > 0)
            {
                if (languageIndex >= _languageCombo.Items.Count)
                    languageIndex = 0;
                _languageCombo.SelectedIndex = languageIndex;
                _initialLanguageIndex = languageIndex;
            }

            _startWithWindowsCheck.Checked = _settings.StartWithWindows;
            _showTrayTempCheck.Checked = _settings.ShowTrayIconTemperature;
            _benchmarkDashboard.DisplayName = _settings.BenchmarkDisplayName ?? "";

            // Desktop Widgets
            _chkShowCpuWidget.Checked = _settings.ShowCpuWidget;
            _chkShowGpuWidget.Checked = _settings.ShowGpuWidget;
            _chkShowCostWidget.Checked = _settings.ShowCostWidget;
            _chkShowRamWidget.Checked = _settings.ShowRamWidget;
            _chkShowNetworkWidget.Checked = _settings.ShowNetworkWidget;
            _chkShowDiskWidget.Checked = _settings.ShowDiskWidget;
            _chkClickThrough.Checked = _settings.WidgetClickThrough;
            ShowSavedHotkey();
            _txtElectricityRate.Text = _settings.ElectricityRatePerKwh.ToString("0.####", CultureInfo.InvariantCulture);
            int curIdx = Array.FindIndex(CurrencyOptions,
                c => string.Equals(c.Symbol, _settings.CurrencySymbol, StringComparison.OrdinalIgnoreCase));
            _cmbCurrency.SelectedIndex = curIdx >= 0 ? curIdx : 0;
            _numSystemOverhead.Value = Math.Clamp(_settings.BaseSystemOverheadWatts, (int)_numSystemOverhead.Minimum, (int)_numSystemOverhead.Maximum);
            SelectClosestPsuEfficiencyPreset(_settings.PsuEfficiencyPercent);
            _monitorRows.Clear(); // reload from settings, not from edited rows
            RefreshMonitorRows(Helpers.MonitorInfoProvider.Refresh());
            _chkWidgetTopMost.Checked = _settings.WidgetTopMost;
            _chkWidgetLocked.Checked = _settings.WidgetLocked;
            _chkWidgetAnimations.Checked = _settings.EnableWidgetAnimations;
            _chkPauseInFullscreen.Checked = _settings.PauseWidgetsInFullscreen;
            int opacityPct = (int)Math.Round(Math.Clamp(_settings.WidgetOpacity, 0.5, 1.0) * 100.0);
            _widgetOpacityTrack.Value = Math.Clamp(opacityPct, 50, 100);
            _widgetOpacityValueLabel.Text = $"{_widgetOpacityTrack.Value}%";
            _widgetScaleTrack.Value = _settings.WidgetScalePercent;
            _widgetScaleValueLabel.Text = $"{_widgetScaleTrack.Value}%";
            SelectWidgetStyle(_settings.WidgetStyle, notifyLive: false);

            // Colors
            _useGradientCheck.Checked = _settings.UseGradientColors;
            _coolColorBtn.BackColor = _settings.GetCoolColorValue();
            _warmColorBtn.BackColor = _settings.GetWarmColorValue();
            _hotColorBtn.BackColor = _settings.GetHotColorValue();
            _criticalColorBtn.BackColor = _settings.GetCriticalColorValue();
            UpdateColorButtonsEnabled();

            // Tray Sensors
            _traySensorsCheckList.Items.Clear();
            foreach (var hw in _availableHardware)
            {
                foreach (var sensor in hw.Sensors)
                {
                    bool isSelected = _settings.TraySensorIds.Contains(sensor.Identifier);
                    string displayName = $"{hw.Name} - {sensor.Name}";
                    _traySensorsCheckList.Items.Add(new SensorItem(displayName, sensor.Identifier, sensor.Value, sensor.Unit, sensor.History, isNetwork: string.Equals(hw.Type, "Network", StringComparison.OrdinalIgnoreCase)), isSelected);
                }
            }

            // Logging
            _chkEnableLogging.Checked = _settings.LogEnabled;
            _txtLogPath.Text = _settings.LogPath;
            _numLogInterval.Value = Math.Clamp(_settings.LogIntervalSeconds, (int)_numLogInterval.Minimum, (int)_numLogInterval.Maximum);
            _cmbLogFormat.SelectedItem = _settings.LogFormat;
            
            _chkLogAvg.Checked = _settings.LogAverage;
            _chkLogMin.Checked = _settings.LogMin;
            _chkLogMax.Checked = _settings.LogMax;

            _logSensorsCheckList.Items.Clear();
            foreach (var hw in _availableHardware)
            {
                foreach (var sensor in hw.Sensors)
                {
                    bool isLogged = _settings.LogSensorIds.Contains(sensor.Identifier);
                    string displayName = $"{hw.Name} - {sensor.Name}";
                    _logSensorsCheckList.Items.Add(new SensorItem(displayName, sensor.Identifier, sensor.Value, sensor.Unit, sensor.History, isNetwork: string.Equals(hw.Type, "Network", StringComparison.OrdinalIgnoreCase)), isLogged);
                }
            }
            _isLoadingSettings = false;
        }

        private void StepFontSize(int delta)
        {
            if (_fontSizeCombo.Items.Count == 0) return;
            int idx = _fontSizeCombo.SelectedIndex;
            if (idx < 0)
                idx = Array.IndexOf(FontSizes, 14);
            if (idx < 0)
                idx = 0;
            idx = Math.Clamp(idx + delta, 0, FontSizes.Length - 1);
            _fontSizeCombo.SelectedIndex = idx;
            ApplyFontSizeImmediate();
        }

        private void ApplyFontSizeImmediate()
        {
            if (_isLoadingSettings) return;
            if (_fontSizeCombo.SelectedIndex < 0 || _fontSizeCombo.SelectedIndex >= FontSizes.Length)
                return;

            _settings.FontSize = FontSizes[_fontSizeCombo.SelectedIndex];
            _onSettingsChanged();
            _settings.Save();
        }
        
        private void OnDrawSensorTab(object? sender, DrawItemEventArgs e)
        {
            if (sender is not TabControl tabs) return;
            
            bool isDark = Helpers.ThemeHelper.IsDarkMode(_settings);
            Color bgColor = Helpers.ThemeHelper.GetBackgroundColor(isDark);
            Color surfaceColor = Helpers.ThemeHelper.GetSurfaceColor(isDark);
            Color textColor = Helpers.ThemeHelper.GetTextColor(isDark);
            Color selectedColor = isDark ? Color.FromArgb(70, 70, 70) : Color.White;
            Color unselectedColor = isDark ? Color.FromArgb(45, 45, 45) : Color.FromArgb(240, 240, 240);

            // Paint background of the tab header area
            // Use e.Bounds to only paint the specific tab, but we also want the empty space to be dark?
            // The TabControl itself handles the empty space background via its BackColor, which we set in ApplyTheme.
            
            var tabRect = tabs.GetTabRect(e.Index);
            bool isSelected = (e.State & DrawItemState.Selected) == DrawItemState.Selected;

            using (var brush = new SolidBrush(isSelected ? selectedColor : unselectedColor))
            {
                e.Graphics.FillRectangle(brush, tabRect);
            }

            var tabText = tabs.TabPages[e.Index].Text;
            TextRenderer.DrawText(e.Graphics, tabText, tabs.Font, tabRect, textColor, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        }

        private static string S(string key) => LocalizationService.GetString(key);
        
        private string GetHardwareCategory(string hardwareType)
        {
            return hardwareType switch
            {
                "Cpu" => "CPU",
                "GpuNvidia" or "GpuAmd" or "GpuIntel" => "GPU",
                "Motherboard" or "SuperIO" or "WMI_ACPI" or "WMI_CIM" or "ThermalZone" => "Motherboard",
                "Storage" or "WMI_Storage" => "Storage",
                "Memory" => "RAM",
                "Network" => "Network",
                _ => "Other" // Fan, PSU, Battery, Controller, etc.
            };
        }

        public class SensorItem
        {
            private const float NonZeroEpsilon = 0.01f;

            public string Name { get; }
            public string Id { get; }
            public float Value { get; set; }
            public string Unit { get; }
            /// <summary>Network speeds are shown in bits per second; disk speeds stay in bytes.</summary>
            public bool IsNetwork { get; }
            /// <summary>Recent samples from TemperatureService (may be empty on first paint).</summary>
            public float[] History { get; private set; }

            public SensorItem(string name, string id, float value, string unit, float[]? history = null, bool isNetwork = false)
            {
                Name = name;
                IsNetwork = isNetwork;
                Id = id;
                Value = value;
                Unit = unit;
                History = history is { Length: > 0 } ? (float[])history.Clone() : Array.Empty<float>();

                if (unit == "°C" && (value > 500 || value < -50))
                {
                    System.Diagnostics.Debug.WriteLine($"[HotCPU SETTINGS] EXTREME TEMP in SensorItem: {name} = {value}°C (ID: {id})");
                }
            }

            /// <summary>
            /// Refresh instantaneous value and history from a live sensor reading.
            /// </summary>
            public void UpdateFromSensor(SensorTemp sensor)
            {
                Value = sensor.Value;
                if (sensor.History is { Length: > 0 })
                    History = (float[])sensor.History.Clone();
            }

            /// <summary>
            /// Mean of finite history samples. Falls back to the current
            /// <see cref="Value"/> when history is empty (sensor just appeared).
            /// </summary>
            public float AverageValue
            {
                get
                {
                    if (History is { Length: > 0 })
                    {
                        double sum = 0;
                        int count = 0;
                        foreach (var v in History)
                        {
                            if (float.IsNaN(v) || float.IsInfinity(v)) continue;
                            sum += v;
                            count++;
                        }
                        if (count > 0)
                            return (float)(sum / count);
                    }

                    if (float.IsNaN(Value) || float.IsInfinity(Value))
                        return 0f;
                    return Value;
                }
            }

            /// <summary>
            /// True when the average reading is meaningfully non-zero.
            /// Prefers history average so a momentary idle reading of 0 does not hide the sensor.
            /// </summary>
            public bool IsSignificantlyNonZero => Math.Abs(AverageValue) > NonZeroEpsilon;

            public override string ToString()
            {
                if (Unit == "B/s" && IsNetwork)
                    return $"{Name} ({SessionSystemMetricsTracker.FormatSpeed(Value)})";
                if (Unit == "B/s")
                    return $"{Name} ({HotCPU.Helpers.StringHelper.FormatBytesPerSecond(Value)})";

                if (Unit == TemperatureFormat.CelsiusUnit)
                    return $"{Name} ({TemperatureFormat.Text(Value)})";

                var rounded = (int)Math.Round(Value);
                // If unit is small/integer based, round it. If float based like Volts, keep decimals
                string valStr = Unit == "RPM" || Unit == "%" ? rounded.ToString() : Value.ToString("F1");

                // Fallback format if resource missing or minimal
                return $"{Name} ({valStr}{Unit})";
            }
        }

        public sealed class LanguageOption
        {
            public LanguageOption(string displayName, string? cultureCode)
            {
                DisplayName = displayName;
                CultureCode = cultureCode;
            }

            public string DisplayName { get; }
            public string? CultureCode { get; }

            public override string ToString() => DisplayName;
        }

        private async void SaveButton_Click(object? sender, EventArgs e)
        {
            if (TryParseSeconds(_refreshIntervalNum.Text, out decimal refreshVal))
            {
                _settings.RefreshIntervalMs = (int)(refreshVal * 1000);
            }
            else
            {
                _settings.RefreshIntervalMs = 1000;
            }

            ApplyTemperatureInputsToSettings();

            if (_fontSizeCombo.SelectedIndex >= 0 && _fontSizeCombo.SelectedIndex < FontSizes.Length)
                _settings.FontSize = FontSizes[_fontSizeCombo.SelectedIndex];
            else
                _settings.FontSize = 14;

            if (_fontFamilyCombo.SelectedItem != null)
                _settings.TrayFontFamily = _fontFamilyCombo.SelectedItem.ToString() ?? "Segoe UI";

            _settings.ThemeMode = GetSelectedThemeId();
            _settings.ShowCpuWidget = _chkShowCpuWidget.Checked;
            _settings.ShowGpuWidget = _chkShowGpuWidget.Checked;
            _settings.ShowCostWidget = _chkShowCostWidget.Checked;
            _settings.ShowRamWidget = _chkShowRamWidget.Checked;
            _settings.ShowNetworkWidget = _chkShowNetworkWidget.Checked;
            _settings.ShowDiskWidget = _chkShowDiskWidget.Checked;
            _settings.WidgetClickThrough = _chkClickThrough.Checked;
            _settings.WidgetHotkey = _hotkeyBox.Combo?.ToString() ?? "";
            ApplyCostWidgetInputsToSettings();
            _settings.WidgetTopMost = _chkWidgetTopMost.Checked;
            _settings.WidgetLocked = _chkWidgetLocked.Checked;
            _settings.EnableWidgetAnimations = _chkWidgetAnimations.Checked;
            _settings.PauseWidgetsInFullscreen = _chkPauseInFullscreen.Checked;
            _settings.WidgetOpacity = _widgetOpacityTrack.Value / 100.0;
            _settings.WidgetScalePercent = _widgetScaleTrack.Value;
            _settings.WidgetStyle = _selectedWidgetStyleId;
            _settings.SetLightTextColor(_lightTextColorBtn.BackColor);
            _settings.SetDarkTextColor(_darkTextColorBtn.BackColor);

            if (_languageCombo.SelectedItem is LanguageOption selectedLanguage)
            {
                _settings.Language = selectedLanguage.CultureCode;
            }

            _settings.StartWithWindows = _startWithWindowsCheck.Checked;
            _settings.ShowTrayIconTemperature = _showTrayTempCheck.Checked;
            _settings.BenchmarkDisplayName = _benchmarkDashboard.DisplayName;
            _settings.UseGradientColors = _useGradientCheck.Checked;

            _settings.SetCoolColor(_coolColorBtn.BackColor);
            _settings.SetWarmColor(_warmColorBtn.BackColor);
            _settings.SetHotColor(_hotColorBtn.BackColor);
            _settings.SetCriticalColor(_criticalColorBtn.BackColor);

            // Update System Startup logic and surface the real outcome. Silent failure here
            // used to leave the checkbox on while Windows ignored the request.
            var startupResult = await StartupManager.TrySetStartupEnabledAsync(_startWithWindowsCheck.Checked);
            HandleStartupResult(startupResult, _startWithWindowsCheck.Checked);

            // Re-read actual state so the persisted flag reflects reality, not intent.
            _settings.StartWithWindows = await StartupManager.IsStartupEnabledAsync();
            _startWithWindowsCheck.Checked = _settings.StartWithWindows;

            // Save Tray Sensors
            var trayIds = new List<string>();
            for (int i = 0; i < _traySensorsCheckList.Items.Count; i++)
            {
                if (_traySensorsCheckList.GetItemChecked(i))
                {
                    if (_traySensorsCheckList.Items[i] is SensorItem item)
                    {
                        trayIds.Add(item.Id);
                    }
                }
            }

            // Save Logging settings
            _settings.LogEnabled = _chkEnableLogging.Checked;
            _settings.LogPath = _txtLogPath.Text;
            _settings.LogIntervalSeconds = (int)_numLogInterval.Value;
            _settings.LogFormat = _cmbLogFormat.SelectedItem?.ToString() ?? "CSV";
            _settings.LogAverage = _chkLogAvg.Checked;
            _settings.LogMin = _chkLogMin.Checked;
            _settings.LogMax = _chkLogMax.Checked;

            _settings.TraySensorIds = trayIds;

            var logIds = new List<string>();
            for (int i = 0; i < _logSensorsCheckList.Items.Count; i++)
            {
                if (_logSensorsCheckList.GetItemChecked(i))
                {
                    if (_logSensorsCheckList.Items[i] is SensorItem item)
                    {
                        logIds.Add(item.Id);
                    }
                }
            }
            _settings.LogSensorIds = logIds;

            _settings.Save();
            _saved = true;
            _onSettingsChanged();
            Close();
        }

        private void OnFontFamilyTextUpdate(object? sender, EventArgs e)
        {
            if (sender is not ComboBox cmb) return;

            string text = cmb.Text;
            int selectionStart = cmb.SelectionStart;

            cmb.BeginUpdate();
            cmb.Items.Clear();

            if (string.IsNullOrWhiteSpace(text))
            {
                cmb.Items.AddRange(_allFontFamilies.ToArray());
            }
            else
            {
                var matches = _allFontFamilies
                    .Where(x => x.IndexOf(text, StringComparison.OrdinalIgnoreCase) >= 0)
                    .ToArray();
                cmb.Items.AddRange(matches);
            }
            cmb.EndUpdate();
            
            // Restore text and state
            cmb.DroppedDown = true;
            cmb.Cursor = Cursors.Default; // Explicitly reset cursor icon just in case

            // Restoring text/selection is tricky as setting Text moves cursor
            // We set DroppedDown first to ensure it's visible
            cmb.SelectionStart = selectionStart;
            cmb.SelectionLength = 0;
            
            // For ComboBox in DropDown mode, modifying Items clears text in some versions.
            // We need to re-set the text if it was cleared.
            if (cmb.Text != text)
            {
                cmb.Text = text;
                cmb.SelectionStart = selectionStart;
            }
            // Avoid auto-selection logic messing with typing
            cmb.SelectedIndex = -1;
        }

        private void OnDrawFontFamilyItem(object? sender, DrawItemEventArgs e)
        {
            if (sender is not ComboBox cmb || e.Index < 0) return;

            string fontName = cmb.Items[e.Index]?.ToString() ?? "";
            
            var theme = Helpers.ThemeHelper.GetTheme(_settings);
            Color mbBack = theme.Surface;
            Color mbText = theme.Text;

            if ((e.State & DrawItemState.Selected) == DrawItemState.Selected)
            {
                mbBack = theme.Selection;
                mbText = theme.Text;
            }

            using (var brush = new SolidBrush(mbBack))
                e.Graphics.FillRectangle(brush, e.Bounds);

            // 1. Draw Font Name
            int nameWidth = Px(180); // Increased width for name since we have more space
            Rectangle nameRect = new Rectangle(e.Bounds.X + Px(4), e.Bounds.Y, nameWidth, e.Bounds.Height); // Added 4px padding
            TextRenderer.DrawText(e.Graphics, fontName, cmb.Font, nameRect, mbText, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);

            // 2. Draw Sample Temp
            // Get current temp
            float currentTemp = 0;
            bool sampleIsTemperature = false;
            var sampleLimits = _settings.CpuLimits;
            if (_tempService?.CurrentReading != null && _settings.TraySensorIds.Count > 0) 
            {
                // Try to find the first monitored sensor
                var targetId = _settings.TraySensorIds[0];
                var sensor = _tempService.CurrentReading.AllTemps
                    .SelectMany(h => h.Sensors)
                    .FirstOrDefault(s => s.Identifier == targetId);
                if (sensor != null)
                {
                    currentTemp = sensor.Value;
                    sampleIsTemperature = sensor.Unit == TemperatureFormat.CelsiusUnit;
                    sampleLimits = _settings.LimitsFor(_tempService.CurrentReading.AllTemps.First(h => h.Sensors.Contains(sensor)).Type);
                }
            }
            
            // If no temp (or 0), show dummy
            string sampleText = currentTemp > 0 ? $"{(int)Math.Round(sampleIsTemperature ? TemperatureFormat.ToDisplay(currentTemp) : currentTemp)}" : "88";
            
            // Determine Color
            Color sampleColor = sampleLimits.LevelOf(currentTemp) switch
            {
                TemperatureLevel.Critical => _settings.GetCriticalColorValue(),
                TemperatureLevel.Hot => _settings.GetHotColorValue(),
                TemperatureLevel.Warm => _settings.GetWarmColorValue(),
                _ => _settings.GetCoolColorValue(),
            };

            // Draw Sample
            using (var font = new Font(fontName, cmb.Font.Size + 2, FontStyle.Regular))
            using (var brush = new SolidBrush(sampleColor))
            {
                // Right align
                // We use Graphics.DrawString for the custom font/brush
                e.Graphics.DrawString(sampleText, font, brush, e.Bounds.X + nameWidth + Px(5), e.Bounds.Y + 1);
            }
        }

        // Shared fonts for nav / category buttons. These used to be created on
        // every tab switch and never disposed (GDI handle leak).
        private readonly Dictionary<(string Family, float Size, FontStyle Style), Font> _uiFonts = new();
        private Font RegularUiFont => UiFont(Font.Name, Font.Size, FontStyle.Regular);
        private Font BoldUiFont => UiFont(Font.Name, Font.Size, FontStyle.Bold);
        private Font NavRegularFont => UiFont("Segoe UI", Font.Size * 10.5f / 9f, FontStyle.Regular);
        private Font NavBoldFont => UiFont("Segoe UI Semibold", Font.Size * 10.5f / 9f, FontStyle.Bold);

        private Font UiFont(string family, float size, FontStyle style)
        {
            if (!_uiFonts.TryGetValue((family, size, style), out var font))
                _uiFonts[(family, size, style)] = font = new Font(family, size, style);
            return font;
        }

        /// <summary>Converts a size at 100% scaling to the pixels of the monitor this window is on.</summary>
        private int Px(int size) => LogicalToDeviceUnits(size);

        /// <summary>
        /// The pages are laid out for 100% and scaled afterwards, but text is measured in the
        /// pixels of the monitor. This brings a measured size back to 100%.
        /// </summary>
        private int AtFullSize(int pixels) => (int)Math.Ceiling(pixels * 96.0 / DeviceDpi);

        /// <summary>
        /// Like <see cref="AtFullSize"/>, for the height of a wrapped text. Fonts don't grow evenly:
        /// a line is 15 pixels high at 100%, but 25 at 150%.
        /// </summary>
        private int WithSpareHeight(int pixels) => (int)Math.Ceiling(AtFullSize(pixels) * 1.12);

        /// <summary>Width of a text at 100% scaling.</summary>
        private int TextW(string text, Font? font = null) => AtFullSize(TextRenderer.MeasureText(text, font ?? RegularUiFont).Width);

        protected override void Dispose(bool disposing)
        {
            base.Dispose(disposing); // controls first, then the fonts they used
            if (disposing)
            {
                foreach (var bmp in _styleThumbnails.Values)
                    bmp.Dispose();
                _styleThumbnails.Clear();
                _previewWidget?.Dispose();
                foreach (var font in _uiFonts.Values)
                    font.Dispose();
            }
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            base.OnFormClosed(e);
            _refreshTimer?.Stop();
            _refreshTimer?.Dispose();

            // If user cancelled / closed without saving, revert live previews.
            if (!_saved)
            {
                bool changed = !string.Equals(_settings.ThemeMode, _origThemeMode, StringComparison.OrdinalIgnoreCase)
                            || !string.Equals(_settings.WidgetStyle, _origWidgetStyle, StringComparison.OrdinalIgnoreCase)
                            || Math.Abs(_settings.WidgetOpacity - _origWidgetOpacity) > 0.001
                            || _settings.WidgetScalePercent != _origWidgetScalePercent
                            || _settings.UseFahrenheit != _origUseFahrenheit;
                if (changed)
                {
                    _settings.ThemeMode = _origThemeMode;
                    _settings.WidgetStyle = _origWidgetStyle;
                    _settings.WidgetOpacity = _origWidgetOpacity;
                    _settings.WidgetScalePercent = _origWidgetScalePercent;
                    _settings.UseFahrenheit = _origUseFahrenheit;
                    _onSettingsChanged();
                }
            }
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= 0x02000000; // WS_EX_COMPOSITED
                return cp;
            }
        }

        public class GradientThresholdSlider : Control
        {
            public event EventHandler? ThresholdsChanged;

            private TemperatureLimits _limits = new(60, 80, 90);

            /// <summary>The limits in °C.</summary>
            internal TemperatureLimits Limits => _limits;

            public Color CoolColor { get; set; } = Color.White;
            public Color WarmColor { get; set; } = Color.Orange;
            public Color HotColor { get; set; } = Color.OrangeRed;
            public Color CriticalColor { get; set; } = Color.Red;

            private const int _min = AppSettings.MinThreshold;
            private const int _max = AppSettings.MaxThreshold;
            private int _thumbSize => LogicalToDeviceUnits(12);
            private int _dragIndex = -1; // 0=Warm, 1=Hot, 2=Critical

            public GradientThresholdSlider()
            {
                SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
                Cursor = Cursors.Hand;
            }

            internal void SetLimits(TemperatureLimits limits)
            {
                _limits = limits.Clamp(_min);
                Invalidate();
                ThresholdsChanged?.Invoke(this, EventArgs.Empty);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                // Clear background with set color (important for AllPaintingInWmPaint)
                e.Graphics.Clear(BackColor);
                
                var g = e.Graphics;
                g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;

                int trackHeight = LogicalToDeviceUnits(10);
                int trackY = (Height - trackHeight) / 2;
                Rectangle trackRect = new Rectangle(_thumbSize / 2, trackY, Width - _thumbSize, trackHeight);

                // Draw Track Background
                using (var path = GetRoundedRect(trackRect, LogicalToDeviceUnits(4)))
                using (var brush = new System.Drawing.Drawing2D.LinearGradientBrush(trackRect, CoolColor, CriticalColor, 0f))
                {
                    // Create a blended gradient based on positions
                    var blend = new System.Drawing.Drawing2D.ColorBlend(4);
                    blend.Colors = new[] { CoolColor, WarmColor, HotColor, CriticalColor };
                    
                    // Normalize positions to 0.0 - 1.0
                    float posWarm = Normalize(_limits.Warm);
                    float posHot = Normalize(_limits.Hot);
                    float posCrit = Normalize(_limits.Critical);
                    
                    // Validate order for blend (must be strictly increasing)
                    // If squeezed, spread them slightly for rendering
                    if (posWarm <= 0) posWarm = 0.01f;
                    if (posHot <= posWarm) posHot = posWarm + 0.01f;
                    if (posCrit <= posHot) posCrit = posHot + 0.01f;
                    if (posCrit >= 1) posCrit = 0.99f;

                    blend.Positions = new[] { 0.0f, posWarm, posHot, 1.0f }; // Using Crit as 1.0 anchor or spread?
                    // Actually, let's map: 0=CoolData, Warm=WarmData, Hot=HotData, 100+=CritData
                    // Or simplified: Just 4 stops.
                    // Let's use simpler logic: 
                    // 0 -> Warm : Cool to Warm
                    // Warm -> Hot : Warm to Hot
                    // Hot -> Crit : Hot to Crit
                    // Crit -> Max : Crit (solid)
                    
                    // Re-do brush with 4 points
                    blend.Positions = new[] { 0.0f, posWarm, posHot, posCrit };
                    // Ensure last is < 1? No, ColorBlend ends at 1.0 usually unless wrap mode.
                    // LinearGradientBrush needs 0.0 and 1.0 anchors.
                    // Let's fake it:
                    blend.Colors = new[] { CoolColor, WarmColor, HotColor, CriticalColor, CriticalColor };
                    blend.Positions = new[] { 0.0f, posWarm, posHot, posCrit, 1.0f };

                    brush.InterpolationColors = blend;
                    g.FillPath(brush, path);
                }

                // Draw Thumbs
                DrawThumb(g, trackRect, _limits.Warm, WarmColor);
                DrawThumb(g, trackRect, _limits.Hot, HotColor);
                DrawThumb(g, trackRect, _limits.Critical, CriticalColor);
            }

            private void DrawThumb(Graphics g, Rectangle trackRect, double value, Color color)
            {
                float normalized = Normalize(value);
                int x = (int)(trackRect.X + (trackRect.Width * normalized));
                int y = trackRect.Y + (trackRect.Height / 2);
                
                var thumbRect = new Rectangle(x - _thumbSize / 2, y - _thumbSize / 2, _thumbSize, _thumbSize);
                
                // Shadow
                using (var brush = new SolidBrush(Color.FromArgb(50, 0, 0, 0)))
                    g.FillEllipse(brush, thumbRect.X + 1, thumbRect.Y + 1, thumbRect.Width, thumbRect.Height);

                // Fill
                using (var brush = new SolidBrush(color))
                    g.FillEllipse(brush, thumbRect);
                
                // Border
                using (var pen = new Pen(Color.White, LogicalToDeviceUnits(2)))
                    g.DrawEllipse(pen, thumbRect);
            }

            private float Normalize(double val)
            {
                return Math.Clamp((float)(val - _min) / (_max - _min), 0f, 1f);
            }

            private int CheckThumbHit(int mouseX, Rectangle trackRect)
            {
                // Find closest thumb
                double[] vals = { _limits.Warm, _limits.Hot, _limits.Critical };
                for (int i = 0; i < 3; i++)
                {
                    float norm = Normalize(vals[i]);
                    int x = (int)(trackRect.X + (trackRect.Width * norm));
                    if (Math.Abs(mouseX - x) < _thumbSize) return i;
                }
                return -1;
            }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                base.OnMouseDown(e);
                int trackHeight = LogicalToDeviceUnits(10);
                int trackY = (Height - trackHeight) / 2;
                Rectangle trackRect = new Rectangle(_thumbSize / 2, trackY, Width - _thumbSize, trackHeight);
                
                _dragIndex = CheckThumbHit(e.X, trackRect);
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                base.OnMouseMove(e);
                if (e.Button == MouseButtons.Left && _dragIndex != -1)
                {
                    int trackHeight = LogicalToDeviceUnits(10);
                    int trackY = (Height - trackHeight) / 2;
                    Rectangle trackRect = new Rectangle(_thumbSize / 2, trackY, Width - _thumbSize, trackHeight);

                    float norm = (float)(e.X - trackRect.X) / trackRect.Width;
                    int val = (int)(_min + (norm * (_max - _min)));
                    val = Math.Clamp(val, _min, _max);

                    if (_dragIndex == 0) // Warm
                    {
                        _limits = _limits with { Warm = Math.Min(val, _limits.Hot - 1) };
                    }
                    else if (_dragIndex == 1) // Hot
                    {
                        _limits = _limits with { Hot = Math.Clamp(val, _limits.Warm + 1, _limits.Critical - 1) };
                    }
                    else if (_dragIndex == 2) // Crit
                    {
                        _limits = _limits with { Critical = Math.Max(val, _limits.Hot + 1) };
                    }
                    
                    Invalidate();
                    ThresholdsChanged?.Invoke(this, EventArgs.Empty);
                }
            }

            protected override void OnMouseUp(MouseEventArgs e)
            {
                base.OnMouseUp(e);
                _dragIndex = -1;
            }

            private System.Drawing.Drawing2D.GraphicsPath GetRoundedRect(Rectangle bounds, int radius)
            {
                int diameter = radius * 2;
                Size size = new Size(diameter, diameter);
                Rectangle arc = new Rectangle(bounds.Location, size);
                System.Drawing.Drawing2D.GraphicsPath path = new System.Drawing.Drawing2D.GraphicsPath();

                if (radius == 0)
                {
                    path.AddRectangle(bounds);
                    return path;
                }

                // Top left arc
                path.AddArc(arc, 180, 90);

                // Top right arc
                arc.X = bounds.Right - diameter;
                path.AddArc(arc, 270, 90);

                // Bottom right arc
                arc.Y = bounds.Bottom - diameter;
                path.AddArc(arc, 0, 90);

                // Bottom left arc
                arc.X = bounds.Left;
                path.AddArc(arc, 90, 90);

                path.CloseFigure();
                return path;
            }
        }

        private sealed class ThemedSlider : Control
        {
            private readonly Func<Helpers.AppTheme> _getTheme;
            private int _minimum = 0;
            private int _maximum = 100;
            private int _value = 50;
            private bool _dragging;
            private bool _hovered;

            public event EventHandler? ValueChanged;

            public int Minimum
            {
                get => _minimum;
                set { _minimum = value; Invalidate(); }
            }

            public int Maximum
            {
                get => _maximum;
                set { _maximum = value; Invalidate(); }
            }

            /// <summary>The mouse and the arrow keys move the value in steps of this size.</summary>
            public int Step { get; set; } = 1;

            public int Value
            {
                get => _value;
                set
                {
                    int clamped = Math.Clamp(value, _minimum, _maximum);
                    if (clamped == _value) return;
                    _value = clamped;
                    Invalidate();
                    ValueChanged?.Invoke(this, EventArgs.Empty);
                }
            }

            public ThemedSlider(Func<Helpers.AppTheme> getTheme)
            {
                _getTheme = getTheme;
                SetStyle(
                    ControlStyles.AllPaintingInWmPaint |
                    ControlStyles.UserPaint |
                    ControlStyles.OptimizedDoubleBuffer |
                    ControlStyles.SupportsTransparentBackColor |
                    ControlStyles.Selectable |
                    ControlStyles.ResizeRedraw,
                    true);
                BackColor = Color.Transparent;
                Cursor = Cursors.Hand;
            }

            protected override bool IsInputKey(Keys keyData) =>
                keyData is Keys.Left or Keys.Right or Keys.Up or Keys.Down || base.IsInputKey(keyData);

            protected override void OnKeyDown(KeyEventArgs e)
            {
                base.OnKeyDown(e);
                int? target = e.KeyData switch
                {
                    Keys.Right or Keys.Up => _value + Step,
                    Keys.Left or Keys.Down => _value - Step,
                    Keys.Home => _minimum,
                    Keys.End => _maximum,
                    _ => null,
                };
                if (target is not int value) return;
                Value = value;
                e.Handled = true;
            }

            protected override void OnGotFocus(EventArgs e) { base.OnGotFocus(e); Invalidate(); }
            protected override void OnLostFocus(EventArgs e) { base.OnLostFocus(e); Invalidate(); }

            private void UpdateFromMouseX(int x)
            {
                int pad = LogicalToDeviceUnits(9);
                int trackW = Math.Max(1, Width - pad * 2);
                float ratio = Math.Clamp((float)(x - pad) / trackW, 0f, 1f);
                Value = _minimum + (int)Math.Round(ratio * (_maximum - _minimum) / Step) * Step;
            }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                base.OnMouseDown(e);
                if (e.Button == MouseButtons.Left)
                {
                    Focus();
                    _dragging = true;
                    UpdateFromMouseX(e.X);
                }
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                base.OnMouseMove(e);
                if (_dragging) UpdateFromMouseX(e.X);
            }

            protected override void OnMouseUp(MouseEventArgs e)
            {
                base.OnMouseUp(e);
                _dragging = false;
                Invalidate();
            }

            protected override void OnMouseEnter(EventArgs e)
            {
                base.OnMouseEnter(e);
                _hovered = true;
                Invalidate();
            }

            protected override void OnMouseLeave(EventArgs e)
            {
                base.OnMouseLeave(e);
                _hovered = false;
                Invalidate();
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                var g = e.Graphics;
                g.SmoothingMode = SmoothingMode.AntiAlias;
                var theme = _getTheme();

                float pad = LogicalToDeviceUnits(9);
                float trackW = Math.Max(1f, Width - pad * 2);
                float trackH = LogicalToDeviceUnits(5);
                float cy = Height / 2f;
                float trackY = cy - trackH / 2f;

                float ratio = _maximum > _minimum
                    ? (float)(_value - _minimum) / (_maximum - _minimum)
                    : 0f;
                float thumbX = pad + ratio * trackW;

                // Unfilled track
                using (var trackPath = CreatePill(new RectangleF(pad, trackY, trackW, trackH)))
                using (var trackBrush = new SolidBrush(theme.IsDark ? Color.FromArgb(65, 255, 255, 255) : Color.FromArgb(45, 0, 0, 0)))
                    g.FillPath(trackBrush, trackPath);

                // Active filled track
                float fillW = Math.Max(trackH, thumbX - pad);
                using (var fillPath = CreatePill(new RectangleF(pad, trackY, Math.Min(trackW, fillW), trackH)))
                using (var fillBrush = new SolidBrush(theme.Accent))
                    g.FillPath(fillBrush, fillPath);

                // Thumb with subtle hover/drag expansion
                float r = LogicalToDeviceUnits((_dragging || _hovered || Focused) ? 8 : 7);
                using (var outerBrush = new SolidBrush(theme.Accent))
                    g.FillEllipse(outerBrush, thumbX - r, cy - r, r * 2, r * 2);

                if (Focused)
                {
                    using var focusPen = new Pen(theme.Text, 1.5f);
                    g.DrawEllipse(focusPen, thumbX - r, cy - r, r * 2, r * 2);
                }

                float innerR = r * 0.48f;
                using (var innerBrush = new SolidBrush(theme.IsDark ? Color.White : theme.Surface))
                    g.FillEllipse(innerBrush, thumbX - innerR, cy - innerR, innerR * 2, innerR * 2);
            }

            private static GraphicsPath CreatePill(RectangleF rect)
            {
                float d = Math.Min(rect.Height, rect.Width);
                var p = new GraphicsPath();
                p.AddArc(rect.X, rect.Y, d, d, 90, 180);
                p.AddArc(rect.Right - d, rect.Y, d, d, 270, 180);
                p.CloseFigure();
                return p;
            }
        }

        /// <summary>Themed frame that keeps its input centered at any scaling.</summary>
        private sealed class InputFrame : Panel
        {
            private readonly Control _input;
            private readonly int _sideSpace;

            public InputFrame(Control input, int sideSpace)
            {
                _input = input;
                _sideSpace = sideSpace;
            }

            protected override bool ScaleChildren => false; // OnLayout places the input.

            protected override void OnLayout(LayoutEventArgs e)
            {
                base.OnLayout(e);
                int side = LogicalToDeviceUnits(_sideSpace);
                _input.SetBounds(side, Math.Max(1, (Height - _input.PreferredSize.Height) / 2), Math.Max(1, Width - side * 2), 0,
                    BoundsSpecified.Location | BoundsSpecified.Width);
            }
        }

        private class BufferedPanel : Panel
        {
            public BufferedPanel()
            {
                SetStyle(ControlStyles.DoubleBuffer | 
                         ControlStyles.UserPaint | 
                         ControlStyles.AllPaintingInWmPaint |
                         ControlStyles.ResizeRedraw, true);
                UpdateStyles();
            }

            protected override void WndProc(ref Message m)
            {
                if (m.Msg == 0x0014) // WM_ERASEBKGND
                {
                    m.Result = (IntPtr)1;
                    return;
                }
                base.WndProc(ref m);
            }
        }

        private class BufferedTableLayoutPanel : TableLayoutPanel
        {
            public BufferedTableLayoutPanel()
            {
                SetStyle(ControlStyles.DoubleBuffer |
                         ControlStyles.UserPaint |
                         ControlStyles.AllPaintingInWmPaint |
                         ControlStyles.ResizeRedraw, true);
                UpdateStyles();
            }

            protected override void WndProc(ref Message m)
            {
                if (m.Msg == 0x0014) // WM_ERASEBKGND
                {
                    m.Result = (IntPtr)1;
                    return;
                }
                base.WndProc(ref m);
            }
        }
    }
}
