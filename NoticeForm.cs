using System.Runtime.InteropServices;
using HotCPU.Helpers;
using HotCPU.Localization;

namespace HotCPU
{
    /// <summary>Tells that the Store has a newer version and leads to it.</summary>
    internal sealed class UpdateForm : NoticeForm
    {
        public UpdateForm(AppTheme theme, Action openStore) : base(theme,
            LocalizationService.GetString("Update_Title"), LocalizationService.Format("Update_Text", AppVersion.Display),
            LocalizationService.GetString("Update_Button"), LocalizationService.GetString("Setup_NotNow"))
        {
            Accepted += openStore;
            AcceptButton = AcceptChoice;
        }
    }

    /// <summary>
    /// Asks once whether errors may be sent from now on. Closing the window means no, and the
    /// Enter key does not choose: permission has to be given on purpose.
    /// </summary>
    internal sealed class ErrorReportForm : NoticeForm
    {
        public ErrorReportForm(AppTheme theme, Action<bool> answer) : base(theme,
            LocalizationService.GetString("ErrorReport_Title"), LocalizationService.GetString("ErrorReport_Text"),
            LocalizationService.GetString("ErrorReport_Allow"), LocalizationService.GetString("ErrorReport_Decline"),
            LocalizationService.GetString("ErrorReport_Details"), ErrorReportClient.OpenDetails)
        {
            bool allowed = false;
            Accepted += () => allowed = true;
            // Not when Windows shuts down or HotCPU ends: that is no answer.
            FormClosed += (_, e) => { if (e.CloseReason is CloseReason.UserClosing or CloseReason.None) answer(allowed); };
        }
    }

    /// <summary>A small window with a heading, a text and two buttons, in front of the other windows.</summary>
    internal abstract class NoticeForm : Form
    {
        private const int TextWidth = 380;
        private readonly AppTheme _theme;
        private readonly Font _headingFont;

        protected event Action? Accepted;
        protected Button AcceptChoice { get; }

        protected NoticeForm(AppTheme theme, string headingText, string bodyText, string acceptText, string declineText,
            string? linkText = null, Action? openLink = null)
        {
            _theme = theme;
            SuspendLayout();
            AutoScaleMode = AutoScaleMode.None; // Sizes below are already in the pixels of the monitor.
            Text = "HotCPU";
            RightToLeft = RtlLayout.Direction;
            RightToLeftLayout = LocalizationService.IsRightToLeft;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterScreen;
            MaximizeBox = false;
            MinimizeBox = false;
            Icon = AppIcon.Create();
            BackColor = theme.Background;
            ForeColor = theme.Text;
            // In front, but without taking the keyboard from the window in use.
            TopMost = true;

            _headingFont = new Font(Font.FontFamily, 13f, FontStyle.Bold);
            Label AddText(string text, int space) => new()
            {
                Text = text,
                AutoSize = true,
                MinimumSize = new Size(Px(TextWidth), 0),
                MaximumSize = new Size(Px(TextWidth), 0),
                Margin = new Padding(0, 0, 0, Px(space)),
                UseMnemonic = false,
            };
            var heading = AddText(headingText, 10);
            heading.Font = _headingFont;
            var text = AddText(bodyText, 10);

            var update = AcceptChoice = CreateButton(acceptText);
            update.BackColor = theme.Accent;
            update.ForeColor = theme.Accent.GetBrightness() > 0.55f ? Color.FromArgb(20, 20, 20) : Color.White;
            update.FlatAppearance.BorderSize = 0;
            update.Click += (_, _) => { Accepted?.Invoke(); Close(); };

            var later = CreateButton(declineText);
            later.BackColor = theme.Surface;
            later.ForeColor = theme.Text;
            later.FlatAppearance.BorderColor = theme.Border;
            later.Click += (_, _) => Close();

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
            buttons.Controls.Add(later);
            buttons.Controls.Add(update);

            var layout = new TableLayoutPanel
            {
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                ColumnCount = 1,
                Padding = new Padding(Px(20), Px(18), Px(20), Px(16)),
            };
            layout.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, Px(TextWidth)));
            layout.Controls.Add(heading);
            layout.Controls.Add(text);
            if (linkText != null)
            {
                var link = new LinkLabel
                {
                    Text = linkText,
                    AutoSize = true,
                    MaximumSize = new Size(Px(TextWidth), 0),
                    LinkColor = theme.Accent,
                    ActiveLinkColor = theme.Accent,
                    Margin = new Padding(0, 0, 0, Px(10)),
                    UseMnemonic = false,
                };
                link.LinkClicked += (_, _) => openLink?.Invoke();
                layout.Controls.Add(link);
            }
            layout.Controls.Add(buttons);
            Controls.Add(layout);

            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            CancelButton = later;
            ResumeLayout(true);
        }

        protected override bool ShowWithoutActivation => true;

        private int Px(int size) => size * DeviceDpi / 96;

        private Button CreateButton(string text)
        {
            var need = TextRenderer.MeasureText(text, Font);
            return new Button
            {
                Text = text,
                Size = new Size(Math.Max(Px(96), need.Width + Px(24)), need.Height + Px(14)),
                Margin = new Padding(Px(4), 0, Px(4), 0),
                FlatStyle = FlatStyle.Flat,
                Cursor = Cursors.Hand,
            };
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            const int useImmersiveDarkMode = 20;
            int dark = _theme.IsDark ? 1 : 0;
            _ = DwmSetWindowAttribute(Handle, useImmersiveDarkMode, ref dark, sizeof(int)); // Older versions of Windows ignore it.
        }

        protected override void Dispose(bool disposing)
        {
            base.Dispose(disposing);
            if (disposing) _headingFont.Dispose();
        }

        [DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);
    }
}
