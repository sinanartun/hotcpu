//! Questions to servers, with the network code of Windows: it knows the user's proxy and which
//! certificates to trust.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Mutex, PoisonError};

use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, PCWSTR, w};

use crate::log::Problem;

/// GitHub refuses questions without a name.
const NAME: PCWSTR = w!("HotCPU/1.0 (+https://github.com/)");
/// For each step: finding the server, connecting, sending and every piece of the answer.
const TIMEOUT_MS: i32 = 12_000;

struct Handle(*mut c_void);

// SAFETY: WinHTTP's handles can be used from any thread.
unsafe impl Sync for Handle {}
unsafe impl Send for Handle {}

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, Problem> {
        if handle.is_null() { Err(Error::from_thread().into()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

pub struct Answer {
    pub status: u32,
    pub length: Option<u64>,
    // In the order in which they have to be closed.
    request: Handle,
    _connection: Handle,
}

/// One for the whole program: every session that sent something leaves an event behind in Windows,
/// even when it is closed.
fn session() -> Result<&'static Handle, Problem> {
    static SESSION: Mutex<Option<&'static Handle>> = Mutex::new(None);
    let mut shared = SESSION.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(session) = *shared {
        return Ok(session);
    }
    // SAFETY: the name is a constant, and the session is never closed once it is shared.
    let session = unsafe {
        let session =
            Handle::new(WinHttpOpen(NAME, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)?;
        session
    };
    Ok(shared.insert(Box::leak(Box::new(session))))
}

/// Follows redirects. An answer other than "OK" is an error.
pub fn get(url: &str) -> Result<Answer, Problem> {
    let answer = ask(url, w!("GET"), "", &[])?;
    if answer.status == 200 {
        Ok(answer)
    } else {
        Err(Problem::expected("HTTP", format!("HTTP {} from {}", answer.status, host(url))))
    }
}

pub fn post_json(url: &str, json: &str) -> Result<Answer, Problem> {
    ask(url, w!("POST"), "Content-Type: application/json; charset=utf-8", json.as_bytes())
}

fn host(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or_default()
}

fn ask(url: &str, method: PCWSTR, headers: &str, body: &[u8]) -> Result<Answer, Problem> {
    let rest = url.strip_prefix("https://").ok_or_else(|| Problem::new("HTTP", "Only https is used"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, path) = (HSTRING::from(host), HSTRING::from(format!("/{path}")));
    let headers: Vec<u16> = headers.encode_utf16().collect();
    // SAFETY: the texts and the body live until the answer is there, and the handles are closed by
    // their owners.
    unsafe {
        let connection = Handle::new(WinHttpConnect(session()?.0, &host, 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            method,
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        // The session is shared, but nothing is remembered from one question to the next.
        let without = WINHTTP_DISABLE_COOKIES.to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&without))?;
        let length = body.len() as u32;
        WinHttpSendRequest(
            request.0,
            (!headers.is_empty()).then_some(&headers),
            (!body.is_empty()).then_some(body.as_ptr().cast()),
            length,
            length,
            0,
        )?;
        WinHttpReceiveResponse(request.0, null_mut())?;
        let number = |header| header_text(&request, header).and_then(|t| t.parse::<u64>().ok());
        let status = number(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) as u32;
        let length = number(WINHTTP_QUERY_CONTENT_LENGTH);
        Ok(Answer { status, length, request, _connection: connection })
    }
}

fn header_text(request: &Handle, header: u32) -> Option<String> {
    let mut text = [0u16; 64];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: the buffer is as long as said.
    unsafe {
        let buffer = Some(text.as_mut_ptr().cast());
        WinHttpQueryHeaders(request.0, header, PCWSTR::null(), buffer, &mut bytes, null_mut()).ok()?;
    }
    String::from_utf16(&text[..bytes as usize / 2]).ok()
}

impl Answer {
    /// The next piece; empty at the end.
    pub fn read(&mut self) -> Result<Vec<u8>, Problem> {
        let mut piece = vec![0; 64 << 10];
        let mut read = 0;
        // SAFETY: the buffer is as long as said.
        unsafe { WinHttpReadData(self.request.0, piece.as_mut_ptr().cast(), piece.len() as u32, &mut read)? };
        piece.truncate(read as usize);
        Ok(piece)
    }

    pub fn read_all(mut self, max: usize) -> Result<Vec<u8>, Problem> {
        let mut all = Vec::new();
        loop {
            let piece = self.read()?;
            if piece.is_empty() {
                return Ok(all);
            }
            all.extend_from_slice(&piece);
            if all.len() > max {
                return Err(Problem::new("HTTP", "The answer is too long"));
            }
        }
    }
}
