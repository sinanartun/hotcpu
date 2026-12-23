using System.Drawing;
using System.Windows.Forms;

namespace HotCPU
{
    /// <summary>HotCPU's icon for the title bars. Without it Windows Forms shows its own.</summary>
    internal static class AppIcon
    {
        /// <summary>A new icon that holds every size; the form picks its small one from it.</summary>
        internal static Icon Create()
        {
            using var stream = typeof(AppIcon).Assembly.GetManifestResourceStream("HotCPU.AppIcon.ico")!;
            return new Icon(stream, SystemInformation.IconSize);
        }
    }
}
