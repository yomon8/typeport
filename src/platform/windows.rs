use super::*;
use crate::input::Error;
use std::{
    io::Write,
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Console::*, DataExchange::*, Memory::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows_sys::core::w;

pub const MODE: &str = "windows";

pub struct Backend;

impl Backend {
    pub fn init() -> crate::Result<Self> {
        Ok(Self)
    }

    pub fn paste_supported(&self) -> bool {
        true
    }

    pub fn startup_notice(&self) -> Option<&'static str> {
        None
    }

    pub fn foreground(&mut self) -> Window {
        foreground()
    }

    pub fn write(&mut self, j: &Job, text: &Text, to: Option<&Window>) -> Result<Action> {
        write(j, text, to)
    }
}

pub fn show(code: &str) -> crate::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open("CONOUT$")
        .and_then(|mut f| writeln!(f, "Pairing code: {code} (5 minutes, 5 attempts)\r"))
        .map_err(|_| "Run in an interactive console to pair.")
}

pub fn blocks(s: &str) {
    // SAFETY: use the borrowed standard handle only for console operations.
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(h, &mut mode) != 0 && SetConsoleMode(h, mode | 5) != 0 {
            let _ = write!(std::io::stdout(), "\x1b[97;40m{s}\x1b[0m");
            SetConsoleMode(h, mode);
        } else {
            print!("{s}")
        }
    }
}

fn foreground() -> Window {
    // SAFETY: process handle owned until CloseHandle; size bounded by path buffer.
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        if h.is_null() || GetWindowThreadProcessId(h, &mut pid) == 0 || pid == 0 {
            return Window::default();
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let mut app = String::new();
        if !p.is_null() {
            let mut buf = vec![0; 32768];
            let mut n = 32768;
            if QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n) != 0 {
                app = String::from_utf16_lossy(&buf[..n as usize])
                    .rsplit('\\')
                    .next()
                    .unwrap_or_default()
                    .into()
            }
            CloseHandle(p);
        }
        Window {
            handle: h as usize,
            pid,
            app,
        }
    }
}

struct Owner(HWND);
impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: creation and destruction are on the same thread.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

struct Clipboard(bool);
impl Drop for Clipboard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: still open on this thread.
            unsafe {
                CloseClipboard();
            }
        }
    }
}

fn publish(format: u32, data: &[u16]) -> Result<()> {
    // SAFETY: transfer ownership only after successful publication.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(data));
        if !mem.is_null() {
            let p = GlobalLock(mem);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast(), data.len());
                GlobalUnlock(mem);
                if !SetClipboardData(format, mem).is_null() {
                    return Ok(());
                }
            }
            GlobalFree(mem);
        }
        Err(Error::ClipboardFailed)
    }
}

fn check(to: &Window) -> Result<()> {
    if foreground() != *to {
        return Err(Error::TargetChanged);
    }
    // SAFETY: only read modifier state.
    if [16, 17, 18, 91, 92]
        .iter()
        .any(|&vk| unsafe { GetAsyncKeyState(vk) } < 0)
    {
        return Err(Error::Modifiers);
    }
    Ok(())
}

fn write(j: &Job, text: &Text, to: Option<&Window>) -> Result<Action> {
    // SAFETY: synchronous on one input thread. The owner outlives the clipboard guard.
    unsafe {
        let owner = Owner(CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        ));
        let private = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if owner.0.is_null() || private == 0 {
            return Err(Error::ClipboardFailed);
        }
        let data: Vec<_> = text
            .0
            .replace("\r\n", "\n")
            .replace(['\r', '\n'], "\r\n")
            .encode_utf16()
            .chain([0])
            .collect();
        for i in 0..10 {
            if j.expired() {
                return Err(Error::Timeout);
            }
            if OpenClipboard(owner.0) != 0 {
                break;
            }
            if i == 9 {
                return Err(Error::ClipboardBusy);
            }
            std::thread::sleep(Duration::from_millis(20))
        }
        let mut clip = Clipboard(true);
        if let Some(w) = to {
            check(w)?
        }
        if j.expired() {
            return Err(Error::Timeout);
        }
        if EmptyClipboard() == 0 {
            return Err(Error::ClipboardFailed);
        }
        publish(private, &[1, 0])?;
        publish(13, &data)?;
        if CloseClipboard() == 0 {
            return Err(Error::ClipboardFailed);
        }
        clip.0 = false;
        let Some(w) = to else {
            return Ok(Action::ClipboardWritten);
        };
        let seq = GetClipboardSequenceNumber();
        if seq == 0 || GetClipboardOwner() != owner.0 {
            return Err(Error::ClipboardChanged);
        }
        check(w)?;
        if seq != GetClipboardSequenceNumber() {
            return Err(Error::ClipboardChanged);
        }
        if j.expired() {
            return Err(Error::Timeout);
        }
        if GetForegroundWindow() as usize != w.handle {
            return Err(Error::TargetChanged);
        }
        let keys = [
            (VK_CONTROL, 0),
            (VK_V, 0),
            (VK_V, KEYEVENTF_KEYUP),
            (VK_CONTROL, KEYEVENTF_KEYUP),
        ]
        .map(|(vk, flags)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
        let size = size_of::<INPUT>() as i32;
        let n = SendInput(4, keys.as_ptr(), size);
        if n == 4 {
            return Ok(Action::PasteDispatched);
        }
        if n > 0 && n < 4 {
            let start = if n == 2 { 2 } else { 3 };
            SendInput(4 - start, keys.as_ptr().add(start as usize), size);
        }
        Err(Error::DispatchFailed)
    }
}

#[test]
fn disposable_clipboard() {
    assert_eq!(size_of::<INPUT>(), 40);
    if std::env::var("TYPEPORT_DISPOSABLE_CLIPBOARD").as_deref() != Ok("1") {
        return;
    }
    let sample = "日本語🙂\nEnglish";
    let rt = tokio::runtime::Runtime::new().unwrap();
    let request = crate::input::Request {
        request_id: "0b47265d-f5a1-4ab4-bc11-7ef758fa7284".into(),
        text: sample.into(),
        target_id: String::new(),
        direct: false,
    };
    let result = rt
        .block_on(crate::input::submit(
            &crate::input::start(Backend::init().unwrap()),
            Some(request.validate(false).unwrap()),
            std::time::Instant::now() + Duration::from_secs(3),
        ))
        .unwrap();
    assert_eq!(result["action"], "clipboard_written");
    // SAFETY: read only the checked allocation size while the clipboard remains open.
    unsafe {
        assert_ne!(OpenClipboard(null_mut()), 0);
        let _guard = Clipboard(true);
        let mem = GetClipboardData(13);
        assert!(!mem.is_null());
        let expected: Vec<_> = "日本語🙂\r\nEnglish".encode_utf16().chain([0]).collect();
        assert!(GlobalSize(mem) >= expected.len() * 2);
        let p = GlobalLock(mem);
        assert!(!p.is_null());
        let matches = std::slice::from_raw_parts(p.cast::<u16>(), expected.len()) == expected;
        GlobalUnlock(mem);
        assert!(matches);
    }
}
