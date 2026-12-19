//! Synchronous WinHTTP on bounded worker threads only. Callers supply a
//! constant service host and a path assembled from validated parameters.
use crate::platform::{text, wide};
use serde_json::Value;
use std::{
    ffi::c_void,
    io::{self, Read},
    ptr::{null, null_mut},
};
use windows_sys::core::w;
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(ptr: *mut c_void) -> io::Result<Self> {
        if ptr.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(ptr))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

pub struct Response {
    request: Handle,
    _connection: Handle,
    _session: Handle,
    pub status: u32,
}
fn success(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
impl Response {
    pub fn header(&self, field: u32) -> Option<String> {
        let mut buf = vec![0u16; 4096];
        let mut n = buf.len() as u32 * 2;
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                field,
                null(),
                buf.as_mut_ptr().cast(),
                &mut n,
                null_mut(),
            )
        };
        (ok != 0).then(|| text(&buf))
    }
    pub fn text(self, limit: usize) -> io::Result<String> {
        if self.status != 200 {
            return Err(io::Error::other(format!("HTTP {}", self.status)));
        }
        let mut s = String::new();
        self.take(limit as u64 + 1).read_to_string(&mut s)?;
        if s.len() > limit {
            return Err(io::Error::other("响应过大"));
        }
        Ok(s)
    }
}
impl Read for Response {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut n = 0;
        unsafe {
            success(WinHttpReadData(
                self.request.0,
                buf.as_mut_ptr().cast(),
                buf.len().min(1024 * 1024) as u32,
                &mut n,
            ))?;
        }
        Ok(n as usize)
    }
}
#[derive(Clone, Copy)]
pub enum Fetch {
    Json,
    Head,
    Redirect,
    Download(Option<(u64, u64)>),
}
pub fn get(host: &str, path: &str, kind: Fetch) -> io::Result<Response> {
    if !matches!(
        host,
        "api.open-meteo.com"
            | "archive-api.open-meteo.com"
            | "geocoding-api.open-meteo.com"
            | "api.github.com"
            | "github.com"
    ) || !path.starts_with('/')
        || path.contains(['\r', '\n', '\0', '\\'])
    {
        return Err(io::Error::other("服务地址无效"));
    }
    let ms = if matches!(kind, Fetch::Download(_)) {
        25000
    } else {
        11000
    };
    unsafe {
        let agent = wide(concat!("LumaDock/", env!("CARGO_PKG_VERSION")));
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        success(WinHttpSetTimeouts(session.0, ms, ms, ms, ms))?;
        let connection = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let verb = if matches!(kind, Fetch::Head | Fetch::Redirect) {
            w!("HEAD")
        } else {
            w!("GET")
        };
        let req = Handle::new(WinHttpOpenRequest(
            connection.0,
            verb,
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
        ))?;
        let policy = if matches!(kind, Fetch::Json | Fetch::Redirect) {
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER
        } else {
            WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
        };
        success(WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        ))?;
        let mut headers = String::from("Accept-Encoding: identity\r\n");
        if host == "api.github.com" {
            headers.push_str("Accept: application/vnd.github+json\r\n");
        }
        if let Fetch::Download(Some((start, end))) = kind {
            headers.push_str(&format!("Range: bytes={start}-{end}\r\n"));
        }
        let h = wide(&headers);
        success(WinHttpSendRequest(
            req.0,
            h.as_ptr(),
            (h.len() - 1) as u32,
            null(),
            0,
            0,
            0,
        ))?;
        success(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        let mut n = 4;
        success(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut n,
            null_mut(),
        ))?;
        Ok(Response {
            request: req,
            _connection: connection,
            _session: session,
            status,
        })
    }
}
pub fn json(host: &str, path: &str) -> io::Result<Value> {
    let data = get(host, path, Fetch::Json)?.text(2 * 1024 * 1024)?;
    Ok(serde_json::from_str(&data)?)
}
