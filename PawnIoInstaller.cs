using System;
using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Security.Principal;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace HotCPU
{
    /// <summary>
    /// Result of a PawnIO download/install attempt.
    /// </summary>
    internal enum PawnIoInstallOutcome
    {
        Installed,
        UserCancelled,
        InstallerFailed,
        DownloadFailed,
        HashMismatch,
        NotAvailable,
    }

    /// <summary>
    /// Detailed result from <see cref="PawnIoInstaller.DownloadAndRunAsync"/>.
    /// Carries the installer exit code so the caller can surface a meaningful
    /// error message instead of a generic "installer reported an error".
    /// </summary>
    internal record PawnIoInstallResult(PawnIoInstallOutcome Outcome, int? ExitCode = null, string? Detail = null);

    /// <summary>
    /// Fetches the official PawnIO installer from GitHub, validates its
    /// SHA-256, and launches it. We deliberately do NOT bundle the signed
    /// setup.exe in our source tree / output:
    ///   * PawnIO is GPL v2. Shipping the binary would drag redistribution
    ///     obligations onto HotCPU. Communicating with the already-installed
    ///     driver through its IOCTL interface (which LibreHardwareMonitorLib
    ///     does for us) is expressly exempted by PawnIO's licence.
    ///   * Downloading on demand guarantees the user always gets the
    ///     latest signed release.
    /// </summary>
    internal static class PawnIoInstaller
    {
        private const string ReleaseApiUrl = "https://api.github.com/repos/namazso/PawnIO.Setup/releases/latest";

        // Hard cap: the real installer is ~3.4 MB. Anything an order of
        // magnitude larger is suspicious and we refuse to execute it.
        private const long MaxInstallerBytes = 32L * 1024 * 1024;

        // PawnIO.Setup is NOT a classic NSIS installer - it exposes its own
        // argument parser: "-install" runs the install action and "-silent"
        // suppresses all UI. (Do NOT pass "-unrestricted": that installs the
        // developer edition which disables module signature checks and still
        // restricts \\.\PawnIO to Administrators/SYSTEM.)
        /// <summary>Installed, but the driver only starts after a restart of Windows.</summary>
        internal const int RebootRequired = 3010;

        private const string InstallArg = "-install";
        private const string SilentArg = "-silent";

        /// <summary>
        /// Download and launch the PawnIO installer. Returns an outcome the
        /// caller can surface to the user. This method is safe to call on the
        /// UI thread (it does all I/O async).
        /// </summary>
        public static async Task<PawnIoInstallResult> DownloadAndRunAsync(
            bool silent,
            IProgress<double>? progress = null,
            CancellationToken cancellationToken = default)
        {
            string? folder = null;
            // Held open (deny-write) from verification until the installer has
            // exited, so nothing can swap the file between the checks and the
            // elevated launch.
            FileStream? lockHandle = null;

            try
            {
                bool isAdmin = CpuDriverHelper.IsRunningAsAdministrator();
                folder = CreateDownloadFolder(
                    isAdmin ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "Temp") : Path.GetTempPath(),
                    administratorsOnly: isAdmin);
                string tempPath = Path.Combine(folder, "PawnIO_setup.exe");

                using var http = new HttpClient(new HttpClientHandler { AllowAutoRedirect = true });
                // GitHub API requires a User-Agent.
                http.DefaultRequestHeaders.UserAgent.ParseAdd("HotCPU/1.0 (+https://github.com/)");
                http.Timeout = TimeSpan.FromMinutes(2);

                // 1. Resolve the latest release metadata.
                var (downloadUrl, expectedSha256, expectedSize) = await ResolveLatestAssetAsync(http, cancellationToken);
                if (string.IsNullOrEmpty(downloadUrl))
                    return new PawnIoInstallResult(PawnIoInstallOutcome.NotAvailable);

                // 2. Download to temp with progress + byte cap.
                using (var resp = await http.GetAsync(downloadUrl, HttpCompletionOption.ResponseHeadersRead, cancellationToken))
                {
                    resp.EnsureSuccessStatusCode();

                    long? contentLength = resp.Content.Headers.ContentLength;
                    if (contentLength is > MaxInstallerBytes)
                        return new PawnIoInstallResult(PawnIoInstallOutcome.DownloadFailed, Detail: Localization.LocalizationService.GetString("PawnIO_TooBig"));

                    using var netStream = await resp.Content.ReadAsStreamAsync(cancellationToken);
                    using var fileStream = new FileStream(tempPath, FileMode.Create, FileAccess.Write, FileShare.None);

                    var buffer = new byte[81920];
                    long totalRead = 0;
                    int read;
                    while ((read = await netStream.ReadAsync(buffer, cancellationToken)) > 0)
                    {
                        totalRead += read;
                        if (totalRead > MaxInstallerBytes)
                            return new PawnIoInstallResult(PawnIoInstallOutcome.DownloadFailed, Detail: Localization.LocalizationService.GetString("PawnIO_TooBig"));

                        await fileStream.WriteAsync(buffer.AsMemory(0, read), cancellationToken);

                        if (contentLength is > 0)
                            progress?.Report(Math.Min(0.99, (double)totalRead / contentLength.Value));
                    }
                    progress?.Report(1.0);
                }

                // 3. Lock the file against writes, then verify it. Everything
                // below reads through this handle's sharing rules, and the
                // handle stays open until the installer has exited.
                lockHandle = new FileStream(tempPath, FileMode.Open, FileAccess.Read, FileShare.Read);

                // 3a. SHA-256 against the GitHub release digest. A release
                // without a published digest is refused: a size check alone
                // is not enough for something we are about to run elevated.
                if (string.IsNullOrEmpty(expectedSha256))
                    return new PawnIoInstallResult(PawnIoInstallOutcome.DownloadFailed, Detail: Localization.LocalizationService.GetString("PawnIO_NoDigest"));

                var actual = ComputeSha256(lockHandle);
                if (!string.Equals(actual, expectedSha256, StringComparison.OrdinalIgnoreCase))
                    return new PawnIoInstallResult(PawnIoInstallOutcome.HashMismatch);

                if (expectedSize > 0 && lockHandle.Length != expectedSize)
                    return new PawnIoInstallResult(PawnIoInstallOutcome.DownloadFailed, Detail: Localization.LocalizationService.GetString("PawnIO_SizeMismatch"));

                // 3b. The digest comes from the same API response as the URL,
                // so it only proves the download is intact. Also require a
                // valid Authenticode signature that chains to a trusted root,
                // which a swapped or tampered release would not have.
                if (!AuthenticodeVerifier.IsSignatureTrusted(tempPath, out var signer))
                    return new PawnIoInstallResult(PawnIoInstallOutcome.HashMismatch, Detail: Localization.LocalizationService.GetString("PawnIO_NotSigned"));

                DebugLog.Info("PawnIO", $"Installer signature OK; signer = {signer}");

                cancellationToken.ThrowIfCancellationRequested();

                // 4. Launch the installer. HotCPU normally runs as Administrator
                // here, so Windows does not ask again; otherwise "runas" makes it ask.
                var psi = new ProcessStartInfo
                {
                    FileName = tempPath,
                    UseShellExecute = true,
                    Verb = "runas",
                };
                // Always pass -install so the setup binary actually runs the
                // install action instead of bouncing into its interactive
                // launcher. -silent additionally suppresses the setup UI.
                var parts = new System.Collections.Generic.List<string> { InstallArg };
                if (silent) parts.Add(SilentArg);
                psi.Arguments = string.Join(' ', parts);

                Process? proc;
                try
                {
                    proc = Process.Start(psi);
                }
                catch (System.ComponentModel.Win32Exception ex) when (unchecked((uint)ex.NativeErrorCode) == 0x800704C7u || ex.NativeErrorCode == 1223)
                {
                    // User rejected the UAC prompt.
                    return new PawnIoInstallResult(PawnIoInstallOutcome.UserCancelled);
                }

                if (proc == null)
                    return new PawnIoInstallResult(PawnIoInstallOutcome.InstallerFailed, Detail: "Process.Start returned null");

                await proc.WaitForExitAsync(cancellationToken);

                // PawnIO.Setup 2.2.0 returns DOS error codes (0 = success,
                // ERROR_SUCCESS_REBOOT_REQUIRED = 3010 means success-pending-reboot).
                // Anything else means the installer rejected the request.
                int exit = proc.ExitCode;
                DebugLog.Info("PawnIO", $"Installer exited with code {exit} (0x{exit:X}); state={CpuDriverHelper.GetPawnIoDriverState()}");
                if (exit != 0 && exit != RebootRequired)
                    return new PawnIoInstallResult(PawnIoInstallOutcome.InstallerFailed, ExitCode: exit);

                if (exit == RebootRequired)
                    return new PawnIoInstallResult(PawnIoInstallOutcome.Installed, ExitCode: exit);

                // Re-check driver registration. If the installer succeeded
                // synchronously this will flip us to Installed.
                return CpuDriverHelper.IsPawnIoInstalled()
                    ? new PawnIoInstallResult(PawnIoInstallOutcome.Installed, ExitCode: exit)
                    : new PawnIoInstallResult(PawnIoInstallOutcome.InstallerFailed, ExitCode: exit, Detail: Localization.LocalizationService.GetString("PawnIO_NotDetected"));
            }
            catch (OperationCanceledException)
            {
                return new PawnIoInstallResult(PawnIoInstallOutcome.UserCancelled);
            }
            catch (Exception ex)
            {
                return new PawnIoInstallResult(PawnIoInstallOutcome.DownloadFailed, Detail: ex.Message);
            }
            finally
            {
                try { lockHandle?.Dispose(); } catch { /* ignore */ }

                // Best-effort cleanup of the downloaded installer. If
                // the process we spawned still has a handle on it, we
                // leave the file for the OS to clean up from %TEMP%.
                try
                {
                    if (folder != null) Directory.Delete(folder, recursive: true);
                }
                catch { /* ignore */ }
            }
        }

        /// <summary>
        /// A new, empty folder for the installer. When HotCPU runs as Administrator, other programs
        /// must not be able to put files next to it: Windows would load a DLL from there into the
        /// installer, with Administrator rights.
        /// </summary>
        internal static string CreateDownloadFolder(string parent, bool administratorsOnly)
        {
            var folder = new DirectoryInfo(Path.Combine(parent, $"HotCPU_PawnIO_{Guid.NewGuid():N}"));
            if (!administratorsOnly)
            {
                folder.Create();
                return folder.FullName;
            }

            var security = new DirectorySecurity();
            security.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
            foreach (var account in new[] { WellKnownSidType.BuiltinAdministratorsSid, WellKnownSidType.LocalSystemSid })
                security.AddAccessRule(new FileSystemAccessRule(
                    new SecurityIdentifier(account, null), FileSystemRights.FullControl,
                    InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit, PropagationFlags.None, AccessControlType.Allow));
            folder.Create(security);
            return folder.FullName;
        }

        private static async Task<(string? url, string? sha256, long size)> ResolveLatestAssetAsync(HttpClient http, CancellationToken ct)
        {
            try
            {
                using var resp = await http.GetAsync(ReleaseApiUrl, ct);
                resp.EnsureSuccessStatusCode();

                using var stream = await resp.Content.ReadAsStreamAsync(ct);
                using var doc = await JsonDocument.ParseAsync(stream, cancellationToken: ct);

                if (!doc.RootElement.TryGetProperty("assets", out var assets)) return default;

                foreach (var asset in assets.EnumerateArray())
                {
                    if (!asset.TryGetProperty("name", out var nameProp)) continue;
                    var name = nameProp.GetString();
                    if (string.IsNullOrEmpty(name)) continue;
                    // We only trust the NSIS installer published by the author.
                    if (!name.EndsWith("setup.exe", StringComparison.OrdinalIgnoreCase)) continue;
                    if (!name.StartsWith("PawnIO", StringComparison.OrdinalIgnoreCase)) continue;

                    string? url = asset.TryGetProperty("browser_download_url", out var urlProp) ? urlProp.GetString() : null;
                    long size = asset.TryGetProperty("size", out var sizeProp) && sizeProp.TryGetInt64(out var s) ? s : 0;

                    string? sha = null;
                    if (asset.TryGetProperty("digest", out var digestProp))
                    {
                        var digest = digestProp.GetString();
                        // GitHub returns "sha256:<hex>". Strip the algorithm prefix.
                        if (!string.IsNullOrEmpty(digest) && digest.StartsWith("sha256:", StringComparison.OrdinalIgnoreCase))
                            sha = digest.Substring("sha256:".Length);
                    }

                    return (url, sha, size);
                }
            }
            catch (Exception ex)
            {
                // Network / JSON error - caller treats as NotAvailable.
                DebugLog.Error("PawnIO", "Failed to resolve latest PawnIO.Setup release", ex);
            }

            return default;
        }

        private static string ComputeSha256(Stream stream)
        {
            stream.Position = 0;
            using var sha = SHA256.Create();
            var hash = sha.ComputeHash(stream);
            stream.Position = 0;
            return Convert.ToHexString(hash);
        }
    }

    /// <summary>
    /// Minimal WinVerifyTrust wrapper: checks that a file carries a valid
    /// Authenticode signature chaining to a trusted root (no UI, revocation
    /// checked against the whole chain).
    /// </summary>
    internal static class AuthenticodeVerifier
    {
        public static bool IsSignatureTrusted(string path, out string? signerSubject)
        {
            signerSubject = null;
            try
            {
                var fileInfo = new WINTRUST_FILE_INFO
                {
                    cbStruct = (uint)Marshal.SizeOf<WINTRUST_FILE_INFO>(),
                    pcwszFilePath = path,
                };

                IntPtr pFile = Marshal.AllocHGlobal(Marshal.SizeOf<WINTRUST_FILE_INFO>());
                try
                {
                    Marshal.StructureToPtr(fileInfo, pFile, false);
                    var data = new WINTRUST_DATA
                    {
                        cbStruct = (uint)Marshal.SizeOf<WINTRUST_DATA>(),
                        dwUIChoice = WTD_UI_NONE,
                        fdwRevocationChecks = WTD_REVOKE_WHOLECHAIN,
                        dwUnionChoice = WTD_CHOICE_FILE,
                        pFile = pFile,
                        dwStateAction = WTD_STATEACTION_VERIFY,
                    };

                    var action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
                    int result = WinVerifyTrust(IntPtr.Zero, ref action, ref data);

                    data.dwStateAction = WTD_STATEACTION_CLOSE;
                    WinVerifyTrust(IntPtr.Zero, ref action, ref data);

                    if (result != 0) return false;
                }
                finally
                {
                    Marshal.DestroyStructure<WINTRUST_FILE_INFO>(pFile);
                    Marshal.FreeHGlobal(pFile);
                }

                try
                {
#pragma warning disable SYSLIB0057 // only used to read the signer name for the log
                    using var cert = new X509Certificate2(X509Certificate.CreateFromSignedFile(path));
#pragma warning restore SYSLIB0057
                    signerSubject = cert.Subject;
                }
                catch { /* signer name is informational only */ }

                return true;
            }
            catch
            {
                return false;
            }
        }

        private static Guid WINTRUST_ACTION_GENERIC_VERIFY_V2 = new("00AAC56B-CD44-11d0-8CC2-00C04FC295EE");
        private const uint WTD_UI_NONE = 2;
        private const uint WTD_REVOKE_WHOLECHAIN = 1;
        private const uint WTD_CHOICE_FILE = 1;
        private const uint WTD_STATEACTION_VERIFY = 1;
        private const uint WTD_STATEACTION_CLOSE = 2;

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct WINTRUST_FILE_INFO
        {
            public uint cbStruct;
            [MarshalAs(UnmanagedType.LPWStr)] public string pcwszFilePath;
            public IntPtr hFile;
            public IntPtr pgKnownSubject;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct WINTRUST_DATA
        {
            public uint cbStruct;
            public IntPtr pPolicyCallbackData;
            public IntPtr pSIPClientData;
            public uint dwUIChoice;
            public uint fdwRevocationChecks;
            public uint dwUnionChoice;
            public IntPtr pFile;
            public uint dwStateAction;
            public IntPtr hWVTStateData;
            public IntPtr pwszURLReference;
            public uint dwProvFlags;
            public uint dwUIContext;
            public IntPtr pSignatureSettings;
        }

        [DllImport("wintrust.dll", ExactSpelling = true, SetLastError = false, CharSet = CharSet.Unicode)]
        private static extern int WinVerifyTrust(IntPtr hwnd, ref Guid pgActionID, ref WINTRUST_DATA pWVTData);
    }
}
