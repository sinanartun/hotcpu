namespace HotCPU.Localization
{
    /// <summary>Right-to-left layout for Arabic, Persian and Urdu.</summary>
    internal static class RtlLayout
    {
        /// <summary>Tag of a panel whose children are already mirrored.</summary>
        public const string MirroredTag = "Mirrored";

        public static RightToLeft Direction => LocalizationService.IsRightToLeft ? RightToLeft.Yes : RightToLeft.No;

        /// <summary>
        /// Gives a text the word order of its own language: right to left when it has Arabic
        /// letters, otherwise left to right. For text that is painted or that mixes both.
        /// </summary>
        public static string InReadingOrder(string text)
        {
            if (!LocalizationService.IsRightToLeft || text.Length == 0) return text;
            bool arabic = text.Any(c => c is >= '\u0600' and <= '\u06FF');
            return (arabic ? '\u202B' : '\u202A') + text + '\u202C';
        }

        /// <summary>Shows a message box that reads in the direction of the current language.</summary>
        public static DialogResult ShowMessage(
            string text,
            string caption,
            MessageBoxButtons buttons,
            MessageBoxIcon icon,
            MessageBoxDefaultButton defaultButton = MessageBoxDefaultButton.Button1,
            IWin32Window? owner = null)
        {
            var options = LocalizationService.IsRightToLeft
                ? MessageBoxOptions.RtlReading | MessageBoxOptions.RightAlign
                : 0;
            return MessageBox.Show(owner, text, caption, buttons, icon, defaultButton, options);
        }

        /// <summary>
        /// Mirrors controls that are placed by coordinates. Windows Forms mirrors flow and
        /// table panels by itself, but not these. Call once, after the parent has its final size.
        /// </summary>
        public static void MirrorChildren(Control parent)
        {
            if (parent is FlowLayoutPanel or TableLayoutPanel or BenchmarkDashboardControl)
            {
                foreach (Control child in parent.Controls)
                    if (parent is TableLayoutPanel) MirrorChildren(child);
                return;
            }

            // Themed frames around a text box, number box or list: the input fills them.
            if (parent.Tag as string is "ModernInputWrapper" or "ModernListWrapper" or MirroredTag) return;
            if (parent is not (Panel or GroupBox or Form)) return;

            int width = parent.ClientSize.Width;
            foreach (Control child in parent.Controls.Cast<Control>().ToList())
            {
                if (child.Dock == DockStyle.None)
                {
                    int left = width - child.Left - child.Width;
                    if (left < 0 && !child.AutoSize)
                    {
                        child.Width += left;
                        left = 0;
                    }
                    var anchor = child.Anchor;
                    bool l = anchor.HasFlag(AnchorStyles.Left), r = anchor.HasFlag(AnchorStyles.Right);
                    if (l != r)
                        child.Anchor = (anchor & ~(AnchorStyles.Left | AnchorStyles.Right)) | (l ? AnchorStyles.Right : AnchorStyles.Left);
                    child.Left = left;
                }
                MirrorChildren(child);
            }
        }
    }
}
