//! Questions to Windows' own list of the hardware.

use std::sync::Once;
use std::time::Duration;

use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4, VariantClear};
use windows::Win32::System::Wmi::*;
use windows::core::{BSTR, HSTRING, PCWSTR, Result};

/// Not for the thread with the windows: the answers take a moment.
pub struct Wmi {
    services: IWbemServices,
    _com: Com,
}

/// While it lives, this thread can use COM.
struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: paired with the successful start in `connect`.
        unsafe { CoUninitialize() };
    }
}

/// Between the tries to connect.
const PAUSES: [Duration; 3] = [Duration::from_millis(250), Duration::from_millis(500), Duration::from_millis(1000)];

/// Tries once more after each pause, and gives the last answer.
fn persist<T>(pauses: &[Duration], mut attempt: impl FnMut() -> Result<T>) -> Result<T> {
    for pause in pauses {
        if let Ok(found) = attempt() {
            return Ok(found);
        }
        std::thread::sleep(*pause);
    }
    attempt()
}

impl Wmi {
    /// Windows can refuse for a moment, so this takes up to two seconds before it gives up.
    pub fn connect() -> Result<Self> {
        persist(&PAUSES, Self::try_connect)
    }

    fn try_connect() -> Result<Self> {
        // Beside a thread with windows, WMI leaves an event behind each time the last other thread is
        // done with COM. So COM stays on for the threads without windows.
        static STAYS_ON: Once = Once::new();
        // SAFETY: everything passed lives for the length of the calls.
        unsafe {
            STAYS_ON.call_once(|| _ = CoIncrementMTAUsage());
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let com = Com;
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let nothing = BSTR::new();
            let services =
                locator.ConnectServer(&BSTR::from(r"ROOT\CIMV2"), &nothing, &nothing, &nothing, 0, &nothing, None)?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Self { services, _com: com })
        }
    }

    /// The properties of every object of the class. What Windows does not know is empty.
    pub fn query(&self, class: &str, properties: &[&str]) -> Result<Vec<Vec<String>>> {
        let question = BSTR::from(format!("SELECT {} FROM {class}", properties.join(", ")));
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let mut rows = Vec::new();
        // SAFETY: as above.
        unsafe {
            let found = self.services.ExecQuery(&BSTR::from("WQL"), &question, flags, None)?;
            loop {
                let (mut object, mut count) = ([None], 0);
                found.Next(WBEM_INFINITE, &mut object, &mut count).ok()?;
                let [Some(object)] = object else { return Ok(rows) };
                let property = |name: &&str| {
                    let mut value = VARIANT::default();
                    object.Get(&HSTRING::from(*name), 0, &mut value, None, None).ok()?;
                    let content = &value.Anonymous.Anonymous;
                    // Windows gives texts and 64-bit numbers as text, smaller numbers as VT_I4.
                    let text = match content.vt {
                        VT_BSTR => Some(String::from_utf16_lossy(&content.Anonymous.bstrVal)),
                        VT_I4 => Some(content.Anonymous.ulVal.to_string()),
                        _ => None,
                    };
                    let _ = VariantClear(&mut value);
                    text
                };
                rows.push(properties.iter().map(|name| property(name).unwrap_or_default()).collect());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_FAIL;

    use super::*;

    #[test]
    fn a_refusal_is_tried_again_but_not_forever() {
        let run = |succeeds_at: usize| {
            let mut tries = 0;
            let result = persist(&[Duration::ZERO; 3], || {
                tries += 1;
                if tries == succeeds_at { Ok(tries) } else { Err(E_FAIL.into()) }
            });
            (result.ok(), tries)
        };
        assert_eq!(run(1), (Some(1), 1));
        assert_eq!(run(4), (Some(4), 4));
        assert_eq!(run(5), (None, 4));
    }
}
