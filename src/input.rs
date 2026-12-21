use crate::{auth::random, platform};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("invalid_input")]
    InvalidInput,
    #[error("timeout")]
    Timeout,
    #[error("id_conflict")]
    IdConflict,
    #[error("busy")]
    Busy,
    #[error("target_changed")]
    TargetChanged,
    #[error("multiline")]
    Multiline,
    #[cfg(not(feature = "mock"))]
    #[error("clipboard_failed")]
    ClipboardFailed,
    #[cfg(all(windows, not(feature = "mock")))]
    #[error("clipboard_busy")]
    ClipboardBusy,
    #[cfg(not(feature = "mock"))]
    #[error("clipboard_changed")]
    ClipboardChanged,
    #[cfg(not(feature = "mock"))]
    #[error("modifiers")]
    Modifiers,
    #[cfg(not(feature = "mock"))]
    #[error("dispatch_failed")]
    DispatchFailed,
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    #[cfg(feature = "mock")]
    MockPaste,
    #[cfg(feature = "mock")]
    MockClipboard,
    #[cfg(not(feature = "mock"))]
    ClipboardWritten,
    #[cfg(not(feature = "mock"))]
    PasteDispatched,
}

#[derive(Default, PartialEq, Clone)]
pub struct Window {
    pub handle: usize,
    pub pid: u32,
    pub app: String,
}
impl Window {
    fn multiline(&self) -> bool {
        matches!(
            self.app.to_ascii_lowercase().as_str(),
            "notepad.exe"
                | "notepad++.exe"
                | "gedit"
                | "gnome-text-editor"
                | "kwrite"
                | "mousepad"
                | "leafpad"
                | "xed"
                | "pluma"
                | "featherpad"
        )
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub request_id: String,
    pub text: String,
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub direct: bool,
}
pub enum Operation {
    Copy,
    Paste(TargetId),
}
pub struct TargetId(String);
struct RequestId(String);
pub struct Text(pub String);
pub struct Write {
    op: Operation,
    id: RequestId,
    text: Text,
}
impl Request {
    pub fn validate(self, paste: bool) -> Result<Write> {
        let Self {
            request_id: id,
            text,
            target_id: t,
            direct,
        } = self;
        if id.len() != 36
            || !id.bytes().enumerate().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => c == b'-',
                14 => c == b'4',
                19 => matches!(c, b'8' | b'9' | b'a' | b'b'),
                _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
            })
            || (direct && (!paste || text.contains(['\r', '\n', '\t', '\u{2028}', '\u{2029}'])))
            || paste == t.is_empty()
            || t.len() > 64
            || text.len() > 16384
            || text.trim().is_empty()
            || text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(Error::InvalidInput);
        }
        Ok(Write {
            op: if paste {
                Operation::Paste(TargetId(t))
            } else {
                Operation::Copy
            },
            id: RequestId(id),
            text: Text(text),
        })
    }
}
pub struct Job {
    write: Option<Write>,
    until: Instant,
    reply: oneshot::Sender<Result<Value>>,
}
impl Job {
    pub fn expired(&self) -> bool {
        self.reply.is_closed() || Instant::now() >= self.until
    }

