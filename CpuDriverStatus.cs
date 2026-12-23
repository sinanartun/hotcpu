using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Principal;
using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;

namespace HotCPU
{
    /// <summary>
    /// Availability state for the low-level CPU temperature source (PawnIO driver)
    /// used by LibreHardwareMonitor to read Ryzen MSR/SMN registers without admin.
    /// </summary>
    internal enum CpuSensorStatus
    {
        /// <summary>A valid CPU temperature reading is being produced.</summary>
        Available,

        /// <summary>
        /// LibreHardwareMonitor detected a CPU, but every temperature sensor it
        /// exposed was 0/invalid. This almost always means the PawnIO kernel
        /// driver is not installed or not running.
        /// </summary>
        DriverMissing,

        /// <summary>
        /// PawnIO is installed and running, but the driver's device ACL
        /// restricts access to Administrators/SYSTEM and HotCPU is currently
        /// running without elevation.
        /// </summary>
        ElevationRequired,

        /// <summary>No CPU hardware was detected by LibreHardwareMonitor at all.</summary>
        NotDetected,
    }

    /// <summary>
    /// Detailed state of the PawnIO kernel driver on this machine.
    /// </summary>
    internal enum PawnIoDriverState
    {
        /// <summary>PawnIO is not installed (or missing the Uninstall entry that LHM checks).</summary>
        NotInstalled,

        /// <summary>A PawnIO service/install entry exists, but the driver is stopped (\\.\PawnIO unavailable).</summary>
        NotRunning,

        /// <summary>The PawnIO device exists, but access was denied (installed in restricted mode).</summary>
        AccessDenied,

        /// <summary>PawnIO is installed, running, and its device handle can be opened by this process.</summary>
        Ready,
    }

    /// <summary>
    /// PawnIO driver detection. LibreHardwareMonitor 0.9.5+ uses PawnIO to read
    /// AMD Zen / Intel temperature and power registers in a non-admin process.
    /// The NuGet package does NOT install the driver - it must be deployed separately.
    /// </summary>
    internal static class CpuDriverHelper
    {
        /// <summary>Official PawnIO installer releases page.</summary>
        public const string PawnIoReleasesUrl = "https://github.com/namazso/PawnIO.Setup/releases";

        private const int ErrorSuccess = 0;
        private const int ErrorAccessDenied = 5;

        /// <summary>
        /// Returns true when PawnIO has its standard Uninstall registration
        /// (<c>DisplayVersion</c>), matching LibreHardwareMonitor's own
        /// <c>PawnIo.IsInstalled</c> check.
        ///
        /// Deliberately does NOT return true for a bare/stopped SCM service key
        /// (e.g. a DEMAND_START DriverStore entry with no Uninstall key): LHM
        /// treats that as not installed, and returning true here previously
        /// trapped users in an "already installed" dead end.
        /// </summary>
        public static bool IsPawnIoInstalled()
        {
            return HasDisplayVersion(RegistryView.Default)
                || HasDisplayVersion(RegistryView.Registry64)
                || HasDisplayVersion(RegistryView.Registry32);
        }

        /// <summary>
        /// Returns true when the current process is running with Administrator
        /// privileges (elevated UAC token).
        /// </summary>
        public static bool IsRunningAsAdministrator()
        {
            try
            {
                using var identity = WindowsIdentity.GetCurrent();
                var principal = new WindowsPrincipal(identity);
                return principal.IsInRole(WindowsBuiltInRole.Administrator);
            }
            catch
            {
                return false;
            }
        }

        /// <summary>
        /// True when an approval in Windows would run HotCPU as another user: the account is not an
        /// administrator, so Windows asks for the password of one that is.
        /// </summary>
        public static bool NeedsOtherAccountToElevate()
        {
            const int tokenElevationType = 18, typeLimited = 3; // "Limited": an administrator without the rights switched on.
            try
            {
                using var identity = WindowsIdentity.GetCurrent();
                return !IsRunningAsAdministrator()
                    && GetTokenInformation(identity.Token, tokenElevationType, out int type, sizeof(int), out _)
                    && type != typeLimited;
            }
            catch
            {
                return false;
            }
        }

