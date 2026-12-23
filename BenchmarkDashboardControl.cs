using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Windows.Forms;
using HotCPU.Helpers;

namespace HotCPU
{
    /// <summary>
    /// Modern, theme-aware Benchmark dashboard hosted inside SettingsForm's
    /// Benchmark tab. Displays a hero score card, live process status, thermal
    /// peak telemetry, recent run history, and leaderboard configuration.
    /// </summary>
    internal sealed class BenchmarkDashboardControl : Panel
    {
        private readonly AppSettings _settings;
        private readonly TemperatureService? _tempService;

        private readonly ToolTip _toolTip = new();
        private readonly Panel _heroCard;
        private readonly Panel _historyCard;
        private readonly Label _titleLabel;
        private readonly Label _subtitleLabel;
        private readonly Label _statusPill;
        private readonly Button _runButton;
        private readonly Button _publishButton;
        private readonly Button _leaderboardButton;
        private readonly Button _copyButton;
        private readonly Button _openFolderButton;
        private readonly Button _clearHistoryButton;
        private readonly Label _publishStatusLabel;
        private readonly Label _historyHeading;
        private readonly Label _leaderboardHeading;
        private readonly Label _nameLabel;
        private readonly TextBox _nameBox;
        private readonly Panel _nameWrap;

        private const string PublishHint = "Publish shares your score to hotcpu.github.rocks/leaderboard using an anonymous hardware ID.";
        private const string RetiredHint = "Your latest result is from an older benchmark that is no longer ranked. Run the benchmark again to publish.";

        private string? _hintShownFor;

        private List<BenchmarkRunEntry> _history = new();
        private string? _enginePath;
        private bool _isRunning;
        private bool _isPublishing;
        private string? _copyFeedback;
        private readonly System.Windows.Forms.Timer _copyFeedbackTimer;

        private readonly Font _fontTitle = new("Segoe UI Semibold", 11.5f, FontStyle.Bold);
        private readonly Font _fontSection = new("Segoe UI Semibold", 9.5f, FontStyle.Bold);
        private readonly Font _fontBody = new("Segoe UI", 9f, FontStyle.Regular);
        private readonly Font _fontSmall = new("Segoe UI", 8.25f, FontStyle.Regular);
        private readonly Font _fontBadge = new("Segoe UI Semibold", 8f, FontStyle.Bold);
        private readonly Font _fontHeroScore = new("Segoe UI", 26f, FontStyle.Bold);
        private readonly Font _fontHeroUnit = new("Segoe UI Semibold", 11f, FontStyle.Bold);

        public string DisplayName
        {
            get => _nameBox.Text?.Trim() ?? "";
            set => _nameBox.Text = value ?? "";
        }

        public BenchmarkDashboardControl(AppSettings settings, TemperatureService? tempService)
        {
            _settings = settings;
            _tempService = tempService;

            Dock = DockStyle.Fill;
            BackColor = Color.Transparent;
            AutoScroll = false;
            HorizontalScroll.Enabled = false;
            HorizontalScroll.Visible = false;
            HorizontalScroll.Maximum = 0;
            AutoScroll = true;
            DoubleBuffered = true;
            SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.AllPaintingInWmPaint | ControlStyles.ResizeRedraw, true);

            _copyFeedbackTimer = new System.Windows.Forms.Timer { Interval = 1800 };
            _copyFeedbackTimer.Tick += (_, _) =>
            {
                _copyFeedbackTimer.Stop();
                _copyFeedback = null;
                if (_copyButton != null && !_copyButton.IsDisposed)
                    _copyButton.Text = "Copy";
            };

            int x = 16;
            int y = 12;

            // Header row
            _titleLabel = new Label
            {
                Text = "CPU Benchmark",
                Font = _fontTitle,
                Location = new Point(x, y),
                AutoSize = true,
            };
            Controls.Add(_titleLabel);

            _statusPill = new Label
            {
                Text = "Checking engine…",
                Font = _fontBadge,
                AutoSize = true,
                Padding = new Padding(8, 3, 8, 3),
                Location = new Point(360, y + 1),
            };
            Controls.Add(_statusPill);
            y += 26;

