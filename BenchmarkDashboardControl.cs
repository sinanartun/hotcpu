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
using HotCPU.Localization;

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
        private readonly Panel _bottomSpacer;

        private const string SiteName = "hotcpu.github.rocks";

        private static string S(string key) => LocalizationService.GetString(key);
        private static string F(string key, params object[] args) => LocalizationService.Format(key, args);

        private static string PublishHint => F("Bench_PublishHint", SiteName + "/leaderboard");
        private static string RetiredHint => S("Bench_RetiredHint");
        private static string LeaderboardText => S("Bench_Leaderboard") + (LocalizationService.IsRightToLeft ? " \u2196" : " \u2197");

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

        /// <summary>Converts a size at 100% scaling to the pixels of the monitor.</summary>
        private int Px(int size) => LogicalToDeviceUnits(size);

        /// <summary><see cref="LayoutAll"/> places everything for the current scaling itself.</summary>
        protected override bool ScaleChildren => false;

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
                    _copyButton.Text = S("Common_Copy");
            };

            // LayoutAll sets every position and size.
            // Header row
            _titleLabel = new Label
            {
                Text = S("Bench_Title"),
                Font = _fontTitle,
            };
            Controls.Add(_titleLabel);

            _statusPill = new Label
            {
                Text = S("Bench_Checking"),
                Font = _fontBadge,
            };
            Controls.Add(_statusPill);

            _subtitleLabel = new Label
            {
                Text = S("Bench_Subtitle"),
                Font = _fontSmall,
            };
            Controls.Add(_subtitleLabel);

            // Hero Score Card
            _heroCard = new BufferedCardPanel();
            _heroCard.Paint += OnPaintHeroCard;
            Controls.Add(_heroCard);

            // Action Buttons row 1: Primary workflow
            _runButton = CreateActionButton(S("Bench_Run"));
            _runButton.Click += OnRunClicked;
            Controls.Add(_runButton);

            _publishButton = CreateActionButton(S("Bench_Publish"));
            _publishButton.Click += OnPublishClicked;
            Controls.Add(_publishButton);

            _leaderboardButton = CreateActionButton(LeaderboardText);
            _leaderboardButton.Click += (_, _) => OpenLeaderboardPage();
            Controls.Add(_leaderboardButton);

            _copyButton = CreateActionButton(S("Common_Copy"));
            _copyButton.Click += OnCopyClicked;
            Controls.Add(_copyButton);

            _openFolderButton = CreateActionButton(S("Common_Folder"));
            _openFolderButton.Click += (_, _) => OpenResultsFolder();
            Controls.Add(_openFolderButton);

            _publishStatusLabel = new Label
            {
                Text = PublishHint,
                Font = _fontSmall,
            };
            Controls.Add(_publishStatusLabel);

            // Recent Runs Card
            _historyHeading = new Label
            {
                Text = S("Bench_RecentRuns"),
                Font = _fontSection,
            };
            Controls.Add(_historyHeading);

            _clearHistoryButton = CreateActionButton(S("Common_Clear"));
            _clearHistoryButton.Click += OnClearHistoryClicked;
            Controls.Add(_clearHistoryButton);

            _historyCard = new BufferedCardPanel();
            _historyCard.Paint += OnPaintHistoryCard;
            Controls.Add(_historyCard);

            // Leaderboard Configuration
            _leaderboardHeading = new Label
            {
                Text = $"{S("Bench_Profile")} ({SiteName})",
                Font = _fontSection,
            };
            Controls.Add(_leaderboardHeading);

            _nameLabel = new Label
            {
                Text = S("Bench_DisplayName"),
                Font = _fontSmall,
            };
            Controls.Add(_nameLabel);

            (_nameWrap, _nameBox) = CreateThemedInput(F("Bench_NameExample", "Gaming-PC"));
            Controls.Add(_nameWrap);

            // Bottom spacer so scrolling clears the last input cleanly
            _bottomSpacer = new Panel { BackColor = Color.Transparent };
            Controls.Add(_bottomSpacer);

            BenchmarkManager.RunStateChanged += OnBenchmarkRunStateChanged;
            BenchmarkManager.RunCompleted += OnBenchmarkRunCompleted;

            RefreshStatus();
            ApplyTheme();
            LayoutAll();
            foreach (var label in new[] { _titleLabel, _statusPill, _subtitleLabel, _publishStatusLabel })
                label.TextChanged += (_, _) => LayoutAll();
        }

        private Button CreateActionButton(string text) => new()
        {
            Text = text,
            Font = _fontBody,
            FlatStyle = FlatStyle.Flat,
            Cursor = Cursors.Hand,
        };

        private (Panel Wrapper, TextBox Box) CreateThemedInput(string placeholder)
        {
            var tb = new TextBox
            {
                BorderStyle = BorderStyle.None,
                Font = _fontBody,
                PlaceholderText = placeholder,
            };

            var wrap = new Panel
            {
                Cursor = Cursors.IBeam,
            };

            wrap.Controls.Add(tb);

            wrap.Click += (_, _) => tb.Focus();
            tb.GotFocus += (_, _) => wrap.Invalidate();
            tb.LostFocus += (_, _) => wrap.Invalidate();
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

        protected override void OnLayout(LayoutEventArgs e)
        {
            // Also runs after DPI scaling.
            if (_bottomSpacer != null) LayoutAll();
            base.OnLayout(e);
        }

        private bool _layingOut;

        /// <summary>
        /// Places everything from top to bottom. Heights come from the fonts, so lines
        /// can't run into each other at any display scaling or in any language.
        /// </summary>
        private void LayoutAll()
        {
            if (_layingOut || IsDisposed) return;
            _layingOut = true;
            SuspendLayout();
            try
            {
                int x = Px(16);
                int availW = Math.Max(Px(360), ClientSize.Width - x * 2 - Px(4));
                int y = Px(12) + AutoScrollPosition.Y;
                int buttonH = Math.Max(Px(30), _fontBody.Height + Px(10));

                _statusPill.Padding = new Padding(Px(8), Px(3), Px(8), Px(3));
                Fit(_titleLabel, availW);
                Fit(_statusPill, availW);
                Place(_titleLabel, x, y);
                Place(_statusPill, Math.Max(x + _titleLabel.Width, x + availW - _statusPill.Width), y);
                y = Math.Max(_titleLabel.Bottom, _statusPill.Bottom) + Px(3);

                Fit(_subtitleLabel, availW);
                Place(_subtitleLabel, x, y);
                y = _subtitleLabel.Bottom + Px(8);

                _heroCard.Size = new Size(availW, HeroRows().Bottom);
                Place(_heroCard, x, y);
                y = _heroCard.Bottom + Px(10);

                // The primary buttons share one row, as wide as their texts need. When they
                // don't fit, the last ones go to a second row.
                int left = x;
                int gap = Px(6);
                foreach (var (button, width) in ButtonWidths(availW, gap))
                {
                    if (left > x && left + width > x + availW)
                    {
                        left = x;
                        y += buttonH + gap;
                    }
                    button.Size = new Size(width, buttonH);
                    Place(button, left, y);
                    left += width + gap;
                }
                y += buttonH + Px(6);

                Fit(_publishStatusLabel, availW);
                Place(_publishStatusLabel, x, y);
                y = _publishStatusLabel.Bottom + Px(9);

                _clearHistoryButton.Size = new Size(Math.Max(Px(66), TextW(S("Common_Clear")) + Px(16)), Math.Max(Px(24), _fontBody.Height + Px(6)));
                Place(_clearHistoryButton, x + availW - _clearHistoryButton.Width, y);
                Fit(_historyHeading, availW - _clearHistoryButton.Width);
                Place(_historyHeading, x, y + (_clearHistoryButton.Height - _historyHeading.Height) / 2);
                y = _clearHistoryButton.Bottom + Px(4);

                _historyCard.Size = new Size(availW, HistoryRowHeight * 4 + Px(12));
                Place(_historyCard, x, y);
                y = _historyCard.Bottom + Px(12);

                Fit(_leaderboardHeading, availW);
                Place(_leaderboardHeading, x, y);
                y = _leaderboardHeading.Bottom + Px(3);
                Fit(_nameLabel, availW);
                Place(_nameLabel, x, y);
                y = _nameLabel.Bottom + Px(4);

                _nameWrap.Size = new Size(Math.Clamp(availW * 55 / 100, Px(180), Px(320)), Math.Max(Px(28), _nameBox.PreferredHeight + Px(6)));
                Place(_nameWrap, x, y);
                _nameBox.SetBounds(Px(8), (_nameWrap.Height - _nameBox.PreferredHeight) / 2, _nameWrap.Width - Px(16), 0,
                    BoundsSpecified.Location | BoundsSpecified.Width);

                // Space at the end, so scrolling clears the last input.
                _bottomSpacer.Size = new Size(Px(10), Px(12));
                Place(_bottomSpacer, x, _nameWrap.Bottom + Px(4));
            }
            finally
            {
                ResumeLayout(false);
                _layingOut = false;
            }
            _heroCard.Invalidate();
            _historyCard.Invalidate();
        }

        private static void Fit(Label label, int maxWidth) => label.Size = label.GetPreferredSize(new Size(maxWidth, 0));

        private int TextW(params string[] texts) => texts.Max(t => TextRenderer.MeasureText(t, _fontBody).Width);

        private IEnumerable<(Button Button, int Width)> ButtonWidths(int availW, int gap)
        {
            var row = new (Button Button, int Base, int Text)[]
            {
                (_runButton, 134, TextW(S("Bench_Run"), S("Bench_Open"))),
                (_publishButton, 118, TextW(S("Bench_Publish"), S("Bench_Publishing"))),
                (_leaderboardButton, 118, TextW(LeaderboardText)),
                (_copyButton, 66, TextW(S("Common_Copy"), S("Common_Copied"))),
                (_openFolderButton, 60, TextW(S("Common_Folder"))),
            };
            int room = availW - gap * (row.Length - 1);
            var widths = row.Select(b => Math.Max(Px(b.Base), b.Text + Px(16))).ToArray();
            int excess = widths.Sum() - room;
            // Take the space back from buttons that have more than their text needs.
            var spare = row.Select((b, n) => Math.Max(0, widths[n] - b.Text - Px(6))).ToArray();
            if (excess > 0 && spare.Sum() >= excess)
            {
                for (int n = 0; n < widths.Length; n++)
                    widths[n] -= Math.Min(spare[n], (int)Math.Ceiling(excess * (double)spare[n] / spare.Sum()));
            }
            return row.Select((b, n) => (b.Button, widths[n]));
        }

        private int PillHeight => _fontBadge.Height + Px(5);
        private int HistoryRowHeight => Math.Max(Px(26), _fontSmall.Height + Px(10));

        /// <summary>Top of each line in the score card, and the height of the card.</summary>
        private (int Badges, int Score, int Cpu, int Pills, int Bottom) HeroRows()
        {
            int badges = Px(10);
            int score = badges + PillHeight + Px(1);
            int cpu = score + _fontHeroScore.Height;
            int pills = cpu + _fontBody.Height + Px(6);
            return (badges, score, cpu, pills, pills + PillHeight + Px(12));
        }

        /// <summary>Sets the distance from the edge where reading starts.</summary>
        private void Place(Control control, int start, int top) =>
            control.Location = new Point(LocalizationService.IsRightToLeft ? ClientSize.Width - start - control.Width : start, top);

        /// <summary>Tells the layout check where a text was painted on a card.</summary>
        internal static Action<string, RectangleF>? PaintedText { get; set; }

        /// <summary>Draws text at a distance from the edge where reading starts.</summary>
        private static void DrawAtStart(Graphics g, string text, Font font, Brush brush, float start, float y, float cardWidth)
        {
            text = RtlLayout.InReadingOrder(text);
            var size = g.MeasureString(text, font);
            float x = LocalizationService.IsRightToLeft ? cardWidth - start - size.Width : start;
            g.DrawString(text, font, brush, x, y);
            PaintedText?.Invoke(text, new RectangleF(x, y, size.Width, font.Height));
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
            LayoutAll();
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
                _statusPill.Text = "● " + S("Bench_Open");
                var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(theme.Accent, theme, theme.Background);
                _statusPill.ForeColor = text;
                _statusPill.BackColor = fill;
                _toolTip.SetToolTip(_statusPill, S("Bench_OpenTip"));
            }
            else if (hasEngine)
            {
                _statusPill.Text = "● " + S("Bench_EngineReady");
                Color green = theme.IsDark ? Color.FromArgb(74, 222, 128) : Color.FromArgb(16, 124, 65);
                var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(green, theme, theme.Background);
                _statusPill.ForeColor = text;
                _statusPill.BackColor = fill;
                _toolTip.SetToolTip(_statusPill, _enginePath);
            }
            else
            {
                _statusPill.Text = "● " + S("Bench_EngineMissing");
                Color red = theme.IsDark ? Color.FromArgb(248, 113, 113) : Color.FromArgb(185, 28, 28);
                var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(red, theme, theme.Background);
                _statusPill.ForeColor = text;
                _statusPill.BackColor = fill;
                _toolTip.SetToolTip(_statusPill, F("Bench_EngineMissingTip", "cargo build --release"));
            }

            _runButton.Enabled = hasEngine && !_isRunning;
            _runButton.Text = _isRunning ? S("Bench_Open") : S("Bench_Run");
            _publishButton.Enabled = LatestIsRanked && !_isPublishing;
            _publishButton.Text = _isPublishing ? S("Bench_Publishing") : S("Bench_Publish");
            _copyButton.Enabled = _history.Count > 0;
            _clearHistoryButton.Enabled = _history.Count > 0;
            if (_copyFeedback == null)
                _copyButton.Text = S("Common_Copy");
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
            _publishStatusLabel.Text = F("Bench_CheckingMachine", SiteName);

            try
            {
                string machineId = await System.Threading.Tasks.Task.Run(HardwareIdentity.GetMachineHardwareId);
                var readHardware = System.Threading.Tasks.Task.Run(BenchmarkHardware.Read);
                var status = await BenchmarkLeaderboardClient.CheckMachineAsync(apiUrl, machineId);
                var hardware = await readHardware;

                string name = DisplayName.Length > 0 ? DisplayName : status.DisplayName ?? "";
                bool firstTime = status.Ok && !status.Registered;
                if (AskWhatToPublish(name, firstTime, hardware) is not { } choice)
                {
                    _publishStatusLabel.Text = S("Bench_PublishCancelled");
                    return;
                }
                DisplayName = choice.Name;
                _settings.BenchmarkDisplayName = choice.Name;
                _settings.Save();
                if (!hardware.IsEmpty) BenchmarkHardware.ShareChoice = choice.ShareHardware;

                _publishStatusLabel.Text = F("Bench_Uploading", SiteName);
                var res = await BenchmarkLeaderboardClient.SubmitAsync(apiUrl, latest, machineId, choice.Name,
                    choice.ShareHardware ? hardware : null);

                if (res.Ok)
                {
                    _publishStatusLabel.Text = F(res.Updated ? "Bench_UpdatedAs" : "Bench_PublishedAs",
                        res.DisplayName ?? choice.Name, res.Rank, BenchmarkResult.FormatScore(res.BestScore), latest.Result.FormatScore());
                    var theme = ThemeHelper.GetTheme(_settings);
                    _publishStatusLabel.ForeColor = theme.IsDark ? Color.FromArgb(110, 231, 183) : Color.FromArgb(16, 124, 65);
                }
                else
                {
                    _publishStatusLabel.Text = F("Bench_UploadFailed", res.Error ?? "");
                    _publishStatusLabel.ForeColor = Color.OrangeRed;
                }
            }
            catch (Exception ex)
            {
                _publishStatusLabel.Text = F("Bench_UploadFailed", ex.Message);
                _publishStatusLabel.ForeColor = Color.OrangeRed;
            }
            finally
            {
                _isPublishing = false;
                UpdateStatusControls();
            }
        }

        private (string Name, bool ShareHardware)? AskWhatToPublish(string name, bool firstTime, BenchmarkHardware hardware)
        {
            using var scaling = Helpers.ScalingScope.MainMonitor();
            using var dlg = CreatePublishDialog(ThemeHelper.GetTheme(_settings), name, firstTime, hardware, BenchmarkHardware.ShareChoice, out var box, out var share);
            return dlg.ShowDialog(FindForm()) == DialogResult.OK ? (box.Text.Trim(), share is { Checked: true }) : null;
        }

        /// <summary>
        /// Shows everything an upload publishes and asks for the name. <paramref name="share"/> is
        /// null when no hardware details were found.
        /// </summary>
        internal static Form CreatePublishDialog(
            AppTheme theme, string name, bool firstTime, BenchmarkHardware hardware, bool shareHardware,
            out TextBox box, out CheckBox? share)
        {
            var dlg = new Form();
            // Sizes are for 100% scaling. ResumeLayout scales them, once every control is in.
            dlg.SuspendLayout();
            dlg.AutoScaleDimensions = new SizeF(96F, 96F);
            dlg.AutoScaleMode = AutoScaleMode.Dpi;
            dlg.Text = S("Bench_Publish");
            dlg.RightToLeft = RtlLayout.Direction;
            dlg.RightToLeftLayout = LocalizationService.IsRightToLeft; // Windows mirrors the controls.
            dlg.FormBorderStyle = FormBorderStyle.FixedDialog;
            dlg.Icon = AppIcon.Create();
            dlg.StartPosition = FormStartPosition.CenterParent;
            dlg.MaximizeBox = false;
            dlg.MinimizeBox = false;
            dlg.BackColor = theme.Background;
            dlg.ForeColor = theme.Text;

            const int margin = 16, width = 440;
            // Text is measured in the pixels of the monitor.
            float k = dlg.DeviceDpi / 96f;
            int AtFullSize(int pixels) => (int)Math.Ceiling(pixels / k);
            int TextWidth(string text) => AtFullSize(TextRenderer.MeasureText(text, dlg.Font).Width);

            Label AddText(string text, int left, int top, int textWidth, Color color)
            {
                var label = new Label { Text = text, Location = new Point(left, top), ForeColor = color, UseMnemonic = false };
                int height = label.GetPreferredSize(new Size((int)(textWidth * k), 0)).Height;
                label.Size = new Size(textWidth, (int)Math.Ceiling(AtFullSize(height) * 1.12));
                dlg.Controls.Add(label);
                return label;
            }

            var nameLabel = AddText(firstTime ? F("Bench_FirstTime", SiteName) : S("Bench_Username"), margin, 14, width, theme.Text);
            box = new TextBox
            {
                Text = name,
                Location = new Point(margin, nameLabel.Bottom + 6),
                Width = width,
                MaxLength = 40,
                BackColor = theme.Surface,
                ForeColor = theme.Text,
                BorderStyle = BorderStyle.FixedSingle,
                PlaceholderText = F("Bench_NameExample", "Gaming-PC"),
            };
            dlg.Controls.Add(box);
            int y = box.Top + AtFullSize(box.Height) + 12;
            y = AddText(S("Bench_AlwaysSent"), margin, y, width, theme.DimText).Bottom + 12;

            share = null;
            if (!hardware.IsEmpty)
            {
                var check = share = new CheckBox
                {
                    Text = S("Bench_ShareHardware"),
                    Checked = shareHardware,
                    Location = new Point(margin, y),
                    Size = new Size(width, AtFullSize(dlg.Font.Height) + 8),
                    ForeColor = theme.Text,
                    UseMnemonic = false,
                };
                dlg.Controls.Add(check);
                y = check.Bottom + 4;

                const int indent = 20;
                var rows = hardware.Rows.ToList();
                int labelWidth = rows.Max(r => TextWidth(S(r.LabelKey))) + 8;
                var values = new List<Label>();
                foreach (var (labelKey, value) in rows)
                {
                    var title = AddText(S(labelKey), margin + indent, y, labelWidth, theme.DimText);
                    var text = AddText(value, margin + indent + labelWidth, y, width - indent - labelWidth, theme.Text);
                    // Model names read from left to right in every language, also after a line break.
                    text.RightToLeft = RightToLeft.No;
                    if (LocalizationService.IsRightToLeft) text.TextAlign = ContentAlignment.TopRight;
                    values.Add(text);
                    y = Math.Max(title.Bottom, text.Bottom) + 3;
                }
                y = AddText(S("Bench_HardwareNote"), margin + indent, y + 3, width - indent, theme.DimText).Bottom;

                void ShowChoice()
                {
                    foreach (var text in values) text.ForeColor = check.Checked ? theme.Text : theme.DimText;
                }
                check.CheckedChanged += (_, _) => ShowChoice();
                ShowChoice();
            }

            int buttonTop = y + 18;
            Button CreateButton(string text, DialogResult result, int right)
            {
                int buttonWidth = Math.Max(80, TextWidth(text) + 16);
                return new Button
                {
                    Text = text,
                    DialogResult = result,
                    Location = new Point(right - buttonWidth, buttonTop),
                    Size = new Size(buttonWidth, 30),
                    FlatStyle = FlatStyle.Flat,
                };
            }
            var cancelBtn = CreateButton(S("Common_Cancel"), DialogResult.Cancel, margin + width);
            cancelBtn.BackColor = theme.Surface;
            cancelBtn.ForeColor = theme.Text;
            cancelBtn.FlatAppearance.BorderColor = theme.Border;
            var okBtn = CreateButton(S("Bench_PublishButton"), DialogResult.OK, cancelBtn.Left - 6);
            okBtn.BackColor = theme.Accent;
            okBtn.ForeColor = GetContrastTextColor(theme.Accent);
            okBtn.FlatAppearance.BorderSize = 0;
            var input = box;
            okBtn.Enabled = input.Text.Trim().Length > 0;
            input.TextChanged += (_, _) => okBtn.Enabled = input.Text.Trim().Length > 0;

            dlg.ClientSize = new Size(width + margin * 2, buttonTop + 30 + 18);
            dlg.Controls.AddRange(new Control[] { okBtn, cancelBtn });
            dlg.AcceptButton = okBtn;
            dlg.CancelButton = cancelBtn;
            dlg.ResumeLayout(false);
            dlg.PerformLayout();
            return dlg;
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
                _copyFeedback = S("Common_Copied");
                _copyButton.Text = _copyFeedback;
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
                DrawAtStart(g, S("Bench_NoResult"), _fontSection, titleBrush, Px(16), Px(12), _heroCard.Width);
                using var format = new StringFormat(LocalizationService.IsRightToLeft ? StringFormatFlags.DirectionRightToLeft : 0);
                g.DrawString(S("Bench_NoResultText"), _fontBody, dimBrush, new RectangleF(Px(16), Px(16) + _fontSection.Height, _heroCard.Width - Px(32), _heroCard.Height - Px(20) - _fontSection.Height), format);
                return;
            }

            var latest = _history[0];
            var best = BenchmarkHistoryStore.GetBestRun(_history)!;
            var res = best.Result;

            var rows = HeroRows();
            float pad = Px(16);

            // Top micro label + badges (always lead with Personal Best, show Last right alongside)
            using (var accentBrush = new SolidBrush(theme.Accent))
                DrawAtStart(g, "★ " + LocalizationService.Upper("Bench_BestPower"), _fontBadge, accentBrush, pad, rows.Badges + Px(2), _heroCard.Width);

            float badgeRight = _heroCard.Width - pad;
            badgeRight = DrawPillAtEnd(g, F("Bench_Last", latest.Result.FormatScore()), badgeRight, rows.Badges, theme.Accent, theme, filled: true) - Px(6);
            DrawPillAtEnd(g, res.GetLocalizedPowerTier(), badgeRight, rows.Badges, theme.Text, theme, filled: false);

            // Hero score + unit
            string scoreStr = res.FormatScore();
            var scoreSize = g.MeasureString(scoreStr, _fontHeroScore);
            using (var scoreBrush = new SolidBrush(theme.Accent))
                DrawAtStart(g, scoreStr, _fontHeroScore, scoreBrush, pad - Px(2), rows.Score, _heroCard.Width);

            using (var unitBrush = new SolidBrush(theme.Text))
                DrawAtStart(g, S("Bench_Apollo"), _fontHeroUnit, unitBrush, pad + scoreSize.Width + Px(2), rows.Score + (_fontHeroScore.Height - _fontHeroUnit.Height) / 2f, _heroCard.Width);

            // CPU + core + samples detail line
            string cores = res.PhysicalCores > 0
                ? $"{res.PhysicalCores}C/{res.LogicalProcessors}T"
                : $"{res.LogicalProcessors}T";
            string samplesText = res.Samples >= 1_000_000
                ? F("Bench_Samples", $"{res.Samples / 1_000_000.0:0.0}M")
                : F("Bench_Samples", $"{res.Samples:N0}");
            string cpuLine = $"{res.CpuName}  ·  {cores}  ·  {res.DurationSecs:0.0}s  ·  {samplesText}";
            using (var textBrush = new SolidBrush(theme.Text))
            using (var sf = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap, Alignment = LocalizationService.IsRightToLeft ? StringAlignment.Far : StringAlignment.Near })
            {
                var line = new RectangleF(pad, rows.Cpu, _heroCard.Width - pad * 2, _fontBody.Height + Px(2));
                g.DrawString(cpuLine, _fontBody, textBrush, line, sf);
                PaintedText?.Invoke(cpuLine, line);
            }

            // Bottom telemetry pills (Thermals + Timestamp)
            float pillX = pad;
            if (latest.Thermals != null && latest.Thermals.SampleCount > 0)
            {
                if (latest.Thermals.PeakCpuTempC > 0)
                    pillX = DrawPillAtStart(g, F("Bench_PeakAvg", TemperatureFormat.Precise(latest.Thermals.PeakCpuTempC), TemperatureFormat.Precise(latest.Thermals.AvgCpuTempC)), pillX, rows.Pills, theme.WarningText, theme) + Px(8);
                if (latest.Thermals.PeakCpuPowerW > 0)
                    pillX = DrawPillAtStart(g, F("Widget_Peak", $"{latest.Thermals.PeakCpuPowerW:0.0} W"), pillX, rows.Pills, theme.Accent, theme) + Px(8);
            }
            else
            {
                using var dimBrush = new SolidBrush(theme.DimText);
                DrawAtStart(g, res.GetHeadlineSummary(), _fontSmall, dimBrush, pad, rows.Pills + Px(3), _heroCard.Width);
            }

            string when = FormatTimestamp(res.FinishedAtUtc);
            if (!string.IsNullOrEmpty(when))
            {
                var wSize = g.MeasureString(when, _fontSmall);
                using var dimBrush = new SolidBrush(theme.DimText);
                DrawAtStart(g, when, _fontSmall, dimBrush, _heroCard.Width - pad - wSize.Width, rows.Pills + Px(3), _heroCard.Width);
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
                DrawAtStart(g, S("Bench_HistoryEmpty"), _fontSmall, dimBrush, Px(14), (_historyCard.Height - _fontSmall.Height) / 2f, _historyCard.Width);
                return;
            }

            var bestRun = BenchmarkHistoryStore.GetBestRun(_history);
            int visibleCount = Math.Min(4, _history.Count);
            float rowH = HistoryRowHeight;
            float pad = Px(12);

            using var textBrush = new SolidBrush(theme.Text);
            using var dimBrush2 = new SolidBrush(theme.DimText);
            using var accentBrush = new SolidBrush(theme.Accent);
            using var divPen = new Pen(Color.FromArgb(theme.IsDark ? 28 : 22, theme.Border), 1f);

            for (int i = 0; i < visibleCount; i++)
            {
                var entry = _history[i];
                var r = entry.Result;
                float ry = Px(6) + i * rowH;
                float textY = ry + (rowH - _fontSmall.Height) / 2f;

                if (i > 0)
                    g.DrawLine(divPen, pad, ry, _historyCard.Width - pad, ry);

                bool isBest = ReferenceEquals(entry, bestRun);
                string prefix = isBest ? "★ " : "   ";
                string scoreCol = $"{prefix}{r.FormatScore()} Apollo";
                DrawAtStart(g, scoreCol, isBest ? _fontBadge : _fontSmall, isBest ? accentBrush : textBrush, pad, textY, _historyCard.Width);

                string thermalCol = entry.Thermals != null && entry.Thermals.PeakCpuTempC > 0
                    ? (entry.Thermals.PeakCpuPowerW > 0
                        ? $"{TemperatureFormat.Precise(entry.Thermals.PeakCpuTempC)} · {entry.Thermals.PeakCpuPowerW:0.0} W"
                        : TemperatureFormat.Precise(entry.Thermals.PeakCpuTempC))
                    : $"{r.DurationSecs:0.0}s · {r.Samples / 1_000_000.0:0.0}M";
                DrawAtStart(g, thermalCol, _fontSmall, dimBrush2, _historyCard.Width * 0.42f, textY, _historyCard.Width);

                string timeCol = FormatTimestamp(r.FinishedAtUtc);
                var ts = g.MeasureString(timeCol, _fontSmall);
                DrawAtStart(g, timeCol, _fontSmall, dimBrush2, _historyCard.Width - pad - ts.Width, textY, _historyCard.Width);
            }
        }

        private void DrawCardSurface(Graphics g, RectangleF rect, AppTheme theme, bool highlightAccent)
        {
            float scale = Px(100) / 100f;
            using var path = CreateRoundedRect(rect, 5f * scale);
            using (var bg = new SolidBrush(theme.Surface))
                g.FillPath(bg, path);

            if (highlightAccent)
            {
                using var bar = new SolidBrush(theme.Accent);
                g.FillRectangle(bar, LocalizationService.IsRightToLeft ? rect.Right - 4 * scale : rect.X + 1, rect.Y + 10 * scale, 3f * scale, rect.Height - 20 * scale);
            }

            using var pen = new Pen(theme.Border, 1f);
            g.DrawPath(pen, path);
        }

        private float DrawPillAtEnd(Graphics g, string text, float rightX, float y, Color color, AppTheme theme, bool filled)
        {
            var sz = g.MeasureString(text, _fontBadge);
            float w = sz.Width + Px(12);
            float h = PillHeight;
            DrawPill(g, new RectangleF(PillLeft(rightX - w, w), y, w, h), text, color, theme, filled);
            return rightX - w;
        }

        private float DrawPillAtStart(Graphics g, string text, float leftX, float y, Color color, AppTheme theme)
        {
            var sz = g.MeasureString(text, _fontBadge);
            float w = sz.Width + Px(12);
            float h = PillHeight;
            DrawPill(g, new RectangleF(PillLeft(leftX, w), y, w, h), text, color, theme, filled: false);
            return leftX + w;
        }

        private float PillLeft(float start, float width) =>
            LocalizationService.IsRightToLeft ? _heroCard.Width - start - width : start;

        private void DrawPill(Graphics g, RectangleF r, string text, Color color, AppTheme theme, bool filled)
        {
            var (fillCol, borderCol, textCol) = ThemeHelper.GetReadableBadgeColors(color, theme, theme.Surface);
            using var path = CreateRoundedRect(r, Px(4));
            using var bg = new SolidBrush(filled ? fillCol : ThemeHelper.CompositeOver(Color.FromArgb(theme.IsDark ? 20 : 14, color), theme.Surface));
            using var border = new Pen(borderCol, 1f);
            g.FillPath(bg, path);
            g.DrawPath(border, path);

            using var brush = new SolidBrush(textCol);
            using var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            g.DrawString(RtlLayout.InReadingOrder(text), _fontBadge, brush, r, sf);
            PaintedText?.Invoke(text, r);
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
                return dto.ToLocalTime().ToString(LocalizationService.ResourceCultureCode == "en-US" ? "MMM dd, HH:mm" : "d MMM, HH:mm", LocalizationService.DisplayDateCulture);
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
