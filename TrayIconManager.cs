using HotCPU.Localization;
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>
    /// Manages the system tray icon, context menu, and temperature display.
    /// </summary>
    internal sealed class TrayIconManager : IDisposable
    {
        // Dictionary of SensorID -> NotifyIcon
        private readonly Dictionary<string, NotifyIcon> _notifyIcons = new();
        
        private readonly TemperatureService _temperatureService;
        private readonly LoggerService _loggerService;
        private readonly AppSettings _settings;
        private readonly Action _exitAction;
        private readonly Func<Task> _startSensors;
        private readonly ContextMenuStrip _contextMenu;
        private bool _disposed;

        // Hidden control whose window handle is created on the UI thread in the
        // constructor. Used to marshal sensor updates from the timer thread.
        // (A ContextMenuStrip has no handle until it is first opened, so its
        // InvokeRequired returns false on any thread before that.)
        private readonly Control _uiInvoker = new Control();
        private readonly SessionPowerTracker _powerTracker;
        private readonly SessionSystemMetricsTracker _systemMetricsTracker = new();
        private readonly DiskMonitor _diskMonitor = new();
        private readonly List<WidgetEntry> _widgets;
        private readonly GlobalHotkey _hotkey = new();
        private bool _widgetsHidden; // by the shortcut or the menu, until shown again
        private ToolStripMenuItem? _hideWidgetsItem;
        private ToolStripMenuItem? _clickThroughItem;
        private readonly WidgetLayoutManager _widgetLayout;
        private readonly System.Windows.Forms.Timer _displayChangeTimer = new() { Interval = 750 };
        private bool _widgetLayoutPaused;
        private bool _displaysChanged;
        private bool _driverWarningShown;
        private ToolStripMenuItem? _driverStatusItem;
        private ToolStripMenuItem? _retrySensorsItem;
        private bool _skippedHardwareShown;
        private readonly TemperatureAlertMonitor _alertMonitor = new();
        private readonly System.Windows.Forms.Timer _updateTimer = new() { Interval = 60_000 };
        private readonly UpdateReminder _updates;
        private UpdateForm? _updateForm;
        private ErrorReportForm? _errorReportForm;

        public TrayIconManager(TemperatureService temperatureService, LoggerService loggerService, AppSettings settings, Action exitAction, Func<Task> startSensors)
        {
            _temperatureService = temperatureService;
            _loggerService = loggerService;
            _settings = settings;
            _exitAction = exitAction;
            _startSensors = startSensors;
            _powerTracker = new SessionPowerTracker(settings);
            _ = _uiInvoker.Handle; // force handle creation on the UI thread

            DebugLog.Info("Tray", $"TrayIconManager ctor; log path = {DebugLog.LogPath}");

            _widgets = CreateWidgetEntries();
            _contextMenu = CreateContextMenu();

            _temperatureService.TemperatureChanged += OnTemperatureChanged;
            
            // Initial update
            if (_temperatureService.CurrentReading != null)
            {
                _powerTracker.RecordReading(_temperatureService.CurrentReading);
                _systemMetricsTracker.RecordReading(_temperatureService.CurrentReading);
            }
            UpdateTrayIcons();

            _widgetLayout = new WidgetLayoutManager(_settings.Save, GetShownWidgets, _settings.GetArrangedSpots);
            _displayChangeTimer.Tick += (_, _) =>
            {
                _displayChangeTimer.Stop();
                _widgetLayout.Update(force: _displaysChanged);
                _displaysChanged = false;
            };
            Microsoft.Win32.SystemEvents.DisplaySettingsChanged += OnDisplaySettingsChanged;

            // Restore any desktop widgets that were enabled on the previous run.
            _widgetLayoutPaused = true;
            foreach (var entry in _widgets.Where(e => e.IsEnabled())) SetWidgetVisible(entry, true, persist: false);
            _widgetLayoutPaused = false;
            UpdateWidgetLayout();

            _hotkey.Pressed += ToggleWidgetsHidden;
            ApplyHotkey();

            _updates = new UpdateReminder(_settings, StoreUpdates.FindAsync,
                () => _disposed || _driverSetupForm != null || Helpers.FullscreenDetector.IsFullscreenAppActive(), ShowUpdate);
            _updateTimer.Tick += async (_, _) =>
            {
                try { await _updates.TickAsync(DateTime.UtcNow); }
                catch (Exception ex) { DebugLog.Error("Update", "Showing the update failed", ex); }
                try { AskAboutErrorReports(); }
                catch (Exception ex) { DebugLog.Error("Report", "Asking about error reports failed", ex); }
            };
            _updateTimer.Start();
        }

        private async Task<UpdateCheckResult> CheckForUpdatesNowAsync()
        {
            var result = await _updates.CheckNowAsync(DateTime.UtcNow);
            if (result == UpdateCheckResult.Found) _updateForm?.Activate(); // The user is waiting for it.
            return result;
        }

        private void ShowUpdate()
        {
            if (_disposed || _updateForm is { IsDisposed: false }) return;
            using var scaling = Helpers.ScalingScope.MainMonitor();
            _updateForm = new UpdateForm(Helpers.ThemeHelper.GetTheme(_settings), StoreUpdates.OpenProductPage);
            _updateForm.Show();
        }

        /// <summary>Only after an error, and never over a game, a video or another window of HotCPU.</summary>
        private void AskAboutErrorReports()
        {
            if (ErrorReporter.Current is not { NeedsPermission: true } reporter) return;
            if (_disposed || _errorReportForm is { IsDisposed: false } || _updateForm is { IsDisposed: false } || _driverSetupForm != null
                || _settingsWindow.Current != null || Helpers.FullscreenDetector.IsFullscreenAppActive()) return;
            using var scaling = Helpers.ScalingScope.MainMonitor();
            _errorReportForm = new ErrorReportForm(Helpers.ThemeHelper.GetTheme(_settings), reporter.Answer);
            _errorReportForm.Show();
        }

        /// <summary>One kind of desktop widget: its setting, its window and its menu item.</summary>
        private sealed class WidgetEntry
        {
            public required string NameKey { get; init; }
            public required Func<bool> IsEnabled { get; init; }
            public required Action<bool> SetEnabled { get; init; }
            public required Func<IDesktopWidget> Create { get; init; }
            /// <summary>Hands the latest values to the window.</summary>
            public required Action<IDesktopWidget, TemperatureReading> Update { get; init; }
            public IDesktopWidget? Window { get; set; }
            public ToolStripMenuItem? MenuItem { get; set; }

            public bool IsOpen => Window is { IsDisposed: false };
        }

        private List<WidgetEntry> CreateWidgetEntries() => new()
        {
            new()
            {
                NameKey = "Widget_Cpu",
                IsEnabled = () => _settings.ShowCpuWidget,
                SetEnabled = v => _settings.ShowCpuWidget = v,
                Create = () =>
                {
                    var widget = new DesktopWidgetForm(DesktopWidgetKind.Cpu, _settings);
                    widget.DriverSetupRequested += ShowDriverSetup;
                    return widget;
                },
                Update = (w, reading) => ((DesktopWidgetForm)w).UpdateData(reading),
            },
            new()
            {
                NameKey = "Widget_Gpu",
                IsEnabled = () => _settings.ShowGpuWidget,
                SetEnabled = v => _settings.ShowGpuWidget = v,
                Create = () => new DesktopWidgetForm(DesktopWidgetKind.Gpu, _settings),
                Update = (w, reading) => ((DesktopWidgetForm)w).UpdateData(reading),
            },
            new()
            {
                NameKey = "Widget_Cost",
                IsEnabled = () => _settings.ShowCostWidget,
                SetEnabled = v => _settings.ShowCostWidget = v,
                Create = () => new CostWidgetForm(_settings, _powerTracker),
                Update = (w, reading) =>
                {
                    var cost = (CostWidgetForm)w;
                    cost.Devices = string.Join("\n", reading.AllTemps
                        .Where(h => h.Type == "Cpu" || h.Type.StartsWith("Gpu", StringComparison.Ordinal)).Select(h => h.Name));
                    cost.UpdateSnapshot(_powerTracker.GetSnapshot());
                },
            },
            new()
            {
                NameKey = "Widget_Ram",
                IsEnabled = () => _settings.ShowRamWidget,
                SetEnabled = v => _settings.ShowRamWidget = v,
                Create = () => new RamWidgetForm(_settings),
                Update = (w, _) => ((RamWidgetForm)w).UpdateSnapshot(_systemMetricsTracker.GetRamSnapshot()),
            },
            new()
            {
                NameKey = "Widget_Network",
                IsEnabled = () => _settings.ShowNetworkWidget,
                SetEnabled = v => _settings.ShowNetworkWidget = v,
                Create = () => new NetworkWidgetForm(_settings, _systemMetricsTracker),
                Update = (w, _) => ((NetworkWidgetForm)w).UpdateSnapshot(_systemMetricsTracker.GetNetworkSnapshot()),
            },
            new()
            {
                NameKey = "Widget_Disk",
                IsEnabled = () => _settings.ShowDiskWidget,
                SetEnabled = v => _settings.ShowDiskWidget = v,
                Create = () => new DiskWidgetForm(_settings),
                Update = (w, reading) => _diskMonitor.Poll(reading, disks =>
                {
                    try { _uiInvoker.BeginInvoke(() => ((DiskWidgetForm)w).UpdateDisks(disks)); }
                    catch (InvalidOperationException) { } // The app is closing.
                }),
            },
        };

        private IEnumerable<IArrangeableWidget> GetShownWidgets()
        {
            foreach (var entry in _widgets)
                if (entry.IsEnabled() && entry.Window != null) yield return entry.Window;
        }

        private void UpdateWidgetLayout()
        {
            if (!_widgetLayoutPaused) _widgetLayout.Update();
        }

        private void OnDisplaySettingsChanged(object? sender, EventArgs e)
        {
            // Windows moves the windows itself while monitors come and go, so
            // wait until that has settled. May arrive on another thread.
            try
            {
                _uiInvoker.BeginInvoke(() =>
                {
                    if (_disposed) return;
                    _displaysChanged = true;
                    RestartDisplayChangeTimer();
                });
            }
            catch (InvalidOperationException) { }
        }

        private void OnWidgetDpiChanged(object? sender, DpiChangedEventArgs e) => RestartDisplayChangeTimer();

        private void RestartDisplayChangeTimer()
        {
            if (_disposed) return;
            _displayChangeTimer.Stop();
            _displayChangeTimer.Start();
        }

        private void OnThemeChangedFromChild()
        {
            Helpers.ThemeHelper.ApplyMenuTheme(_contextMenu, _settings);
            UpdateTrayIcons();
            foreach (var entry in _widgets) entry.Window?.RefreshTheme();
            _settingsWindow.Current?.RefreshTheme();
        }

        private void SetWidgetVisible(WidgetEntry entry, bool visible, bool persist = true)
        {
            if (persist)
            {
                entry.SetEnabled(visible);
                _settings.Save();
                // Turning a widget on means wanting to see it.
                if (visible) SetWidgetsHidden(false);
            }

            if (visible)
            {
                if (!entry.IsOpen)
                {
                    var widget = entry.Create();
                    widget.ThemeChanged += OnThemeChangedFromChild;
                    widget.WidgetOptionsChanged += SyncAllWidgetOptions;
                    widget.Dropped += _widgetLayout.OnDropped;
                    widget.DpiChanged += OnWidgetDpiChanged;
                    widget.HiddenByUser += () =>
                    {
                        if (entry.MenuItem != null) entry.MenuItem.Checked = false;
                        UpdateHideWidgetsItem();
                        UpdateWidgetLayout();
                    };
                    entry.Window = widget;
                }

                var window = entry.Window!;
                var reading = _temperatureService.CurrentReading;
                if (reading != null) entry.Update(window, reading);
                window.RefreshTheme();
                // Don't pop a widget over a fullscreen game/video; it appears
                // when the fullscreen app closes.
                if (!window.IsFullscreenSuspended && ShouldSuspendWidgets())
                    window.SetFullscreenSuspended(true);
                if (!window.Visible && !window.IsFullscreenSuspended) window.Show();
            }
            else
            {
                entry.Window?.Hide();
            }

            if (entry.MenuItem != null) entry.MenuItem.Checked = visible;
            UpdateHideWidgetsItem();
            UpdateWidgetLayout();
        }

        private bool ShouldSuspendWidgets() => _widgetsHidden || IsFullscreenPauseActive();

        private void ToggleWidgetsHidden() => SetWidgetsHidden(!_widgetsHidden);

        private void SetWidgetsHidden(bool hidden)
        {
            _widgetsHidden = hidden;
            bool suspend = ShouldSuspendWidgets();
            foreach (var entry in _widgets) entry.Window?.SetFullscreenSuspended(suspend);
            UpdateHideWidgetsItem();
        }

        private void UpdateHideWidgetsItem()
        {
            if (_hideWidgetsItem == null) return;
            _hideWidgetsItem.Text = S(_widgetsHidden ? "Tray_Menu_ShowWidgets" : "Tray_Menu_HideWidgets");
            _hideWidgetsItem.ShortcutKeyDisplayString = _hotkey.Active?.ToString();
            _hideWidgetsItem.Enabled = _widgets.Any(e => e.IsEnabled());
        }

        private void ApplyHotkey()
        {
            var wanted = HotkeyCombo.Parse(_settings.WidgetHotkey);
            if (!_hotkey.Set(wanted))
            {
                DebugLog.Info("Tray", $"Shortcut {wanted} is taken by another program");
                ShowBalloonText("HotCPU", LocalizationService.Format("Hotkey_InUse", wanted.ToString()!));
            }
            UpdateHideWidgetsItem();
        }

        private void SyncAllWidgetOptions()
        {
            foreach (var entry in _widgets) entry.Window?.SyncOptionsFromSettings();
            if (_clickThroughItem != null) _clickThroughItem.Checked = _settings.WidgetClickThrough;
            UpdateWidgetLayout();
        }

        private bool IsFullscreenPauseActive()
        {
            try
            {
                return _settings.PauseWidgetsInFullscreen
                    && Helpers.FullscreenDetector.IsFullscreenAppActive();
            }
            catch
            {
                return false;
            }
        }

        private static string S(string key) => HotCPU.Localization.LocalizationService.GetString(key);

        private void OnNotifyIconMouseClick(object? sender, MouseEventArgs e)
        {
            DebugLog.Info("Tray", $"MouseClick button={e.Button} cursor=({Cursor.Position.X},{Cursor.Position.Y})");
            if (e.Button != MouseButtons.Left)
            {
                return;
            }

            ShowSettings();
        }

        private void OnNotifyIconDoubleClick(object? sender, EventArgs e)
        {
            DebugLog.Info("Tray", "DoubleClick");
            ShowSettings();
        }

        private ContextMenuStrip CreateContextMenu()
        {
            var menu = new ContextMenuStrip { RightToLeft = RtlLayout.Direction };

            menu.Opened += (_, _) => DebugLog.Info("Menu", "Opened");
            menu.Closed += (_, e) => DebugLog.Info("Menu", $"Closed reason={e.CloseReason}");
            menu.ItemClicked += (_, e) => DebugLog.Info("Menu", $"ItemClicked raw: {e.ClickedItem?.Text}");

            _driverStatusItem = new ToolStripMenuItem(S("Tray_Menu_InstallPawnIo"))
            {
                Visible = false,
            };
            _driverStatusItem.Click += (s, e) =>
            {
                DebugLog.Info("Menu", "Install PawnIO clicked");
                ShowDriverSetup();
            };

            _retrySensorsItem = new ToolStripMenuItem(S("Tray_Menu_RetrySensors"))
            {
                Visible = false,
            };
            _retrySensorsItem.Click += async (s, e) =>
            {
                DebugLog.Info("Menu", "Retry skipped sensors clicked");
                _retrySensorsItem.Enabled = false;
                try { await Task.Run(() => _temperatureService.RetrySkippedHardware()); }
                catch (Exception ex) { DebugLog.Error("Menu", "Retrying skipped sensors failed", ex); }
                finally { _retrySensorsItem.Enabled = true; }
            };

            var benchmarkItem = new ToolStripMenuItem(S("Tray_Menu_Benchmark"));
            benchmarkItem.Click += (s, e) =>
            {
                DebugLog.Info("Menu", "Benchmark clicked");
                try
                {
                    BenchmarkManager.RunBenchmark(_settings, _temperatureService);
                }
                catch (Exception ex)
                {
                    DebugLog.Error("Menu", "Benchmark launch failed", ex);
                }
            };

            var settingsItem = new ToolStripMenuItem(S("Tray_Menu_Settings"));
            settingsItem.Click += (s, e) =>
            {
                DebugLog.Info("Menu", "Settings clicked");
                ShowSettings();
            };

            var exitItem = new ToolStripMenuItem(S("Tray_Menu_Exit"));
            exitItem.Click += (s, e) =>
            {
                DebugLog.Info("Menu", "Exit clicked - invoking _exitAction");
                try
                {
                    _exitAction();
                    DebugLog.Info("Menu", "_exitAction returned");
                }
                catch (Exception ex)
                {
                    DebugLog.Error("Menu", "_exitAction threw", ex);
                }
            };

            var widgetsMenu = new ToolStripMenuItem(S("Widget_Desktop"));
            foreach (var entry in _widgets)
            {
                var item = new ToolStripMenuItem(S(entry.NameKey)) { CheckOnClick = true, Checked = entry.IsEnabled() };
                item.Click += (_, _) => SetWidgetVisible(entry, item.Checked);
                entry.MenuItem = item;
                widgetsMenu.DropDownItems.Add(item);
            }

            _hideWidgetsItem = new ToolStripMenuItem();
            _hideWidgetsItem.Click += (_, _) => ToggleWidgetsHidden();
            UpdateHideWidgetsItem();

            // Also here and not only in Settings: widgets that let clicks
            // through have no menu of their own to turn it off again.
            _clickThroughItem = new ToolStripMenuItem(S("Widget_ClickThrough"))
            {
                CheckOnClick = true,
                Checked = _settings.WidgetClickThrough,
            };
            _clickThroughItem.Click += (_, _) =>
            {
                _settings.WidgetClickThrough = _clickThroughItem.Checked;
                _settings.Save();
                SyncAllWidgetOptions();
                _settingsWindow.Current?.ShowClickThrough(_settings.WidgetClickThrough);
            };

            widgetsMenu.DropDownItems.Add(new ToolStripSeparator());
            widgetsMenu.DropDownItems.Add(_hideWidgetsItem);
            widgetsMenu.DropDownItems.Add(_clickThroughItem);

            menu.Items.Add(_driverStatusItem);
            menu.Items.Add(_retrySensorsItem);
            menu.Items.Add(new ToolStripSeparator { Visible = false, Name = "DriverSeparator" });
            menu.Items.Add(widgetsMenu);
            menu.Items.Add(benchmarkItem);
            menu.Items.Add(settingsItem);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(exitItem);

            Helpers.ThemeHelper.ApplyMenuTheme(menu, _settings);
            return menu;
        }

        /// <summary>
        /// Reload re-opens LibreHardwareMonitor, which can take seconds. Run it
        /// off the UI thread so the tray and menus stay responsive.
        /// </summary>
        private async Task ReloadInBackgroundAsync()
        {
            try
            {
                await Task.Run(() => _temperatureService.Reload());
            }
            catch (Exception ex)
            {
                DebugLog.Error("Tray", "Reload failed", ex);
            }
        }

        private DriverSetupForm? _driverSetupForm;
        private DriverSetup? _driverSetup;
        private bool _sensorsStarted = true; // Except while the setup installs the driver first.
        private bool _balloonOpensDriverSetup;

        private Task StartSensorsAsync()
        {
            _sensorsStarted = true;
            return _startSensors();
        }

        /// <summary>
        /// Goes on with the setup after the restart as Administrator. The sensors stay closed until
        /// the driver is installed; the setup opens them, or closing its window does.
        /// </summary>
        public void ContinueDriverSetup(bool reinstall)
        {
            _sensorsStarted = false;
            // Not before the message loop runs: the setup needs it to get back to this thread.
            _uiInvoker.BeginInvoke(() => ShowDriverSetup(setup => setup.ContinueAsync(reinstall)));
        }

        private void ShowDriverSetup() => ShowDriverSetup(setup => setup.BeginAsync());

        private async void ShowDriverSetup(Func<DriverSetup, Task> begin)
        {
            if (_disposed) return;
            if (_driverSetupForm is { IsDisposed: false })
            {
                _driverSetupForm.Activate();
                return;
            }

            _balloonOpensDriverSetup = false;
            DebugLog.Info("Setup", $"Opening; driver={CpuDriverHelper.GetPawnIoDriverState()}, isAdmin={CpuDriverHelper.IsRunningAsAdministrator()}");
            try
            {
                var host = new DriverSetupHost(this);
                var setup = new DriverSetup(host);
                DriverSetupForm form;
                using (Helpers.ScalingScope.MainMonitor())
                {
                    form = new DriverSetupForm(setup, Helpers.ThemeHelper.GetTheme(_settings), () => host.CpuTemperature,
                        host.IsAdministrator, CpuDriverHelper.NeedsOtherAccountToElevate());
                }
                form.FormClosed += (_, _) =>
                {
                    _driverSetupForm = null;
                    _driverSetup = null;
                    if (!_disposed && !_sensorsStarted) _ = StartSensorsAsync();
                };
                (_driverSetup, _driverSetupForm) = (setup, form);

                // The window opens when the first step is known, not with a step that is then replaced.
                var started = form.RunAsync(() => begin(setup));
                using (Helpers.ScalingScope.MainMonitor()) form.Show();
                form.Activate();
                await started;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Setup", "Opening the setup window failed", ex);
                if (!_disposed && !_sensorsStarted) _ = StartSensorsAsync();
            }
        }

        /// <summary>Connects the setup to the sensors, the installer and the restart.</summary>
        private sealed class DriverSetupHost(TrayIconManager tray) : IDriverSetupHost
        {
            public PawnIoDriverState DriverState => CpuDriverHelper.GetPawnIoDriverState();
            public bool IsAdministrator { get; } = CpuDriverHelper.IsRunningAsAdministrator();
            public bool SensorsUntouched => !tray._sensorsStarted;

            public float? CpuTemperature =>
                tray._temperatureService.CurrentReading is { HasCpuTemperature: true } reading ? reading.Temperature : null;

            public Task<RelaunchResult> RelaunchForSetupAsync(bool reinstall) =>
                tray.RestartAsAdministratorAsync(reinstall ? Program.ReinstallDriverArg : Program.SetupDriverArg);

            // Checking the signature can wait for the network, so not on the UI thread.
            public Task<PawnIoInstallResult> InstallAsync(IProgress<double> progress, System.Threading.CancellationToken cancellation) =>
                Task.Run(() => PawnIoInstaller.DownloadAndRunAsync(silent: true, progress, cancellation));

            public async Task<float?> ReadCpuTemperatureAsync()
            {
                if (tray._sensorsStarted)
                {
                    await tray.ReloadInBackgroundAsync();
                }
                else
                {
                    // The driver may need a moment after its installation.
                    for (int i = 0; i < 10 && DriverState != PawnIoDriverState.Ready; i++) await Task.Delay(500);
                    await tray.StartSensorsAsync();
                }
                for (int i = 0; i < 12 && CpuTemperature == null; i++) await Task.Delay(500);
                return CpuTemperature;
            }
        }

        private async Task<RelaunchResult> RestartAsAdministratorAsync(string setupArg)
        {
            try
            {
                var exe = Environment.ProcessPath;
                if (string.IsNullOrEmpty(exe))
                    exe = Application.ExecutablePath;
                var psi = new System.Diagnostics.ProcessStartInfo
                {
                    FileName = exe,
                    Arguments = $"{Program.RestartedArg} {Program.NoElevateArg} {setupArg}",
                    UseShellExecute = true,
                    Verb = "runas",
                };

                // Waits for the approval; meanwhile the window keeps working.
                using var started = await Task.Run(() => System.Diagnostics.Process.Start(psi));
                if (started == null) return RelaunchResult.Failed;

                // The new copy now waits for this one to close. If it is already gone, it could not
                // run, for example as another user, and closing this one would leave nothing.
                await Task.Delay(1500);
                if (HasExited(started))
                {
                    DebugLog.Error("Setup", "The copy with Administrator rights closed right away");
                    return RelaunchResult.Failed;
                }
            }
            catch (System.ComponentModel.Win32Exception ex) when (unchecked((uint)ex.NativeErrorCode) == 0x800704C7u || ex.NativeErrorCode == 1223)
            {
                DebugLog.Info("Setup", "The approval was refused");
                return RelaunchResult.Refused;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Setup", "Restarting as Administrator failed", ex);
                return RelaunchResult.Failed;
            }

            if (!_settings.AutoElevateAtStartup)
            {
                // The user chose admin mode again: allow the startup prompt
                // on later manual launches (never at logon).
                _settings.AutoElevateAtStartup = true;
                _settings.Save();
            }
            _exitAction();
            return RelaunchResult.Started;
        }

        private static bool HasExited(System.Diagnostics.Process process)
        {
            try { return process.HasExited; }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException) { return false; }
        }

        /// <summary>
        /// Opens the setup by itself, once: on the first start by hand that finds no driver. Never at
        /// sign-in, and not over a game or video.
        /// </summary>
        private bool TryOfferDriverSetup(TemperatureReading reading)
        {
            if (!ShouldOfferDriverSetup(_settings, reading.CpuStatus, CpuDriverHelper.GetPawnIoDriverState(), Program.IsLaunchedByStartupTask())
                || Helpers.FullscreenDetector.IsFullscreenAppActive())
                return false;
            _settings.DriverSetupOffered = true;
            _settings.Save();
            ShowDriverSetup();
            return true;
        }

        internal static bool ShouldOfferDriverSetup(AppSettings settings, CpuSensorStatus status, PawnIoDriverState driver, bool launchedAtLogon) =>
            !settings.DriverSetupOffered && !launchedAtLogon
            && status == CpuSensorStatus.DriverMissing
            && (driver is PawnIoDriverState.NotInstalled or PawnIoDriverState.NotRunning);

        private readonly SingleWindow<SettingsForm> _settingsWindow = new();

        private void ShowSettings()
        {
            using var scaling = Helpers.ScalingScope.MainMonitor();
            _settingsWindow.Show(CreateSettingsForm);
        }

        private SettingsForm CreateSettingsForm()
        {
            var hardware = new List<HardwareTemps>();
            if (_temperatureService.CurrentReading != null)
            {
                hardware = _temperatureService.CurrentReading.AllTemps;
            }

            return new SettingsForm(_settings, OnSettingsChanged, hardware, _temperatureService, ShowTestAlert, _hotkey.IsAvailable,
                NeedsDriverSetup(_temperatureService.CurrentReading) ? ShowDriverSetup : null, CheckForUpdatesNowAsync);
        }

        private void OnSettingsChanged()
        {
            // The Settings window calls this, and it may create widgets.
            using var scaling = Helpers.ScalingScope.EachMonitor();
            TemperatureFormat.Apply(_settings);
            _temperatureService.UpdateInterval(_settings.RefreshIntervalMs);
            _loggerService.UpdateSettings();
            Helpers.ThemeHelper.ApplyMenuTheme(_contextMenu, _settings);
            UpdateTrayIcons();
            _widgetLayoutPaused = true;
            foreach (var entry in _widgets) SetWidgetVisible(entry, entry.IsEnabled(), persist: false);
            SetWidgetsHidden(_widgetsHidden);
            ApplyHotkey();
            _widgetLayoutPaused = false;
            SyncAllWidgetOptions();
        }

        private void OnTemperatureChanged(TemperatureReading reading)
        {
            if (_disposed || _contextMenu.IsDisposed) return;

            if (_uiInvoker.InvokeRequired)
            {
                try 
                {
                    // BeginInvoke: never block the temperature poller on the UI
                    // thread (avoids deadlocks with Reload/service locks).
                    _uiInvoker.BeginInvoke(() => OnTemperatureChanged(reading));
                }
                catch (ObjectDisposedException) { }
                catch (InvalidOperationException) { }
                return;
            }

            try
            {
                _powerTracker.RecordReading(reading);
                _systemMetricsTracker.RecordReading(reading);
                UpdateTrayIcons();
                _driverSetup?.OnReading();
                foreach (var alert in _alertMonitor.Update(reading, _settings, DateTime.UtcNow))
                    ShowTemperatureAlert(alert, _settings.TemperatureAlertSound);
            }
            catch (Exception ex)
            {
                DebugLog.Error("Tray", "UpdateTrayIcons failed", ex);
            }
        }

        private void UpdateTrayIcons()
        {
            if (_disposed) return;
            var reading = _temperatureService.CurrentReading;
            if (reading == null) return;

            // Reveal / hide the PawnIO shortcut in the context menu.
            UpdateDriverStatusMenu(reading);

            // Without numbers, several icons would all look the same: show one.
            bool showNumbers = _settings.ShowTrayIconTemperature;
            var activeIds = new HashSet<string>(showNumbers ? _settings.TraySensorIds : []);
            
            // Fallback: If no sensors selected, use default behavior (Main CPU)
            if (activeIds.Count == 0)
            {
                // We fake an ID for the default view
                activeIds.Add("DEFAULT_CPU"); 
            }

            // 1. Build sensor map
            var allSensors = reading.AllTemps
                .SelectMany(h => h.Sensors)
                .GroupBy(s => s.Identifier)
                .ToDictionary(g => g.Key, g => g.First());

            var sensorHardwareInfo = reading.AllTemps
                .SelectMany(h => h.Sensors.Select(s => new { s.Identifier, h.Type, h.Name }))
                .GroupBy(x => x.Identifier)
                .ToDictionary(g => g.Key, g => g.First());

            // 2. Remove icons no longer needed
            var toRemove = _notifyIcons.Keys.Where(k => !activeIds.Contains(k)).ToList();
            foreach (var key in toRemove)
            {
                if (_notifyIcons.TryGetValue(key, out var icon))
                {
                    icon.DoubleClick -= OnNotifyIconDoubleClick;
                    icon.MouseClick -= OnNotifyIconMouseClick;
                    icon.Visible = false;
                    icon.Icon?.Dispose();
                    icon.Dispose();
                    _notifyIcons.Remove(key);
                }
            }

            // 3. Add/Update icons
            foreach (var id in activeIds)
            {
                if (!_notifyIcons.ContainsKey(id))
                {
                    // Create new icon
                    var newIcon = new NotifyIcon
                    {
                        Visible = true,
                        ContextMenuStrip = _contextMenu,
                        Text = "HotCPU"
                    };
                    newIcon.DoubleClick += OnNotifyIconDoubleClick;
                    newIcon.MouseClick += OnNotifyIconMouseClick;
                    newIcon.BalloonTipClicked += OnBalloonClicked;
                    _notifyIcons[id] = newIcon;
                }

                    var notifyIcon = _notifyIcons[id];

                if (!showNumbers)
                {
                    ShowStatusIcon(notifyIcon, TrayStatus.From(reading, _settings));
                    continue;
                }

                // Calculate value for this icon
                float temp = 0;
                TemperatureLevel level = TemperatureLevel.Cool;
                bool suppressColorChange = false;
                bool renderBadge = true;
                string prefix = "";
                SensorTemp? selectedSensor = null;
                bool isUploadSensor = false;
                bool isThroughputSensor = false;
                bool isNetworkHardware = false;
                string? hardwareName = null;
                string? hardwareType = null;
                var limits = _settings.CpuLimits;
                bool sensorMissing = false;

                if (id == "DEFAULT_CPU")
                {
                    temp = reading.Temperature;
                    level = reading.Level;
                    if (!reading.HasCpuTemperature)
                    {
                        // CPU sensor is unavailable - don't pretend there's a
                        // value. Suppress threshold coloring and show dashes.
                        suppressColorChange = true;
                    }
                }
                else if (allSensors.TryGetValue(id, out var sensor))
                {
                    selectedSensor = sensor;
                    temp = sensor.Temperature;
                    isUploadSensor = IsUploadSensor(sensor);
                    isThroughputSensor = IsThroughputSensor(sensor);
                    if (sensorHardwareInfo.TryGetValue(id, out var hwInfo))
                    {
                        hardwareName = hwInfo.Name;
                        hardwareType = hwInfo.Type;
                        isNetworkHardware = string.Equals(hwInfo.Type, "Network", StringComparison.OrdinalIgnoreCase);
                    }
                    if (!isNetworkHardware && LooksLikeNetworkText(hardwareName))
                        isNetworkHardware = true;
                    if (!isNetworkHardware && LooksLikeNetworkText(sensor.Name))
                        isNetworkHardware = true;
                    if (isUploadSensor)
                    {
                        prefix = "↑";
                        suppressColorChange = true;
                    }
                    if (isNetworkHardware || isThroughputSensor)
                        renderBadge = false;

                    // Temperature thresholds only make sense for temperatures.
                    // A fan at 1200 RPM or a 4000 MHz clock must not render as Critical.
                    if (string.Equals(sensor.Type, "Temperature", StringComparison.OrdinalIgnoreCase))
                    {
                        limits = _settings.LimitsFor(hardwareType);
                        level = limits.LevelOf(temp);
                    }
                    else
                    {
                        suppressColorChange = true;
                    }
                }
                else
                {
                    // Sensor not found (disconnected / driver hiccup). Show
                    // dashes rather than a believable "0.0".
                    sensorMissing = true;
                    suppressColorChange = true;
                    temp = 0;
                }
                
                // Draw
                try
                {
                    var oldIcon = notifyIcon.Icon;
                    
                    string text = "";
                    if ((id == "DEFAULT_CPU" && !reading.HasCpuTemperature) || sensorMissing)
                    {
                        // No real CPU reading - render dashes instead of
                        // whatever the fallback happened to latch onto.
                        text = "--";
                    }
                    else if (isThroughputSensor && selectedSensor != null)
                    {
                        text = FormatThroughputInline(selectedSensor, isNetworkHardware);
                    }
                    else if (selectedSensor is null or { Unit: TemperatureFormat.CelsiusUnit })
                    {
                        text = TemperatureFormat.Number(temp);
                    }
                    else
                    {
                        // Smart formatting for 16x16 icon
                        if (temp > -10 && temp < 10) 
                            text = temp.ToString("F1"); // "1.2", "-5.5"
                        else if (temp >= 1000 && temp < 10000) 
                            text = (temp / 1000f).ToString("F1") + "k"; // "1.5k"
                        else if (temp >= 10000)
                            text = (temp / 1000f).ToString("F0") + "k"; // "15k"
                        else
                            text = Math.Round(temp).ToString(); // "50", "-15", "999"
                    }

                    if (!string.IsNullOrEmpty(prefix))
                        text = prefix + text;

                    if (id == "DEFAULT_CPU" && reading.CpuStatus == CpuSensorStatus.ElevationRequired)
                    {
                        notifyIcon.Icon = TrayIconGenerator.CreateWarningIcon();
                    }
                    else
                    {
                        notifyIcon.Icon = TrayIconGenerator.CreateIcon(
                            text,
                            temp,
                            level,
                            _settings,
                            suppressColorChange,
                            renderBadge,
                            limits);
                    }
                    oldIcon?.Dispose();

                    string hoverText = id == "DEFAULT_CPU"
                        ? TrayHoverText.ForMain(reading)
                        : selectedSensor != null
                            ? TrayHoverText.ForSensor(hardwareName ?? "", selectedSensor, isNetworkHardware)
                            : "HotCPU";
                    if (notifyIcon.Text != hoverText) notifyIcon.Text = hoverText;
                }
                catch { }
            }

            // Automatically suspend widget animations and hide widgets while a
            // fullscreen game/video/presentation is active.
            var active = _widgets.Where(e => e.IsOpen && e.IsEnabled()).ToList();
            if (active.Count > 0)
            {
                bool suspend = ShouldSuspendWidgets();
                foreach (var entry in active)
                {
                    entry.Window!.SetFullscreenSuspended(suspend);
                    if (!suspend && entry.Window.Visible) entry.Update(entry.Window, reading);
                }
            }
        }

        private void ShowStatusIcon(NotifyIcon notifyIcon, TrayStatus status)
        {
            try
            {
                var oldIcon = notifyIcon.Icon;
                notifyIcon.Icon = status.NeedsAdministrator
                    ? TrayIconGenerator.CreateWarningIcon()
                    : TrayIconGenerator.CreateStatusIcon(status, _settings);
                oldIcon?.Dispose();
                if (notifyIcon.Text != status.HoverText) notifyIcon.Text = status.HoverText;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Tray", "Drawing the tray icon failed", ex);
            }
        }

        private static bool NeedsDriverSetup(TemperatureReading? reading) =>
            reading?.CpuStatus is CpuSensorStatus.DriverMissing or CpuSensorStatus.ElevationRequired;

        private void OnBalloonClicked(object? sender, EventArgs e)
        {
            if (_balloonOpensDriverSetup) ShowDriverSetup();
        }

        private void UpdateDriverStatusMenu(TemperatureReading reading)
        {
            bool needsAction = NeedsDriverSetup(reading);

            if (_driverStatusItem != null)
            {
                _driverStatusItem.Visible = needsAction;
                if (needsAction)
                {
                    _driverStatusItem.Text = reading.CpuStatus == CpuSensorStatus.ElevationRequired
                        ? S("Tray_Menu_RestartAsAdmin")
                        : S("Tray_Menu_InstallPawnIo");
                }
            }

            bool skipped = _temperatureService.HasSkippedHardware;
            if (_retrySensorsItem != null)
                _retrySensorsItem.Visible = skipped;

            // Toggle the separator that sits right after the status items.
            if (_contextMenu.Items["DriverSeparator"] is ToolStripSeparator sep)
            {
                sep.Visible = needsAction || skipped;
            }

            // Shown again only after the hardware worked in between.
            if (skipped && !_skippedHardwareShown)
                ShowBalloon("Tray_Balloon_SkippedTitle", "Tray_Balloon_SkippedText");
            _skippedHardwareShown = skipped && (_skippedHardwareShown || _notifyIcons.Count > 0);

            if (needsAction && !_driverWarningShown)
            {
                _driverWarningShown = true;
                if (_driverSetupForm == null && !TryOfferDriverSetup(reading))
                {
                    ShowBalloon("Tray_Balloon_SensorTitle", "Tray_Balloon_SensorText");
                    _balloonOpensDriverSetup = true;
                }
            }
        }

        private void ShowTemperatureAlert(TemperatureAlert alert, bool sound)
        {
            DebugLog.Info("Tray", $"Temperature alert: {alert.DeviceName} at {alert.Celsius:0.0} C");
            var host = _notifyIcons.Values.FirstOrDefault(i => i.Visible);
            if (host != null)
            {
                try
                {
                    TrayNotification.ShowSilent(
                        host,
                        LocalizationService.Format("Alert_Title", TemperatureFormat.Text(alert.Celsius)),
                        LocalizationService.Format("Alert_Text", alert.DeviceName),
                        ToolTipIcon.Warning);
                }
                catch (Exception ex) { DebugLog.Error("Tray", "Showing the temperature alert failed", ex); }
            }
            // Played by the app, so it is heard even while Windows holds back
            // notifications, for example during a game.
            if (sound) System.Media.SystemSounds.Hand.Play();
        }

        /// <summary>A sample alert for the Test button in Settings.</summary>
        private void ShowTestAlert(bool sound)
        {
            var reading = _temperatureService.CurrentReading;
            ShowTemperatureAlert(new(reading.CpuName, Math.Max(_settings.CpuLimits.Critical, reading.Temperature)), sound);
        }

        private void ShowBalloon(string titleKey, string textKey) => ShowBalloonText(S(titleKey), S(textKey));

        private void ShowBalloonText(string title, string text)
        {
            _balloonOpensDriverSetup = false;
            // Use the first visible tray icon to host the balloon. There will
            // always be at least one by the time this runs because
            // UpdateTrayIcons creates DEFAULT_CPU on the first call.
            NotifyIcon? host = null;
            foreach (var ni in _notifyIcons.Values)
            {
                if (ni.Visible) { host = ni; break; }
            }
            if (host == null) return;

            try
            {
                host.BalloonTipTitle = title;
                host.BalloonTipText = text;
                host.BalloonTipIcon = ToolTipIcon.Warning;
                host.ShowBalloonTip(8000);
            }
            catch
            {
                // Showing a balloon is a nicety, never fatal.
            }
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;

            _temperatureService.TemperatureChanged -= OnTemperatureChanged;
            Microsoft.Win32.SystemEvents.DisplaySettingsChanged -= OnDisplaySettingsChanged;
            _displayChangeTimer.Dispose();
            _updateTimer.Dispose();
            _updateForm?.Dispose();
            _errorReportForm?.Dispose();
            
            // Dispose all icons - unsubscribe events first
            foreach (var icon in _notifyIcons.Values)
            {
                icon.DoubleClick -= OnNotifyIconDoubleClick;
                icon.MouseClick -= OnNotifyIconMouseClick;
                icon.Visible = false;
                icon.Icon?.Dispose();
                icon.Dispose();
            }
            _notifyIcons.Clear();
            
            _driverSetupForm?.Dispose();
            _contextMenu.Dispose();
            foreach (var entry in _widgets) entry.Window?.Dispose();
            _hotkey.Dispose();
            _uiInvoker.Dispose();
        }

        private static bool IsUploadSensor(SensorTemp sensor)
        {
            if (sensor == null) return false;
            var name = sensor.Name ?? "";
            return name.IndexOf("upload", StringComparison.OrdinalIgnoreCase) >= 0
                || name.IndexOf("uploaded", StringComparison.OrdinalIgnoreCase) >= 0;
        }

        private static bool IsThroughputSensor(SensorTemp sensor)
        {
            if (sensor == null) return false;
            var unit = sensor.Unit ?? string.Empty;
            return sensor.Type.Equals("Throughput", StringComparison.OrdinalIgnoreCase)
                   || unit.Contains("/s", StringComparison.OrdinalIgnoreCase)
                   || unit.Contains("bps", StringComparison.OrdinalIgnoreCase);
        }

        private static bool LooksLikeNetworkText(string? text)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            return text.IndexOf("network", StringComparison.OrdinalIgnoreCase) >= 0
                   || text.IndexOf("ethernet", StringComparison.OrdinalIgnoreCase) >= 0
                   || text.IndexOf("wi-fi", StringComparison.OrdinalIgnoreCase) >= 0
                   || text.IndexOf("wifi", StringComparison.OrdinalIgnoreCase) >= 0
                   || text.IndexOf("vethernet", StringComparison.OrdinalIgnoreCase) >= 0;
        }


        private static string FormatThroughputInline(SensorTemp sensor, bool isNetwork)
        {
            float value = sensor.Value;
            if (float.IsNaN(value) || float.IsInfinity(value)) value = 0;
            if (value < 0) value = 0;

            // LibreHardwareMonitor reports Throughput in bytes per second.
            // Other units are only handled for robustness.
            double bytesPerSecond = ResolveThroughputUnit(sensor.Unit ?? string.Empty).ToUpperInvariant() switch
            {
                "GB/S" => value * 1_000_000_000d,
                "MB/S" => value * 1_000_000d,
                "KB/S" => value * 1_000d,
                "BPS" => value / 8d,
                _ => value
            };

            // Network speeds are shown in bits, like the network widget; disks stay in bytes.
            if (isNetwork)
                return SessionSystemMetricsTracker.FormatSpeedCompact(bytesPerSecond);

            double displayValue;
            string suffix;
            if (bytesPerSecond >= 1_000_000_000d)
            {
                displayValue = bytesPerSecond / 1_000_000_000d;
                suffix = "G";
            }
            else if (bytesPerSecond >= 1_000_000d)
            {
                displayValue = bytesPerSecond / 1_000_000d;
                suffix = "M";
            }
            else
            {
                displayValue = bytesPerSecond / 1_000d;
                suffix = "K";
            }

            int iv = (int)Math.Round(displayValue);
            if (iv < 0) iv = 0;
            if (iv > 99) iv = 99;
            return iv.ToString("D2") + suffix;
        }

        private static string ResolveThroughputUnit(string unit)
        {
            if (string.IsNullOrWhiteSpace(unit)) return string.Empty;
            if (unit.Contains("GB/s", StringComparison.OrdinalIgnoreCase)) return "GB/s";
            if (unit.Contains("MB/s", StringComparison.OrdinalIgnoreCase)) return "MB/s";
            if (unit.Contains("KB/s", StringComparison.OrdinalIgnoreCase)) return "KB/s";
            if (unit.Contains("B/s", StringComparison.OrdinalIgnoreCase)) return "B/s";
            if (unit.Contains("bps", StringComparison.OrdinalIgnoreCase)) return "bps";
            return string.Empty;
        }
    }

}
