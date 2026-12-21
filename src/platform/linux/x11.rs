use crate::input::{Action, Error, Job, Result, Text, Window};
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask,
            KeyButMask, PropMode, SelectionNotifyEvent, WindowClass,
        },
        xtest::ConnectionExt as XTestExt,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as WrapperExt,
};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        CLIPBOARD,
        TARGETS,
        TIMESTAMP,
        UTF8_STRING,
        STRING,
        TEXT,
        TEXT_PLAIN_UTF8: b"text/plain;charset=utf-8",
        TEXT_PLAIN: b"text/plain",
        KDE_SECRET: b"x-kde-passwordManagerHint",
        TYPEPORT_CLIP,
        TYPEPORT_WAKE,
        TYPEPORT_STOP,
    }
}

const XK_CONTROL_L: u32 = 0xffe3;
const XK_CONTROL_R: u32 = 0xffe4;
const XK_V_LOWER: u32 = 0x0076;
const XK_V_UPPER: u32 = 0x0056;
const KEY_PRESS_EVENT: u8 = 2;
const KEY_RELEASE_EVENT: u8 = 3;

enum ClipCmd {
    Set {
        text: Vec<u8>,
        reply: mpsc::SyncSender<std::result::Result<u64, ()>>,
    },
    Check {
        seq: u64,
        reply: mpsc::SyncSender<bool>,
    },
}

struct ClipState {
    owned: bool,
    seq: u64,
    timestamp: u32,
    text: Vec<u8>,
}

fn handle_selection_request(
    conn: &RustConnection,
    atoms: &Atoms,
    state: &ClipState,
    req: &x11rb::protocol::xproto::SelectionRequestEvent,
) {
    let mut property = if req.property == NONE {
        req.target
    } else {
        req.property
    };
    let ok = if req.selection == atoms.CLIPBOARD && state.owned {
        if req.target == atoms.TARGETS {
            let targets = [
                atoms.TARGETS,
                atoms.TIMESTAMP,
                atoms.UTF8_STRING,
                atoms.TEXT_PLAIN_UTF8,
                atoms.TEXT_PLAIN,
                atoms.STRING,
                atoms.KDE_SECRET,
            ];
            conn.change_property32(
                PropMode::REPLACE,
                req.requestor,
                property,
                AtomEnum::ATOM,
                &targets,
            )
            .is_ok()
        } else if req.target == atoms.TIMESTAMP {
            conn.change_property32(
                PropMode::REPLACE,
                req.requestor,
                property,
                atoms.TIMESTAMP,
                &[state.timestamp],
            )
            .is_ok()
        } else if req.target == atoms.UTF8_STRING
            || req.target == atoms.TEXT_PLAIN_UTF8
            || req.target == atoms.TEXT_PLAIN
            || req.target == atoms.STRING
            || req.target == atoms.TEXT
        {
            conn.change_property8(
                PropMode::REPLACE,
                req.requestor,
                property,
                req.target,
                &state.text,
            )
            .is_ok()
        } else if req.target == atoms.KDE_SECRET {
            conn.change_property8(
                PropMode::REPLACE,
                req.requestor,
                property,
                req.target,
                b"secret",
            )
            .is_ok()
        } else {
            false
        }
    } else {
        false
    };
    if !ok {
        property = NONE;
    }
    let notify = SelectionNotifyEvent {
        response_type: x11rb::protocol::xproto::SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: req.time,
        requestor: req.requestor,
        selection: req.selection,
        target: req.target,
        property,
    };
    let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
    let _ = conn.flush();
}

fn server_timestamp(
    conn: &RustConnection,
    owner: u32,
    atoms: &Atoms,
    state: &mut ClipState,
    stop: &mut bool,
) -> u32 {
    if conn
        .change_property8(
            PropMode::APPEND,
            owner,
            atoms.TYPEPORT_CLIP,
            AtomEnum::STRING,
            &[],
        )
        .is_err()
        || conn.flush().is_err()
    {
        return CURRENT_TIME;
    }
    for _ in 0..64 {
        let Ok(ev) = conn.wait_for_event() else {
            return CURRENT_TIME;
        };
        match ev {
            Event::PropertyNotify(e) if e.window == owner && e.atom == atoms.TYPEPORT_CLIP => {
                return e.time;
            }
            Event::SelectionRequest(req) => handle_selection_request(conn, atoms, state, &req),
            Event::SelectionClear(clear) if clear.selection == atoms.CLIPBOARD => {
                state.owned = false;
                state.seq = state.seq.wrapping_add(1);
            }
            Event::ClientMessage(msg) if msg.type_ == atoms.TYPEPORT_STOP => {
                *stop = true;
                return CURRENT_TIME;
            }
            _ => {}
        }
    }
    CURRENT_TIME
}

