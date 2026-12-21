use super::*;
use std::{
    ffi::OsStr,
    io::{IsTerminal, Write},
};

mod wayland;
mod x11;

pub const MODE: &str = "linux";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    Wayland,
    X11,
    None,
}

fn detect_session(
    wayland_display: Option<&OsStr>,
    session_type: Option<&OsStr>,
    display: Option<&OsStr>,
) -> Session {
    let has_wayland = wayland_display.is_some_and(|v| !v.is_empty());
    let is_wayland_type = session_type
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case("wayland"));
    if has_wayland || is_wayland_type {
        return Session::Wayland;
    }
    if display.is_some_and(|v| !v.is_empty()) {
        return Session::X11;
    }
    Session::None
}

enum Inner {
    X11(Box<x11::X11>),
    Wayland(wayland::Wayland),
}

pub struct Backend(Inner);

impl Backend {
    pub fn init() -> crate::Result<Self> {
        let wayland_display = std::env::var_os("WAYLAND_DISPLAY");
        let session_type = std::env::var_os("XDG_SESSION_TYPE");
        let display = std::env::var_os("DISPLAY");
        match detect_session(
            wayland_display.as_deref(),
            session_type.as_deref(),
            display.as_deref(),
        ) {
            Session::Wayland => Ok(Self(Inner::Wayland(wayland::Wayland::init()?))),
            Session::X11 => Ok(Self(Inner::X11(Box::new(x11::X11::init()?)))),
            Session::None => Err(
                "No graphical desktop session detected (DISPLAY and WAYLAND_DISPLAY are unset).",
            ),
        }
    }

    pub fn paste_supported(&self) -> bool {
        matches!(self.0, Inner::X11(_))
    }

    pub fn startup_notice(&self) -> Option<&'static str> {
        match self.0 {
            Inner::X11(_) => None,
            Inner::Wayland(_) => Some("Wayland session: Copy only mode (paste disabled)."),
        }
    }

    pub fn foreground(&mut self) -> Window {
        match &mut self.0 {
            Inner::X11(b) => b.foreground(),
            Inner::Wayland(_) => Window::default(),
        }
    }

    pub fn write(&mut self, j: &Job, text: &Text, to: Option<&Window>) -> Result<Action> {
        match &mut self.0 {
            Inner::X11(b) => b.write(j, text, to),
            Inner::Wayland(b) => b.write(j, text, to),
        }
    }
}

pub fn show(code: &str) -> crate::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/tty")
        .and_then(|mut f| writeln!(f, "Pairing code: {code} (5 minutes, 5 attempts)"))
        .map_err(|_| "Run in an interactive terminal to pair.")
}

pub fn blocks(s: &str) {
    if std::io::stdout().is_terminal() {
        let _ = write!(std::io::stdout(), "\x1b[97;40m{s}\x1b[0m");
    } else {
        print!("{s}");
    }
}

#[test]
fn session_detection_never_falls_back_from_wayland_to_xwayland() {
    assert_eq!(
        detect_session(
            Some(OsStr::new("wayland-0")),
            Some(OsStr::new("wayland")),
            Some(OsStr::new(":0"))
        ),
        Session::Wayland
    );
    assert_eq!(
        detect_session(None, Some(OsStr::new("Wayland")), Some(OsStr::new(":0"))),
        Session::Wayland
    );
    assert_eq!(
        detect_session(
            Some(OsStr::new("")),
            Some(OsStr::new("x11")),
            Some(OsStr::new(":0"))
        ),
        Session::X11
    );
    assert_eq!(
        detect_session(None, None, Some(OsStr::new(":99"))),
        Session::X11
    );
    assert_eq!(detect_session(None, None, None), Session::None);
    assert_eq!(
        detect_session(Some(OsStr::new("")), None, Some(OsStr::new(""))),
        Session::None
    );
}
