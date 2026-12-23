using System.Security.AccessControl;
using System.Security.Principal;

namespace HotCPU.Tests
{
    public class DriverSetupTests
    {
        private sealed class FakeHost : IDriverSetupHost
        {
            public PawnIoDriverState DriverState { get; set; } = PawnIoDriverState.NotInstalled;
            public bool IsAdministrator { get; set; }
            public bool SensorsUntouched { get; set; }
            public float? CpuTemperature { get; set; }
            public float? AfterReading { get; set; } = 52;
            public RelaunchResult Relaunch { get; set; } = RelaunchResult.Started;
            public PawnIoInstallResult Install { get; set; } = new(PawnIoInstallOutcome.Installed, 0);
            public TaskCompletionSource? HoldDownload { get; set; }
            public List<string> Calls { get; } = new();

            public Task<RelaunchResult> RelaunchForSetupAsync(bool reinstall)
            {
                Calls.Add(reinstall ? "relaunch to reinstall" : "relaunch");
                return Task.FromResult(Relaunch);
            }

            public async Task<PawnIoInstallResult> InstallAsync(IProgress<double> progress, CancellationToken cancellation)
            {
                Calls.Add("install");
                progress.Report(0.5);
                if (HoldDownload != null)
                {
                    await HoldDownload.Task;
                    if (cancellation.IsCancellationRequested) return new(PawnIoInstallOutcome.UserCancelled);
                }
                progress.Report(1);
                if (Install.Outcome == PawnIoInstallOutcome.Installed && Install.ExitCode == 0) DriverState = PawnIoDriverState.Ready;
                return Install;
            }

            public Task<float?> ReadCpuTemperatureAsync()
            {
                Calls.Add("read");
                SensorsUntouched = false;
                return Task.FromResult(CpuTemperature = AfterReading);
            }
        }

        private static (DriverSetup Setup, List<DriverSetupStep> Steps) Create(FakeHost host)
        {
            var setup = new DriverSetup(host);
            var steps = new List<DriverSetupStep>();
            setup.Changed += () => { if (steps.LastOrDefault((DriverSetupStep)(-1)) != setup.Step) steps.Add(setup.Step); };
            return (setup, steps);
        }

        [Fact]
        public async Task Opening_NeverInstallsOrRestarts()
        {
            foreach (var state in Enum.GetValues<PawnIoDriverState>())
                foreach (bool admin in new[] { false, true })
                {
                    var host = new FakeHost { DriverState = state, IsAdministrator = admin, SensorsUntouched = true };
                    await Create(host).Setup.BeginAsync();
                    Assert.DoesNotContain(host.Calls, c => c != "read");
                }
        }

        [Fact]
        public async Task Install_WithoutRights_OnlyRestarts_AndTheNewCopyInstallsAndReads()
        {
            var first = new FakeHost();
            var (setup, steps) = Create(first);
            await setup.BeginAsync();
            Assert.Equal(DriverSetupStep.Offer, setup.Step);
            await setup.ProceedAsync();
            Assert.Equal(new[] { "relaunch" }, first.Calls);
            Assert.Equal(DriverSetupStep.WaitingForApproval, steps[^1]);

            var second = new FakeHost { IsAdministrator = true, SensorsUntouched = true };
            (setup, steps) = Create(second);
            await setup.ContinueAsync(reinstall: false);
            Assert.Equal(new[] { "install", "read" }, second.Calls);
            Assert.Equal(new[] { DriverSetupStep.Offer, DriverSetupStep.Downloading, DriverSetupStep.Installing, DriverSetupStep.Checking, DriverSetupStep.Done }, steps);
        }