fn clipboard_loop(conn: RustConnection, owner: u32, atoms: Atoms, rx: mpsc::Receiver<ClipCmd>) {
    let mut state = ClipState {
        owned: false,
        seq: 0,
        timestamp: CURRENT_TIME,
        text: Vec::new(),
    };
    let mut stop = false;

    let process_event = |ev: Event, state: &mut ClipState, stop: &mut bool| match ev {
        Event::SelectionRequest(req) => handle_selection_request(&conn, &atoms, state, &req),
        Event::SelectionClear(clear) if clear.selection == atoms.CLIPBOARD => {
            state.owned = false;
            state.seq = state.seq.wrapping_add(1);
        }
        Event::ClientMessage(msg) if msg.type_ == atoms.TYPEPORT_STOP => {
            *stop = true;
        }
        _ => {}
    };

    while !stop {
        let Ok(ev) = conn.wait_for_event() else {
            break;
        };
        process_event(ev, &mut state, &mut stop);
        while !stop {
            match conn.poll_for_event() {
                Ok(Some(ev)) => process_event(ev, &mut state, &mut stop),
                Ok(None) => break,
                Err(_) => {
                    stop = true;
                    break;
                }
            }
        }
        while !stop {
            match rx.try_recv() {
                Ok(ClipCmd::Set { text, reply }) => {
                    let ts = server_timestamp(&conn, owner, &atoms, &mut state, &mut stop);
                    if stop {
                        let _ = reply.send(Err(()));
                        break;
                    }
                    state.text = text;
                    state.timestamp = ts;
                    state.seq = state.seq.wrapping_add(1);
                    let claimed = conn
                        .set_selection_owner(owner, atoms.CLIPBOARD, ts)
                        .ok()
                        .and_then(|_| conn.get_selection_owner(atoms.CLIPBOARD).ok())
                        .and_then(|c| c.reply().ok())
                        .is_some_and(|r| r.owner == owner);
                    state.owned = claimed;
                    let _ = conn.flush();
                    let _ = reply.send(if claimed { Ok(state.seq) } else { Err(()) });
                }
                Ok(ClipCmd::Check { seq, reply }) => {
                    let ok = state.owned && state.seq == seq;
                    let _ = reply.send(ok);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    stop = true;
                    break;
                }
            }
        }
    }
    let _ = conn.destroy_window(owner);
    let _ = conn.flush();
}

pub struct X11 {
    conn: RustConnection,
    root: u32,
    atoms: Atoms,
    owner: u32,
    clip_tx: mpsc::Sender<ClipCmd>,
    clip_thread: Option<JoinHandle<()>>,
}

impl Drop for X11 {
    fn drop(&mut self) {
        let msg = ClientMessageEvent::new(32, self.owner, self.atoms.TYPEPORT_STOP, [0u32; 5]);
        let _ = self
            .conn
            .send_event(false, self.owner, EventMask::NO_EVENT, msg);
        let _ = self.conn.flush();
        if let Some(handle) = self.clip_thread.take() {
            let _ = handle.join();
        }
    }
}

