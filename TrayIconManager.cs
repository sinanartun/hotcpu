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
        private readonly ContextMenuStrip _contextMenu;
        private bool _disposed;

        // Hidden control whose window handle is created on the UI thread in the
        // constructor. Used to marshal sensor updates from the timer thread.
        // (A ContextMenuStrip has no handle until it is first opened, so its
        // InvokeRequired returns false on any thread before that.)
        private readonly Control _uiInvoker = new Control();
        private readonly SessionPowerTracker _powerTracker;
        private readonly SessionSystemMetricsTracker _systemMetricsTracker = new();
        private DesktopWidgetForm? _cpuWidget;
        private DesktopWidgetForm? _gpuWidget;
        private CostWidgetForm? _costWidget;
        private RamWidgetForm? _ramWidget;
        private NetworkWidgetForm? _networkWidget;
        private readonly WidgetLayoutManager _widgetLayout;
        private readonly System.Windows.Forms.Timer _displayChangeTimer = new() { Interval = 750 };
        private bool _widgetLayoutPaused;
        private bool _displaysChanged;
        private ToolStripMenuItem? _cpuWidgetMenuItem;
        private ToolStripMenuItem? _gpuWidgetMenuItem;
        private ToolStripMenuItem? _costWidgetMenuItem;
        private ToolStripMenuItem? _ramWidgetMenuItem;
        private ToolStripMenuItem? _networkWidgetMenuItem;
        private bool _driverWarningShown;
        private ToolStripMenuItem? _driverStatusItem;
        private ToolStripMenuItem? _retrySensorsItem;
        private bool _skippedHardwareShown;
        private readonly TemperatureAlertMonitor _alertMonitor = new();

        public TrayIconManager(TemperatureService temperatureService, LoggerService loggerService, AppSettings settings, Action exitAction)
        {
            _temperatureService = temperatureService;
            _loggerService = loggerService;
            _settings = settings;
            _exitAction = exitAction;
            _powerTracker = new SessionPowerTracker(settings);
            _ = _uiInvoker.Handle; // force handle creation on the UI thread

            DebugLog.Info("Tray", $"TrayIconManager ctor; log path = {DebugLog.LogPath}");

            _contextMenu = CreateContextMenu();

            _temperatureService.TemperatureChanged += OnTemperatureChanged;
            
            // Initial update
            if (_temperatureService.CurrentReading != null)
            {
                _powerTracker.RecordReading(_temperatureService.CurrentReading);
                _systemMetricsTracker.RecordReading(_temperatureService.CurrentReading);
            }
            UpdateTrayIcons();

            _widgetLayout = new WidgetLayoutManager(_settings.Save, GetShownWidgets);
            _displayChangeTimer.Tick += (_, _) =>
            {
                _displayChangeTimer.Stop();
                _widgetLayout.Update(force: _displaysChanged);
                _displaysChanged = false;
            };
            Microsoft.Win32.SystemEvents.DisplaySettingsChanged += OnDisplaySettingsChanged;

            // Restore any desktop widgets that were enabled on the previous run.
            _widgetLayoutPaused = true;
            if (_settings.ShowCpuWidget) SetWidgetVisible(DesktopWidgetKind.Cpu, true, persist: false);
            if (_settings.ShowGpuWidget) SetWidgetVisible(DesktopWidgetKind.Gpu, true, persist: false);
            if (_settings.ShowCostWidget) SetCostWidgetVisible(true, persist: false);
            if (_settings.ShowRamWidget) SetRamWidgetVisible(true, persist: false);
            if (_settings.ShowNetworkWidget) SetNetworkWidgetVisible(true, persist: false);
            _widgetLayoutPaused = false;
            UpdateWidgetLayout();
        }

        private IEnumerable<IArrangeableWidget> GetShownWidgets()
        {
            if (_settings.ShowCpuWidget && _cpuWidget != null) yield return _cpuWidget;
            if (_settings.ShowGpuWidget && _gpuWidget != null) yield return _gpuWidget;
            if (_settings.ShowCostWidget && _costWidget != null) yield return _costWidget;
            if (_settings.ShowRamWidget && _ramWidget != null) yield return _ramWidget;
            if (_settings.ShowNetworkWidget && _networkWidget != null) yield return _networkWidget;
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
            _cpuWidget?.RefreshTheme();
            _gpuWidget?.RefreshTheme();
            _costWidget?.RefreshTheme();
            _ramWidget?.RefreshTheme();
            _networkWidget?.RefreshTheme();
            if (_currentSettingsForm != null && !_currentSettingsForm.IsDisposed)
                _currentSettingsForm.RefreshTheme();
        }

        private void SetWidgetVisible(DesktopWidgetKind kind, bool visible, bool persist = true)
        {
            if (persist)
            {
                if (kind == DesktopWidgetKind.Cpu) _settings.ShowCpuWidget = visible;
                else _settings.ShowGpuWidget = visible;
                _settings.Save();
            }

            ref DesktopWidgetForm? slot = ref (kind == DesktopWidgetKind.Cpu ? ref _cpuWidget : ref _gpuWidget);
            if (visible)
            {
                if (slot == null || slot.IsDisposed)
                {
                    var widget = new DesktopWidgetForm(kind, _settings);
                    widget.ThemeChanged += OnThemeChangedFromChild;
                    widget.WidgetOptionsChanged += SyncAllWidgetOptions;
                    widget.Dropped += _widgetLayout.OnDropped;
                    widget.DpiChanged += OnWidgetDpiChanged;
                    widget.HiddenByUser += hiddenKind =>
                    {
                        if (hiddenKind == DesktopWidgetKind.Cpu && _cpuWidgetMenuItem != null)
                            _cpuWidgetMenuItem.Checked = false;
                        if (hiddenKind == DesktopWidgetKind.Gpu && _gpuWidgetMenuItem != null)
                            _gpuWidgetMenuItem.Checked = false;
                        UpdateWidgetLayout();
                    };
                    slot = widget;
                }

                var reading = _temperatureService.CurrentReading;
                if (reading != null) slot.UpdateData(reading);
                slot.RefreshTheme();
                // Don't pop a widget over a fullscreen game/video; it appears
                // when the fullscreen app closes.
                if (!slot.IsFullscreenSuspended && IsFullscreenPauseActive())
                    slot.SetFullscreenSuspended(true);
                if (!slot.Visible && !slot.IsFullscreenSuspended) slot.Show();
            }
            else
            {
                slot?.Hide();
            }

            if (kind == DesktopWidgetKind.Cpu && _cpuWidgetMenuItem != null)
                _cpuWidgetMenuItem.Checked = visible;
            if (kind == DesktopWidgetKind.Gpu && _gpuWidgetMenuItem != null)
                _gpuWidgetMenuItem.Checked = visible;
            UpdateWidgetLayout();
        }

        private void SetCostWidgetVisible(bool visible, bool persist = true)
        {
            if (persist)
            {
                _settings.ShowCostWidget = visible;
                _settings.Save();
            }

            if (visible)
            {
                if (_costWidget == null || _costWidget.IsDisposed)
                {
                    var widget = new CostWidgetForm(_settings, _powerTracker);
                    widget.ThemeChanged += OnThemeChangedFromChild;
                    widget.WidgetOptionsChanged += SyncAllWidgetOptions;
                    widget.Dropped += _widgetLayout.OnDropped;
                    widget.DpiChanged += OnWidgetDpiChanged;
                    widget.HiddenByUser += () =>
                    {
                        if (_costWidgetMenuItem != null)
                            _costWidgetMenuItem.Checked = false;
                        UpdateWidgetLayout();
                    };
                    _costWidget = widget;
                }

                _costWidget.UpdateSnapshot(_powerTracker.GetSnapshot());
                _costWidget.RefreshTheme();
                if (!_costWidget.IsFullscreenSuspended && IsFullscreenPauseActive())
                    _costWidget.SetFullscreenSuspended(true);
                if (!_costWidget.Visible && !_costWidget.IsFullscreenSuspended) _costWidget.Show();
            }
            else
            {
                _costWidget?.Hide();
            }

            if (_costWidgetMenuItem != null)
                _costWidgetMenuItem.Checked = visible;
            UpdateWidgetLayout();
        }

        private void SyncAllWidgetOptions()
        {
            _cpuWidget?.SyncOptionsFromSettings();
            _gpuWidget?.SyncOptionsFromSettings();
            _costWidget?.SyncOptionsFromSettings();
            _ramWidget?.SyncOptionsFromSettings();
            _networkWidget?.SyncOptionsFromSettings();
            UpdateWidgetLayout();
        }

        private void SetRamWidgetVisible(bool visible, bool persist = true)
        {
            if (persist)
            {
                _settings.ShowRamWidget = visible;
                _settings.Save();
            }

            if (visible)
            {
                if (_ramWidget == null || _ramWidget.IsDisposed)
                {
                    var widget = new RamWidgetForm(_settings);
                    widget.ThemeChanged += OnThemeChangedFromChild;
                    widget.WidgetOptionsChanged += SyncAllWidgetOptions;
                    widget.Dropped += _widgetLayout.OnDropped;
                    widget.DpiChanged += OnWidgetDpiChanged;
                    widget.HiddenByUser += () =>
                    {
                        if (_ramWidgetMenuItem != null)
                            _ramWidgetMenuItem.Checked = false;
                        UpdateWidgetLayout();
                    };
                    _ramWidget = widget;
                }

                _ramWidget.UpdateSnapshot(_systemMetricsTracker.GetRamSnapshot());
                _ramWidget.RefreshTheme();
                if (!_ramWidget.IsFullscreenSuspended && IsFullscreenPauseActive())
                    _ramWidget.SetFullscreenSuspended(true);
                if (!_ramWidget.Visible && !_ramWidget.IsFullscreenSuspended) _ramWidget.Show();
            }
            else
            {
                _ramWidget?.Hide();
            }

            if (_ramWidgetMenuItem != null)
                _ramWidgetMenuItem.Checked = visible;
            UpdateWidgetLayout();
        }

        private void SetNetworkWidgetVisible(bool visible, bool persist = true)
        {
            if (persist)
            {
                _settings.ShowNetworkWidget = visible;
                _settings.Save();
            }

            if (visible)
            {
                if (_networkWidget == null || _networkWidget.IsDisposed)
                {
                    var widget = new NetworkWidgetForm(_settings, _systemMetricsTracker);
                    widget.ThemeChanged += OnThemeChangedFromChild;
                    widget.WidgetOptionsChanged += SyncAllWidgetOptions;
                    widget.Dropped += _widgetLayout.OnDropped;
                    widget.DpiChanged += OnWidgetDpiChanged;
                    widget.HiddenByUser += () =>
                    {
                        if (_networkWidgetMenuItem != null)
                            _networkWidgetMenuItem.Checked = false;
                        UpdateWidgetLayout();
                    };
                    _networkWidget = widget;
                }

                _networkWidget.UpdateSnapshot(_systemMetricsTracker.GetNetworkSnapshot());
                _networkWidget.RefreshTheme();
                if (!_networkWidget.IsFullscreenSuspended && IsFullscreenPauseActive())
                    _networkWidget.SetFullscreenSuspended(true);
                if (!_networkWidget.Visible && !_networkWidget.IsFullscreenSuspended) _networkWidget.Show();
            }
            else
            {
                _networkWidget?.Hide();
            }

            if (_networkWidgetMenuItem != null)
                _networkWidgetMenuItem.Checked = visible;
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
                PromptInstallPawnIo();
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
            _cpuWidgetMenuItem = new ToolStripMenuItem(S("Widget_Cpu"))
            {
                CheckOnClick = true,
                Checked = _settings.ShowCpuWidget,
            };
            _cpuWidgetMenuItem.Click += (_, _) =>
            {
                SetWidgetVisible(DesktopWidgetKind.Cpu, _cpuWidgetMenuItem.Checked);
            };

            _gpuWidgetMenuItem = new ToolStripMenuItem(S("Widget_Gpu"))
            {
                CheckOnClick = true,
                Checked = _settings.ShowGpuWidget,
            };
            _gpuWidgetMenuItem.Click += (_, _) =>
            {
                SetWidgetVisible(DesktopWidgetKind.Gpu, _gpuWidgetMenuItem.Checked);
            };

            _costWidgetMenuItem = new ToolStripMenuItem(S("Widget_Cost"))
            {
                CheckOnClick = true,
                Checked = _settings.ShowCostWidget,
            };
            _costWidgetMenuItem.Click += (_, _) =>
            {
                SetCostWidgetVisible(_costWidgetMenuItem.Checked);
            };

            _ramWidgetMenuItem = new ToolStripMenuItem(S("Widget_Ram"))
            {
                CheckOnClick = true,
                Checked = _settings.ShowRamWidget,
            };
            _ramWidgetMenuItem.Click += (_, _) =>
            {
                SetRamWidgetVisible(_ramWidgetMenuItem.Checked);
            };

            _networkWidgetMenuItem = new ToolStripMenuItem(S("Widget_Network"))
            {
                CheckOnClick = true,
                Checked = _settings.ShowNetworkWidget,
            };
            _networkWidgetMenuItem.Click += (_, _) =>
            {
                SetNetworkWidgetVisible(_networkWidgetMenuItem.Checked);
            };

            widgetsMenu.DropDownItems.Add(_cpuWidgetMenuItem);
            widgetsMenu.DropDownItems.Add(_gpuWidgetMenuItem);
            widgetsMenu.DropDownItems.Add(_costWidgetMenuItem);
            widgetsMenu.DropDownItems.Add(_ramWidgetMenuItem);
            widgetsMenu.DropDownItems.Add(_networkWidgetMenuItem);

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

        private static void OpenPawnIoReleases()
        {
            try
            {
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
                {
                    FileName = CpuDriverHelper.PawnIoReleasesUrl,
                    UseShellExecute = true,
                });
            }
            catch
            {
                // Best-effort: if the shell cannot open a browser, there is
                // nothing useful to show the user here.
            }
        }

        private bool _driverInstallInProgress;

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

        private void RestartApplication(bool asAdmin = false)
        {
            try
            {
                var exe = Environment.ProcessPath;
                if (string.IsNullOrEmpty(exe))
                    exe = Application.ExecutablePath;
                var psi = new System.Diagnostics.ProcessStartInfo
                {
                    FileName = exe,
                    Arguments = asAdmin ? $"{Program.RestartedArg} {Program.NoElevateArg}" : Program.RestartedArg,
                    UseShellExecute = true,
                };
                if (asAdmin)
                    psi.Verb = "runas";

                System.Diagnostics.Process.Start(psi);

                if (asAdmin && !_settings.AutoElevateAtStartup)
                {
                    // The user chose admin mode again: allow the startup prompt
                    // on later manual launches (never at logon).
                    _settings.AutoElevateAtStartup = true;
                    try { _settings.Save(); } catch (Exception saveEx) { DebugLog.Error("Tray", "Save AutoElevateAtStartup failed", saveEx); }
                }
            }
            catch (System.ComponentModel.Win32Exception ex) when (asAdmin && (unchecked((uint)ex.NativeErrorCode) == 0x800704C7u || ex.NativeErrorCode == 1223))
            {
                // User cancelled the UAC elevation prompt - keep the current instance running.
                DebugLog.Info("Tray", "Restart as Administrator cancelled by user");
                return;
            }
            catch (Exception ex)
            {
                DebugLog.Error("Tray", $"Restart (asAdmin={asAdmin}) failed", ex);
                return;
            }
            _exitAction();
        }

        private async void PromptInstallPawnIo()
        {
            if (_driverInstallInProgress) return;

            var driverState = CpuDriverHelper.GetPawnIoDriverState();
            bool isAdmin = CpuDriverHelper.IsRunningAsAdministrator();
            DebugLog.Info("PawnIO", $"PromptInstallPawnIo invoked; driverState={driverState}, isAdmin={isAdmin}");

            if (driverState == PawnIoDriverState.AccessDenied && !isAdmin)
            {
                // PawnIO is already installed and running, but its device ACL
                // restricts \\.\PawnIO to Administrators/SYSTEM. Restart elevated.
                RestartApplication(asAdmin: true);
                return;
            }

            bool skipConfirm = false;

            if (driverState == PawnIoDriverState.Ready)
            {
                // PawnIO is installed and \\.\PawnIO opened cleanly. First try
                // reloading LHM in case the driver finished starting after HotCPU.
                await ReloadInBackgroundAsync();
                if (_temperatureService.CurrentReading.HasCpuTemperature)
                {
                    _driverWarningShown = false;
                    return;
                }

                // Still no CPU temperature even though \\.\PawnIO opened: LHM
                // may have cached PawnIo.IsInstalled=false before the driver was
                // installed, or the driver needs a fresh install.
                var readyChoice = RtlLayout.ShowMessage(
                    S("PawnIO_NotResponding_Text"),
                    S("PawnIO_NotResponding_Title"),
                    MessageBoxButtons.YesNoCancel,
                    MessageBoxIcon.Information,
                    MessageBoxDefaultButton.Button1);

                if (readyChoice == DialogResult.Cancel) return;
                if (readyChoice == DialogResult.Yes)
                {
                    RestartApplication(asAdmin: false);
                    return;
                }

                // User chose No -> proceed to download and reinstall.
                skipConfirm = true;
            }

            if (!skipConfirm)
            {
                string statePrefix = driverState switch
                {
                    PawnIoDriverState.NotRunning => S("PawnIO_NotRunning") + "\n\n",
                    _ => string.Empty
                };

                var choice = RtlLayout.ShowMessage(
                    statePrefix + S("PawnIO_Install_Text"),
                    S("PawnIO_Install_Title"),
                    MessageBoxButtons.YesNoCancel,
                    MessageBoxIcon.Information,
                    MessageBoxDefaultButton.Button1);

                if (choice == DialogResult.Cancel) return;

                if (choice == DialogResult.No)
                {
                    // Offer the manual link as a fallback so users can audit
                    // the binary themselves before installing.
                    OpenPawnIoReleases();
                    return;
                }
            }

            _driverInstallInProgress = true;
            if (_driverStatusItem != null)
            {
                _driverStatusItem.Enabled = false;
                _driverStatusItem.Text = S("Tray_Menu_DownloadingPawnIo");
            }

            // Two-phase progress indicator: flip to "Installing..." once the
            // download finishes so the user knows something is still
            // happening during the silent install.
            var progress = new Progress<double>(pct =>
            {
                if (_driverStatusItem == null) return;
                if (pct >= 1.0)
                {
                    _driverStatusItem.Text = S("Tray_Menu_InstallingPawnIo");
                }
            });

            PawnIoInstallResult result;
            try
            {
                // Silent install: passes "-install -silent" to PawnIO_setup.exe.
                // The UAC prompt still surfaces because it's enforced by Windows.
                result = await PawnIoInstaller.DownloadAndRunAsync(silent: true, progress);
            }
            finally
            {
                _driverInstallInProgress = false;
                if (_driverStatusItem != null)
                {
                    _driverStatusItem.Enabled = true;
                    _driverStatusItem.Text = S("Tray_Menu_InstallPawnIo");
                }
            }

            switch (result.Outcome)
            {
                case PawnIoInstallOutcome.Installed:
                    const int ErrorSuccessRebootRequired = 3010;
                    _driverWarningShown = false;

                    if (result.ExitCode == ErrorSuccessRebootRequired)
                    {
                        RtlLayout.ShowMessage(
                            S("PawnIO_Reboot"),
                            "HotCPU",
                            MessageBoxButtons.OK,
                            MessageBoxIcon.Information);
                        break;
                    }

                    var postInstallState = CpuDriverHelper.GetPawnIoDriverState();
                    if (postInstallState == PawnIoDriverState.AccessDenied && !CpuDriverHelper.IsRunningAsAdministrator())
                    {
                        var elevate = RtlLayout.ShowMessage(
                            S("Tray_Dialog_RestartAsAdminAfterInstall"),
                            "HotCPU",
                            MessageBoxButtons.YesNo,
                            MessageBoxIcon.Information,
                            MessageBoxDefaultButton.Button1);

                        if (elevate == DialogResult.Yes)
                        {
                            RestartApplication(asAdmin: true);
                        }
                        break;
                    }

                    // Re-open LHM so the freshly-registered driver is picked
                    // up immediately.
                    await ReloadInBackgroundAsync();

                    if (_temperatureService.CurrentReading.HasCpuTemperature)
                    {
                        RtlLayout.ShowMessage(
                            S("PawnIO_Active"),
                            "HotCPU",
                            MessageBoxButtons.OK,
                            MessageBoxIcon.Information);
                    }
                    else
                    {
                        // LibreHardwareMonitor caches PawnIo.IsInstalled in a
                        // static constructor on startup; restarting HotCPU
                        // lets it re-evaluate the newly installed driver.
                        var restart = RtlLayout.ShowMessage(
                            S("PawnIO_NeedRestart"),
                            "HotCPU",
                            MessageBoxButtons.YesNo,
                            MessageBoxIcon.Information,
                            MessageBoxDefaultButton.Button1);

                        if (restart == DialogResult.Yes)
                        {
                            RestartApplication(asAdmin: false);
                        }
                    }
                    break;

                case PawnIoInstallOutcome.UserCancelled:
                    // User cancelled the UAC prompt or closed the wizard - no-op.
                    break;

                case PawnIoInstallOutcome.HashMismatch:
                    RtlLayout.ShowMessage(
                        S("PawnIO_VerifyFailed") +
                        (result.Detail != null ? "\n" + LocalizationService.Format("PawnIO_Reason", result.Detail) : string.Empty) +
                        "\n\n" + S("PawnIO_InstallManually"),
                        "HotCPU",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Warning);
                    OpenPawnIoReleases();
                    break;

                case PawnIoInstallOutcome.DownloadFailed:
                case PawnIoInstallOutcome.NotAvailable:
                    RtlLayout.ShowMessage(
                        S("PawnIO_DownloadFailed") +
                        (result.Detail != null ? "\n" + LocalizationService.Format("PawnIO_Reason", result.Detail) : string.Empty) +
                        "\n\n" + S("PawnIO_InstallManually"),
                        "HotCPU",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Warning);
                    OpenPawnIoReleases();
                    break;

                case PawnIoInstallOutcome.InstallerFailed:
                    // Surface the exit code and any captured detail so users
                    // (and we) can tell the difference between "rejected
                    // because already installed", "access denied" and a real
                    // failure. PawnIO.Setup 2.2.0 uses DOS error codes, so
                    // looking up the exit code in `net helpmsg <code>` gives
                    // a human-readable explanation.
                    var exitInfo = result.ExitCode.HasValue
                        ? LocalizationService.Format("PawnIO_ExitCode", $"{result.ExitCode.Value} (0x{result.ExitCode.Value:X})")
                        : S("PawnIO_NoExitCode");
                    RtlLayout.ShowMessage(
                        S("PawnIO_InstallerError") + "\n\n" + exitInfo +
                        (result.Detail != null ? $"\n{result.Detail}" : string.Empty) +
                        "\n\n" + S("PawnIO_Retry"),
                        "HotCPU",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Warning);
                    break;
            }
        }

        private SettingsForm? _currentSettingsForm;

        private void ShowSettings()
        {
            if (_currentSettingsForm != null && !_currentSettingsForm.IsDisposed)
            {
                _currentSettingsForm.BringToFront();
                _currentSettingsForm.Activate();
                return;
            }

            var hardware = new List<HardwareTemps>();
            if (_temperatureService.CurrentReading != null)
            {
                hardware = _temperatureService.CurrentReading.AllTemps;
            }
 
            _currentSettingsForm = new SettingsForm(_settings, OnSettingsChanged, hardware, _temperatureService, ShowTestAlert);
            _currentSettingsForm.FormClosed += (s, e) => _currentSettingsForm = null;
            _currentSettingsForm.Show();
        }

        private void OnSettingsChanged()
        {
            TemperatureFormat.Apply(_settings);
            _temperatureService.UpdateInterval(_settings.RefreshIntervalMs);
            _loggerService.UpdateSettings();
            Helpers.ThemeHelper.ApplyMenuTheme(_contextMenu, _settings);
            UpdateTrayIcons();
            _widgetLayoutPaused = true;
            SetWidgetVisible(DesktopWidgetKind.Cpu, _settings.ShowCpuWidget, persist: false);
            SetWidgetVisible(DesktopWidgetKind.Gpu, _settings.ShowGpuWidget, persist: false);
            SetCostWidgetVisible(_settings.ShowCostWidget, persist: false);
            SetRamWidgetVisible(_settings.ShowRamWidget, persist: false);
            SetNetworkWidgetVisible(_settings.ShowNetworkWidget, persist: false);
            if (!_settings.PauseWidgetsInFullscreen)
            {
                _cpuWidget?.SetFullscreenSuspended(false);
                _gpuWidget?.SetFullscreenSuspended(false);
                _costWidget?.SetFullscreenSuspended(false);
                _ramWidget?.SetFullscreenSuspended(false);
                _networkWidget?.SetFullscreenSuspended(false);
            }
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

            var activeIds = new HashSet<string>(_settings.TraySensorIds);
            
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
                    _notifyIcons[id] = newIcon;
                }

                    var notifyIcon = _notifyIcons[id];
                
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
                    if (_settings.ShowTrayIconTemperature)
                    {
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

                    // NotifyIcon.Text is limited to 63 characters on older
                    // Windows versions; the Windows 10/11 API accepts more but
                    // we keep the message short to stay compatible.
                    string hoverText = id == "DEFAULT_CPU"
                        ? TruncateTooltip(reading.TooltipText)
                        : "HotCPU";
                    try { notifyIcon.Text = hoverText; } catch { }
                }
                catch { }
            }

            // Automatically suspend widget animations and hide widgets while a
            // fullscreen game/video/presentation is active.
            bool hasActiveWidgets = (_cpuWidget != null && !_cpuWidget.IsDisposed && _settings.ShowCpuWidget)
                                 || (_gpuWidget != null && !_gpuWidget.IsDisposed && _settings.ShowGpuWidget)
                                 || (_costWidget != null && !_costWidget.IsDisposed && _settings.ShowCostWidget)
                                 || (_ramWidget != null && !_ramWidget.IsDisposed && _settings.ShowRamWidget)
                                 || (_networkWidget != null && !_networkWidget.IsDisposed && _settings.ShowNetworkWidget);
            if (hasActiveWidgets)
            {
                bool suspendForFullscreen = IsFullscreenPauseActive();
                _cpuWidget?.SetFullscreenSuspended(suspendForFullscreen);
                _gpuWidget?.SetFullscreenSuspended(suspendForFullscreen);
                _costWidget?.SetFullscreenSuspended(suspendForFullscreen);
                _ramWidget?.SetFullscreenSuspended(suspendForFullscreen);
                _networkWidget?.SetFullscreenSuspended(suspendForFullscreen);

                if (!suspendForFullscreen)
                {
                    if (_cpuWidget != null && !_cpuWidget.IsDisposed && _cpuWidget.Visible)
                        _cpuWidget.UpdateData(reading);
                    if (_gpuWidget != null && !_gpuWidget.IsDisposed && _gpuWidget.Visible)
                        _gpuWidget.UpdateData(reading);
                    if (_costWidget != null && !_costWidget.IsDisposed && _costWidget.Visible)
                        _costWidget.UpdateSnapshot(_powerTracker.GetSnapshot());
                    if (_ramWidget != null && !_ramWidget.IsDisposed && _ramWidget.Visible)
                        _ramWidget.UpdateSnapshot(_systemMetricsTracker.GetRamSnapshot());
                    if (_networkWidget != null && !_networkWidget.IsDisposed && _networkWidget.Visible)
                        _networkWidget.UpdateSnapshot(_systemMetricsTracker.GetNetworkSnapshot());
                }
            }
        }

        private static string TruncateTooltip(string text)
        {
            // NotifyIcon.Text has a historical 63-character limit. Keep within
            // bounds and append an ellipsis when we truncate.
            const int Limit = 63;
            if (string.IsNullOrEmpty(text) || text.Length <= Limit) return text ?? string.Empty;
            return text.Substring(0, Limit - 1) + "…";
        }

        private void UpdateDriverStatusMenu(TemperatureReading reading)
        {
            bool needsAction = reading.CpuStatus is CpuSensorStatus.DriverMissing or CpuSensorStatus.ElevationRequired;

            if (_driverStatusItem != null)
            {
                _driverStatusItem.Visible = needsAction;
                if (needsAction && !_driverInstallInProgress)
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
                ShowBalloon("Tray_Balloon_SensorTitle", "Tray_Balloon_SensorText");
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

        private void ShowBalloon(string titleKey, string textKey)
        {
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
                host.BalloonTipTitle = S(titleKey);
                host.BalloonTipText = S(textKey);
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
            
            _contextMenu.Dispose();
            _cpuWidget?.Dispose();
            _gpuWidget?.Dispose();
            _costWidget?.Dispose();
            _ramWidget?.Dispose();
            _networkWidget?.Dispose();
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