        [Theory]
        [InlineData(true)]
        [InlineData(false)]
        public async Task NoRights_GoesBackToTheOffer_AndCanBeTriedAgain(bool refused)
        {
            var result = refused ? RelaunchResult.Refused : RelaunchResult.Failed;
            var host = new FakeHost { Relaunch = result };
            var (setup, _) = Create(host);
            await setup.BeginAsync();
            await setup.ProceedAsync();
            Assert.Equal(DriverSetupStep.Offer, setup.Step);
            Assert.Equal(result, setup.RelaunchProblem);
            await setup.ProceedAsync();
            Assert.Equal(new[] { "relaunch", "relaunch" }, host.Calls);
        }

        [Fact]
        public async Task Continuing_WithoutRights_InstallsNothing()
        {
            foreach (bool reinstall in new[] { false, true })
            {
                var host = new FakeHost { SensorsUntouched = true };
                var (setup, _) = Create(host);
                await setup.ContinueAsync(reinstall);
                Assert.Empty(host.Calls);
                Assert.Equal(DriverSetupStep.Offer, setup.Step);
            }
        }

        [Fact]
        public async Task InstalledButRestricted_OnlyNeedsTheRestart()
        {
            var host = new FakeHost { DriverState = PawnIoDriverState.AccessDenied };
            var (setup, _) = Create(host);
            await setup.BeginAsync();
            Assert.Equal(DriverSetupStep.NeedsAdministrator, setup.Step);
            await setup.ProceedAsync();

            var second = new FakeHost { DriverState = PawnIoDriverState.Ready, IsAdministrator = true, SensorsUntouched = true };
            (setup, _) = Create(second);
            await setup.ContinueAsync(reinstall: false);
            Assert.Equal(new[] { "read" }, second.Calls);
            Assert.Equal(DriverSetupStep.Done, setup.Step);
        }

        [Fact]
        public async Task FailedDownload_IsTriedAgain_WithoutAnotherApproval()
        {
            var host = new FakeHost { IsAdministrator = true, SensorsUntouched = true, Install = new(PawnIoInstallOutcome.DownloadFailed, Detail: "offline") };
            var (setup, _) = Create(host);
            await setup.ContinueAsync(reinstall: false);
            Assert.Equal(DriverSetupStep.InstallFailed, setup.Step);
            Assert.Equal("offline", setup.InstallProblem!.Detail);

            host.Install = new(PawnIoInstallOutcome.Installed, 0);
            await setup.ProceedAsync();
            Assert.Equal(new[] { "install", "install", "read" }, host.Calls);
            Assert.Equal(DriverSetupStep.Done, setup.Step);
            Assert.Null(setup.InstallProblem);
        }

        [Fact]
        public async Task InstalledButNoReading_ReinstallsInANewCopy()
        {
            var host = new FakeHost { IsAdministrator = true, SensorsUntouched = true, AfterReading = null };
            var (setup, _) = Create(host);
            await setup.ContinueAsync(reinstall: false);
            Assert.Equal(DriverSetupStep.NoReading, setup.Step);
            await setup.ProceedAsync();
            Assert.Equal("relaunch to reinstall", host.Calls[^1]);

            var second = new FakeHost { DriverState = PawnIoDriverState.Ready, IsAdministrator = true, SensorsUntouched = true };
            await Create(second).Setup.ContinueAsync(reinstall: true);
            Assert.Equal(new[] { "install", "read" }, second.Calls);
        }

        [Fact]
        public async Task RebootNeeded_DoesNotLookForATemperature()
        {
            var host = new FakeHost { IsAdministrator = true, SensorsUntouched = true, Install = new(PawnIoInstallOutcome.Installed, PawnIoInstaller.RebootRequired) };
            var (setup, _) = Create(host);
            await setup.ContinueAsync(reinstall: false);
            Assert.Equal(DriverSetupStep.RebootNeeded, setup.Step);
            Assert.Equal(new[] { "install" }, host.Calls);
        }

        [Fact]
        public async Task ClosingDuringTheDownload_CancelsIt()
        {
            var host = new FakeHost { IsAdministrator = true, SensorsUntouched = true, HoldDownload = new() };
            var (setup, _) = Create(host);
            var running = setup.ContinueAsync(reinstall: false);
            Assert.Equal(DriverSetupStep.Downloading, setup.Step);
            setup.Cancel();
            host.HoldDownload.SetResult();
            await running;
            Assert.Equal(DriverSetupStep.Offer, setup.Step);
            Assert.Equal(new[] { "install" }, host.Calls);
        }

