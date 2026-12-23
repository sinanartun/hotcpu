using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    /// <summary>
    /// The one window for getting a CPU temperature: why the driver is needed, the progress of the
    /// installation and the result. What happens is decided by <see cref="DriverSetup"/>.
    /// </summary>
    internal sealed class DriverSetupForm : Form
    {
        private const int TextWidth = 420;

        private readonly DriverSetup _setup;
        private readonly AppTheme _theme;
        private readonly bool _isAdministrator;
        private readonly bool _needsOtherAccount;
        private readonly Func<float?> _temperature;

        private readonly TableLayoutPanel _layout;
        private readonly Label _heading;
        private readonly Label _text;
        private readonly Label _note;
        private readonly Label _problem;
        private readonly ProgressBar _progress;
        private readonly LinkLabel _link;
        private readonly Button _mainButton;
        private readonly Button _closeButton;

        public DriverSetupForm(DriverSetup setup, AppTheme theme, Func<float?> temperature, bool isAdministrator, bool needsOtherAccount)
        {
            _setup = setup;
            _theme = theme;
            _temperature = temperature;
            _isAdministrator = isAdministrator;
            _needsOtherAccount = needsOtherAccount;

            SuspendLayout();
            AutoScaleMode = AutoScaleMode.None; // Sizes below are already in the pixels of the monitor.
            Text = S("Setup_Title");
            RightToLeft = RtlLayout.Direction;
            RightToLeftLayout = LocalizationService.IsRightToLeft;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterScreen;
            MaximizeBox = false;
            MinimizeBox = false;
            Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            BackColor = theme.Background;
            ForeColor = theme.Text;

            Label AddText(Color color, int space, Font? font = null)
            {
                var label = new Label
                {
                    AutoSize = true,
                    // The full width, also for short lines: narrower, a text can wrap once more than it was measured for.
                    MinimumSize = new Size(Px(TextWidth), 0),
                    MaximumSize = new Size(Px(TextWidth), 0),
                    Margin = new Padding(0, 0, 0, Px(space)),
                    ForeColor = color,
                    UseMnemonic = false,
                };
                if (font != null) label.Font = font;
                return label;
            }

            _heading = AddText(theme.Text, 10, new Font(Font.FontFamily, 13f, FontStyle.Bold));
            _text = AddText(theme.Text, 10);
            _note = AddText(theme.DimText, 10);
            _problem = AddText(theme.WarningText, 10);
            _progress = new ProgressBar
            {
                Size = new Size(Px(TextWidth), Px(16)),
                Margin = new Padding(0, Px(2), 0, Px(10)),
                MarqueeAnimationSpeed = 30,
                RightToLeftLayout = LocalizationService.IsRightToLeft,
            };
            _link = new LinkLabel
            {
                Text = S("Setup_ManualLink"),
                AutoSize = true,
                MaximumSize = new Size(Px(TextWidth), 0),
                Margin = new Padding(0, 0, 0, Px(8)),
                LinkColor = theme.Accent,
                ActiveLinkColor = theme.Text,
                UseMnemonic = false,
            };
            _link.LinkClicked += (_, _) => OpenDownloadPage();

            _mainButton = new Button { Margin = new Padding(Px(4), 0, Px(4), 0), FlatStyle = FlatStyle.Flat, Cursor = Cursors.Hand };
            _mainButton.BackColor = theme.Accent;
            _mainButton.ForeColor = theme.Accent.GetBrightness() > 0.55f ? Color.FromArgb(20, 20, 20) : Color.White;
            _mainButton.FlatAppearance.BorderSize = 0;
            _mainButton.Click += async (_, _) => await RunAsync(_setup.ProceedAsync);

            _closeButton = new Button { Margin = new Padding(Px(4), 0, 0, 0), FlatStyle = FlatStyle.Flat, Cursor = Cursors.Hand };
            _closeButton.BackColor = theme.Surface;
            _closeButton.ForeColor = theme.Text;
            _closeButton.FlatAppearance.BorderColor = theme.Border;
            _closeButton.Click += (_, _) => Close();

            // The first button is at the end of the line: right, or left for right-to-left languages.
            var buttons = new FlowLayoutPanel
            {
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                FlowDirection = FlowDirection.RightToLeft,
                WrapContents = false,
                Anchor = AnchorStyles.Right,
                Margin = new Padding(0, Px(8), 0, 0),
            };
            buttons.Controls.Add(_closeButton);
            buttons.Controls.Add(_mainButton);

            _layout = new TableLayoutPanel
            {
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                ColumnCount = 1,
                Padding = new Padding(Px(20), Px(18), Px(20), Px(16)),
            };
            _layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, Px(TextWidth)));
            foreach (var control in new Control[] { _heading, _text, _note, _problem, _progress, _link, buttons })
                _layout.Controls.Add(control);
            Controls.Add(_layout);

            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            AcceptButton = _mainButton;
            CancelButton = _closeButton;
            ResumeLayout(true);

            _setup.Changed += ShowStep;
            ShowStep();
        }

        /// <summary>Runs a part of the setup. A mistake in it must not end HotCPU.</summary>
        public async Task RunAsync(Func<Task> action)
        {
            try { await action(); }
            catch (Exception ex) { DebugLog.Error("Setup", "The CPU temperature setup failed", ex); }
        }

        private static string S(string key) => LocalizationService.GetString(key);

        private int Px(int size) => size * DeviceDpi / 96;

        private void ShowStep()
        {
            if (IsDisposed) return;

            string heading = S("Setup_Title"), text = "", note = "", problem = "", main = "";
            string close = S("Setup_Close");
            bool link = false;
            switch (_setup.Step)
            {
                case DriverSetupStep.Offer:
                    text = (_setup.DriverState == PawnIoDriverState.NotRunning ? S("PawnIO_NotRunning") + "\n\n" : "") + S("Setup_Offer");
                    note = S("Setup_Steps") + (_isAdministrator ? "" : "\n\n" + S("Setup_Approval"));
                    main = S("Setup_Install");
                    close = S("Setup_NotNow");
                    link = true;
                    break;
                case DriverSetupStep.NeedsAdministrator:
                    text = S("Setup_RestartText");
                    main = S("Setup_RestartButton");
                    close = S("Setup_NotNow");
                    break;
                case DriverSetupStep.WaitingForApproval:
                    heading = S("Setup_Waiting");
                    break;
                case DriverSetupStep.Downloading:
                    heading = S("Tray_Menu_DownloadingPawnIo");
                    break;
                case DriverSetupStep.Installing:
                    heading = S("Tray_Menu_InstallingPawnIo");
                    break;
                case DriverSetupStep.Checking:
                    heading = S("Setup_Checking");
                    break;
                case DriverSetupStep.Done:
                    heading = LocalizationService.Format("Setup_Done", _temperature() is float t ? TemperatureFormat.Text(t) : "--");
                    text = S("Setup_DoneText");
                    break;
                case DriverSetupStep.RebootNeeded:
                    text = S("PawnIO_Reboot");
                    break;
                case DriverSetupStep.InstallFailed:
                    (heading, text) = DescribeProblem(_setup.InstallProblem!);
                    main = S("Setup_TryAgain");
                    link = true;
                    break;
                case DriverSetupStep.NoReading:
                    text = S("Setup_NoReading");
                    main = S("Setup_TryAgain");
                    link = true;
                    break;
            }
            // Before the approval, so that nobody is surprised by the password prompt.
            if (main.Length > 0 && _needsOtherAccount) note = (note + "\n\n" + S("Setup_OtherAccount")).Trim();
            if (_setup.RelaunchProblem is { } relaunch && !_setup.IsBusy)
                problem = S(relaunch == RelaunchResult.Refused ? "Setup_Refused" : "Setup_RestartFailed");

            SuspendLayout();
            _layout.SuspendLayout();
            Show(_heading, heading);
            Show(_text, text);
            Show(_note, note);
            Show(_problem, problem);
            _link.Visible = link;
            _progress.Visible = _setup.IsBusy;
            bool measured = _setup.Step == DriverSetupStep.Downloading && _setup.DownloadProgress > 0;
            _progress.Style = measured ? ProgressBarStyle.Continuous : ProgressBarStyle.Marquee;
            if (measured) _progress.Value = (int)Math.Clamp(_setup.DownloadProgress * 100, 0, 100);
            ShowButton(_mainButton, main);
            ShowButton(_closeButton, _setup.Step switch
            {
                DriverSetupStep.Downloading => S("Common_Cancel"),
                DriverSetupStep.Installing => "", // See OnFormClosing.
                _ => close,
            });
            _layout.ResumeLayout(true);
            ResumeLayout(true);
        }

        private static void Show(Label label, string text)
        {
            if (label.Text != text) label.Text = text;
            label.Visible = text.Length > 0;
        }

        private void ShowButton(Button button, string text)
        {
            if (button.Text != text)
            {
                button.Text = text;
                var need = TextRenderer.MeasureText(text, button.Font);
                button.Size = new Size(Math.Max(Px(96), need.Width + Px(24)), need.Height + Px(14));
            }
            button.Visible = text.Length > 0;
        }

        private static (string Heading, string Text) DescribeProblem(PawnIoInstallResult result)
        {
            string reason = result.Detail != null ? LocalizationService.Format("PawnIO_Reason", result.Detail) + "\n\n" : "";
            if (result.Outcome == PawnIoInstallOutcome.HashMismatch)
                return (S("PawnIO_VerifyFailed"), reason + S("PawnIO_Retry"));
            if (result.Outcome != PawnIoInstallOutcome.InstallerFailed)
                return (S("PawnIO_DownloadFailed"), reason + S("PawnIO_Retry"));

            // The installer uses Windows error codes: "net helpmsg <code>" explains them.
            string code = result.ExitCode is int exit
                ? LocalizationService.Format("PawnIO_ExitCode", $"{exit} (0x{exit:X})")
                : S("PawnIO_NoExitCode");
            return (S("PawnIO_InstallerError"), code + "\n" + (reason.Length > 0 ? reason : "\n") + S("PawnIO_Retry"));
        }

        private static void OpenDownloadPage()
        {
            try
            {
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
                {
                    FileName = CpuDriverHelper.PawnIoReleasesUrl,
                    UseShellExecute = true,
                });
            }
            catch (Exception ex)
            {
                DebugLog.Error("Setup", "Opening the PawnIO page failed", ex);
            }
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            const int useImmersiveDarkMode = 20;
            int dark = _theme.IsDark ? 1 : 0;
            _ = DwmSetWindowAttribute(Handle, useImmersiveDarkMode, ref dark, sizeof(int)); // Older versions of Windows ignore it.
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            // The installer cannot be stopped halfway, and its result is still to come.
            if (_setup.Step == DriverSetupStep.Installing && e.CloseReason == CloseReason.UserClosing) e.Cancel = true;
            base.OnFormClosing(e);
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            _setup.Changed -= ShowStep;
            _setup.Cancel();
            base.OnFormClosed(e);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                _setup.Changed -= ShowStep;
                _heading.Font.Dispose();
            }
            base.Dispose(disposing);
        }

        [DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);
    }
}