            _subtitleLabel = new Label
            {
                Text = "30-second multi-core 3D ray-trace · 1.0k = 1,000 Apollo Computers.",
                Font = _fontSmall,
                Location = new Point(x, y),
                AutoSize = true,
            };
            Controls.Add(_subtitleLabel);
            y += 24;

            // Hero Score Card
            _heroCard = new BufferedCardPanel
            {
                Location = new Point(x, y),
                Size = new Size(510, 148),
            };
            _heroCard.Paint += OnPaintHeroCard;
            Controls.Add(_heroCard);
            y += 158;

            // Action Buttons row 1: Primary workflow
            _runButton = CreateActionButton("Run Benchmark", x, y, 134);
            _runButton.Click += OnRunClicked;
            Controls.Add(_runButton);

            _publishButton = CreateActionButton("Publish Score", x + 142, y, 118);
            _publishButton.Click += OnPublishClicked;
            Controls.Add(_publishButton);

            _leaderboardButton = CreateActionButton("Leaderboard ↗", x + 268, y, 118);
            _leaderboardButton.Click += (_, _) => OpenLeaderboardPage();
            Controls.Add(_leaderboardButton);

            _copyButton = CreateActionButton("Copy", x + 394, y, 66);
            _copyButton.Click += OnCopyClicked;
            Controls.Add(_copyButton);

            _openFolderButton = CreateActionButton("Folder", x + 466, y, 60);
            _openFolderButton.Click += (_, _) => OpenResultsFolder();
            Controls.Add(_openFolderButton);
            y += 36;

            _publishStatusLabel = new Label
            {
                Text = PublishHint,
                Font = _fontSmall,
                Location = new Point(x, y),
                AutoSize = true,
            };
            Controls.Add(_publishStatusLabel);
            y += 24;

            // Recent Runs Card
            _historyHeading = new Label
            {
                Text = "Recent Runs",
                Font = _fontSection,
                Location = new Point(x, y),
                AutoSize = true,
            };
            Controls.Add(_historyHeading);

            _clearHistoryButton = CreateActionButton("Clear", x + 460, y - 4, 66);
            _clearHistoryButton.Height = 24;
            _clearHistoryButton.Click += OnClearHistoryClicked;
            Controls.Add(_clearHistoryButton);
            y += 24;

            _historyCard = new BufferedCardPanel
            {
                Location = new Point(x, y),
                Size = new Size(510, 116),
            };
            _historyCard.Paint += OnPaintHistoryCard;
            Controls.Add(_historyCard);
            y += 128;

            // Leaderboard Configuration
            _leaderboardHeading = new Label
            {
                Text = "Leaderboard Profile (hotcpu.github.rocks)",
                Font = _fontSection,
                Location = new Point(x, y),
                AutoSize = true,
            };
            Controls.Add(_leaderboardHeading);
            y += 22;

            _nameLabel = new Label
            {
                Text = "Display Name (asked automatically on first upload if left blank)",
                Font = _fontSmall,
                Location = new Point(x, y),
                AutoSize = true,
            };
            Controls.Add(_nameLabel);
            y += 18;

            (_nameWrap, _nameBox) = CreateThemedInput(new Point(x, y), 280, "e.g. Sinan-PC");
            Controls.Add(_nameWrap);

            // Bottom spacer so scrolling clears the last input cleanly
            Controls.Add(new Panel { Location = new Point(x, y + 36), Size = new Size(10, 12), BackColor = Color.Transparent });

            Resize += (_, _) => LayoutResponsiveWidths();

            BenchmarkManager.RunStateChanged += OnBenchmarkRunStateChanged;
            BenchmarkManager.RunCompleted += OnBenchmarkRunCompleted;

            RefreshStatus();
            ApplyTheme();
            LayoutResponsiveWidths();
        }

        private Button CreateActionButton(string text, int x, int y, int width) => new()
        {
            Text = text,
            Font = _fontBody,
            Location = new Point(x, y),
            Size = new Size(width, 30),
            FlatStyle = FlatStyle.Flat,
            Cursor = Cursors.Hand,
        };

