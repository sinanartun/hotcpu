using System.Reflection;

namespace HotCPU
{
    /// <summary>
    /// The version people see. Packages need four numbers (1.13.0.0), but the app,
    /// the website and the leaderboard show only what matters: 1.13, or 1.13.1 for a fix.
    /// </summary>
    internal static class AppVersion
    {
        public static string Display => Format(typeof(AppVersion).Assembly.GetName().Version);

        internal static string Format(Version? v)
        {
            if (v == null) return "0";
            string s = $"{v.Major}.{v.Minor}";
            if (v.Build > 0 || v.Revision > 0) s += $".{v.Build}";
            if (v.Revision > 0) s += $".{v.Revision}";
            return s;
        }
    }
}