        [Fact]
        public async Task ATemperatureThatAppearsByItself_FinishesTheSetup()
        {
            var host = new FakeHost();
            var (setup, _) = Create(host);
            await setup.BeginAsync();
            setup.OnReading();
            Assert.Equal(DriverSetupStep.Offer, setup.Step);
            host.CpuTemperature = 48;
            setup.OnReading();
            Assert.Equal(DriverSetupStep.Done, setup.Step);
        }

        [Fact]
        public void SetupArguments_CountOnlyWithAdministratorRights()
        {
            string[] go = { Program.RestartedArg, Program.NoElevateArg, Program.SetupDriverArg };
            Assert.Equal(DriverSetupMode.Continue, Program.GetDriverSetupMode(go, isAdmin: true));
            Assert.Equal(DriverSetupMode.WhenNeeded, Program.GetDriverSetupMode(go, isAdmin: false));
            Assert.Equal(DriverSetupMode.Reinstall, Program.GetDriverSetupMode(new[] { Program.ReinstallDriverArg }, isAdmin: true));
            Assert.Equal(DriverSetupMode.WhenNeeded, Program.GetDriverSetupMode(Array.Empty<string>(), isAdmin: true));
        }

        [Fact]
        public void TheWindow_OpensByItselfOnce_AndNotAtSignIn()
        {
            var settings = new AppSettings();
            bool Offer(CpuSensorStatus status, PawnIoDriverState driver, bool logon = false) =>
                TrayIconManager.ShouldOfferDriverSetup(settings, status, driver, logon);

            Assert.True(Offer(CpuSensorStatus.DriverMissing, PawnIoDriverState.NotInstalled));
            Assert.True(Offer(CpuSensorStatus.DriverMissing, PawnIoDriverState.NotRunning));
            Assert.False(Offer(CpuSensorStatus.DriverMissing, PawnIoDriverState.NotInstalled, logon: true));
            Assert.False(Offer(CpuSensorStatus.DriverMissing, PawnIoDriverState.Ready));
            Assert.False(Offer(CpuSensorStatus.ElevationRequired, PawnIoDriverState.AccessDenied));
            Assert.False(Offer(CpuSensorStatus.Available, PawnIoDriverState.NotInstalled));
            settings.DriverSetupOffered = true;
            Assert.False(Offer(CpuSensorStatus.DriverMissing, PawnIoDriverState.NotInstalled));
        }

        [Fact]
        public void DownloadFolder_OfAnAdministrator_IsClosedToOtherPrograms()
        {
            string folder = PawnIoInstaller.CreateDownloadFolder(Path.GetTempPath(), administratorsOnly: true);
            try
            {
                var security = new DirectoryInfo(folder).GetAccessControl(AccessControlSections.Access);
                Assert.True(security.AreAccessRulesProtected);
                var allowed = security.GetAccessRules(true, true, typeof(SecurityIdentifier)).Cast<FileSystemAccessRule>()
                    .Select(r => (SecurityIdentifier)r.IdentityReference);
                Assert.All(allowed, sid => Assert.True(
                    sid.IsWellKnown(WellKnownSidType.BuiltinAdministratorsSid) || sid.IsWellKnown(WellKnownSidType.LocalSystemSid)));
            }
            finally
            {
                // The owner may still change the permissions, which deleting needs without Administrator rights.
                var open = new DirectorySecurity();
                open.AddAccessRule(new FileSystemAccessRule(WindowsIdentity.GetCurrent().User!, FileSystemRights.FullControl, AccessControlType.Allow));
                new DirectoryInfo(folder).SetAccessControl(open);
                Directory.Delete(folder);
            }
        }
    }
}