        private (Panel Wrapper, TextBox Box) CreateThemedInput(Point location, int width, string placeholder)
        {
            var tb = new TextBox
            {
                BorderStyle = BorderStyle.None,
                Font = _fontBody,
                PlaceholderText = placeholder,
            };

            var wrap = new Panel
            {
                Location = location,
                Size = new Size(width, 28),
                Cursor = Cursors.IBeam,
            };

            tb.Width = Math.Max(20, wrap.Width - 16);
            tb.Location = new Point(8, Math.Max(3, (wrap.Height - tb.PreferredHeight) / 2));
            tb.Anchor = AnchorStyles.Left | AnchorStyles.Right;
            wrap.Controls.Add(tb);

            wrap.Click += (_, _) => tb.Focus();
            tb.GotFocus += (_, _) => wrap.Invalidate();
            tb.LostFocus += (_, _) => wrap.Invalidate();
            wrap.Resize += (_, _) =>
            {
                tb.Width = Math.Max(20, wrap.Width - 16);
                tb.Top = Math.Max(3, (wrap.Height - tb.PreferredHeight) / 2);
            };
            wrap.Paint += (_, e) =>
            {
                var theme = ThemeHelper.GetTheme(_settings);
                var r = wrap.ClientRectangle;
                using var pen = new Pen(tb.Focused ? theme.Accent : theme.Border, 1f);
                e.Graphics.DrawRectangle(pen, 0, 0, r.Width - 1, r.Height - 1);
                if (tb.Focused)
                {
                    using var accent = new SolidBrush(theme.Accent);
                    e.Graphics.FillRectangle(accent, 1, r.Height - 2, r.Width - 2, 2);
                }
            };

            return (wrap, tb);
        }

        private void LayoutResponsiveWidths()
        {
            int x = 16;
            int availW = Math.Max(360, ClientSize.Width - (x * 2) - 4);

            _heroCard.Width = availW;
            _historyCard.Width = availW;
            _statusPill.Left = Math.Max(x + 150, x + availW - _statusPill.Width);
            _clearHistoryButton.Left = Math.Max(x + 150, x + availW - _clearHistoryButton.Width);
            _publishStatusLabel.MaximumSize = new Size(availW, 0);

            _nameWrap.Width = Math.Clamp(availW * 55 / 100, 180, 320);

            _heroCard.Invalidate();
            _historyCard.Invalidate();
        }

        public void RefreshStatus()
        {
            if (IsDisposed) return;

            _enginePath = BenchmarkManager.FindBenchmarkExecutable();
            _isRunning = BenchmarkManager.IsRunning;
            _history = BenchmarkManager.SyncAndLoadHistory();

            // Keep the outcome of an upload on screen until there is a new result.
            string? latest = _history.Count > 0 ? _history[0].Result.FinishedAtUtc : null;
            if (!_isPublishing && latest != _hintShownFor)
            {
                _hintShownFor = latest;
                _publishStatusLabel.Text = _history.Count > 0 && !LatestIsRanked ? RetiredHint : PublishHint;
                _publishStatusLabel.ForeColor = ThemeHelper.GetTheme(_settings).DimText;
            }
            UpdateStatusControls();
            _heroCard.Invalidate();
            _historyCard.Invalidate();
            LayoutResponsiveWidths();
        }

        private bool LatestIsRanked =>
            _history.Count > 0 && _history[0].Result.BenchmarkKind == BenchmarkHistoryStore.RankedKind;

        public void ApplyTheme()
        {
            if (IsDisposed) return;

            var theme = ThemeHelper.GetTheme(_settings);
            ThemeHelper.ApplyScrollBarTheme(this, theme.IsDark);

            _titleLabel.ForeColor = theme.Text;
            _subtitleLabel.ForeColor = theme.DimText;
            _publishStatusLabel.ForeColor = theme.DimText;
            _historyHeading.ForeColor = theme.Text;
            _leaderboardHeading.ForeColor = theme.Text;
            _nameLabel.ForeColor = theme.DimText;

            _nameWrap.BackColor = theme.Surface;
            _nameBox.BackColor = theme.Surface;
            _nameBox.ForeColor = theme.Text;
            _nameWrap.Invalidate();

            // Primary accent Run button
            _runButton.BackColor = theme.Accent;
            _runButton.ForeColor = GetContrastTextColor(theme.Accent);
            _runButton.FlatAppearance.BorderSize = 0;
            _runButton.FlatAppearance.MouseOverBackColor = ControlPaint.Light(theme.Accent, 0.12f);

            // Secondary buttons
            foreach (var btn in new[] { _publishButton, _leaderboardButton, _copyButton, _openFolderButton, _clearHistoryButton })
            {
                btn.BackColor = theme.Surface;
                btn.ForeColor = theme.Text;
                btn.FlatAppearance.BorderSize = 1;
                btn.FlatAppearance.BorderColor = theme.Border;
                btn.FlatAppearance.MouseOverBackColor = theme.Selection;
            }

            UpdateStatusControls();
            _heroCard.Invalidate();
            _historyCard.Invalidate();
        }

