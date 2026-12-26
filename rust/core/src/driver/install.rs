//! Fetches the official PawnIO installer from GitHub, checks it and runs it. HotCPU does not carry
//! the installer itself: PawnIO is under the GPL, whose rules for passing it on would then count for
//! HotCPU, and this way the user gets the latest signed version.

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Installed,
    Cancelled,
    InstallerFailed,
    DownloadFailed,
    /// The file is not the one that was published, or not signed.
    NotGenuine,
    NotAvailable,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    /// The name of one of HotCPU's texts.
    Text(&'static str),
    /// What Windows said.
    Message(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstallResult {
    pub outcome: Outcome,
    pub exit_code: Option<u32>,
    pub detail: Option<Detail>,
}

impl From<Outcome> for InstallResult {
    fn from(outcome: Outcome) -> Self {
        Self { outcome, exit_code: None, detail: None }
    }
}

/// Installed, but the driver only starts after a restart of Windows.
pub const REBOOT_REQUIRED: u32 = 3010;

/// The real one has about 3.4 MB. Something ten times as large is not run.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_BYTES: u64 = 32 << 20;

/// A file of a release on GitHub.
#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// "sha256:" and the checksum. A file without one is refused.
    digest: Option<String>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Asset {
    /// The installer in GitHub's answer about the latest release.
    fn find(release: &[u8]) -> Result<Option<Self>, serde_json::Error> {
        #[derive(Deserialize)]
        struct Release {
            #[serde(default)]
            assets: Vec<Asset>,
        }
        let release: Release = serde_json::from_slice(release)?;
        Ok(release.assets.into_iter().find(|a| {
            let name = a.name.to_ascii_lowercase();
            name.starts_with("pawnio") && name.ends_with("setup.exe")
        }))
    }

    fn sha256(&self) -> Option<&str> {
        let digest = self.digest.as_deref()?;
        let (method, sum) = digest.split_once(':')?;
        (method.eq_ignore_ascii_case("sha256") && sum.len() == 64).then_some(sum)
    }

    /// Whether `bytes` are the published file.
    fn check(&self, bytes: &[u8]) -> Result<(), InstallResult> {
        use sha2::{Digest, Sha256};
        let failed = |outcome, text| InstallResult { detail: Some(Detail::Text(text)), ..Outcome::into(outcome) };
        let expected = self.sha256().ok_or_else(|| failed(Outcome::DownloadFailed, "PawnIO_NoDigest"))?;
        let actual: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(Outcome::NotGenuine.into());
        }
        if self.size > 0 && self.size != bytes.len() as u64 {
            return Err(failed(Outcome::DownloadFailed, "PawnIO_SizeMismatch"));
        }
        Ok(())
    }
}

#[cfg(windows)]
pub use run::download_and_run;

#[cfg(windows)]
mod run {
    use std::fs::{File, OpenOptions};
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows::Win32::Foundation::{ERROR_CANCELLED, HLOCAL, HWND, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::WinTrust::*;
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::{CreateDirectoryW, FILE_SHARE_READ};
    use windows::Win32::System::Com::CoCreateGuid;
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    use super::*;
    use crate::driver::{is_administrator, state, windows::is_installed};
    use crate::log::{self, Problem};
    use crate::{folders, http};

    const LATEST_RELEASE: &str = "https://api.github.com/repos/namazso/PawnIO.Setup/releases/latest";
    /// The setup has its own options. Not "-unrestricted": that is for developers and turns off the
    /// check of the modules.
    const INSTALL: PCWSTR = w!("-install -silent");

    /// Takes as long as the download and the installation; `progress` gets values from 0 to 1.
    pub fn download_and_run(progress: impl Fn(f64), cancelled: &AtomicBool) -> InstallResult {
        let folder = match DownloadFolder::new() {
            Ok(folder) => folder,
            Err(e) => return failed(Outcome::DownloadFailed, Detail::Message(e.message())),
        };
        install(&folder.0, progress, cancelled).unwrap_or_else(|stopped| stopped)
    }

    fn failed(outcome: Outcome, detail: Detail) -> InstallResult {
        InstallResult { detail: Some(detail), ..outcome.into() }
    }

    fn not_downloaded(problem: impl Into<Problem>) -> InstallResult {
        failed(Outcome::DownloadFailed, Detail::Message(problem.into().message))
    }

    /// Both ways out carry the result; the error is the one that comes early.
    fn install(folder: &Path, progress: impl Fn(f64), cancelled: &AtomicBool) -> Result<InstallResult, InstallResult> {
        let release = http::get(LATEST_RELEASE).and_then(|answer| answer.read_all(4 << 20));
        let asset = release.and_then(|json| Ok(Asset::find(&json)?)).unwrap_or_else(|problem| {
            log::error("PawnIO", "Failed to resolve latest PawnIO.Setup release", &problem);
            None
        });
        let asset = asset.ok_or(Outcome::NotAvailable)?;

        let path = folder.join("PawnIO_setup.exe");
        let bytes = download(&asset.browser_download_url, &progress, cancelled)?;
        std::fs::write(&path, bytes).map_err(not_downloaded)?;
        progress(1.0);

        // From here until the installer has ended nobody can write to the file, so what is checked is
        // what runs.
        let mut file =
            OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&path).map_err(not_downloaded)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(not_downloaded)?;
        asset.check(&bytes)?;
        // The checksum comes from the same place as the file, so it only proves that the download is
        // intact. A changed release would not have a trusted signature.
        if !is_signature_trusted(&path) {
            return Err(failed(Outcome::NotGenuine, Detail::Text("PawnIO_NotSigned")));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(Outcome::Cancelled.into());
        }
        run(&path, &file)
    }

    fn download(url: &str, progress: impl Fn(f64), cancelled: &AtomicBool) -> Result<Vec<u8>, InstallResult> {
        let too_big = || failed(Outcome::DownloadFailed, Detail::Text("PawnIO_TooBig"));
        let mut answer = http::get(url).map_err(not_downloaded)?;
        let length = answer.length.filter(|l| *l > 0);
        if length.is_some_and(|l| l > MAX_BYTES) {
            return Err(too_big());
        }
        let mut bytes = Vec::new();
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err(Outcome::Cancelled.into());
            }
            let part = answer.read().map_err(not_downloaded)?;
            if part.is_empty() {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&part);
            if bytes.len() as u64 > MAX_BYTES {
                return Err(too_big());
            }
            if let Some(length) = length {
                progress((bytes.len() as f64 / length as f64).min(0.99));
            }
        }
    }

    /// `_checked` keeps the file closed for writing. Windows asks for an approval when HotCPU does not
    /// run as Administrator.
    fn run(path: &Path, _checked: &File) -> Result<InstallResult, InstallResult> {
        let file = HSTRING::from(path);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: INSTALL,
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the texts live until the end, and the process handle is ours.
        let exit_code = unsafe {
            ShellExecuteExW(&mut info).map_err(|e| {
                if e.code() == ERROR_CANCELLED.to_hresult() {
                    Outcome::Cancelled.into()
                } else {
                    failed(Outcome::InstallerFailed, Detail::Message(e.message()))
                }
            })?;
            let process = windows::core::Owned::new(info.hProcess);
            WaitForSingleObject(*process, INFINITE);
            let mut code = 0;
            let read = GetExitCodeProcess(*process, &mut code);
            read.map_err(|e| failed(Outcome::InstallerFailed, Detail::Message(e.message())))?;
            code
        };
        log::info("PawnIO", &format!("Installer exited with code {exit_code}; state={:?}", state()));
        let exit_code = Some(exit_code);
        Ok(match exit_code {
            Some(REBOOT_REQUIRED) => InstallResult { exit_code, ..Outcome::Installed.into() },
            Some(0) if is_installed() => InstallResult { exit_code, ..Outcome::Installed.into() },
            Some(0) => {
                InstallResult { exit_code, ..failed(Outcome::InstallerFailed, Detail::Text("PawnIO_NotDetected")) }
            }
            _ => InstallResult { exit_code, ..Outcome::InstallerFailed.into() },
        })
    }

    /// Whether the file has a valid signature from someone whom Windows trusts.
    fn is_signature_trusted(path: &Path) -> bool {
        let path = HSTRING::from(path);
        let mut file = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(path.as_ptr()),
            ..Default::default()
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
            dwStateAction: WTD_STATEACTION_VERIFY,
            ..Default::default()
        };
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: everything the structure points to lives until the second call, which frees what the
        // first one kept.
        unsafe {
            let result = WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
            result == 0
        }
    }

    /// A new, empty folder for the installer; it goes away at the end. When HotCPU runs as
    /// Administrator, other programs must not be able to put files next to the installer: Windows
    /// would load a DLL from there into it, with Administrator rights.
    struct DownloadFolder(PathBuf);

    impl DownloadFolder {
        fn new() -> windows::core::Result<Self> {
            if is_administrator() {
                Self::create(&folders::windows_folder().join("Temp"), true)
            } else {
                Self::create(&std::env::temp_dir(), false)
            }
        }

        fn create(parent: &Path, administrators_only: bool) -> windows::core::Result<Self> {
            // SAFETY: the description of the rights is freed after its only use.
            unsafe {
                let path = parent.join(format!("HotCPU_PawnIO_{:032x}", CoCreateGuid()?.to_u128()));
                let name = HSTRING::from(path.as_path());
                if !administrators_only {
                    CreateDirectoryW(&name, None)?;
                    return Ok(Self(path));
                }
                // Full access for administrators (BA) and Windows itself (SY); nothing is inherited.
                let rights = w!("D:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)");
                let mut descriptor = PSECURITY_DESCRIPTOR::default();
                ConvertStringSecurityDescriptorToSecurityDescriptorW(rights, SDDL_REVISION_1, &mut descriptor, None)?;
                let attributes = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor.0,
                    bInheritHandle: false.into(),
                };
                let created = CreateDirectoryW(&name, Some(&attributes));
                LocalFree(Some(HLOCAL(descriptor.0)));
                created?;
                Ok(Self(path))
            }
        }
    }

    impl Drop for DownloadFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::process::Command;

        #[test]
        fn the_folder_of_an_administrator_is_closed_to_other_programs() {
            let folder = DownloadFolder::create(&std::env::temp_dir(), true).unwrap();
            let output = Command::new("icacls").arg(&folder.0).output().unwrap();
            let rights = String::from_utf8_lossy(&output.stdout).into_owned();
            // One line for each of the two groups; "(I)" would be an inherited right.
            assert_eq!(rights.matches("(OI)(CI)(F)").count(), 2, "{rights}");
            assert!(!rights.contains("(I)"), "{rights}");
            if !is_administrator() {
                assert!(std::fs::write(folder.0.join("a.dll"), "x").is_err());
            }
        }

        #[test]
        fn signatures_are_checked() {
            let folder = DownloadFolder::create(&std::env::temp_dir(), false).unwrap();
            let unsigned = folder.0.join("unsigned.exe");
            std::fs::copy(std::env::current_exe().unwrap(), &unsigned).unwrap();
            assert!(!is_signature_trusted(&unsigned));
            assert!(!is_signature_trusted(&folder.0.join("missing.exe")));
        }

        /// Downloads the installer and checks it, but does not run it.
        #[test]
        #[ignore = "needs the network"]
        fn the_published_installer_is_accepted() {
            let release = http::get(LATEST_RELEASE).and_then(|a| a.read_all(4 << 20)).unwrap();
            let asset = Asset::find(&release).unwrap().unwrap();
            let bytes = download(&asset.browser_download_url, |_| {}, &AtomicBool::new(false)).unwrap();
            asset.check(&bytes).unwrap();
            let folder = DownloadFolder::create(&std::env::temp_dir(), false).unwrap();
            let path = folder.0.join("PawnIO_setup.exe");
            std::fs::write(&path, &bytes).unwrap();
            assert!(is_signature_trusted(&path));
            // One changed byte, and it is not.
            let mut changed = bytes;
            let middle = changed.len() / 2;
            changed[middle] ^= 1;
            assert_eq!(asset.check(&changed), Err(Outcome::NotGenuine.into()));
            std::fs::write(&path, &changed).unwrap();
            assert!(!is_signature_trusted(&path));
            println!("{} with {} bytes", asset.name, changed.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{"tag_name":"2.2.0","assets":[
        {"name":"source.zip","browser_download_url":"https://x/source.zip","size":1,"digest":null},
        {"name":"PawnIO_Setup.exe","browser_download_url":"https://x/PawnIO_Setup.exe","size":3,
         "digest":"sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"}]}"#;

    #[test]
    fn only_the_published_file_is_accepted() {
        let asset = Asset::find(RELEASE.as_bytes()).unwrap().unwrap();
        assert_eq!(asset.browser_download_url, "https://x/PawnIO_Setup.exe");
        assert_eq!(asset.check(b"abc"), Ok(()));
        assert_eq!(asset.check(b"abd"), Err(Outcome::NotGenuine.into()));

        let text = |asset: Asset| asset.check(b"abc").unwrap_err().detail;
        let wrong_size = Asset { size: 4, ..asset.clone() };
        assert_eq!(text(wrong_size), Some(Detail::Text("PawnIO_SizeMismatch")));
        for digest in [None, Some("md5:900150983cd24fb0d6963f7d28e17f72".into()), Some("sha256:".into())] {
            assert_eq!(text(Asset { digest, ..asset.clone() }), Some(Detail::Text("PawnIO_NoDigest")));
        }
    }

    #[test]
    fn a_release_without_the_installer_has_none() {
        assert_eq!(Asset::find(b"{}").unwrap(), None);
        assert!(Asset::find(b"<html>").is_err());
    }
}
