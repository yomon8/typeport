use super::*;
use axum::body::{Body, to_bytes};
use hyper::Request;
use hyper_util::rt::TokioIo;
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{net::TcpStream, sync::Notify};
use tokio_rustls::TlsConnector;

const ERR: &str = "GitHub request failed or exceeded its limit.";

fn tls_connector() -> Result<TlsConnector> {
    let mut roots = RootCertStore::empty();
    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = roots.add(cert);
    }
    if roots.is_empty() {
        return Err("System CA certificates unavailable.");
    }
    let config = ClientConfig::builder_with_provider(Arc::new(rustls_pure::provider()))
        .with_safe_default_protocol_versions()
        .map_err(|_| ERR)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

async fn run_cancellable<T>(
    interrupted: &AtomicBool,
    notify: &Notify,
    deadline: Instant,
    fut: impl std::future::Future<Output = T>,
) -> Result<T> {
    if interrupted.load(Ordering::Relaxed) || Instant::now() >= deadline {
        return Err(ERR);
    }
    tokio::select! {
        biased;
        _ = notify.notified() => Err(ERR),
        _ = tokio::time::sleep_until(deadline.into()) => Err(ERR),
        out = fut => {
            if interrupted.load(Ordering::Relaxed) {
                Err(ERR)
            } else {
                Ok(out)
            }
        }
    }
}

async fn get_async(
    tls: &TlsConnector,
    url: &str,
    max: usize,
    end: Instant,
    interrupted: &AtomicBool,
    notify: &Notify,
) -> Result<Vec<u8>> {
    let mut url = url.to_string();
    for _ in 0..5 {
        if interrupted.load(Ordering::Relaxed) || Instant::now() >= end {
            return Err(ERR);
        }
        let u = url.parse::<hyper::Uri>().map_err(|_| ERR)?;
        if u.scheme_str() != Some("https") {
            return Err(ERR);
        }
        let host = u.host().ok_or(ERR)?.to_string();
        let pq = u.path_and_query().map_or("/", |p| p.as_str()).to_string();
        let step_deadline = end.min(Instant::now() + Duration::from_secs(15));
        let tcp = run_cancellable(
            interrupted,
            notify,
            step_deadline,
            TcpStream::connect((host.as_str(), 443)),
        )
        .await?
        .map_err(|_| ERR)?;
        let server_name = ServerName::try_from(host.clone()).map_err(|_| ERR)?;
        let stream = run_cancellable(
            interrupted,
            notify,
            step_deadline,
            tls.connect(server_name, tcp),
        )
        .await?
        .map_err(|_| ERR)?;
        let (mut sender, conn) = run_cancellable(
            interrupted,
            notify,
            step_deadline,
            hyper::client::conn::http1::handshake(TokioIo::new(stream)),
        )
        .await?
        .map_err(|_| ERR)?;
        let driver = tokio::spawn(async move {
            let _ = conn.await;
        });
        let req = Request::builder()
            .method("GET")
            .uri(&pq)
            .header("host", &host)
            .header("user-agent", "typeport")
            .header("connection", "close")
            .body(Body::empty())
            .map_err(|_| ERR)?;
        let resp = run_cancellable(interrupted, notify, step_deadline, sender.send_request(req))
            .await?
            .map_err(|_| ERR)?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or(ERR)?;
            if !redirect(loc) {
                driver.abort();
                return Err(ERR);
            }
            url = loc.to_string();
            driver.abort();
            continue;
        }
        if status != 200 {
            driver.abort();
            return Err(ERR);
        }
        let body = run_cancellable(
            interrupted,
            notify,
            end,
            to_bytes(Body::new(resp.into_body()), max),
        )
        .await?
        .map_err(|_| ERR)?;
        driver.abort();
        return Ok(body.to_vec());
    }
    Err(ERR)
}

pub fn run() -> Result<()> {
    if !stable(crate::VERSION) {
        return Err("Install a stable Typeport release manually before using --update.");
    }
    let path = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|_| "Cannot locate executable.")?;
    let tls = tls_connector()?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| ERR)?;
    let interrupted = Arc::new(AtomicBool::new(false));
    let notify = Arc::new(Notify::new());
    {
        let interrupted = interrupted.clone();
        let notify = notify.clone();
        rt.spawn(async move {
            use tokio::signal::unix::{SignalKind, signal};
            let mut term = signal(SignalKind::terminate()).ok();
            let term_fut = async {
                if let Some(s) = term.as_mut() {
                    let _ = s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            };
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term_fut => {}
            }
            interrupted.store(true, Ordering::Relaxed);
            notify.notify_waiters();
        });
    }
    let end = Instant::now() + Duration::from_secs(300);
    install(
        &path,
        |u, m| rt.block_on(get_async(&tls, u, m, end, &interrupted, &notify)),
        |p| {
            let v = probe_version(p)?;
            if interrupted.load(Ordering::Relaxed) || Instant::now() >= end {
                return Err(ERR);
            }
            Ok(v)
        },
    )
}