        private void UpdateStatusControls()
        {
            var theme = ThemeHelper.GetTheme(_settings);
            bool hasEngine = !string.IsNullOrEmpty(_enginePath);

            if (_isRunning)
            {
                _statusPill.Text = "● Benchmark Open";
                var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(theme.Accent, theme, theme.Background);
                _statusPill.ForeColor = text;
                _statusPill.BackColor = fill;
                _toolTip.SetToolTip(_statusPill, "The benchmark window is open. Each result appears here as soon as its race finishes.");
            }
            else if (hasEngine)
            {
                _statusPill.Text = "● Engine Ready";
                Color green = theme.IsDark ? Color.FromArgb(74, 222, 128) : Color.FromArgb(16, 124, 65);
                var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(green, theme, theme.Background);
                _statusPill.ForeColor = text;
                _statusPill.BackColor = fill;
                _toolTip.SetToolTip(_statusPill, _enginePath);
            }
            else
            {
                _statusPill.Text = "● Engine Missing";
                Color red = theme.IsDark ? Color.FromArgb(248, 113, 113) : Color.FromArgb(185, 28, 28);
                var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(red, theme, theme.Background);
                _statusPill.ForeColor = text;
                _statusPill.BackColor = fill;
                _toolTip.SetToolTip(_statusPill, "Build hotcpu-benchmark.exe in the benchmark folder (cargo build --release).");
            }

            _runButton.Enabled = hasEngine && !_isRunning;
            _runButton.Text = _isRunning ? "Benchmark Open" : "Run Benchmark";
            _publishButton.Enabled = LatestIsRanked && !_isPublishing;
            _publishButton.Text = _isPublishing ? "Publishing…" : "Publish Score";
            _copyButton.Enabled = _history.Count > 0;
            _clearHistoryButton.Enabled = _history.Count > 0;
            if (_copyFeedback == null)
                _copyButton.Text = "Copy";
        }

        private void OnRunClicked(object? sender, EventArgs e)
        {
            _settings.BenchmarkDisplayName = DisplayName;
            _settings.Save();

            if (BenchmarkManager.RunBenchmark(_settings, _tempService))
            {
                _isRunning = true;
                UpdateStatusControls();
            }
        }