impl X11 {
    pub fn init() -> crate::Result<Self> {
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|_| "Cannot connect to X11 display.")?;
        let root = conn
            .setup()
            .roots
            .get(screen_num)
            .ok_or("No X11 screen available.")?
            .root;
        let xtest_present = conn
            .query_extension(b"XTEST")
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|r| r.present);
        if !xtest_present {
            return Err("X11 XTEST extension is unavailable.");
        }
        let atoms = Atoms::new(&conn)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or("Cannot initialize X11 atoms.")?;

        let (clip_conn, clip_screen) =
            RustConnection::connect(None).map_err(|_| "Cannot open X11 clipboard connection.")?;
        let clip_root = clip_conn
            .setup()
            .roots
            .get(clip_screen)
            .ok_or("No X11 screen available.")?
            .root;
        let clip_atoms = Atoms::new(&clip_conn)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or("Cannot initialize X11 clipboard atoms.")?;
        let owner = clip_conn
            .generate_id()
            .map_err(|_| "Cannot allocate X11 clipboard window.")?;
        clip_conn
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                owner,
                clip_root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                0,
                &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .map_err(|_| "Cannot create X11 clipboard window.")?;
        clip_conn
            .sync()
            .map_err(|_| "Cannot synchronize X11 clipboard window.")?;

        let (clip_tx, clip_rx) = mpsc::channel();
        let clip_thread = thread::Builder::new()
            .name("typeport-x11-clip".into())
            .spawn(move || clipboard_loop(clip_conn, owner, clip_atoms, clip_rx))
            .map_err(|_| "Cannot start X11 clipboard thread.")?;

        Ok(Self {
            conn,
            root,
            atoms,
            owner,
            clip_tx,
            clip_thread: Some(clip_thread),
        })
    }

    fn wake_clipboard(&self) -> Result<()> {
        let msg = ClientMessageEvent::new(32, self.owner, self.atoms.TYPEPORT_WAKE, [0u32; 5]);
        self.conn
            .send_event(false, self.owner, EventMask::NO_EVENT, msg)
            .and_then(|_| self.conn.flush())
            .map_err(|_| Error::ClipboardFailed)
    }

    fn read_u32_prop(&self, win: u32, prop: Atom, ty: AtomEnum) -> Option<u32> {
        let reply = self
            .conn
            .get_property(false, win, prop, ty, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        reply.value32()?.next()
    }

    fn active_window_id(&self) -> Option<u32> {
        if let Some(win) =
            self.read_u32_prop(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)
            && win != NONE
            && win != self.root
        {
            return Some(win);
        }
        let focus = self.conn.get_input_focus().ok()?.reply().ok()?.focus;
        if focus != NONE && focus != 1 && focus != self.root {
            return Some(focus);
        }
        None
    }

    fn resolve_pid(&self, start: u32) -> Option<(u32, u32)> {
        let mut cur = start;
        for _ in 0..16 {
            if let Some(pid) = self.read_u32_prop(cur, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
                && pid != 0
            {
                return Some((cur, pid));
            }
            let tree = self.conn.query_tree(cur).ok()?.reply().ok()?;
            if tree.parent == NONE || tree.parent == self.root || tree.parent == cur {
                break;
            }
            cur = tree.parent;
        }
        None
    }

    pub fn foreground(&mut self) -> Window {
        let Some(win) = self.active_window_id() else {
            return Window::default();
        };
        let Some((client_win, pid)) = self.resolve_pid(win) else {
            return Window::default();
        };
        Window {
            handle: client_win as usize,
            pid,
            app: proc_app(pid),
        }
    }

    fn check(&mut self, to: &Window) -> Result<()> {
        if self.foreground() != *to {
            return Err(Error::TargetChanged);
        }
        let ptr = self
            .conn
            .query_pointer(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or(Error::DispatchFailed)?;
        let held = KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4;
        if (ptr.mask & held) != KeyButMask::default() {
            return Err(Error::Modifiers);
        }
        Ok(())
    }

    fn set_clipboard(&self, j: &Job, text: Vec<u8>) -> Result<u64> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.clip_tx
            .send(ClipCmd::Set { text, reply: tx })
            .map_err(|_| Error::ClipboardFailed)?;
        self.wake_clipboard()?;
        let wait = j.remaining();
        if wait.is_zero() {
            return Err(Error::Timeout);
        }
        match rx.recv_timeout(wait) {
            Ok(Ok(seq)) => Ok(seq),
            Ok(Err(())) => Err(Error::ClipboardFailed),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Error::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::ClipboardFailed),
        }
    }

    fn clipboard_still_owned(&self, j: &Job, seq: u64) -> Result<bool> {
        let owner = self
            .conn
            .get_selection_owner(self.atoms.CLIPBOARD)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or(Error::ClipboardChanged)?
            .owner;
        if owner != self.owner {
            return Ok(false);
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.clip_tx
            .send(ClipCmd::Check { seq, reply: tx })
            .map_err(|_| Error::ClipboardChanged)?;
        self.wake_clipboard().map_err(|_| Error::ClipboardChanged)?;
        let wait = j.remaining();
        if wait.is_zero() {
            return Err(Error::Timeout);
        }
        match rx.recv_timeout(wait) {
            Ok(ok) => Ok(ok),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Error::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::ClipboardChanged),
        }
    }

    fn paste_keycodes(&self) -> Result<(u8, u8)> {
        let setup = self.conn.setup();
        let min = setup.min_keycode;
        let max = setup.max_keycode;
        let count = max.saturating_sub(min).saturating_add(1);
        let reply = self
            .conn
            .get_keyboard_mapping(min, count)
            .ok()
            .and_then(|c| c.reply().ok())
            .ok_or(Error::DispatchFailed)?;
        resolve_paste_keycodes(min, reply.keysyms_per_keycode as usize, &reply.keysyms)
            .ok_or(Error::DispatchFailed)
    }

    fn send_key(&self, kind: u8, keycode: u8) -> std::result::Result<(), ()> {
        self.conn
            .xtest_fake_input(kind, keycode, CURRENT_TIME, NONE, 0, 0, 0)
            .map_err(|_| ())?;
        Ok(())
    }

    pub fn write(&mut self, j: &Job, text: &Text, to: Option<&Window>) -> Result<Action> {
        if j.expired() {
            return Err(Error::Timeout);
        }
        if let Some(w) = to {
            self.check(w)?;
        }
        let normalized = text.0.replace("\r\n", "\n").replace('\r', "\n");
        let seq = self.set_clipboard(j, normalized.into_bytes())?;
        let Some(w) = to else {
            return Ok(Action::ClipboardWritten);
        };
        self.check(w)?;
        if !self.clipboard_still_owned(j, seq)? {
            return Err(Error::ClipboardChanged);
        }
        if j.expired() {
            return Err(Error::Timeout);
        }
        let (ctrl, v) = self.paste_keycodes()?;
        if self.foreground() != *w {
            return Err(Error::TargetChanged);
        }
        if !self.clipboard_still_owned(j, seq)? {
            return Err(Error::ClipboardChanged);
        }
        if j.expired() {
            return Err(Error::Timeout);
        }
        if self.send_key(KEY_PRESS_EVENT, ctrl).is_err() {
            return Err(Error::DispatchFailed);
        }
        if self.send_key(KEY_PRESS_EVENT, v).is_err() {
            let _ = self.send_key(KEY_RELEASE_EVENT, ctrl);
            let _ = self.conn.flush();
            return Err(Error::DispatchFailed);
        }
        let rel_v = self.send_key(KEY_RELEASE_EVENT, v);
        let rel_ctrl = self.send_key(KEY_RELEASE_EVENT, ctrl);
        if rel_v.is_err() || rel_ctrl.is_err() || self.conn.sync().is_err() {
            let _ = self.send_key(KEY_RELEASE_EVENT, v);
            let _ = self.send_key(KEY_RELEASE_EVENT, ctrl);
            let _ = self.conn.flush();
            return Err(Error::DispatchFailed);
        }
        Ok(Action::PasteDispatched)
    }
}

