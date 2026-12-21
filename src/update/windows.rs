use super::*;
use std::{
    ffi::c_void,
    process::{Command, Stdio},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{Win32::Networking::WinHttp::*, core::w};
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: each WinHTTP handle is uniquely owned by its wrapper.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
use std::sync::atomic::{AtomicBool, Ordering};
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

// Handle Ctrl+C without interrupting the two renames or their rollback.
unsafe extern "system" fn interrupt(event: u32) -> i32 {
    if event <= 1 {
        INTERRUPTED.store(true, Ordering::Relaxed);
        return 1;
    }
    0
}

const ERR: &str = "GitHub request failed or exceeded its limit.";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn get(url: &str, max: usize, end: Instant) -> Result<Vec<u8>> {
    let mut url = url.to_string();
    // SAFETY: synchronous calls only; handles, UTF-16 strings and buffers live through each call.
    unsafe {
        let session = Handle(WinHttpOpen(
            w!("typeport"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() || WinHttpSetTimeouts(session.0, 10000, 10000, 10000, 15000) == 0 {
            return Err(ERR);
        }
        for _ in 0..5 {
            if INTERRUPTED.load(Ordering::Relaxed) || Instant::now() > end {
                return Err(ERR);
            }
            let u = url.parse::<hyper::Uri>().map_err(|_| ERR)?;
            let conn = Handle(WinHttpConnect(
                session.0,
                wide(u.host().ok_or(ERR)?).as_ptr(),
                443,
                0,
            ));
            if conn.0.is_null() {
                return Err(ERR);
            }
            let req = Handle(WinHttpOpenRequest(
                conn.0,
                w!("GET"),
                wide(u.path_and_query().ok_or(ERR)?.as_str()).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ));
            let h = req.0;
            let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            if h.is_null()
                || WinHttpSetOption(
                    h,
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    (&policy as *const u32).cast(),
                    4,
                ) == 0
                || WinHttpSendRequest(h, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(h, null_mut()) == 0
            {
                return Err(ERR);
            }
            let mut status = 0u32;
            if WinHttpQueryHeaders(
                h,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ) == 0
            {
                return Err(ERR);
            }
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut buf = vec![0u16; 16384];
                let mut n = 32768;
                if WinHttpQueryHeaders(
                    h,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    buf.as_mut_ptr().cast(),
                    &mut n,
                    null_mut(),
                ) == 0
                {
                    return Err(ERR);
                }
                url = String::from_utf16(&buf[..n as usize / 2]).map_err(|_| ERR)?;
                if !redirect(&url) {
                    return Err(ERR);
                }
                continue;
            }
            if status != 200 {
                return Err(ERR);
            }
            let mut data = Vec::new();
            let mut buf = [0u8; 16384];
            loop {
                let mut n = 0;
                if INTERRUPTED.load(Ordering::Relaxed)
                    || Instant::now() > end
                    || WinHttpReadData(h, buf.as_mut_ptr().cast(), 16384, &mut n) == 0
                    || data.len() + n as usize > max
                {
                    return Err(ERR);
                }
                if n == 0 {
                    return Ok(data);
                }
                data.extend_from_slice(&buf[..n as usize])
            }
        }
    }
    Err(ERR)
}
fn version(p: &Path) -> Result<String> {
    let err = "Cannot verify executable version.";
    let mut child = Command::new(p)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| err)?;
    let start = Instant::now();
    while child.try_wait().map_err(|_| err)?.is_none() {
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        std::thread::sleep(Duration::from_millis(20))
    }
    let o = child.wait_with_output().map_err(|_| err)?;
    if !o.status.success() {
        return Err(err);
    }
    Ok(String::from_utf8(o.stdout).map_err(|_| err)?.trim().into())
}
pub fn run() -> Result<()> {
    if !stable(crate::VERSION) {
        return Err("Install a stable Typeport release manually before using --update.");
    }
    let path = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|_| "Cannot locate executable.")?;
    let end = Instant::now() + Duration::from_secs(300);
    // SAFETY: the callback only touches process-lifetime atomic state.
    if unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(interrupt), 1) }
        == 0
    {
        return Err("Cannot install interrupt handler.");
    }
    install(
        &path,
        |u, m| get(u, m, end),
        |p| {
            let v = version(p)?;
            if INTERRUPTED.load(Ordering::Relaxed) || Instant::now() > end {
                return Err(ERR);
            }
            Ok(v)
        },
    )
}