        private async void OnPublishClicked(object? sender, EventArgs e)
        {
            if (!LatestIsRanked || _isPublishing) return;

            _settings.BenchmarkDisplayName = DisplayName;
            _settings.Save();

            string apiUrl = BenchmarkLeaderboardClient.ResolveApiUrl(_settings);
            var latest = _history[0];

            _isPublishing = true;
            UpdateStatusControls();
            _publishStatusLabel.Text = "Checking machine registration on hotcpu.github.rocks…";

            try
            {
                string machineId = await System.Threading.Tasks.Task.Run(HardwareIdentity.GetMachineHardwareId);
                var status = await BenchmarkLeaderboardClient.CheckMachineAsync(apiUrl, machineId);

                string? nameToSend = DisplayName;

                if (status.Ok && status.Registered)
                {
                    // Already registered: no username prompt needed, existing record will be updated.
                    if (string.IsNullOrWhiteSpace(nameToSend) && !string.IsNullOrWhiteSpace(status.DisplayName))
                    {
                        DisplayName = status.DisplayName;
                        _settings.BenchmarkDisplayName = status.DisplayName;
                        _settings.Save();
                    }
                    _publishStatusLabel.Text = $"Updating score for {status.DisplayName ?? nameToSend}…";
                }
                else if (string.IsNullOrWhiteSpace(nameToSend))
                {
                    // First-time submission: ask the user once for a leaderboard username.
                    string? prompted = PromptForDisplayName();
                    if (string.IsNullOrWhiteSpace(prompted))
                    {
                        _publishStatusLabel.Text = "Publish cancelled.";
                        return;
                    }
                    nameToSend = prompted.Trim();
                    DisplayName = nameToSend;
                    _settings.BenchmarkDisplayName = nameToSend;
                    _settings.Save();
                }

                _publishStatusLabel.Text = "Uploading score to hotcpu.github.rocks…";
                var res = await BenchmarkLeaderboardClient.SubmitAsync(apiUrl, latest, machineId, nameToSend);

                if (res.NeedsDisplayName)
                {
                    string? prompted = PromptForDisplayName();
                    if (string.IsNullOrWhiteSpace(prompted))
                    {
                        _publishStatusLabel.Text = "Publish cancelled.";
                        return;
                    }
                    nameToSend = prompted.Trim();
                    DisplayName = nameToSend;
                    _settings.BenchmarkDisplayName = nameToSend;
                    _settings.Save();
                    res = await BenchmarkLeaderboardClient.SubmitAsync(apiUrl, latest, machineId, nameToSend);
                }

                if (res.Ok)
                {
                    string verb = res.Updated ? "Updated" : "Published";
                    _publishStatusLabel.Text = $"{verb} as {res.DisplayName} · Rank #{res.Rank} · Best {res.BestScore:0.0}k · Last {latest.Result.Score:0.0}k Apollo";
                    var theme = ThemeHelper.GetTheme(_settings);
                    _publishStatusLabel.ForeColor = theme.IsDark ? Color.FromArgb(110, 231, 183) : Color.FromArgb(16, 124, 65);
                }
                else
                {
                    _publishStatusLabel.Text = $"Upload failed: {res.Error}";
                    _publishStatusLabel.ForeColor = Color.OrangeRed;
                }
            }
            catch (Exception ex)
            {
                _publishStatusLabel.Text = $"Upload failed: {ex.Message}";
                _publishStatusLabel.ForeColor = Color.OrangeRed;
            }
            finally
            {
                _isPublishing = false;
                UpdateStatusControls();
            }
        }

        private string? PromptForDisplayName()
        {
            var theme = ThemeHelper.GetTheme(_settings);
            using var dlg = new Form
            {
                Text = "Choose Leaderboard Username",
                FormBorderStyle = FormBorderStyle.FixedDialog,
                StartPosition = FormStartPosition.CenterParent,
                ClientSize = new Size(360, 146),
                MaximizeBox = false,
                MinimizeBox = false,
                BackColor = theme.Background,
                ForeColor = theme.Text,
            };

            var lbl = new Label
            {
                Text = "First time publishing from this PC!\nEnter a username to appear on hotcpu.github.rocks:",
                Location = new Point(16, 14),
                AutoSize = true,
                ForeColor = theme.Text,
            };
            var box = new TextBox
            {
                Location = new Point(16, 56),
                Width = 328,
                MaxLength = 40,
                BackColor = theme.Surface,
                ForeColor = theme.Text,
                BorderStyle = BorderStyle.FixedSingle,
                PlaceholderText = "e.g. Sinan-PC",
            };
            var okBtn = new Button
            {
                Text = "Publish",
                DialogResult = DialogResult.OK,
                Location = new Point(178, 98),
                Size = new Size(80, 30),
                FlatStyle = FlatStyle.Flat,
                BackColor = theme.Accent,
                ForeColor = GetContrastTextColor(theme.Accent),
            };
            okBtn.FlatAppearance.BorderSize = 0;

            var cancelBtn = new Button
            {
                Text = "Cancel",
                DialogResult = DialogResult.Cancel,
                Location = new Point(264, 98),
                Size = new Size(80, 30),
                FlatStyle = FlatStyle.Flat,
                BackColor = theme.Surface,
                ForeColor = theme.Text,
            };
            cancelBtn.FlatAppearance.BorderColor = theme.Border;

            dlg.Controls.AddRange(new Control[] { lbl, box, okBtn, cancelBtn });
            dlg.AcceptButton = okBtn;
            dlg.CancelButton = cancelBtn;

            return dlg.ShowDialog(FindForm()) == DialogResult.OK ? box.Text?.Trim() : null;
        }

