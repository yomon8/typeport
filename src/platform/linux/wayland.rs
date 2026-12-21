use crate::input::{Action, Error, Job, Result, Text, Window};
use std::{
    io::{PipeReader, PipeWriter, Read, Write},
    os::fd::{AsRawFd, OwnedFd},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{wl_registry, wl_seat},
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};

const MIME_TYPES: [&str; 4] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "x-kde-passwordManagerHint",
];

enum Cmd {
    Set {
        text: Vec<u8>,
        reply: mpsc::SyncSender<std::result::Result<(), ()>>,
    },
    Stop,
}

enum Manager {
    Ext(ExtDataControlManagerV1),
    Wlr(ZwlrDataControlManagerV1),
}

enum Device {
    Ext(ExtDataControlDeviceV1),
    Wlr(ZwlrDataControlDeviceV1),
}

enum ActiveSource {
    Ext(ExtDataControlSourceV1),
    Wlr(ZwlrDataControlSourceV1),
}

struct State {
    seat: Option<wl_seat::WlSeat>,
    ext_manager: Option<ExtDataControlManagerV1>,
    wlr_manager: Option<ZwlrDataControlManagerV1>,
    finished: bool,
    text: Vec<u8>,
    source: Option<ActiveSource>,
}

fn write_fd_bounded(fd: OwnedFd, data: &[u8]) {
    let raw = fd.as_raw_fd();
    // SAFETY: valid owned file descriptor from Wayland send event.
    unsafe {
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if flags >= 0 {
            let _ = libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut written = 0;
    while written < data.len() {
        let remaining = &data[written..];
        // SAFETY: valid non-blocking pipe fd and slice bounds.
        let n = unsafe { libc::write(raw, remaining.as_ptr().cast(), remaining.len()) };
        if n > 0 {
            written += n as usize;
            continue;
        }
        if n == 0 {
            break;
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if err.kind() != std::io::ErrorKind::WouldBlock {
            break;
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        let mut pfd = libc::pollfd {
            fd: raw,
            events: libc::POLLOUT,
            revents: 0,
        };
        let ms = left.as_millis().min(500) as libc::c_int;
        // SAFETY: valid single pollfd struct.
        let ready = unsafe { libc::poll(&mut pfd, 1, ms) };
        if ready <= 0 || (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
            break;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_seat" if state.seat.is_none() => {
                    state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(name, 1, qh, ()));
                }
                "ext_data_control_manager_v1" if state.ext_manager.is_none() => {
                    state.ext_manager = Some(registry.bind::<ExtDataControlManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
                "zwlr_data_control_manager_v1" if state.wlr_manager.is_none() => {
                    state.wlr_manager = Some(registry.bind::<ZwlrDataControlManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlManagerV1,
        _: <ExtDataControlManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::DataOffer { id } => id.destroy(),
            ext_data_control_device_v1::Event::Finished => state.finished = true,
            _ => {}
        }
    }

    wayland_client::event_created_child!(State, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        _: ext_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlSourceV1, ()> for State {
    fn event(
        state: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                let data = if mime_type == "x-kde-passwordManagerHint" {
                    b"secret".as_slice()
                } else {
                    state.text.as_slice()
                };
                write_fd_bounded(fd, data);
            }
            ext_data_control_source_v1::Event::Cancelled => {
                if matches!(&state.source, Some(ActiveSource::Ext(active)) if active == source) {
                    state.source = None;
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlManagerV1,
        _: <ZwlrDataControlManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_device_v1::Event::DataOffer { id } => id.destroy(),
            zwlr_data_control_device_v1::Event::Finished => state.finished = true,
            _ => {}
        }
    }

    wayland_client::event_created_child!(State, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlOfferV1,
        _: zwlr_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for State {
    fn event(
        state: &mut Self,
        source: &ZwlrDataControlSourceV1,
        event: zwlr_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_data_control_source_v1::Event::Send { mime_type, fd } => {
                let data = if mime_type == "x-kde-passwordManagerHint" {
                    b"secret".as_slice()
                } else {
                    state.text.as_slice()
                };
                write_fd_bounded(fd, data);
            }
            zwlr_data_control_source_v1::Event::Cancelled => {
                if matches!(&state.source, Some(ActiveSource::Wlr(active)) if active == source) {
                    state.source = None;
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

fn set_nonblocking(fd: libc::c_int) {
    // SAFETY: valid file descriptor owned by pipe.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            let _ = libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}

fn drain_pipe(pipe: &mut PipeReader) {
    let mut buf = [0u8; 64];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }
}

fn wayland_loop(
    conn: Connection,
    mut queue: wayland_client::EventQueue<State>,
    mut state: State,
    manager: Manager,
    device: Device,
    rx: mpsc::Receiver<Cmd>,
    mut wake_read: PipeReader,
) {
    let qh = queue.handle();
    let mut stop = false;
    while !stop {
        if queue.dispatch_pending(&mut state).is_err() {
            break;
        }
        while !stop {
            match rx.try_recv() {
                Ok(Cmd::Set { text, reply }) => {
                    if state.finished {
                        let _ = reply.send(Err(()));
                        continue;
                    }
                    if let Some(old) = state.source.take() {
                        match old {
                            ActiveSource::Ext(s) => s.destroy(),
                            ActiveSource::Wlr(s) => s.destroy(),
                        }
                    }
                    state.text = text;
                    match (&manager, &device) {
                        (Manager::Ext(m), Device::Ext(d)) => {
                            let src = m.create_data_source(&qh, ());
                            for mime in MIME_TYPES {
                                src.offer(mime.into());
                            }
                            d.set_selection(Some(&src));
                            state.source = Some(ActiveSource::Ext(src));
                        }
                        (Manager::Wlr(m), Device::Wlr(d)) => {
                            let src = m.create_data_source(&qh, ());
                            for mime in MIME_TYPES {
                                src.offer(mime.into());
                            }
                            d.set_selection(Some(&src));
                            state.source = Some(ActiveSource::Wlr(src));
                        }
                        _ => unreachable!(),
                    }
                    let ok = queue.flush().is_ok();
                    let _ = reply.send(if ok { Ok(()) } else { Err(()) });
                }
                Ok(Cmd::Stop) => {
                    stop = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    stop = true;
                }
            }
        }
        if stop {
            break;
        }
        if queue.flush().is_err() {
            break;
        }
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let mut fds = [
            libc::pollfd {
                fd: guard.connection_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake_read.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: fds array has length 2 and valid descriptors.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            drop(guard);
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if (fds[0].revents & libc::POLLIN) != 0 {
            if let Err(e) = guard.read()
                && !matches!(
                    e,
                    wayland_client::backend::WaylandError::Io(ref io)
                        if io.kind() == std::io::ErrorKind::WouldBlock
                )
            {
                break;
            }
        } else {
            drop(guard);
        }
        if (fds[0].revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
            break;
        }
        if (fds[1].revents & libc::POLLIN) != 0 {
            drain_pipe(&mut wake_read);
        }
    }
    if let Some(old) = state.source.take() {
        match old {
            ActiveSource::Ext(s) => s.destroy(),
            ActiveSource::Wlr(s) => s.destroy(),
        }
    }
    match device {
        Device::Ext(d) => d.destroy(),
        Device::Wlr(d) => d.destroy(),
    }
    match manager {
        Manager::Ext(m) => m.destroy(),
        Manager::Wlr(m) => m.destroy(),
    }
    let _ = conn.flush();
}

pub struct Wayland {
    tx: mpsc::Sender<Cmd>,
    wake: PipeWriter,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Wayland {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
        let _ = self.wake.write(&[1]);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Wayland {
    pub fn init() -> crate::Result<Self> {
        let conn =
            Connection::connect_to_env().map_err(|_| "Cannot connect to Wayland display.")?;
        let display = conn.display();
        let mut queue = conn.new_event_queue::<State>();
        let qh = queue.handle();
        let mut state = State {
            seat: None,
            ext_manager: None,
            wlr_manager: None,
            finished: false,
            text: Vec::new(),
            source: None,
        };
        let _registry = display.get_registry(&qh, ());
        queue
            .roundtrip(&mut state)
            .map_err(|_| "Cannot query Wayland compositor globals.")?;

        let manager = if let Some(ext) = state.ext_manager.take() {
            Manager::Ext(ext)
        } else if let Some(wlr) = state.wlr_manager.take() {
            Manager::Wlr(wlr)
        } else {
            return Err(
                "Wayland compositor does not support data-control clipboard access. Use an X11 session or a compositor supporting ext-data-control / wlr-data-control.",
            );
        };
        let Some(seat) = state.seat.as_ref() else {
            return Err("No Wayland seat available.");
        };
        let device = match &manager {
            Manager::Ext(m) => Device::Ext(m.get_data_device(seat, &qh, ())),
            Manager::Wlr(m) => Device::Wlr(m.get_data_device(seat, &qh, ())),
        };
        queue
            .roundtrip(&mut state)
            .map_err(|_| "Cannot initialize Wayland clipboard device.")?;
        if state.finished {
            return Err("Wayland compositor rejected data-control clipboard access.");
        }

        let (wake_read, wake_write) =
            std::io::pipe().map_err(|_| "Cannot create Wayland wakeup pipe.")?;
        set_nonblocking(wake_read.as_raw_fd());
        set_nonblocking(wake_write.as_raw_fd());

        let (tx, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("typeport-wayland-clip".into())
            .spawn(move || wayland_loop(conn, queue, state, manager, device, rx, wake_read))
            .map_err(|_| "Cannot start Wayland clipboard thread.")?;

        Ok(Self {
            tx,
            wake: wake_write,
            thread: Some(thread),
        })
    }

    pub fn write(&mut self, j: &Job, text: &Text, to: Option<&Window>) -> Result<Action> {
        if j.expired() {
            return Err(Error::Timeout);
        }
        if to.is_some() {
            return Err(Error::TargetChanged);
        }
        let normalized = text.0.replace("\r\n", "\n").replace('\r', "\n");
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(Cmd::Set {
                text: normalized.into_bytes(),
                reply: reply_tx,
            })
            .map_err(|_| Error::ClipboardFailed)?;
        let _ = self.wake.write(&[1]);
        let wait = j.remaining();
        if wait.is_zero() {
            return Err(Error::Timeout);
        }
        match reply_rx.recv_timeout(wait) {
            Ok(Ok(())) => Ok(Action::ClipboardWritten),
            Ok(Err(())) => Err(Error::ClipboardFailed),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(Error::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(Error::ClipboardFailed),
        }
    }
}
