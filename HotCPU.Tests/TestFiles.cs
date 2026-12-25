using System.Runtime.CompilerServices;

namespace HotCPU.Tests
{
    /// <summary>Tests must never read or change the settings and benchmark results of the person who runs them.</summary>
    internal static class TestFiles
    {
        [ModuleInitializer]
        internal static void UseTemporaryFolder()
        {
            string folder = Directory.CreateTempSubdirectory("hotcpu-tests-").FullName;
            AppSettings.SettingsPath = Path.Combine(folder, "settings.json");
            BenchmarkHistoryStore.DataFolder = folder;
            AppDomain.CurrentDomain.ProcessExit += (_, _) =>
            {
                try { Directory.Delete(folder, recursive: true); }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
            };
        }
    }

    /// <summary>For tests that change <see cref="AppSettings.SettingsPath"/>: they must not run at the same time.</summary>
    [CollectionDefinition("SettingsPath")]
    public class SettingsPathCollection { }
}