        private static void OpenLeaderboardPage()
        {
            try
            {
                Process.Start(new ProcessStartInfo
                {
                    FileName = BenchmarkLeaderboardClient.DefaultLeaderboardPageUrl,
                    UseShellExecute = true,
                });
            }
            catch { }
        }

        private void OnCopyClicked(object? sender, EventArgs e)
        {
            if (_history.Count == 0) return;
            try
            {
                var latest = _history[0];
                Clipboard.SetText(latest.Result.FormatClipboardSummary(latest.Thermals));
                _copyFeedback = "Copied!";
                _copyButton.Text = "Copied!";
                _copyFeedbackTimer.Stop();
                _copyFeedbackTimer.Start();
            }
            catch { }
        }

        private void OnClearHistoryClicked(object? sender, EventArgs e)
        {
            BenchmarkHistoryStore.ClearHistory();
            _history.Clear();
            UpdateStatusControls();
            _heroCard.Invalidate();
            _historyCard.Invalidate();
        }

        private void OnBenchmarkRunStateChanged(bool running)
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(() => OnBenchmarkRunStateChanged(running)); } catch { }
                return;
            }
            _isRunning = running;
            UpdateStatusControls();
        }

        private void OnBenchmarkRunCompleted(BenchmarkRunEntry entry)
        {
            if (IsDisposed) return;
            if (InvokeRequired)
            {
                try { BeginInvoke(() => OnBenchmarkRunCompleted(entry)); } catch { }
                return;
            }
            RefreshStatus();
        }

        private void OnPaintHeroCard(object? sender, PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

            var theme = ThemeHelper.GetTheme(_settings);
            var rect = new RectangleF(0.5f, 0.5f, _heroCard.Width - 1f, _heroCard.Height - 1f);

            DrawCardSurface(g, rect, theme, highlightAccent: _history.Count > 0);

            if (_history.Count == 0)
            {
                using var titleBrush = new SolidBrush(theme.Text);
                using var dimBrush = new SolidBrush(theme.DimText);
                g.DrawString("No Benchmark Result Yet", _fontSection, titleBrush, 16, 44);
                g.DrawString(
                    "Click Run Benchmark to start a 30-second multi-threaded CPU race.\n" +
                    "HotCPU will automatically record your score, peak temperature, and CPU power.",
                    _fontBody, dimBrush, new RectangleF(16, 68, _heroCard.Width - 32, 60));
                return;
            }

            var latest = _history[0];
            var best = BenchmarkHistoryStore.GetBestRun(_history)!;
            var res = best.Result;

            float pad = 16f;
            float y = 12f;

            // Top micro label + badges (always lead with Personal Best, show Last right alongside)
            using (var accentBrush = new SolidBrush(theme.Accent))
                g.DrawString("★ BEST APOLLO POWER", _fontBadge, accentBrush, pad, y);

            float badgeRight = _heroCard.Width - pad;
            badgeRight = DrawPillRightAligned(g, $"Last: {latest.Result.FormatScore()}", badgeRight, y - 2, theme.Accent, theme, filled: true) - 6;
            DrawPillRightAligned(g, res.GetPowerTier(), badgeRight, y - 2, theme.Text, theme, filled: false);

            y += 20f;

            // Hero score + unit
            string scoreStr = res.FormatScore();
            var scoreSize = g.MeasureString(scoreStr, _fontHeroScore);
            using (var scoreBrush = new SolidBrush(theme.Accent))
                g.DrawString(scoreStr, _fontHeroScore, scoreBrush, pad - 2, y);

            using (var unitBrush = new SolidBrush(theme.Text))
                g.DrawString($"{res.BaselineName}s", _fontHeroUnit, unitBrush, pad + scoreSize.Width + 2, y + 15);

            y += 46f;

            // CPU + core + samples detail line
            string cores = res.PhysicalCores > 0
                ? $"{res.PhysicalCores}C/{res.LogicalProcessors}T"
                : $"{res.LogicalProcessors}T";
            string samplesText = res.Samples >= 1_000_000
                ? $"{res.Samples / 1_000_000.0:0.0}M samples"
                : $"{res.Samples:N0} samples";
            string cpuLine = $"{res.CpuName}  ·  {cores}  ·  {res.DurationSecs:0.0}s  ·  {samplesText}";
            using (var textBrush = new SolidBrush(theme.Text))
            using (var sf = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap })
                g.DrawString(cpuLine, _fontBody, textBrush, new RectangleF(pad, y, _heroCard.Width - pad * 2, 20), sf);

            y += 26f;

            // Bottom telemetry pills (Thermals + Timestamp)
            float pillX = pad;
            if (latest.Thermals != null && latest.Thermals.SampleCount > 0)
            {
                if (latest.Thermals.PeakCpuTempC > 0)
                    pillX = DrawPillLeftAligned(g, $"Peak {latest.Thermals.PeakCpuTempC:0.0}°C  (Avg {latest.Thermals.AvgCpuTempC:0.0}°C)", pillX, y, theme.WarningText, theme) + 8;
                if (latest.Thermals.PeakCpuPowerW > 0)
                    pillX = DrawPillLeftAligned(g, $"Peak {latest.Thermals.PeakCpuPowerW:0.0} W", pillX, y, theme.Accent, theme) + 8;
            }
            else
            {
                using var dimBrush = new SolidBrush(theme.DimText);
                g.DrawString(res.GetHeadlineSummary(), _fontSmall, dimBrush, pad, y + 3);
            }

            string when = FormatTimestamp(res.FinishedAtUtc);
            if (!string.IsNullOrEmpty(when))
            {
                var wSize = g.MeasureString(when, _fontSmall);
                using var dimBrush = new SolidBrush(theme.DimText);
                g.DrawString(when, _fontSmall, dimBrush, _heroCard.Width - pad - wSize.Width, y + 3);
            }
        }

        private void OnPaintHistoryCard(object? sender, PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

            var theme = ThemeHelper.GetTheme(_settings);
            var rect = new RectangleF(0.5f, 0.5f, _historyCard.Width - 1f, _historyCard.Height - 1f);
            DrawCardSurface(g, rect, theme, highlightAccent: false);

            if (_history.Count == 0)
            {
                using var dimBrush = new SolidBrush(theme.DimText);
                g.DrawString("Run history will appear here after your first benchmark.", _fontSmall, dimBrush, 14, 46);
                return;
            }

            var bestRun = BenchmarkHistoryStore.GetBestRun(_history);
            int visibleCount = Math.Min(4, _history.Count);
            float rowH = (_historyCard.Height - 12f) / 4f;
            float pad = 12f;

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush2 = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);
            using var divPen = new Pen(Color.FromArgb(theme.IsDark ? 28 : 22, theme.Border), 1f);

            for (int i = 0; i < visibleCount; i++)
            {
                var entry = _history[i];
                var r = entry.Result;
                float ry = 6f + i * rowH;

                if (i > 0)
                    g.DrawLine(divPen, pad, ry, _historyCard.Width - pad, ry);

                bool isBest = ReferenceEquals(entry, bestRun);
                string prefix = isBest ? "★ " : "   ";
                string scoreCol = $"{prefix}{r.FormatScore()} Apollo";
                g.DrawString(scoreCol, isBest ? _fontBadge : _fontSmall, isBest ? accentBrush : textBrush, pad, ry + 5);

                string thermalCol = entry.Thermals != null && entry.Thermals.PeakCpuTempC > 0
                    ? (entry.Thermals.PeakCpuPowerW > 0
                        ? $"{entry.Thermals.PeakCpuTempC:0.0}°C · {entry.Thermals.PeakCpuPowerW:0.0} W"
                        : $"{entry.Thermals.PeakCpuTempC:0.0}°C")
                    : $"{r.DurationSecs:0.0}s · {r.Samples / 1_000_000.0:0.0}M";
                g.DrawString(thermalCol, _fontSmall, dimBrush2, _historyCard.Width * 0.42f, ry + 5);

                string timeCol = FormatTimestamp(r.FinishedAtUtc);
                var ts = g.MeasureString(timeCol, _fontSmall);
                g.DrawString(timeCol, _fontSmall, dimBrush2, _historyCard.Width - pad - ts.Width, ry + 5);
            }
        }

        private static void DrawCardSurface(Graphics g, RectangleF rect, AppTheme theme, bool highlightAccent)
        {
            using var path = CreateRoundedRect(rect, 5f);
            using (var bg = new SolidBrush(theme.Surface))
                g.FillPath(bg, path);

            if (highlightAccent)
            {
                using var bar = new SolidBrush(theme.Accent);
                g.FillRectangle(bar, rect.X + 1, rect.Y + 10, 3f, rect.Height - 20);
            }

            using var pen = new Pen(theme.Border, 1f);
            g.DrawPath(pen, path);
        }

        private float DrawPillRightAligned(Graphics g, string text, float rightX, float y, Color color, AppTheme theme, bool filled)
        {
            var sz = g.MeasureString(text, _fontBadge);
            float w = sz.Width + 12f;
            float h = 20f;
            var r = new RectangleF(rightX - w, y, w, h);
            DrawPill(g, r, text, color, theme, filled);
            return r.X;
        }

        private float DrawPillLeftAligned(Graphics g, string text, float leftX, float y, Color color, AppTheme theme)
        {
            var sz = g.MeasureString(text, _fontBadge);
            float w = sz.Width + 12f;
            float h = 20f;
            var r = new RectangleF(leftX, y, w, h);
            DrawPill(g, r, text, color, theme, filled: false);
            return r.Right;
        }

        private void DrawPill(Graphics g, RectangleF r, string text, Color color, AppTheme theme, bool filled)
        {
            var (fillCol, borderCol, textCol) = ThemeHelper.GetReadableBadgeColors(color, theme, theme.Surface);
            using var path = CreateRoundedRect(r, 4f);
            using var bg = new SolidBrush(filled ? fillCol : ThemeHelper.CompositeOver(Color.FromArgb(theme.IsDark ? 20 : 14, color), theme.Surface));
            using var border = new Pen(borderCol, 1f);
            g.FillPath(bg, path);
            g.DrawPath(border, path);

            using var brush = new SolidBrush(textCol);
            using var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            g.DrawString(text, _fontBadge, brush, r, sf);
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

        private static Color GetContrastTextColor(Color bg)
        {
            double luma = (0.299 * bg.R) + (0.587 * bg.G) + (0.114 * bg.B);
            return luma > 145 ? Color.FromArgb(20, 20, 24) : Color.White;
        }

        private static string FormatTimestamp(string? utcString)
        {
            if (string.IsNullOrWhiteSpace(utcString)) return "";
            if (DateTimeOffset.TryParse(utcString, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out var dto))
            {
                return dto.ToLocalTime().ToString("MMM dd, HH:mm", CultureInfo.InvariantCulture);
            }
            return utcString;
        }

        private static void OpenResultsFolder()
        {
            try
            {
                string? dir = Path.GetDirectoryName(BenchmarkManager.LastResultsPath);
                if (string.IsNullOrEmpty(dir)) return;
                Directory.CreateDirectory(dir);
                Process.Start(new ProcessStartInfo { FileName = dir, UseShellExecute = true });
            }
            catch { }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                BenchmarkManager.RunStateChanged -= OnBenchmarkRunStateChanged;
                BenchmarkManager.RunCompleted -= OnBenchmarkRunCompleted;
                _copyFeedbackTimer.Stop();
                _copyFeedbackTimer.Dispose();
                _toolTip.Dispose();
                _fontTitle.Dispose();
                _fontSection.Dispose();
                _fontBody.Dispose();
                _fontSmall.Dispose();
                _fontBadge.Dispose();
                _fontHeroScore.Dispose();
                _fontHeroUnit.Dispose();
            }
            base.Dispose(disposing);
        }

        private sealed class BufferedCardPanel : Panel
        {
            public BufferedCardPanel()
            {
                DoubleBuffered = true;
                BackColor = Color.Transparent;
                SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.ResizeRedraw, true);
            }
        }
    }
}
