using Xunit;

namespace HotCPU.Tests
{
    [Collection("SettingsPath")]
    public class UpdateReminderTests : IDisposable
    {
        private static readonly DateTime Start = new(2026, 12, 24, 8, 0, 0, DateTimeKind.Utc);
        private readonly string _oldPath = AppSettings.SettingsPath;
        private readonly string _path = Path.Combine(Path.GetTempPath(), $"hotcpu-update-{Guid.NewGuid():N}.json");
        private readonly AppSettings _settings = new();
        private string? _inStore;
        private bool _fails, _fullscreen;
        private int _checks, _shown;

        public UpdateReminderTests() => AppSettings.SettingsPath = _path;

        public void Dispose()
        {
            AppSettings.SettingsPath = _oldPath;
            File.Delete(_path);
        }

        private UpdateReminder Create() => new(_settings, () =>
        {
            _checks++;
            return _fails ? Task.FromException<string?>(new InvalidOperationException("offline")) : Task.FromResult(_inStore);
        }, () => _fullscreen, () => _shown++);

        [Fact]
        public async Task ChecksOnceADay_AlsoAfterARestart()
        {
            await Create().TickAsync(Start);
            var reminder = Create();
            for (int minute = 1; minute < 24 * 60; minute += 7) await reminder.TickAsync(Start.AddMinutes(minute));
            Assert.Equal((1, 0), (_checks, _shown));
            await reminder.TickAsync(Start.AddDays(1));
            Assert.Equal(2, _checks);
        }

        [Fact]
        public async Task ShowsEachVersionOnce_AlsoAfterARestart()
        {
            _inStore = "1.14.0.0";
            await Create().TickAsync(Start);
            await Create().TickAsync(Start.AddDays(1));
            Assert.Equal((2, 1), (_checks, _shown));
            _inStore = "1.15.0.0";
            await Create().TickAsync(Start.AddDays(2));
            Assert.Equal(2, _shown);
        }

        [Fact]
        public async Task WaitsForAFullscreenApp()
        {
            (_inStore, _fullscreen) = ("1.14.0.0", true);
            var reminder = Create();
            await reminder.TickAsync(Start);
            Assert.Equal(0, _shown);
            _fullscreen = false;
            await reminder.TickAsync(Start.AddMinutes(1));
            await reminder.TickAsync(Start.AddMinutes(2));
            Assert.Equal((1, 1), (_checks, _shown));
        }

        [Fact]
        public async Task FailedCheck_IsSilent_AndTriedAgainAfterAnHour()
        {
            _fails = true;
            var reminder = Create();
            await reminder.TickAsync(Start);
            await reminder.TickAsync(Start.AddMinutes(59));
            Assert.Equal((1, 0), (_checks, _shown));
            Assert.Null(_settings.LastUpdateCheckUtc);
            (_fails, _inStore) = (false, "1.14.0.0");
            await reminder.TickAsync(Start.AddHours(1));
            Assert.Equal((2, 1), (_checks, _shown));
        }

        [Fact]
        public async Task TurnedOff_NeverAsksTheStore()
        {
            (_inStore, _settings.CheckForUpdates) = ("1.14.0.0", false);
            await Create().TickAsync(Start);
            Assert.Equal((0, 0), (_checks, _shown));
        }

        [Fact]
        public async Task TimeInTheFuture_DoesNotStopTheChecks()
        {
            _settings.LastUpdateCheckUtc = Start.AddYears(5);
            await Create().TickAsync(Start);
            Assert.Equal(1, _checks);
        }

        [Fact]
        public async Task CheckNow_ShowsAVersionAgain_AlsoWhenTurnedOffOrFullscreen()
        {
            (_inStore, _settings.OfferedUpdate, _settings.CheckForUpdates, _fullscreen) = ("1.15.0.0", "1.15.0.0", false, true);
            Assert.Equal(UpdateCheckResult.Found, await Create().CheckNowAsync(Start));
            Assert.Equal((1, 1), (_checks, _shown));
        }

        [Fact]
        public async Task CheckNow_CountsAsTheDailyCheck_AndItsVersionIsNotOfferedAgain()
        {
            _inStore = "1.15.0.0";
            var reminder = Create();
            await reminder.CheckNowAsync(Start);
            await reminder.TickAsync(Start.AddHours(1));
            Assert.Equal(1, _checks);
            await reminder.TickAsync(Start.AddDays(1));
            Assert.Equal((2, 1), (_checks, _shown));
        }

        [Fact]
        public async Task CheckNow_TellsNoUpdateFromNoAnswer()
        {
            var reminder = Create();
            Assert.Equal(UpdateCheckResult.None, await reminder.CheckNowAsync(Start));
            _fails = true;
            Assert.Equal(UpdateCheckResult.NoAnswer, await reminder.CheckNowAsync(Start));
            _fails = false;
            Assert.Equal(UpdateCheckResult.None, await reminder.CheckNowAsync(Start));
            Assert.Equal((3, 0), (_checks, _shown));
        }

        [Fact]
        public async Task CheckNow_DuringTheDailyCheck_AsksTheStoreOnce()
        {
            var answer = new TaskCompletionSource<string?>();
            var reminder = new UpdateReminder(_settings, () => { _checks++; return answer.Task; }, () => false, () => _shown++);
            var daily = reminder.TickAsync(Start);
            var asked = reminder.CheckNowAsync(Start);
            answer.SetResult(null);
            await daily;
            Assert.Equal((UpdateCheckResult.None, 1), (await asked, _checks));
        }

        [Fact]
        public void Describe_UsesTheInstalledVersion_WhenTheStoreDoesNotNameANewerOne()
        {
            Version installed = new(1, 13, 0, 0);
            Assert.Equal("1.14.0.0", StoreUpdates.Describe(new(1, 14, 0, 0), installed));
            Assert.Equal("after 1.13.0.0", StoreUpdates.Describe(installed, installed));
        }
    }
}
