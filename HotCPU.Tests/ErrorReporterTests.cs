using System.Text.Json;
using Xunit;

namespace HotCPU.Tests
{
    [Collection("SettingsPath")]
    public class ErrorReporterTests : IDisposable
    {
        private readonly string _oldPath = AppSettings.SettingsPath;
        private readonly string _folder = Directory.CreateTempSubdirectory("hotcpu-errors-").FullName;
        private readonly AppSettings _settings = new();
        private readonly List<ErrorReport> _sent = new();
        private DateTime _now = new(2026, 12, 25, 8, 0, 0, DateTimeKind.Utc);
        private bool _arrives = true;

        public ErrorReporterTests() => AppSettings.SettingsPath = Path.Combine(_folder, "settings.json");

        public void Dispose()
        {
            AppSettings.SettingsPath = _oldPath;
            Directory.Delete(_folder, recursive: true);
        }

        private ErrorReporter Create() => new(_settings, Path.Combine(_folder, "error-reports.json"), report =>
        {
            lock (_sent) _sent.Add(report);
            return Task.FromResult(_arrives);
        }, () => _now);

        private void Add(ErrorReporter reporter, string area, Exception? ex = null)
        {
            reporter.Add(area, "Drawing failed", ex ?? new InvalidOperationException("broken"));
            reporter.Flush(TimeSpan.FromSeconds(10));
        }

        [Fact]
        public void SendsNothingWithoutPermission_AndIsOffByDefault()
        {
            var reporter = Create();
            Assert.False(reporter.NeedsPermission);
            Add(reporter, "Widget");
            Assert.Empty(_sent);
            Assert.True(reporter.NeedsPermission);

            reporter.Answer(false);
            reporter.Flush(TimeSpan.FromSeconds(10));
            Add(reporter, "Tray");
            Assert.Empty(_sent);
            Assert.False(reporter.NeedsPermission);
            Assert.False(Create().NeedsPermission);
            var saved = AppSettings.Load();
            Assert.Equal((false, true), (saved.SendErrorReports, saved.ErrorReportsOffered));
        }

        [Fact]
        public void Yes_AlsoSendsTheErrorsThatLedToTheQuestion()
        {
            var reporter = Create();
            Add(reporter, "Widget");
            Add(reporter, "Widget");
            reporter.Answer(true);
            reporter.Flush(TimeSpan.FromSeconds(10));
            Assert.Equal("Widget", Assert.Single(_sent).Area);
            Add(reporter, "Tray");
            Assert.Equal(2, _sent.Count);
        }

        [Fact]
        public void TurnedOffLater_StopsAtOnce()
        {
            _settings.SendErrorReports = true;
            var reporter = Create();
            Add(reporter, "Widget");
            _settings.SendErrorReports = false;
            Add(reporter, "Tray");
            Assert.Single(_sent);
        }

        [Fact]
        public void SameError_OnceADay_AlsoAfterARestart()
        {
            _settings.SendErrorReports = true;
            Add(Create(), "Widget", new InvalidOperationException("first text"));
            Add(Create(), "Widget", new InvalidOperationException("other text"));
            Assert.Single(_sent);
            _now += TimeSpan.FromDays(1);
            Add(Create(), "Widget");
            Assert.Equal(2, _sent.Count);
        }

        [Fact]
        public void ManyDifferentErrors_StopAtTheDailyLimit()
        {
            _settings.SendErrorReports = true;
            var reporter = Create();
            for (int i = 0; i < 30; i++) Add(reporter, "Area" + i);
            Assert.Equal(ErrorReporter.MaxPerDay, _sent.Count);
        }

        [Fact]
        public void ReportThatDidNotArrive_IsTriedAgainAfterAnHour()
        {
            (_settings.SendErrorReports, _arrives) = (true, false);
            var reporter = Create();
            Add(reporter, "Widget");
            Add(reporter, "Widget");
            Assert.Single(_sent);
            _now += ErrorReporter.RetryInterval;
            Add(reporter, "Widget");
            Assert.Equal(2, _sent.Count);
        }

        [Fact]
        public void MissingNetworkAndRefusedApproval_AreNoErrors()
        {
            Assert.True(ErrorReporter.IsExpected(new InvalidOperationException("x", new HttpRequestException("offline"))));
            Assert.True(ErrorReporter.IsExpected(new TaskCanceledException()));
            Assert.True(ErrorReporter.IsExpected(new System.ComponentModel.Win32Exception(1223)));
            Assert.False(ErrorReporter.IsExpected(new System.ComponentModel.Win32Exception(5)));
            Assert.False(ErrorReporter.IsExpected(new IOException("disk full")));
        }

        [Theory]
        [InlineData(@"Access to the path 'C:\Users\Ayşe Kaya\AppData\x.json' is denied.", "Access to the path '<path>' is denied.")]
        [InlineData(@"Loading \\nas\ayse\log.csv failed", "Loading <path>")]
        [InlineData("D:/games/a b.txt", "<path>")]
        [InlineData("file of ayşe on DESKTOP-1, not ayşegül", "file of <name> on <name>, not ayşegül")]
        [InlineData("mail to a.b@example.com now", "mail to <mail> now")]
        [InlineData("owner S-1-5-21-1004336348-1177238915-1001", "owner <account>")]
        [InlineData("https://hotcpu.github.rocks/api failed", "https://hotcpu.github.rocks/api failed")]
        public void Redact_TakesOutWhatTellsWhoTheUserIs(string text, string expected) =>
            Assert.Equal(expected, ErrorReporter.Redact(text, "Ayşe", "DESKTOP-1", ""));

        [Fact]
        public void Report_HasInnerErrorsAndNoPaths_AndFitsTheServer()
        {
            Exception error;
            try
            {
                try { throw new IOException(@"Cannot write C:\Users\me\a.txt"); }
                catch (IOException inner) { throw new InvalidOperationException(new string('<', 50_000), inner); }
            }
            catch (Exception ex) { error = ex; }

            var report = ErrorReporter.CreateReport("Settings", $"Saving to {Path.GetTempPath()} failed\n{error}", error);
            Assert.Equal("System.InvalidOperationException > System.IO.IOException", report.ErrorType);
            Assert.Contains(nameof(Report_HasInnerErrorsAndNoPaths_AndFitsTheServer), report.Stack);
            string json = ErrorReportClient.ToJson(report);
            Assert.DoesNotContain(@":\", json);
            Assert.True(json.Length < 16_384, $"{json.Length} characters");

            // The names that leaderboard-worker/src/worker.js reads and the privacy page describes.
            var fields = JsonDocument.Parse(json).RootElement.EnumerateObject().Select(p => p.Name);
            Assert.Equal(new[] { "appVersion", "windowsVersion", "runtimeVersion", "area", "context", "errorType", "message", "stack" }, fields);
        }
    }
}