fn proc_app(pid: u32) -> String {
    let Ok(path) = std::fs::read_link(format!("/proc/{pid}/exe")) else {
        return String::new();
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return String::new();
    };
    name.strip_suffix(" (deleted)").unwrap_or(name).into()
}

fn resolve_paste_keycodes(min: u8, per: usize, keysyms: &[u32]) -> Option<(u8, u8)> {
    if per == 0 {
        return None;
    }
    let mut ctrl_l = None;
    let mut ctrl_r = None;
    let mut v_col0 = None;
    let mut v_any = None;
    let mut v_upper = None;
    for (idx, chunk) in keysyms.chunks_exact(per).enumerate() {
        let Ok(offset) = u8::try_from(idx) else {
            break;
        };
        let Some(code) = min.checked_add(offset) else {
            break;
        };
        if ctrl_l.is_none() && chunk.contains(&XK_CONTROL_L) {
            ctrl_l = Some(code);
        }
        if ctrl_r.is_none() && chunk.contains(&XK_CONTROL_R) {
            ctrl_r = Some(code);
        }
        if v_col0.is_none() && chunk[0] == XK_V_LOWER {
            v_col0 = Some(code);
        }
        if v_any.is_none() && chunk.contains(&XK_V_LOWER) {
            v_any = Some(code);
        }
        if v_upper.is_none() && chunk.contains(&XK_V_UPPER) {
            v_upper = Some(code);
        }
    }
    Some((ctrl_l.or(ctrl_r)?, v_col0.or(v_any).or(v_upper)?))
}

