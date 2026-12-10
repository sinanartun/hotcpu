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
        private static readonly Font NavRegularFont = new Font("Segoe UI", 10.5f, FontStyle.Regular);
        private static readonly Font NavBoldFont = new Font("Segoe UI Semibold", 10.5f, FontStyle.Bold);
        private Panel _sidebarPanel = null!;
        private Panel _bottomBar = null!;
        private Label _brandTitleLabel = null!;
        private Label _brandVersionLabel = null!;
        private Button? _activeNavButton;

        // Content Panels
        private Panel _contentPanel = null!;
        private Panel _panelGeneral = null!;
        private Panel _panelColors = null!;
        private Panel _panelSensors = null!;
        private Panel _panelTray = null!;
        private Panel _panelLogging = null!;
        private Panel _panelBenchmark = null!;
        private Panel _panelWidgets = null!;
        
        // Nav Buttons
        private Button _btnGeneral = null!;
        private Button _btnColors = null!;
        private Button _btnSensors = null!;
        private Button _btnTray = null!;
        private Button _btnWidgets = null!;
        private Button _btnLogging = null!;
        private Button _btnBenchmark = null!;

        // Desktop Widget Controls
        private CheckBox _chkShowCpuWidget = null!;
        private CheckBox _chkShowGpuWidget = null!;
        private CheckBox _chkShowCostWidget = null!;
        private TextBox _txtElectricityRate = null!;
        private ComboBox _cmbCurrency = null!;
        private ComboBox _cmbPsuEfficiency = null!;
        private NumericUpDown _numSystemOverhead = null!;
        private Button _btnRefreshMonitors = null!;
        private Panel _monitorListPanel = null!;
        private readonly List<MonitorRow> _monitorRows = new();
        private sealed record MonitorRow(Helpers.ConnectedMonitor Monitor, CheckBox Enabled, NumericUpDown Watts);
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
        private readonly string _origThemeMode;
        private readonly string _origWidgetStyle;
        private readonly double _origWidgetOpacity;
        private bool _saved;

        // Original Fields
        private CheckedListBox _sensorsCheckList = null!;
        private CheckedListBox _traySensorsCheckList = null!;
        private readonly List<HardwareTemps> _availableHardware;
        
        // Category tab controls (sensor visibility)
        private FlowLayoutPanel? _sensorNavPanel;
        private Panel? _sensorContentPanel;
        private Dictionary<string, Button> _categoryButtons = new();
        private Dictionary<string, CheckedListBox> _categoryLists = new();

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
        private NumericUpDown _warmThresholdNum = null!;
        private NumericUpDown _hotThresholdNum = null!;
        private NumericUpDown _criticalThresholdNum = null!;
        private CheckBox _startWithWindowsCheck = null!;
        private CheckBox _showTrayTempCheck = null!;
        private TextBox _benchmarkNameBox = null!;
        private TextBox _benchmarkUrlBox = null!;
        private Label _benchmarkStatusLabel = null!;
        private Label _benchmarkLastResultLabel = null!;
        private Button _benchmarkRunButton = null!;
        private Button _benchmarkRefreshResultButton = null!;
        private Button _benchmarkOpenFolderButton = null!;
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
        private GradientThresholdSlider _gradientSlider = null!;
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
        private System.Windows.Forms.Timer? _refreshTimer;

        public SettingsForm(AppSettings settings, Action onSettingsChanged, List<HardwareTemps> availableHardware, TemperatureService? tempService = null)
        {
            _settings = settings;
            _onSettingsChanged = onSettingsChanged;
            _availableHardware = availableHardware;
            _tempService = tempService;

            _origThemeMode = settings.ThemeMode;
            _origWidgetStyle = settings.WidgetStyle;
            _origWidgetOpacity = settings.WidgetOpacity;
            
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

        private void OnRefreshTimerTick(object? sender, EventArgs e)
        {
            if (_tempService == null) return;
            var reading = _tempService.CurrentReading;
            if (reading == null) return;

            var allSensors = reading.AllTemps
                .SelectMany(t => t.Sensors)
                .DistinctBy(s => s.Identifier)
                .ToDictionary(s => s.Identifier);

            // Update all category lists (value + history for average-based filters)
            foreach (var list in _categoryLists.Values)
            {
                for (int i = 0; i < list.Items.Count; i++)
                {
                    if (list.Items[i] is SensorItem item && allSensors.TryGetValue(item.Id, out var sensor))
                    {
                        if (item.Unit == "°C" && (sensor.Value > 500 || sensor.Value < -50))
                        {
                            System.Diagnostics.Debug.WriteLine($"[HotCPU REFRESH] EXTREME TEMP in CurrentReading: {item.Name} = {sensor.Value}°C (ID: {item.Id})");
                        }
                        item.UpdateFromSensor(sensor);
                    }
                }
                list.Invalidate();
            }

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

        /// <summary>
        /// Checks sensors whose <em>average</em> reading (from history) is
        /// significantly non-zero. Using the instantaneous value missed sensors
        /// that were briefly 0 at click time (idle cores, idle network, etc.).
        /// </summary>
        private void SelectNonZeroSensors()
        {
            var visibleList = _categoryLists.Values.FirstOrDefault(l => l.Visible);
            if (visibleList == null) return;

            // Prefer live history from TemperatureService if available so we
            // don't depend only on whatever snapshot was stored in the item.
            Dictionary<string, SensorTemp>? live = null;
            if (_tempService?.CurrentReading?.AllTemps != null)
            {
                live = _tempService.CurrentReading.AllTemps
                    .SelectMany(h => h.Sensors)
                    .DistinctBy(s => s.Identifier)
                    .ToDictionary(s => s.Identifier);
            }

            for (int i = 0; i < visibleList.Items.Count; i++)
            {
                if (visibleList.Items[i] is not SensorItem item) continue;

                if (live != null && live.TryGetValue(item.Id, out var sensor))
                    item.UpdateFromSensor(sensor);

                visibleList.SetItemChecked(i, item.IsSignificantlyNonZero);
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
                StartupChangeResult.DisabledByUser =>
                    "Windows is blocking HotCPU from starting automatically.\n\n" +
                    "Open Task Manager \u2192 Startup apps and enable HotCPU, or enable it in Settings \u2192 Apps \u2192 Startup.",
                StartupChangeResult.DisabledByPolicy =>
                    "Your organization's policy prevents apps from starting with Windows.\n\n" +
                    "Contact your IT administrator to enable this.",
                _ =>
                    "Could not enable 'Start with Windows'. Please try again or set it manually from Windows Settings \u2192 Apps \u2192 Startup."
            };

            MessageBox.Show(this, message, "Start with Windows", MessageBoxButtons.OK, MessageBoxIcon.Warning);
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
            // Every size below is in 96-DPI pixels. Scale them to the
            // monitor's DPI; without this the window kept its 100% layout
            // while the text grew, so on 150%/200% screens controls overlapped
            // and the Save button could end up out of reach.
            AutoScaleDimensions = new SizeF(96F, 96F);
            AutoScaleMode = AutoScaleMode.Dpi;
            ClientSize = new Size(780, 580);
            FormBorderStyle = FormBorderStyle.Sizable;
            MinimumSize = new Size(640, 440);
            MaximizeBox = false;
            MinimizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;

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
            root.RowStyles.Add(new RowStyle(SizeType.Absolute, 58f));        // bottom bar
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
                e.Graphics.DrawLine(pen, _sidebarPanel.Width - 1, 0, _sidebarPanel.Width - 1, _sidebarPanel.Height);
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
                Padding = new Padding(16, 12, 18, 12),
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

            _panelSensors = new BufferedPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
            BuildSensorsPanel(_panelSensors);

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
            WrapModernInputs(_panelSensors);
            WrapModernInputs(_panelTray);
            WrapModernInputs(_panelWidgets);
            WrapModernInputs(_panelLogging);
            WrapModernInputs(_panelBenchmark);

            _btnGeneral   = CreateNavButton("SettingsForm_Tab_General",   "⚙",  navPanel, _panelGeneral);
            _btnColors    = CreateNavButton("SettingsForm_Tab_Colors",    "🎨", navPanel, _panelColors);
            _btnSensors   = CreateNavButton("SettingsForm_Tab_Sensors",   "📊", navPanel, _panelSensors);
            _btnTray      = CreateNavButton("SettingsForm_Tab_Tray",      "🖥", navPanel, _panelTray);
            _btnWidgets   = CreateNavButtonLiteral("Widgets",             "🧩", navPanel, _panelWidgets);
            _btnLogging   = CreateNavButton("SettingsForm_Tab_Logging",   "📝", navPanel, _panelLogging);
            _btnBenchmark = CreateNavButton("SettingsForm_Tab_Benchmark", "⚡", navPanel, _panelBenchmark);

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
                Padding = new Padding(10, 0, 10, 0),
                Margin = new Padding(10, 0, 0, 0),
                FlatStyle = FlatStyle.Flat,
                Font = RegularUiFont,
                Cursor = Cursors.Hand,
            };
            _cancelButton.Click += (s, e) => Close();
            buttonFlow.Controls.Add(_cancelButton);

            CancelButton = _cancelButton;

            foreach (var panel in new[] { _panelGeneral, _panelColors, _panelSensors, _panelTray, _panelLogging, _panelBenchmark })
                panel.AutoScroll = true;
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
                    int barH = Math.Max(14, b.Height - 16);
                    int barY = (b.Height - barH) / 2;
                    e.Graphics.FillRectangle(pillBrush, 2, barY, 3, barH);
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
            if (_contentPanel.Controls.Contains(_panelGeneral)) HighlightButton(_btnGeneral);
            else if (_contentPanel.Controls.Contains(_panelColors)) HighlightButton(_btnColors);
            else if (_contentPanel.Controls.Contains(_panelSensors)) HighlightButton(_btnSensors);
            else if (_contentPanel.Controls.Contains(_panelTray)) HighlightButton(_btnTray);
            else if (_contentPanel.Controls.Contains(_panelWidgets)) HighlightButton(_btnWidgets);
            else if (_contentPanel.Controls.Contains(_panelLogging)) HighlightButton(_btnLogging);
            else if (_contentPanel.Controls.Contains(_panelBenchmark)) HighlightButton(_btnBenchmark);

            // Update All Content Panels (visible and hidden)
            _contentPanel.Invalidate();
            UpdateControlTheme(_panelGeneral, surfaceColor, textColor, borderColor);
            UpdateControlTheme(_panelColors, surfaceColor, textColor, borderColor);
            UpdateControlTheme(_panelSensors, surfaceColor, textColor, borderColor);
            UpdateControlTheme(_panelTray, surfaceColor, textColor, borderColor);
            UpdateControlTheme(_panelWidgets, surfaceColor, textColor, borderColor);
            UpdateControlTheme(_panelLogging, surfaceColor, textColor, borderColor);
            UpdateControlTheme(_panelBenchmark, surfaceColor, textColor, borderColor);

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

            // Refresh Sensor Nav Buttons (restore active/inactive states)
            var activeCategory = _categoryLists.FirstOrDefault(x => x.Value.Visible).Key;
            if (activeCategory != null)
            {
                ShowSensorCategory(activeCategory);
            }

            if (_themeGalleryBorder != null)
                _themeGalleryBorder.BackColor = theme.Border;
            if (_themeGalleryFlow != null)
            {
                _themeGalleryFlow.BackColor = theme.Header;
                Helpers.ThemeHelper.ApplyScrollBarTheme(_themeGalleryFlow, theme.IsDark);
            }
            foreach (var card in _themeCards.Values)
                card.Invalidate();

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

                foreach (var (style, id, _) in DesktopWidgetForm.StyleCatalog)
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
                if (c is Panel p && p.Tag as string is "ModernInputWrapper" or "ModernListWrapper")
                    continue;

                if (c is TextBox tb)
                {
                    int targetH = Math.Max(28, tb.Height + 6);
                    var wrapper = new Panel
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
                    tb.Width = Math.Max(20, wrapper.Width - 16);
                    tb.Location = new Point(8, Math.Max(3, (wrapper.Height - tb.PreferredHeight) / 2));
                    tb.Anchor = AnchorStyles.Left | AnchorStyles.Right;

                    wrapper.Controls.Add(tb);
                    wrapper.Click += (_, _) => tb.Focus();
                    tb.GotFocus += (_, _) => wrapper.Invalidate();
                    tb.LostFocus += (_, _) => wrapper.Invalidate();
                    wrapper.Resize += (_, _) =>
                    {
                        tb.Width = Math.Max(20, wrapper.Width - 16);
                        tb.Top = Math.Max(3, (wrapper.Height - tb.PreferredHeight) / 2);
                    };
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
                    int targetH = Math.Max(28, num.Height + 6);
                    var wrapper = new Panel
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
                    num.Width = Math.Max(36, wrapper.Width - 10);
                    num.Location = new Point(5, Math.Max(3, (wrapper.Height - num.PreferredHeight) / 2));
                    num.Anchor = AnchorStyles.Left | AnchorStyles.Right;

                    wrapper.Controls.Add(num);
                    num.GotFocus += (_, _) => wrapper.Invalidate();
                    num.LostFocus += (_, _) => wrapper.Invalidate();
                    wrapper.Resize += (_, _) =>
                    {
                        num.Width = Math.Max(36, wrapper.Width - 10);
                        num.Top = Math.Max(3, (wrapper.Height - num.PreferredHeight) / 2);
                    };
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
                    // Lists inside _sensorContentPanel are switched via clb.Visible;
                    // _sensorContentPanel itself provides the 1px themed border.
                    if (container == _sensorContentPanel)
                    {
                        clb.BorderStyle = BorderStyle.None;
                        continue;
                    }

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
                if (c is Panel wp && wp.Tag as string == "ModernInputWrapper")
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

        private void ShowPanel(Panel panel)
        {
            _contentPanel.Controls.Clear();
            _contentPanel.Controls.Add(panel);
            
            // Validate visual state of buttons
            ResetNavButtons();
            if (panel == _panelGeneral) HighlightButton(_btnGeneral);
            else if (panel == _panelColors) HighlightButton(_btnColors);
            else if (panel == _panelSensors) HighlightButton(_btnSensors);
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

            foreach (var btn in new[] { _btnGeneral, _btnColors, _btnSensors, _btnTray, _btnWidgets, _btnLogging, _btnBenchmark })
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
            AddLabel(page, "Tray Text Font", x, y);
            _fontFamilyCombo = CreateComboBox(page, 170, y - 3, 220);
            _fontFamilyCombo.DrawMode = DrawMode.OwnerDrawFixed;
            _fontFamilyCombo.DropDownStyle = ComboBoxStyle.DropDown; 
            _fontFamilyCombo.AutoCompleteMode = AutoCompleteMode.None; // Disable standard auto-complete
            _fontFamilyCombo.DropDownWidth = 250; 
            _fontFamilyCombo.ItemHeight = 20; 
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

            page.Resize += (_, _) =>
            {
                int availW = Math.Max(260, page.ClientSize.Width - (x * 2));
                _themeGalleryBorder.Width = availW;
                int innerW = availW - 2 - SystemInformation.VerticalScrollBarWidth - 16;
                int cardW = Math.Clamp((innerW - (4 * 8)) / 4, 96, 148);
                foreach (var card in _themeCards.Values)
                {
                    if (card.Width != cardW)
                        card.Width = cardW;
                }
            };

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
                    var previewRect = new Rectangle(r.X, r.Y, r.Width, 34);
                    var footerRect = new Rectangle(r.X, r.Y + 34, r.Width, r.Height - 34);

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
                    int dotD = 8;
                    int dotGap = 5;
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
                        capturedName,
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
            AddLabel(page, S("SettingsForm_General_TextColorDark"), 272, y);
            _darkTextColorBtn = CreateColorButton(page, 422, y - 3, Color.White);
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
        }

        private void BuildBenchmarkPanel(Panel page)
        {
            // Double-buffered scrollable host + stack prevent flicker over
            // gradient backgrounds when hovering buttons or typing in inputs.
            var scroll = new BufferedPanel
            {
                Dock = DockStyle.Fill,
                AutoScroll = true,
                Padding = new Padding(16, 12, 16, 12),
                BackColor = Color.Transparent,
            };
            page.Controls.Add(scroll);

            var stack = new BufferedTableLayoutPanel
            {
                ColumnCount = 1,
                RowCount = 12,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                Dock = DockStyle.Top,
                BackColor = Color.Transparent,
                Padding = new Padding(0),
            };
            stack.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100f));
            for (int i = 0; i < 12; i++)
                stack.RowStyles.Add(new RowStyle(SizeType.AutoSize));

            int row = 0;
            void AddRow(Control c, int bottomPad = 8)
            {
                c.Margin = new Padding(0, 0, 8, bottomPad);
                c.Dock = DockStyle.Fill;
                stack.Controls.Add(c, 0, row++);
            }

            AddRow(new Label
            {
                Text = "CPU Benchmark",
                AutoSize = true,
                Font = new Font(Font, FontStyle.Bold),
            }, 4);

            AddRow(new Label
            {
                Text = "Run a 15-second multi-threaded ray-trace race (Rust engine). " +
                       "Score is Raspberry Power: 1.0 = one Raspberry Pi 5. " +
                       "Example: 42.5 means your PC is about 42.5× a Pi 5.",
                AutoSize = true,
                MaximumSize = new Size(580, 0),
                ForeColor = Color.Gray,
            }, 12);

            AddRow(new Label
            {
                Text = "Display name (optional leaderboard name)",
                AutoSize = true,
            }, 2);

            _benchmarkNameBox = new TextBox
            {
                Width = 360,
                Anchor = AnchorStyles.Left | AnchorStyles.Top,
                PlaceholderText = "e.g. Sinan-PC",
            };
            // TextBox does not Dock.Fill well for height; keep natural height.
            _benchmarkNameBox.Margin = new Padding(0, 0, 8, 10);
            stack.Controls.Add(_benchmarkNameBox, 0, row++);

            AddRow(new Label
            {
                Text = "Upload URL (leave empty until remote site is ready)",
                AutoSize = true,
            }, 2);

            _benchmarkUrlBox = new TextBox
            {
                Width = 560,
                Anchor = AnchorStyles.Left | AnchorStyles.Right | AnchorStyles.Top,
                PlaceholderText = "https://your-site.example/api/benchmarks",
            };
            _benchmarkUrlBox.Margin = new Padding(0, 0, 8, 10);
            stack.Controls.Add(_benchmarkUrlBox, 0, row++);

            _benchmarkStatusLabel = new Label
            {
                AutoSize = true,
                MaximumSize = new Size(580, 0),
                Text = "Engine: checking…",
            };
            AddRow(_benchmarkStatusLabel, 10);

            AddRow(new Label
            {
                Text = "Last result",
                AutoSize = true,
                Font = new Font(Font, FontStyle.Bold),
            }, 4);

            // Fixed-height multi-line box so long paths/results scroll inside
            // instead of pushing over the action buttons.
            _benchmarkLastResultLabel = new Label
            {
                AutoSize = false,
                Size = new Size(580, 110),
                MaximumSize = new Size(580, 110),
                Text = "No result yet. Run a benchmark to generate a score.",
            };
            AddRow(_benchmarkLastResultLabel, 10);

            var actions = new FlowLayoutPanel
            {
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                FlowDirection = FlowDirection.LeftToRight,
                WrapContents = true,
                BackColor = Color.Transparent,
                Margin = new Padding(0, 0, 0, 8),
            };

            _benchmarkRunButton = new Button
            {
                Text = "Run benchmark…",
                Size = new Size(140, 32),
                Margin = new Padding(0, 0, 8, 4),
                UseVisualStyleBackColor = true,
            };
            _benchmarkRunButton.Click += (_, _) =>
            {
                _settings.BenchmarkDisplayName = _benchmarkNameBox.Text?.Trim() ?? "";
                _settings.BenchmarkUploadUrl = _benchmarkUrlBox.Text?.Trim() ?? "";
                _settings.Save();
                BenchmarkManager.RunBenchmark(_settings);
            };
            actions.Controls.Add(_benchmarkRunButton);

            _benchmarkRefreshResultButton = new Button
            {
                Text = "Refresh result",
                Size = new Size(120, 32),
                Margin = new Padding(0, 0, 8, 4),
                UseVisualStyleBackColor = true,
            };
            _benchmarkRefreshResultButton.Click += (_, _) => RefreshBenchmarkStatus();
            actions.Controls.Add(_benchmarkRefreshResultButton);

            _benchmarkOpenFolderButton = new Button
            {
                Text = "Open results folder",
                Size = new Size(150, 32),
                Margin = new Padding(0, 0, 8, 4),
                UseVisualStyleBackColor = true,
            };
            _benchmarkOpenFolderButton.Click += (_, _) => OpenBenchmarkResultsFolder();
            actions.Controls.Add(_benchmarkOpenFolderButton);

            stack.Controls.Add(actions, 0, row++);

            var pathHint = new Label
            {
                Text = $"Results file: {BenchmarkManager.LastResultsPath}",
                AutoSize = true,
                MaximumSize = new Size(580, 0),
                ForeColor = Color.Gray,
                Margin = new Padding(0, 4, 8, 12),
            };
            stack.Controls.Add(pathHint, 0, row++);

            scroll.Controls.Add(stack);

            // Keep text boxes full width inside the scroll host without
            // triggering scrollbar resize oscillation or wrapper fights.
            bool resizingFields = false;
            int lastWidth = -1;
            void ResizeFields()
            {
                if (resizingFields) return;
                int w = Math.Max(200, scroll.ClientSize.Width - 40);
                if (Math.Abs(w - lastWidth) < 2) return;

                resizingFields = true;
                lastWidth = w;
                stack.SuspendLayout();
                try
                {
                    Control nameTarget = (_benchmarkNameBox.Parent?.Tag as string == "ModernInputWrapper")
                        ? _benchmarkNameBox.Parent
                        : _benchmarkNameBox;
                    Control urlTarget = (_benchmarkUrlBox.Parent?.Tag as string == "ModernInputWrapper")
                        ? _benchmarkUrlBox.Parent
                        : _benchmarkUrlBox;

                    nameTarget.Width = Math.Min(360, w);
                    urlTarget.Width = w;
                    _benchmarkLastResultLabel.Width = w;
                    _benchmarkLastResultLabel.MaximumSize = new Size(w, 110);
                    _benchmarkStatusLabel.MaximumSize = new Size(w, 0);
                    pathHint.MaximumSize = new Size(w, 0);
                }
                finally
                {
                    stack.ResumeLayout(true);
                    resizingFields = false;
                }
            }
            scroll.Resize += (_, _) => ResizeFields();
            ResizeFields();

            RefreshBenchmarkStatus();
        }

        private void RefreshBenchmarkStatus()
        {
            if (_benchmarkStatusLabel == null || _benchmarkLastResultLabel == null)
                return;

            string? exe = BenchmarkManager.FindBenchmarkExecutable();
            if (string.IsNullOrEmpty(exe))
            {
                _benchmarkStatusLabel.Text =
                    "Engine: not found. Build with  cargo build --release  in the benchmark folder.";
                _benchmarkStatusLabel.ForeColor = Color.OrangeRed;
                if (_benchmarkRunButton != null)
                    _benchmarkRunButton.Enabled = false;
            }
            else
            {
                _benchmarkStatusLabel.Text = $"Engine: ready  ({exe})";
                _benchmarkStatusLabel.ForeColor = Color.ForestGreen;
                if (_benchmarkRunButton != null)
                    _benchmarkRunButton.Enabled = true;
            }

            _benchmarkLastResultLabel.Text = FormatLastBenchmarkResult(BenchmarkManager.LastResultsPath);
        }

        private static string FormatLastBenchmarkResult(string path)
        {
            try
            {
                if (!File.Exists(path))
                    return "No result yet. Run a benchmark to generate a score.";

                using var doc = JsonDocument.Parse(File.ReadAllText(path));
                var root = doc.RootElement;

                string scoreText = "?";
                if (root.TryGetProperty("score", out var s))
                {
                    scoreText = s.ValueKind == JsonValueKind.Number
                        ? s.GetDouble().ToString("0.##", CultureInfo.InvariantCulture)
                        : s.ToString();
                }
                string baseline = root.TryGetProperty("baselineDevice", out var bd)
                    ? bd.GetString() ?? "Raspberry Pi 5"
                    : "Raspberry Pi 5";
                string cpu = root.TryGetProperty("cpuName", out var c) ? c.GetString() ?? "" : "";
                string duration = root.TryGetProperty("durationSecs", out var d)
                    ? d.GetDouble().ToString("0.0", CultureInfo.InvariantCulture)
                    : "?";
                string finished = root.TryGetProperty("finishedAtUtc", out var f)
                    ? f.GetString() ?? ""
                    : "";
                string kind = root.TryGetProperty("benchmarkKind", out var k)
                    ? k.GetString() ?? ""
                    : "";
                long samples = root.TryGetProperty("samples", out var sm) ? sm.GetInt64() : 0;

                string summary;
                if (double.TryParse(scoreText, NumberStyles.Float, CultureInfo.InvariantCulture, out var scoreVal))
                {
                    summary = scoreVal < 1.15 && scoreVal > 0.85
                        ? $"Your computer is about as powerful as one {baseline}."
                        : $"Your computer has the power of about {scoreText} {baseline} boards.";
                }
                else
                {
                    summary = $"Raspberry Power: {scoreText} × {baseline}";
                }

                return
                    $"{summary}\n" +
                    $"Score: {scoreText} × {baseline}\n" +
                    $"CPU: {cpu}\n" +
                    $"Duration: {duration}s  ·  Samples: {samples:N0}\n" +
                    $"Finished: {finished}\n" +
                    $"Kind: {kind}";
            }
            catch (Exception ex)
            {
                return $"Could not read last result: {ex.Message}";
            }
        }

        private static void OpenBenchmarkResultsFolder()
        {
            try
            {
                string path = BenchmarkManager.LastResultsPath;
                string? dir = Path.GetDirectoryName(path);
                if (string.IsNullOrEmpty(dir))
                    return;
                Directory.CreateDirectory(dir);
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
                {
                    FileName = dir,
                    UseShellExecute = true,
                });
            }
            catch (Exception ex)
            {
                MessageBox.Show(
                    $"Could not open results folder:\n{ex.Message}",
                    "Benchmark",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Warning);
            }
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

            // === Gradient Slider ===
            AddLabel(page, "Temperature Thresholds", x, y);
            y += 25;

            _gradientSlider = new GradientThresholdSlider
            {
                Location = new Point(x, y),
                Size = new Size(500, 40),
                WarmThreshold = _settings.WarmThreshold,
                HotThreshold = _settings.HotThreshold,
                CriticalThreshold = _settings.CriticalThreshold,
                CoolColor = _settings.GetCoolColorValue(),
                WarmColor = _settings.GetWarmColorValue(),
                HotColor = _settings.GetHotColorValue(),
                CriticalColor = _settings.GetCriticalColorValue()
            };
            page.Controls.Add(_gradientSlider);
            y += 70;

            // === Threshold Inputs (Synced with Slider) ===
            int colWidth = 120;
            int col1 = x;
            int col2 = x + colWidth + 20;
            int col3 = x + (colWidth + 20) * 2;
            int col4 = x + (colWidth + 20) * 3;

            // Header Labels
            // AddLabel(page, S("SettingsForm_General_WarmThreshold"), col2, y);
            // AddLabel(page, S("SettingsForm_General_HotThreshold"), col3, y);
            
            // Numeric Input Row
            _warmThresholdNum = CreateNumericUpDown(page, col2, y, 30, 99);
            _warmThresholdNum.Width = 80;
            
            _hotThresholdNum = CreateNumericUpDown(page, col3, y, 30, 99);
            _hotThresholdNum.Width = 80;

            _criticalThresholdNum = CreateNumericUpDown(page, col4, y, 30, 99);
            _criticalThresholdNum.Width = 80;
            
            // Labels for inputs
             var l1 =  new Label { Text = "Warm", Location = new Point(col2, y - 20), AutoSize = true };
             var l2 =  new Label { Text = "Hot", Location = new Point(col3, y - 20), AutoSize = true };
             var l3 =  new Label { Text = "Critical", Location = new Point(col4, y - 20), AutoSize = true };
             page.Controls.Add(l1); page.Controls.Add(l2); page.Controls.Add(l3);

            y += 60;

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

            // === Event Wiring ===
            _gradientSlider.ThresholdsChanged += (s, e) =>
            {
                _warmThresholdNum.Value = Math.Clamp(_gradientSlider.WarmThreshold, _warmThresholdNum.Minimum, _warmThresholdNum.Maximum);
                _hotThresholdNum.Value = Math.Clamp(_gradientSlider.HotThreshold, _hotThresholdNum.Minimum, _hotThresholdNum.Maximum);
                _criticalThresholdNum.Value = Math.Clamp(_gradientSlider.CriticalThreshold, _criticalThresholdNum.Minimum, _criticalThresholdNum.Maximum);
            };

            _warmThresholdNum.ValueChanged += (s, e) => _gradientSlider.SetThresholds((int)_warmThresholdNum.Value, _gradientSlider.HotThreshold, _gradientSlider.CriticalThreshold);
            _hotThresholdNum.ValueChanged += (s, e) => _gradientSlider.SetThresholds(_gradientSlider.WarmThreshold, (int)_hotThresholdNum.Value, _gradientSlider.CriticalThreshold);
            _criticalThresholdNum.ValueChanged += (s, e) => _gradientSlider.SetThresholds(_gradientSlider.WarmThreshold, _gradientSlider.HotThreshold, (int)_criticalThresholdNum.Value);

            // Color Changes update slider
            _coolColorBtn.BackColorChanged += (s, e) => { _gradientSlider.CoolColor = _coolColorBtn.BackColor; _gradientSlider.Invalidate(); };
            _warmColorBtn.BackColorChanged += (s, e) => { _gradientSlider.WarmColor = _warmColorBtn.BackColor; _gradientSlider.Invalidate(); };
            _hotColorBtn.BackColorChanged += (s, e) => { _gradientSlider.HotColor = _hotColorBtn.BackColor; _gradientSlider.Invalidate(); };
            _criticalColorBtn.BackColorChanged += (s, e) => { _gradientSlider.CriticalColor = _criticalColorBtn.BackColor; _gradientSlider.Invalidate(); };
        }

        private void BuildSensorsPanel(Panel page)
        {
            var label = new Label
            {
                Text = S("SettingsForm_Sensors_Title"),
                Location = new Point(10, 10),
                AutoSize = true
            };
            page.Controls.Add(label);

            var chkSelectAll = new CheckBox 
            { 
                Text = S("SettingsForm_SelectAll"),
                Location = new Point(10, 415), 
                AutoSize = true,
                UseVisualStyleBackColor = true
            };
            page.Controls.Add(chkSelectAll);

            var btnSelectNonZero = new Button
            {
                Text = "Non-Zero",
                Location = new Point(120, 415), // Adjusted position slightly right
                Size = new Size(80, 23),
                UseVisualStyleBackColor = true
            };
            btnSelectNonZero.Click += (s, e) => SelectNonZeroSensors();
            page.Controls.Add(btnSelectNonZero);



            // === Custom "Tab" Layout for Sensors (to support Dark Mode) ===
            
            // 1. Navigation Buttons Container
            _sensorNavPanel = new FlowLayoutPanel
            {
                Location = new Point(10, 35),
                Size = new Size(540, 30),
                BackColor = Color.Transparent, // Let theme handling set this or keep transparent
                Padding = new Padding(0)
            };
            page.Controls.Add(_sensorNavPanel);

            // 2. Content Container (acts as the 1px themed border for category lists)
            _sensorContentPanel = new Panel
            {
                Tag = "ModernListWrapper",
                Location = new Point(10, 65),
                Size = new Size(540, 340),
                Padding = new Padding(1),
                BorderStyle = BorderStyle.None,
            };
            page.Controls.Add(_sensorContentPanel);

            // Create "tabs" (Buttons + Lists)
            string[] categories = { "CPU", "GPU", "RAM", "Network" };
            
            foreach (var category in categories)
            {
                // Nav Button
                var btn = new Button
                {
                    Text = category,
                    Size = new Size(70, 30),
                    FlatStyle = FlatStyle.Flat,
                    Margin = new Padding(0, 0, 5, 0),
                    Tag = category
                };
                btn.FlatAppearance.BorderSize = 0;
                btn.Click += (s, e) => ShowSensorCategory(category);
                
                _sensorNavPanel.Controls.Add(btn);
                _categoryButtons[category] = btn;

                // Content List
                var list = new CheckedListBox
                {
                    CheckOnClick = true,
                    Dock = DockStyle.Fill,
                    Visible = false // Hidden by default
                };
                _sensorContentPanel.Controls.Add(list);
                _categoryLists[category] = list;
            }

            // Select first category by default
            if (categories.Any())
                ShowSensorCategory(categories[0]);

            // Keep reference to CPU list (compatibility)
            _sensorsCheckList = _categoryLists["CPU"];

            chkSelectAll.CheckedChanged += (s, e) =>
            {
                // Find currently visible list
                var visibleList = _categoryLists.Values.FirstOrDefault(l => l.Visible);
                if (visibleList != null)
                {
                    for (int i = 0; i < visibleList.Items.Count; i++)
                        visibleList.SetItemChecked(i, chkSelectAll.Checked);
                }
            };
        }

        private void ShowSensorCategory(string category)
        {
            // 1. Update Buttons
            bool isDark = Helpers.ThemeHelper.IsDarkMode(_settings);
            Color activeColor = isDark ? Color.FromArgb(80, 80, 80) : Color.FromArgb(180, 180, 180);
            Color inactiveColor = isDark ? Color.FromArgb(50, 50, 50) : Color.FromArgb(220, 220, 220);
            Color textColor = Helpers.ThemeHelper.GetTextColor(isDark);

            foreach (var kvp in _categoryButtons)
            {
                if (kvp.Key == category)
                {
                    kvp.Value.BackColor = activeColor;
                    kvp.Value.Font = BoldUiFont;
                }
                else
                {
                    kvp.Value.BackColor = inactiveColor;
                    kvp.Value.Font = RegularUiFont;
                }
                kvp.Value.ForeColor = textColor;
            }

            // 2. Show Content
            foreach (var kvp in _categoryLists)
            {
                kvp.Value.Visible = (kvp.Key == category);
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
            page.AutoScroll = true;
            int x = 16;
            int y = 12;

            var title = new Label
            {
                Text = "Desktop Widgets",
                Font = BoldUiFont,
                Location = new Point(x, y),
                AutoSize = true,
            };
            page.Controls.Add(title);

            _chkShowCpuWidget = new CheckBox
            {
                Text = "CPU Widget",
                Location = new Point(165, y - 1),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkShowCpuWidget);

            _chkShowGpuWidget = new CheckBox
            {
                Text = "GPU Widget",
                Location = new Point(275, y - 1),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkShowGpuWidget);

            _chkShowCostWidget = new CheckBox
            {
                Text = "Session Cost",
                Location = new Point(385, y - 1),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkShowCostWidget);
            y += 26;

            var styleHeading = new Label
            {
                Text = "Choose a Widget Style (click to preview live):",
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

            page.Resize += (_, _) =>
            {
                int availW = Math.Max(260, page.ClientSize.Width - (x * 2));
                _styleGalleryBorder.Width = availW;

                // Size 4 cards evenly across the available inner width (minus
                // padding and vertical scrollbar) so there's no dead gap on the right.
                int innerW = availW - 2 - SystemInformation.VerticalScrollBarWidth - 16;
                int cardW = Math.Clamp((innerW - (4 * 8)) / 4, 104, 148);
                foreach (var card in _styleCards.Values)
                {
                    if (card.Width != cardW)
                        card.Width = cardW;
                }
            };

            foreach (var (_, id, label) in DesktopWidgetForm.StyleCatalog)
            {
                var capturedId = id;
                var capturedLabel = label;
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
                        float availW = card.Width - 16;
                        float availH = card.Height - 30;
                        float scale = Math.Min(availW / thumb.Width, availH / thumb.Height);
                        scale = Math.Min(scale, 1f);
                        int dw = Math.Max(1, (int)Math.Round(thumb.Width * scale));
                        int dh = Math.Max(1, (int)Math.Round(thumb.Height * scale));
                        int dx = (card.Width - dw) / 2;
                        int dy = 6 + (int)Math.Round((availH - dh) / 2f);
                        g.DrawImage(thumb, new Rectangle(dx, dy, dw, dh));
                    }

                    // Style label at bottom
                    var labelRect = new Rectangle(4, card.Height - 22, card.Width - 8, 18);
                    TextRenderer.DrawText(
                        g,
                        capturedLabel,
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

            // Opacity + Reset Positions row
            AddLabel(page, "Opacity:", x, y + 3);
            _widgetOpacityTrack = new ThemedSlider(() => Helpers.ThemeHelper.GetTheme(_settings))
            {
                Location = new Point(84, y - 2),
                Size = new Size(210, 28),
                Minimum = 50,
                Maximum = 100,
                Value = 94,
            };
            _widgetOpacityValueLabel = new Label
            {
                Text = "94%",
                Location = new Point(302, y + 3),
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
                Text = "Reset Positions",
                Location = new Point(416, y - 2),
                Size = new Size(140, 28),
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
                _settings.Save();
                _onSettingsChanged();
            };
            page.Controls.Add(_btnResetWidgetPos);
            y += 34;

            // Compact 2x2 behavior checkboxes
            _chkWidgetTopMost = new CheckBox
            {
                Text = "Always on Top",
                Location = new Point(x, y),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkWidgetTopMost);

            _chkWidgetLocked = new CheckBox
            {
                Text = "Lock Widget Position",
                Location = new Point(250, y),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkWidgetLocked);
            y += 24;

            _chkWidgetAnimations = new CheckBox
            {
                Text = "Smooth gauge && bar animations",
                Location = new Point(x, y),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkWidgetAnimations);

            _chkPauseInFullscreen = new CheckBox
            {
                Text = "Auto-hide in fullscreen apps / games",
                Location = new Point(250, y),
                AutoSize = true,
                UseVisualStyleBackColor = true,
            };
            page.Controls.Add(_chkPauseInFullscreen);
            y += 30;

            // Session Cost / Power estimation settings
            var costHeading = new Label
            {
                Text = "Session Cost Settings",
                Font = BoldUiFont,
                Location = new Point(x, y),
                AutoSize = true,
            };
            page.Controls.Add(costHeading);
            y += 24;

            AddLabel(page, "Rate / kWh:", x, y + 4);
            _txtElectricityRate = new TextBox
            {
                Location = new Point(x + 82, y + 1),
                Width = 72,
                Text = "0.15",
            };
            page.Controls.Add(_txtElectricityRate);

            AddLabel(page, "Currency:", x + 170, y + 4);
            _cmbCurrency = CreateComboBox(page, x + 236, y, 64);
            _cmbCurrency.Items.AddRange(new object[] { "$", "€", "₺", "£" });

            AddLabel(page, "System Overhead (W):", x + 314, y + 4);
            _numSystemOverhead = new NumericUpDown
            {
                Location = new Point(x + 454, y + 1),
                Width = 68,
                Minimum = 0,
                Maximum = 300,
                Increment = 5,
                Value = 40,
            };
            page.Controls.Add(_numSystemOverhead);
            y += 34;

            AddLabel(page, "PSU Efficiency:", x, y + 4);
            _cmbPsuEfficiency = CreateComboBox(page, x + 102, y, 196);
            foreach (var preset in PsuEfficiencyPresets)
                _cmbPsuEfficiency.Items.Add(preset.Label);
            y += 34;

            // Monitors plug into the wall directly, so they are added on top of the PSU estimate.
            // One row per connected monitor; rows are (re)built by RefreshMonitorRows.
            AddLabel(page, "Monitors:", x, y + 4);
            _btnRefreshMonitors = new Button
            {
                Text = "Refresh",
                Location = new Point(x + 102, y),
                Size = new Size(MonitorRefreshButtonWidth, 26),
                Cursor = Cursors.Hand,
            };
            _btnRefreshMonitors.Click += (_, _) => RefreshMonitorRows(Helpers.MonitorInfoProvider.Refresh());
            page.Controls.Add(_btnRefreshMonitors);
            y += 32;

            _monitorListPanel = new Panel
            {
                Location = new Point(x, y),
                Size = new Size(520, 0),
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
            };
            page.Controls.Add(_monitorListPanel);
        }

        private const int MonitorRefreshButtonWidth = 80;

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

            // Controls created after the form's DPI scaling must be scaled by hand;
            // the Refresh button's width tells how much the form was scaled.
            float scale = _btnRefreshMonitors.Width / (float)MonitorRefreshButtonWidth;

            var rows = new Panel
            {
                Location = Point.Empty,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
            };

            var dimLabels = new List<Label>();
            int y = 0;
            if (monitors.Count == 0)
            {
                var none = new Label { Text = "No monitors detected", Location = new Point(0, y + 4), AutoSize = true };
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
                    Text = monitor.Width > 0 && monitor.Height > 0
                        ? $"{monitor.Name} ({monitor.Width}\u00D7{monitor.Height})"
                        : monitor.Name,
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
                Text = "~20-30 W for a 27\" LED monitor, 40-60 W for large / HDR displays.",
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

            if (_cmbCurrency.SelectedItem is string sym && !string.IsNullOrWhiteSpace(sym))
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
                BorderStyle = BorderStyle.Fixed3D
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
            _chkLogAvg = new CheckBox { Text = S("SettingsForm_Logging_Stats_Avg"), Location = new Point(10, 20), AutoSize = true, UseVisualStyleBackColor = true };
            _chkLogMin = new CheckBox { Text = S("SettingsForm_Logging_Stats_Min"), Location = new Point(70, 20), AutoSize = true, UseVisualStyleBackColor = true };
            _chkLogMax = new CheckBox { Text = S("SettingsForm_Logging_Stats_Max"), Location = new Point(130, 20), AutoSize = true, UseVisualStyleBackColor = true };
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
                Location = new Point(x + 400, y - 2), 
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

                    int dropW = SystemInformation.VerticalScrollBarWidth + 2;
                    var arrowRect = new Rectangle(Width - dropW - 1, 1, dropW, Height - 2);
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
                    using var chevPen = new Pen(Focused ? theme.Accent : theme.DimText, 1.5f)
                    {
                        StartCap = LineCap.Round,
                        EndCap = LineCap.Round,
                        LineJoin = LineJoin.Round,
                    };
                    g.DrawLines(chevPen, new[]
                    {
                        new PointF(cx - 3.5f, cy - 1.5f),
                        new PointF(cx, cy + 2f),
                        new PointF(cx + 3.5f, cy - 1.5f),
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

            string text = cmb.Items[e.Index]?.ToString() ?? "";
            var textBounds = new Rectangle(e.Bounds.X + 4, e.Bounds.Y, Math.Max(1, e.Bounds.Width - 4), e.Bounds.Height);
            TextRenderer.DrawText(e.Graphics, text, cmb.Font, textBounds, textColor, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);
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
                var result = MessageBox.Show(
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
            _settings.WarmThreshold = (int)_warmThresholdNum.Value;
            _settings.HotThreshold = (int)_hotThresholdNum.Value;
            _settings.CriticalThreshold = (int)_criticalThresholdNum.Value;
            if (_fontSizeCombo.SelectedIndex >= 0 && _fontSizeCombo.SelectedIndex < FontSizes.Length)
                _settings.FontSize = FontSizes[_fontSizeCombo.SelectedIndex];
            else
                _settings.FontSize = 14;

            _settings.ThemeMode = GetSelectedThemeId();
            _settings.ShowCpuWidget = _chkShowCpuWidget.Checked;
            _settings.ShowGpuWidget = _chkShowGpuWidget.Checked;
            _settings.ShowCostWidget = _chkShowCostWidget.Checked;
            ApplyCostWidgetInputsToSettings();
            _settings.WidgetTopMost = _chkWidgetTopMost.Checked;
            _settings.WidgetLocked = _chkWidgetLocked.Checked;
            _settings.EnableWidgetAnimations = _chkWidgetAnimations.Checked;
            _settings.PauseWidgetsInFullscreen = _chkPauseInFullscreen.Checked;
            _settings.WidgetOpacity = _widgetOpacityTrack.Value / 100.0;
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

            string[] popularCultures =
            {
                "en-US", // English
                "zh-CN", // Chinese (Simplified)
                "es-ES", // Spanish
                "hi-IN", // Hindi
                "ar-SA", // Arabic
                "bn-BD", // Bengali
                "pt-BR", // Portuguese
                "ru-RU", // Russian
                "ja-JP", // Japanese
                "pa-IN", // Punjabi
                "de-DE", // German
                "fr-FR", // French
                "ur-PK", // Urdu
                "id-ID", // Indonesian
                "vi-VN", // Vietnamese
                "ko-KR", // Korean
                "it-IT", // Italian
                "tr-TR", // Turkish
                "ta-IN", // Tamil
                "te-IN", // Telugu
                "mr-IN", // Marathi
                "fa-IR", // Persian
                "sw-KE", // Swahili
                "nl-NL", // Dutch
                "pl-PL"  // Polish
            };

            foreach (var code in popularCultures)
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

            _warmThresholdNum.Value = _settings.WarmThreshold;
            _hotThresholdNum.Value = _settings.HotThreshold;
            _criticalThresholdNum.Value = _settings.CriticalThreshold;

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
            _benchmarkNameBox.Text = _settings.BenchmarkDisplayName ?? "";
            _benchmarkUrlBox.Text = _settings.BenchmarkUploadUrl ?? "";

            // Desktop Widgets
            _chkShowCpuWidget.Checked = _settings.ShowCpuWidget;
            _chkShowGpuWidget.Checked = _settings.ShowGpuWidget;
            _chkShowCostWidget.Checked = _settings.ShowCostWidget;
            _txtElectricityRate.Text = _settings.ElectricityRatePerKwh.ToString("0.####", CultureInfo.InvariantCulture);
            int curIdx = _cmbCurrency.Items.IndexOf(_settings.CurrencySymbol);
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
            SelectWidgetStyle(_settings.WidgetStyle, notifyLive: false);

            // Colors
            _useGradientCheck.Checked = _settings.UseGradientColors;
            _coolColorBtn.BackColor = _settings.GetCoolColorValue();
            _warmColorBtn.BackColor = _settings.GetWarmColorValue();
            _hotColorBtn.BackColor = _settings.GetHotColorValue();
            _criticalColorBtn.BackColor = _settings.GetCriticalColorValue();
            UpdateColorButtonsEnabled();

            // Sensors - populate by category
            foreach (var list in _categoryLists.Values)
                list.Items.Clear();
                
            foreach (var hw in _availableHardware)
            {
                // Determine which category this hardware belongs to
                string category = GetHardwareCategory(hw.Type);
                
                // Debug: Log hardware types
                System.Diagnostics.Debug.WriteLine($"[HotCPU SETTINGS] Hardware: {hw.Name}, Type: {hw.Type}, Category: {category}, Sensors: {hw.Sensors.Count}");
                
                if (_categoryLists.TryGetValue(category, out var targetList))
                {
                    foreach (var sensor in hw.Sensors)
                    {
                        bool isVisible = !_settings.HiddenSensorIds.Contains(sensor.Identifier);
                        string displayName = $"{hw.Name} - {sensor.Name}";
                        targetList.Items.Add(new SensorItem(displayName, sensor.Identifier, sensor.Value, sensor.Unit, sensor.History), isVisible);
                    }
                }
            }

            // Tray Sensors
            _traySensorsCheckList.Items.Clear();
            foreach (var hw in _availableHardware)
            {
                foreach (var sensor in hw.Sensors)
                {
                    bool isSelected = _settings.TraySensorIds.Contains(sensor.Identifier);
                    string displayName = $"{hw.Name} - {sensor.Name}";
                    _traySensorsCheckList.Items.Add(new SensorItem(displayName, sensor.Identifier, sensor.Value, sensor.Unit, sensor.History), isSelected);
                }
            }

            // Logging
            _chkEnableLogging.Checked = _settings.LogEnabled;
            _txtLogPath.Text = _settings.LogPath;
            _numLogInterval.Value = Math.Max(1, _settings.LogIntervalSeconds);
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
                    _logSensorsCheckList.Items.Add(new SensorItem(displayName, sensor.Identifier, sensor.Value, sensor.Unit, sensor.History), isLogged);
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
            /// <summary>Recent samples from TemperatureService (may be empty on first paint).</summary>
            public float[] History { get; private set; }

            public SensorItem(string name, string id, float value, string unit, float[]? history = null)
            {
                Name = name;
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
                if (Unit == "B/s")
                    return $"{Name} ({HotCPU.Helpers.StringHelper.FormatBytesPerSecond(Value)})";

                var rounded = (int)Math.Round(Value);
                // If unit is small/integer based, round it. If float based like Volts, keep decimals
                string valStr = Unit == "°C" || Unit == "RPM" || Unit == "%" ? rounded.ToString() : Value.ToString("F1");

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

            _settings.WarmThreshold = (int)_warmThresholdNum.Value;
            _settings.HotThreshold = (int)_hotThresholdNum.Value;
            _settings.CriticalThreshold = (int)_criticalThresholdNum.Value;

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
            ApplyCostWidgetInputsToSettings();
            _settings.WidgetTopMost = _chkWidgetTopMost.Checked;
            _settings.WidgetLocked = _chkWidgetLocked.Checked;
            _settings.EnableWidgetAnimations = _chkWidgetAnimations.Checked;
            _settings.PauseWidgetsInFullscreen = _chkPauseInFullscreen.Checked;
            _settings.WidgetOpacity = _widgetOpacityTrack.Value / 100.0;
            _settings.WidgetStyle = _selectedWidgetStyleId;
            _settings.SetLightTextColor(_lightTextColorBtn.BackColor);
            _settings.SetDarkTextColor(_darkTextColorBtn.BackColor);

            if (_languageCombo.SelectedItem is LanguageOption selectedLanguage)
            {
                _settings.Language = selectedLanguage.CultureCode;
            }

            _settings.StartWithWindows = _startWithWindowsCheck.Checked;
            _settings.ShowTrayIconTemperature = _showTrayTempCheck.Checked;
            _settings.BenchmarkDisplayName = _benchmarkNameBox.Text?.Trim() ?? "";
            _settings.BenchmarkUploadUrl = _benchmarkUrlBox.Text?.Trim() ?? "";
            _settings.UseGradientColors = _useGradientCheck.Checked;

            _settings.SetCoolColor(_coolColorBtn.BackColor);
            _settings.SetWarmColor(_warmColorBtn.BackColor);
            _settings.SetHotColor(_hotColorBtn.BackColor);
            _settings.SetCriticalColor(_criticalColorBtn.BackColor);

            // Update hidden sensors - collect from all category lists
            // Build new lists and swap them in with a single assignment. The
            // logger and temperature timers read these lists from other
            // threads, so they must never see a list being cleared and refilled.
            var hiddenIds = new List<string>();
            foreach (var list in _categoryLists.Values)
            {
                for (int i = 0; i < list.Items.Count; i++)
                {
                    // If UNCHECKED, it means hidden
                    if (!list.GetItemChecked(i))
                    {
                        if (list.Items[i] is SensorItem item)
                        {
                            hiddenIds.Add(item.Id);
                        }
                    }
                }
            }

            // Update System Startup logic and surface the real outcome. Silent failure here
            // used to leave the checkbox on while Windows ignored the request.
            var startupResult = await StartupManager.TrySetStartupEnabledAsync(_startWithWindowsCheck.Checked);
            HandleStartupResult(startupResult, _startWithWindowsCheck.Checked);

            // Re-read actual state so the persisted flag reflects reality, not intent.
            _settings.StartWithWindows = await StartupManager.IsStartupEnabledAsync();
            _startWithWindowsCheck.Checked = _settings.StartWithWindows;

            _settings.HiddenSensorIds = hiddenIds;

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
            int nameWidth = 180; // Increased width for name since we have more space
            Rectangle nameRect = new Rectangle(e.Bounds.X + 4, e.Bounds.Y, nameWidth, e.Bounds.Height); // Added 4px padding
            TextRenderer.DrawText(e.Graphics, fontName, cmb.Font, nameRect, mbText, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);

            // 2. Draw Sample Temp
            // Get current temp
            float currentTemp = 0;
            if (_tempService?.CurrentReading != null && _settings.TraySensorIds.Count > 0) 
            {
                // Try to find the first monitored sensor
                var targetId = _settings.TraySensorIds[0];
                var sensor = _tempService.CurrentReading.AllTemps
                    .SelectMany(h => h.Sensors)
                    .FirstOrDefault(s => s.Identifier == targetId);
                if (sensor != null) currentTemp = sensor.Value;
            }
            
            // If no temp (or 0), show dummy
            string sampleText = currentTemp > 0 ? $"{(int)Math.Round(currentTemp)}" : "88";
            
            // Determine Color
            Color sampleColor = _settings.GetCoolColorValue();
            if (currentTemp >= _settings.CriticalThreshold) sampleColor = _settings.GetCriticalColorValue();
            else if (currentTemp >= _settings.HotThreshold) sampleColor = _settings.GetHotColorValue();
            else if (currentTemp >= _settings.WarmThreshold) sampleColor = _settings.GetWarmColorValue();

            // Draw Sample
            using (var font = new Font(fontName, cmb.Font.Size + 2, FontStyle.Regular))
            using (var brush = new SolidBrush(sampleColor))
            {
                // Right align
                // We use Graphics.DrawString for the custom font/brush
                e.Graphics.DrawString(sampleText, font, brush, e.Bounds.X + nameWidth + 5, e.Bounds.Y + 1);
            }
        }

        // Shared fonts for nav / category buttons. These used to be created on
        // every tab switch and never disposed (GDI handle leak).
        private Font? _regularUiFont;
        private Font? _boldUiFont;
        private Font RegularUiFont => _regularUiFont ??= new Font(Font, FontStyle.Regular);
        private Font BoldUiFont => _boldUiFont ??= new Font(Font, FontStyle.Bold);

        protected override void Dispose(bool disposing)
        {
            base.Dispose(disposing); // controls first, then the fonts they used
            if (disposing)
            {
                foreach (var bmp in _styleThumbnails.Values)
                    bmp.Dispose();
                _styleThumbnails.Clear();
                _previewWidget?.Dispose();
                _regularUiFont?.Dispose();
                _boldUiFont?.Dispose();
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
                            || Math.Abs(_settings.WidgetOpacity - _origWidgetOpacity) > 0.001;
                if (changed)
                {
                    _settings.ThemeMode = _origThemeMode;
                    _settings.WidgetStyle = _origWidgetStyle;
                    _settings.WidgetOpacity = _origWidgetOpacity;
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

            public int WarmThreshold { get; set; } = 60;
            public int HotThreshold { get; set; } = 80;
            public int CriticalThreshold { get; set; } = 90;

            public Color CoolColor { get; set; } = Color.White;
            public Color WarmColor { get; set; } = Color.Orange;
            public Color HotColor { get; set; } = Color.OrangeRed;
            public Color CriticalColor { get; set; } = Color.Red;

            private int _min = 0;
            private int _max = 99; // 0 to 99 C
            private int _thumbSize = 12;
            private int _dragIndex = -1; // 0=Warm, 1=Hot, 2=Critical

            public GradientThresholdSlider()
            {
                SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
                Cursor = Cursors.Hand;
            }

            public void SetThresholds(int warm, int hot, int critical)
            {
                WarmThreshold = Math.Clamp(warm, _min, _max);
                HotThreshold = Math.Clamp(hot, WarmThreshold + 1, _max);
                CriticalThreshold = Math.Clamp(critical, HotThreshold + 1, _max);
                Invalidate();
                ThresholdsChanged?.Invoke(this, EventArgs.Empty);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                // Clear background with set color (important for AllPaintingInWmPaint)
                e.Graphics.Clear(BackColor);
                
                var g = e.Graphics;
                g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;

                int trackHeight = 10;
                int trackY = (Height - trackHeight) / 2;
                Rectangle trackRect = new Rectangle(_thumbSize / 2, trackY, Width - _thumbSize, trackHeight);

                // Draw Track Background
                using (var path = GetRoundedRect(trackRect, 4))
                using (var brush = new System.Drawing.Drawing2D.LinearGradientBrush(trackRect, CoolColor, CriticalColor, 0f))
                {
                    // Create a blended gradient based on positions
                    var blend = new System.Drawing.Drawing2D.ColorBlend(4);
                    blend.Colors = new[] { CoolColor, WarmColor, HotColor, CriticalColor };
                    
                    // Normalize positions to 0.0 - 1.0
                    float posWarm = Normalize(WarmThreshold);
                    float posHot = Normalize(HotThreshold);
                    float posCrit = Normalize(CriticalThreshold);
                    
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
                DrawThumb(g, trackRect, WarmThreshold, WarmColor);
                DrawThumb(g, trackRect, HotThreshold, HotColor);
                DrawThumb(g, trackRect, CriticalThreshold, CriticalColor);
            }

            private void DrawThumb(Graphics g, Rectangle trackRect, int value, Color color)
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
                using (var pen = new Pen(Color.White, 2))
                    g.DrawEllipse(pen, thumbRect);
            }

            private float Normalize(int val)
            {
                return Math.Clamp((float)(val - _min) / (_max - _min), 0f, 1f);
            }

            private int CheckThumbHit(int mouseX, Rectangle trackRect)
            {
                // Find closest thumb
                int[] vals = { WarmThreshold, HotThreshold, CriticalThreshold };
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
                int trackHeight = 10;
                int trackY = (Height - trackHeight) / 2;
                Rectangle trackRect = new Rectangle(_thumbSize / 2, trackY, Width - _thumbSize, trackHeight);
                
                _dragIndex = CheckThumbHit(e.X, trackRect);
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                base.OnMouseMove(e);
                if (e.Button == MouseButtons.Left && _dragIndex != -1)
                {
                    int trackHeight = 10;
                    int trackY = (Height - trackHeight) / 2;
                    Rectangle trackRect = new Rectangle(_thumbSize / 2, trackY, Width - _thumbSize, trackHeight);

                    float norm = (float)(e.X - trackRect.X) / trackRect.Width;
                    int val = (int)(_min + (norm * (_max - _min)));
                    val = Math.Clamp(val, _min, _max);

                    if (_dragIndex == 0) // Warm
                    {
                        WarmThreshold = Math.Clamp(val, _min, HotThreshold - 1);
                    }
                    else if (_dragIndex == 1) // Hot
                    {
                        HotThreshold = Math.Clamp(val, WarmThreshold + 1, CriticalThreshold - 1);
                    }
                    else if (_dragIndex == 2) // Crit
                    {
                        CriticalThreshold = Math.Clamp(val, HotThreshold + 1, _max);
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
                    ControlStyles.ResizeRedraw,
                    true);
                BackColor = Color.Transparent;
                Cursor = Cursors.Hand;
            }

            private void UpdateFromMouseX(int x)
            {
                int pad = 9;
                int trackW = Math.Max(1, Width - pad * 2);
                float ratio = Math.Clamp((float)(x - pad) / trackW, 0f, 1f);
                Value = _minimum + (int)Math.Round(ratio * (_maximum - _minimum));
            }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                base.OnMouseDown(e);
                if (e.Button == MouseButtons.Left)
                {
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

                float pad = 9f;
                float trackW = Math.Max(1f, Width - pad * 2);
                float trackH = 5f;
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
                float r = (_dragging || _hovered) ? 8f : 7f;
                using (var outerBrush = new SolidBrush(theme.Accent))
                    g.FillEllipse(outerBrush, thumbX - r, cy - r, r * 2, r * 2);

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
