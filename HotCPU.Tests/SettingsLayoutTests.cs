using System.Diagnostics;

namespace HotCPU.Tests
{
    /// <summary>
    /// Opens the Settings window at other display scalings and in every language, and looks for
    /// cut-off text and controls that cover each other. A process of its own is needed for each
    /// scaling; see HotCPU.LayoutCheck.
    /// </summary>
    public class SettingsLayoutTests
    {
        [Fact]
        public async Task SettingsWindow_HasNoLayoutFaults_AtAnyScalingOrLanguage()
        {
            // Every language at two of the scalings; all of them at all scalings takes minutes.
            // For that, run HotCPU.LayoutCheck --scale 150 and so on without --lang.
            var languages = Localization.LocalizationService.SupportedCultures;
            var runs = new[] { 100, 125, 150, 175, 200, 250 }
                .Select((scale, i) => RunAsync(scale, string.Join(',', languages.Where((_, n) => n % 3 == i % 3))));
            var reports = await Task.WhenAll(runs);
            Assert.True(reports.All(r => r.ExitCode == 0), string.Join(Environment.NewLine, reports.Where(r => r.ExitCode != 0).Select(r => r.Output)));
        }

        private static async Task<(int ExitCode, string Output)> RunAsync(int scale, string languages)
        {
            string tool = Path.Combine(AppContext.BaseDirectory, "HotCPU.LayoutCheck.dll");
            using var process = Process.Start(new ProcessStartInfo("dotnet", $"\"{tool}\" --scale {scale} --lang {languages}")
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                StandardOutputEncoding = System.Text.Encoding.UTF8,
                UseShellExecute = false,
                CreateNoWindow = true,
            })!;
            var error = process.StandardError.ReadToEndAsync();
            string output = await process.StandardOutput.ReadToEndAsync();
            await process.WaitForExitAsync();
            return (process.ExitCode, output + await error);
        }
    }
}