#[test]
fn keycode_resolution_prefers_left_control_and_unshifted_v() {
    let syms = [
        XK_CONTROL_R,
        0,
        0,
        XK_V_LOWER,
        XK_CONTROL_L,
        0,
        XK_V_LOWER,
        XK_V_UPPER,
    ];
    assert_eq!(resolve_paste_keycodes(8, 2, &syms), Some((10, 11)));
    assert_eq!(
        resolve_paste_keycodes(8, 2, &[XK_CONTROL_R, 0, 0, XK_V_UPPER]),
        Some((8, 9))
    );
    assert_eq!(resolve_paste_keycodes(8, 2, &[XK_CONTROL_L, 0]), None);
    assert_eq!(resolve_paste_keycodes(8, 0, &syms), None);
}

#[test]
fn xvfb_clipboard_foreground_and_paste() {
    use std::time::{Duration, Instant};
    if std::env::var("TYPEPORT_X11_TEST").as_deref() != Ok("1") {
        return;
    }
    let mut backend = X11::init().unwrap();
    let sample = "日本語🙂\r\nEnglish";
    let (reply, _rx) = tokio::sync::oneshot::channel();
    let job = Job::test_job(Instant::now() + Duration::from_secs(3), reply);

    // 1. Write clipboard and verify readback from an independent X11 client.
    let action = backend.write(&job, &Text(sample.into()), None).unwrap();
    assert!(matches!(action, Action::ClipboardWritten));

    let (reader, screen_num) = RustConnection::connect(None).unwrap();
    let root = reader.setup().roots[screen_num].root;
    let atoms = Atoms::new(&reader).unwrap().reply().unwrap();
    let reader_win = reader.generate_id().unwrap();
    reader
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            reader_win,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )
        .unwrap();
    reader.sync().unwrap();

    let read_target = |target: Atom| -> Vec<u8> {
        let prop = atoms.TYPEPORT_CLIP;
        reader.delete_property(reader_win, prop).unwrap();
        reader
            .convert_selection(reader_win, atoms.CLIPBOARD, target, prop, CURRENT_TIME)
            .unwrap();
        reader.flush().unwrap();
        loop {
            if let Event::SelectionNotify(ev) = reader.wait_for_event().unwrap() {
                assert_ne!(ev.property, NONE);
                let reply = reader
                    .get_property(true, reader_win, prop, AtomEnum::ANY, 0, 65536)
                    .unwrap()
                    .reply()
                    .unwrap();
                return reply.value;
            }
        }
    };

    assert_eq!(
        read_target(atoms.UTF8_STRING),
        "日本語🙂\nEnglish".as_bytes()
    );
    assert_eq!(read_target(atoms.KDE_SECRET), b"secret");

    // 2. Stealing CLIPBOARD triggers SelectionClear detection.
    let seq = backend.set_clipboard(&job, b"owned".to_vec()).unwrap();
    assert!(backend.clipboard_still_owned(&job, seq).unwrap());
    reader
        .set_selection_owner(reader_win, atoms.CLIPBOARD, CURRENT_TIME)
        .unwrap();
    reader.sync().unwrap();
    assert!(!backend.clipboard_still_owned(&job, seq).unwrap());

    // 3. Foreground window resolution with _NET_WM_PID and XTEST paste dispatch.
    let app_win = reader.generate_id().unwrap();
    reader
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            app_win,
            root,
            0,
            0,
            64,
            64,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .unwrap();
    let pid = std::process::id();
    reader
        .change_property32(
            PropMode::REPLACE,
            app_win,
            atoms._NET_WM_PID,
            AtomEnum::CARDINAL,
            &[pid],
        )
        .unwrap();
    reader
        .change_property32(
            PropMode::REPLACE,
            root,
            atoms._NET_ACTIVE_WINDOW,
            AtomEnum::WINDOW,
            &[app_win],
        )
        .unwrap();
    reader.map_window(app_win).unwrap();
    reader.sync().unwrap();

    let fg = backend.foreground();
    assert_eq!(fg.handle, app_win as usize);
    assert_eq!(fg.pid, pid);
    assert!(!fg.app.is_empty());

    let (reply2, _rx2) = tokio::sync::oneshot::channel();
    let paste_job = Job::test_job(Instant::now() + Duration::from_secs(3), reply2);
    let pasted = backend
        .write(&paste_job, &Text("hello".into()), Some(&fg))
        .unwrap();
    assert!(matches!(pasted, Action::PasteDispatched));

    let _ = reader.destroy_window(app_win);
    let _ = reader.destroy_window(reader_win);
    let _ = reader.flush();
}
