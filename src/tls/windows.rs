use super::*;
use schannel::{
    cert_context::CertContext,
    schannel_cred::{Direction, Protocol, SchannelCred},
    tls_stream::{Builder, HandshakeError, TlsStream},
};
use std::{
    future::poll_fn,
    io::{self, Read, Write},
    pin::Pin,
    task::{Context, Poll, Waker},
};
use windows_sys::Win32::Security::Cryptography::*;
pub struct Config {
    cred: SchannelCred,
    _key: Key,
    certificate_warning: std::sync::Once,
}
struct Key(usize);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the temporary CNG container belongs only to this endpoint.
        unsafe {
            if NCryptDeleteKey(self.0, 0) != 0 {
                NCryptFreeObject(self.0);
            }
        }
    }
}
impl Config {
    pub(super) fn new(id: Identity) -> Fallible<Self> {
        let mut provider = 0;
        let name = format!("typeport-{}", hex::encode(auth::random::<16>()));
        let mut wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        let mut buf = BCryptBuffer {
            cbBuffer: (wide.len() * 2) as u32,
            BufferType: NCRYPTBUFFER_PKCS_KEY_NAME,
            pvBuffer: wide.as_mut_ptr().cast(),
        };
        let params = BCryptBufferDesc {
            ulVersion: 0,
            cBuffers: 1,
            pBuffers: &mut buf,
        };
        let mut handle = 0;
        // SAFETY: the name, descriptor and PKCS8 bytes outlive the synchronous import.
        unsafe {
            if NCryptOpenStorageProvider(&mut provider, MS_KEY_STORAGE_PROVIDER, 0) != 0 {
                return Err("CNG unavailable".into());
            }
            let status = NCryptImportKey(
                provider,
                0,
                NCRYPT_PKCS8_PRIVATE_KEY_BLOB,
                &params,
                &mut handle,
                id.key.as_ptr(),
                id.key.len() as u32,
                0,
            );
            NCryptFreeObject(provider);
            if status != 0 {
                return Err("Cannot import key".into());
            }
        }
        let key = Key(handle);
        let cert = CertContext::new(&id.cert)?;
        cert.set_key_prov_info()
            .container(&name)
            .provider("Microsoft Software Key Storage Provider")
            .silent(true)
            .set()?;
        let cred = SchannelCred::builder()
            .enabled_protocols(&[Protocol::Tls13])
            .cert(cert)
            .acquire(Direction::Inbound)?;
        Ok(Self {
            cred,
            _key: key,
            certificate_warning: std::sync::Once::new(),
        })
    }
}

// Schannel accepts a synchronous Read + Write stream and preserves its TLS
// state on WouldBlock. Poll the socket with the current task's waker so a
// speculative HTTP read never prevents a ready response from being sent.
struct Socket {
    tcp: tokio::net::TcpStream,
    waker: Waker,
}

fn sync_result<T>(poll: Poll<io::Result<T>>) -> io::Result<T> {
    match poll {
        Poll::Ready(r) => r,
        Poll::Pending => Err(io::ErrorKind::WouldBlock.into()),
    }
}

impl Read for Socket {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        use tokio::io::{AsyncRead, ReadBuf};
        let mut buf = ReadBuf::new(dst);
        let mut cx = Context::from_waker(&self.waker);
        sync_result(Pin::new(&mut self.tcp).poll_read(&mut cx, &mut buf))?;
        Ok(buf.filled().len())
    }
}

impl Write for Socket {
    fn write(&mut self, src: &[u8]) -> io::Result<usize> {
        use tokio::io::AsyncWrite;
        let mut cx = Context::from_waker(&self.waker);
        sync_result(Pin::new(&mut self.tcp).poll_write(&mut cx, src))
    }

    fn flush(&mut self) -> io::Result<()> {
        // Tokio TCP has no userspace write buffer.
        Ok(())
    }
}

struct Stream(TlsStream<Socket>);

impl Stream {
    fn poll_io<T>(
        &mut self,
        cx: &Context<'_>,
        op: impl FnOnce(&mut TlsStream<Socket>) -> io::Result<T>,
    ) -> Poll<io::Result<T>> {
        self.0.get_mut().waker.clone_from(cx.waker());
        match op(&mut self.0) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Poll::Pending,
            result => Poll::Ready(result),
        }
    }
}

impl tokio::io::AsyncRead for Stream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        self.poll_io(cx, |tls| {
            let n = tls.read(buf.initialize_unfilled())?;
            buf.advance(n);
            Ok(())
        })
    }
}

impl tokio::io::AsyncWrite for Stream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.poll_io(cx, |tls| tls.write(buf))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_io(cx, Write::flush)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_io(cx, TlsStream::shutdown)
    }
}

async fn accept(tcp: tokio::net::TcpStream, cfg: &Config) -> io::Result<Stream> {
    let mut socket = Some(tcp);
    let mut handshake: Option<schannel::tls_stream::MidHandshakeTlsStream<Socket>> = None;
    poll_fn(|cx| {
        let result = if let Some(mut pending) = handshake.take() {
            pending.get_mut().waker.clone_from(cx.waker());
            pending.handshake()
        } else {
            let io = Socket {
                tcp: socket.take().expect("initial handshake"),
                waker: cx.waker().clone(),
            };
            Builder::new().accept(cfg.cred.clone(), io)
        };
        match result {
            Ok(io) => Poll::Ready(Ok(Stream(io))),
            Err(HandshakeError::Failure(e)) => Poll::Ready(Err(e)),
            Err(HandshakeError::Interrupted(next)) => {
                handshake = Some(next);
                Poll::Pending
            }
        }
    })
    .await
}

pub async fn connect(
    socket: tokio::net::TcpStream,
    state: server::State,
    origin: String,
    cfg: Arc<Config>,
) {
    match tokio::time::timeout(Duration::from_secs(5), accept(socket, &cfg)).await {
        Ok(Ok(io)) => server::serve(io, state, origin).await,
        Ok(Err(e))
            if e.raw_os_error() == Some(windows_sys::Win32::Foundation::SEC_E_CERT_UNKNOWN) =>
        {
            // Each address has its own certificate. A failed connection is
            // still dropped, even when the warning has already been shown.
            cfg.certificate_warning.call_once(|| {
                eprintln!("A client rejected the certificate for {origin} (0x80090327). Verify the SHA-256 fingerprint on the PC and phone. Further identical warnings for this address are suppressed until restart.");
            });
        }
        Ok(Err(e)) => {
            if let Some(code) = e.raw_os_error() {
                eprintln!("TLS handshake failed (0x{code:08X}).");
            } else {
                eprintln!("TLS handshake failed.");
            }
        }
        Err(_) => eprintln!("TLS handshake timed out."),
    }
}
