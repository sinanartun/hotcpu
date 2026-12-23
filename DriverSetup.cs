using System;
using System.Threading;
using System.Threading.Tasks;

namespace HotCPU
{
    internal enum DriverSetupStep
    {
        /// <summary>The driver is missing: explain it and offer to install it.</summary>
        Offer,
        /// <summary>The driver is there, but HotCPU has to run as Administrator to use it.</summary>
        NeedsAdministrator,
        WaitingForApproval,
        Downloading,
        Installing,
        /// <summary>Opening the sensors and waiting for the first CPU temperature.</summary>
        Checking,
        Done,
        RebootNeeded,
        InstallFailed,
        /// <summary>The driver is ready, but there is still no CPU temperature.</summary>
        NoReading,
    }

    /// <summary>What came of asking Windows to start HotCPU again.</summary>
    internal enum RelaunchResult
    {
        /// <summary>The new copy is running; this one is closing.</summary>
        Started,
        /// <summary>The user did not approve.</summary>
        Refused,
        Failed,
    }

    /// <summary>What the setup needs from the rest of the app.</summary>
    internal interface IDriverSetupHost
    {
        PawnIoDriverState DriverState { get; }
        bool IsAdministrator { get; }

        /// <summary>
        /// False once LibreHardwareMonitor was opened. It looks for PawnIO only once per
        /// process, so a driver that is installed later needs a new process.
        /// </summary>
        bool SensorsUntouched { get; }

        /// <summary>The CPU temperature in °C, or null when there is none at the moment.</summary>
        float? CpuTemperature { get; }

        /// <summary>Starts HotCPU again as Administrator, where it continues with the setup.</summary>
        /// <param name="reinstall">Install the driver again, although it seems to be ready.</param>
        Task<RelaunchResult> RelaunchForSetupAsync(bool reinstall);

        Task<PawnIoInstallResult> InstallAsync(IProgress<double> progress, CancellationToken cancellation);

        /// <summary>Opens the sensors and waits a few seconds for a CPU temperature.</summary>
        Task<float?> ReadCpuTemperatureAsync();
    }

    /// <summary>
    /// The steps from "no CPU temperature" to a reading, without any window. To get by with a
    /// single approval, HotCPU first starts itself again as Administrator and then installs the
    /// driver from there. Nothing is downloaded before the user has chosen Install.
    /// </summary>
    internal sealed class DriverSetup
    {
        private readonly IDriverSetupHost _host;
        private CancellationTokenSource? _download;

        public DriverSetup(IDriverSetupHost host) => _host = host;

        public event Action? Changed;

        public DriverSetupStep Step { get; private set; } = DriverSetupStep.Offer;
        public PawnIoDriverState DriverState { get; private set; }
        public double DownloadProgress { get; private set; }
        /// <summary>Why the last try to get Administrator rights did not work, if it did not.</summary>
        public RelaunchResult? RelaunchProblem { get; private set; }
        public PawnIoInstallResult? InstallProblem { get; private set; }

        public bool IsBusy => Step is DriverSetupStep.WaitingForApproval or DriverSetupStep.Downloading
            or DriverSetupStep.Installing or DriverSetupStep.Checking;

        /// <summary>Shows where things stand. Installs and restarts nothing.</summary>
        public async Task BeginAsync()
        {
            DriverState = _host.DriverState;
            if (_host.CpuTemperature != null) Go(DriverSetupStep.Done);
            else if (DriverState == PawnIoDriverState.Ready) await CheckAsync();
            else Go(DriverState == PawnIoDriverState.AccessDenied && !_host.IsAdministrator
                ? DriverSetupStep.NeedsAdministrator : DriverSetupStep.Offer);
        }

        /// <summary>Goes on after the restart that <see cref="ProceedAsync"/> asked for.</summary>
        public async Task ContinueAsync(bool reinstall)
        {
            if (reinstall && CanInstallHere)
            {
                await InstallAsync();
                return;
            }
            await BeginAsync();
            if (Step == DriverSetupStep.Offer && CanInstallHere) await InstallAsync();
        }

        /// <summary>Call for each new reading: the temperature may also appear by itself.</summary>
        public void OnReading()
        {
            if (!IsBusy && (Step == DriverSetupStep.Done || _host.CpuTemperature != null)) Go(DriverSetupStep.Done);
        }

        /// <summary>The user pressed the main button: Install, Reopen as administrator or Try again.</summary>
        public async Task ProceedAsync()
        {
            if (IsBusy || Step is DriverSetupStep.Done or DriverSetupStep.RebootNeeded) return;

            if (CanInstallHere)
            {
                await InstallAsync();
                return;
            }

            var before = Step;
            RelaunchProblem = null;
            Go(DriverSetupStep.WaitingForApproval);
            var result = await _host.RelaunchForSetupAsync(reinstall: before == DriverSetupStep.NoReading && _host.IsAdministrator);
            if (result == RelaunchResult.Started) return; // This copy is closing.
            RelaunchProblem = result;
            Go(before);
        }

        /// <summary>Stops a download. An installation that has started is left to finish.</summary>
        public void Cancel()
        {
            if (Step == DriverSetupStep.Downloading) _download?.Cancel();
        }

        private bool CanInstallHere => _host.IsAdministrator && _host.SensorsUntouched;

        private async Task InstallAsync()
        {
            RelaunchProblem = null;
            InstallProblem = null;
            DownloadProgress = 0;
            Go(DriverSetupStep.Downloading);

            PawnIoInstallResult result;
            using (_download = new CancellationTokenSource())
            {
                result = await _host.InstallAsync(new OrderedProgress(OnProgress), _download.Token);
            }
            _download = null;

            DriverState = _host.DriverState;
            if (result.Outcome == PawnIoInstallOutcome.UserCancelled) Go(DriverSetupStep.Offer);
            else if (result.Outcome != PawnIoInstallOutcome.Installed)
            {
                InstallProblem = result;
                Go(DriverSetupStep.InstallFailed);
            }
            else if (result.ExitCode == PawnIoInstaller.RebootRequired) Go(DriverSetupStep.RebootNeeded);
            else await CheckAsync();
        }

        private void OnProgress(double value)
        {
            if (Step != DriverSetupStep.Downloading) return;
            DownloadProgress = value;
            Go(value >= 1 ? DriverSetupStep.Installing : DriverSetupStep.Downloading);
        }

        private async Task CheckAsync()
        {
            Go(DriverSetupStep.Checking);
            Go(await _host.ReadCpuTemperatureAsync() != null ? DriverSetupStep.Done : DriverSetupStep.NoReading);
        }

        private void Go(DriverSetupStep step)
        {
            if (step != Step) DebugLog.Info("Setup", $"{Step} -> {step} (driver={DriverState})");
            Step = step;
            Changed?.Invoke();
        }

        /// <summary>
        /// Reports on the thread that started the setup, before the result arrives there.
        /// Progress{T} does not promise that order without a user interface, as in the tests.
        /// </summary>
        private sealed class OrderedProgress(Action<double> report) : IProgress<double>
        {
            private readonly SynchronizationContext? _context = SynchronizationContext.Current;

            public void Report(double value)
            {
                if (_context == null) report(value);
                else _context.Post(_ => report(value), null);
            }
        }
    }
}