    #[cfg(all(target_os = "linux", not(feature = "mock")))]
    pub fn remaining(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    #[cfg(all(test, target_os = "linux", not(feature = "mock")))]
    pub(crate) fn test_job(until: Instant, reply: oneshot::Sender<Result<Value>>) -> Self {
        Self {
            write: None,
            until,
            reply,
        }
    }
}
pub type Input = mpsc::Sender<Job>;
pub async fn submit(input: &Input, write: Option<Write>, until: Instant) -> Result<Value> {
    let (reply, rx) = oneshot::channel();
    tokio::time::timeout_at(until.into(), async {
        input
            .send(Job {
                write,
                until,
                reply,
            })
            .await
            .map_err(|_| Error::Timeout)?;
        rx.await.map_err(|_| Error::Timeout)?
    })
    .await
    .map_err(|_| Error::Timeout)?
}
struct Entry {
    digest: [u8; 32],
    result: Result<Action>,
    expires: Instant,
}
struct Service {
    backend: platform::Backend,
    seen: HashMap<String, Entry>,
    last: Window,
    id: String,
}
impl Service {
    fn new(backend: platform::Backend) -> Self {
        Self {
            backend,
            seen: HashMap::new(),
            last: Window::default(),
            id: String::new(),
        }
    }
    fn snapshot(&mut self) {
        let w = self.backend.foreground();
        if w != self.last {
            self.id = if w.handle == 0 || w.pid == 0 {
                String::new()
            } else {
                hex::encode(random::<16>())
            };
            self.last = w
        }
    }
    fn apply(&mut self, j: &Job) -> Result<Value> {
        if j.expired() {
            return Err(Error::Timeout);
        }
        let Some(w) = &j.write else {
            self.snapshot();
            return Ok(
                json!({"target_id":self.id,"app":self.last.app,"multiline":self.last.multiline()}),
            );
        };
        let target = match &w.op {
            Operation::Paste(t) => &t.0[..],
            _ => "",
        };
        let digest = Sha256::new()
            .chain_update(&w.text.0)
            .chain_update([0])
            .chain_update(target)
            .finalize()
            .into();
        self.seen.retain(|_, e| e.expires > Instant::now());
        if let Some(e) = self.seen.get(&w.id.0) {
            if e.digest != digest {
                return Err(Error::IdConflict);
            }
            return e.result.map(|a| json!({"action":a}));
        }
        if self.seen.len() >= 2048 {
            return Err(Error::Busy);
        }
        let result = (|| {
            let to = if !target.is_empty() {
                self.snapshot();
                if self.id != target {
                    return Err(Error::TargetChanged);
                }
                if !self.last.multiline() && w.text.0.contains(['\r', '\n', '\u{2028}', '\u{2029}'])
                {
                    return Err(Error::Multiline);
                }
                Some(&self.last)
            } else {
                None
            };
            self.backend.write(j, &w.text, to)
        })();
        if matches!(result, Err(Error::TargetChanged)) {
            self.last = Window::default();
            self.id.clear()
        }
        self.seen.insert(
            w.id.0.clone(),
            Entry {
                digest,
                result,
                expires: Instant::now() + Duration::from_secs(300),
            },
        );
        result.map(|a| json!({"action":a}))
    }
}
pub fn start(backend: platform::Backend) -> Input {
    let (tx, mut rx) = mpsc::channel::<Job>(32);
    std::thread::spawn(move || {
        let mut s = Service::new(backend);
        while let Some(j) = rx.blocking_recv() {
            let result = s.apply(&j);
            let _ = j.reply.send(result);
        }
    });
    tx
}
#[cfg(test)]
mod tests {
    use super::*;
    fn request(s: &str) -> Request {
        Request {
            request_id: "0b47265d-f5a1-4ab4-bc11-7ef758fa7284".into(),
            text: s.into(),
            target_id: String::new(),
            direct: false,
        }
    }
    #[test]
    fn direct_is_single_line_paste_only() {
        let paste = |text: &str, direct| {
            Request {
                target_id: "window".into(),
                direct,
                ..request(text)
            }
            .validate(true)
        };
        assert!(paste("日本語🙂", true).is_ok());
        for separator in ['\r', '\n', '\t', '\u{2028}', '\u{2029}'] {
            let text = format!("first{separator}second");
            assert!(paste(&text, true).is_err());
            assert!(paste(&text, false).is_ok());
        }
        assert!(
            Request {
                direct: true,
                ..request("copy")
            }
            .validate(false)
            .is_err()
        );
        let legacy: Request = serde_json::from_str(
            r#"{"request_id":"0b47265d-f5a1-4ab4-bc11-7ef758fa7284","text":"a\nb","target_id":"window"}"#
        ).unwrap();
        assert!(legacy.validate(true).is_ok());
    }

    #[test]
    fn policy() {
        for s in ["", " \t\r\n", "\0", "a\x1b", "\u{85}", &"🙂".repeat(4097)] {
            assert!(request(s).validate(false).is_err())
        }
        assert!(request(&"🙂".repeat(4096)).validate(false).is_ok());
        assert!(request("line").validate(true).is_err());
        for app in [
            "notepad.exe",
            "Notepad++.exe",
            "gedit",
            "gnome-text-editor",
            "kwrite",
            "mousepad",
            "leafpad",
            "xed",
            "pluma",
            "featherpad",
        ] {
            assert!(
                Window {
                    app: app.into(),
                    ..Default::default()
                }
                .multiline()
            )
        }
        for app in [
            "cmd.exe",
            "Code.exe",
            "chrome.exe",
            "WindowsTerminal.exe",
            "bash",
            "gnome-terminal-server",
            "kitty",
            "alacritty",
            "konsole",
            "kate",
            "code",
            "firefox",
            "chromium",
            "other.exe",
            "",
        ] {
            assert!(
                !Window {
                    app: app.into(),
                    ..Default::default()
                }
                .multiline()
            )
        }
    }
    #[cfg(feature = "mock")]
    #[tokio::test]
    async fn concurrent_replay() {
        let tx = start(platform::Backend::init().unwrap());
        let until = Instant::now() + Duration::from_secs(3);
        let send = |s: &str| submit(&tx, Some(request(s).validate(false).unwrap()), until);
        let (a, b) = tokio::join!(send("a"), send("a"));
        assert!(a.is_ok());
        assert_eq!(a, b);
        assert_eq!(send("b").await, Err(Error::IdConflict));
        assert_eq!(submit(&tx, None, Instant::now()).await, Err(Error::Timeout));
    }
}

#[cfg(all(test, feature = "mock"))]
#[tokio::test]
async fn stale_target_and_canceled_work() {
    let input = start(platform::Backend::init().unwrap());
    let until = Instant::now() + Duration::from_secs(2);
    let snapshot = submit(&input, None, until).await.unwrap();
    assert_eq!(snapshot["app"], "Notepad.exe");
    let request = Request {
        request_id: "0b47265d-f5a1-4ab4-bc11-7ef758fa7284".into(),
        text: "日本語🙂\nEnglish".into(),
        target_id: "stale".into(),
        direct: false,
    };
    assert_eq!(
        submit(&input, Some(request.validate(true).unwrap()), until).await,
        Err(Error::TargetChanged)
    );
    let (reply, rx) = oneshot::channel();
    drop(rx);
    assert_eq!(
        Service::new(platform::Backend::init().unwrap()).apply(&Job {
            reply,
            until,
            write: None
        }),
        Err(Error::Timeout)
    );
}