        /// <summary>
        /// Returns true only when PawnIO is properly installed, running, and
        /// accessible to this process.
        /// </summary>
        public static bool IsPawnIoReady() => GetPawnIoDriverState() == PawnIoDriverState.Ready;

        /// <summary>
        /// Probes both the registry and the <c>\\.\PawnIO</c> device object to
        /// distinguish between "not installed", "stopped/demand-start",
        /// "restricted (access denied)", and "ready".
        /// </summary>
        public static PawnIoDriverState GetPawnIoDriverState()
        {
            bool hasUninstall = IsPawnIoInstalled();
            bool hasServiceOrFile = HasServiceKey() || HasDriverFile();
            int deviceError = ProbePawnIoDevice();
            return ClassifyDriverState(hasUninstall, hasServiceOrFile, deviceError);
        }

        internal static PawnIoDriverState ClassifyDriverState(
            bool hasUninstallEntry,
            bool hasServiceOrFile,
            int deviceOpenError)
        {
            if (deviceOpenError == ErrorAccessDenied)
                return PawnIoDriverState.AccessDenied;

            if (deviceOpenError == ErrorSuccess)
                return hasUninstallEntry ? PawnIoDriverState.Ready : PawnIoDriverState.NotInstalled;

            return (hasUninstallEntry || hasServiceOrFile)
                ? PawnIoDriverState.NotRunning
                : PawnIoDriverState.NotInstalled;
        }

        private static bool HasDisplayVersion(RegistryView view)
        {
            try
            {
                using var hive = RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, view);
                using var key = hive.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO");
                var ver = key?.GetValue("DisplayVersion") as string;
                return !string.IsNullOrWhiteSpace(ver);
            }
            catch
            {
                return false;
            }
        }

        private static bool HasServiceKey()
        {
            try
            {
                using var key = Registry.LocalMachine.OpenSubKey(
                    @"SYSTEM\CurrentControlSet\Services\PawnIO",
                    writable: false);
                return key != null;
            }
            catch
            {
                return false;
            }
        }

        private static bool HasDriverFile()
        {
            try
            {
                var programFiles = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
                if (!string.IsNullOrEmpty(programFiles))
                {
                    var sysPath = Path.Combine(programFiles, "PawnIO", "PawnIO.sys");
                    return File.Exists(sysPath);
                }
            }
            catch
            {
                /* sandbox / access denied */
            }
            return false;
        }

        private static int ProbePawnIoDevice()
        {
            const uint GenericRead = 0x80000000;
            const uint GenericWrite = 0x40000000;
            const uint FileShareRead = 0x00000001;
            const uint FileShareWrite = 0x00000002;
            const uint OpenExisting = 3;
            const uint FileAttributeNormal = 0x80;

            try
            {
                using SafeFileHandle handle = CreateFileW(
                    @"\\.\PawnIO",
                    GenericRead | GenericWrite,
                    FileShareRead | FileShareWrite,
                    IntPtr.Zero,
                    OpenExisting,
                    FileAttributeNormal,
                    IntPtr.Zero);

                if (!handle.IsInvalid)
                    return ErrorSuccess;

                return Marshal.GetLastWin32Error();
            }
            catch
            {
                return -1;
            }
        }

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetTokenInformation(IntPtr token, int informationClass, out int information, int length, out int returnLength);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern SafeFileHandle CreateFileW(
            string lpFileName,
            uint dwDesiredAccess,
            uint dwShareMode,
            IntPtr lpSecurityAttributes,
            uint dwCreationDisposition,
            uint dwFlagsAndAttributes,
            IntPtr hTemplateFile);
    }
}
