use super::*;
use std::sync::Once;

pub struct Config {
    server: Arc<rustls::ServerConfig>,
    certificate_warning: Once,
}

impl Config {
    pub(super) fn new(id: Identity) -> Fallible<Self> {
        let server = rustls::ServerConfig::builder_with_provider(Arc::new(rustls_pure::provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_no_client_auth()
            .with_single_cert(
                vec![id.cert.into()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(id.key).into(),
            )?;
        Ok(Self {
            server: Arc::new(server),
            certificate_warning: Once::new(),
        })
    }
}

pub async fn connect(
    socket: tokio::net::TcpStream,
    state: server::State,
    origin: String,
    cfg: Arc<Config>,
) {
    match tokio::time::timeout(
        Duration::from_secs(5),
        tokio_rustls::TlsAcceptor::from(cfg.server.clone()).accept(socket),
    )
    .await
    {
        Ok(Ok(io)) => server::serve(io, state, origin).await,
        Ok(Err(e)) => {
            let rejected = e
                .get_ref()
                .and_then(|err| err.downcast_ref::<rustls::Error>())
                .is_some_and(|err| {
                    matches!(
                        err,
                        rustls::Error::AlertReceived(
                            rustls::AlertDescription::CertificateUnknown
                                | rustls::AlertDescription::BadCertificate
                        )
                    )
                });
            if rejected {
                cfg.certificate_warning.call_once(|| {
                    eprintln!("A client rejected the certificate for {origin}. Verify the SHA-256 fingerprint on the PC and phone. Further identical warnings for this address are suppressed until restart.");
                });
            } else {
                eprintln!("TLS handshake failed.");
            }
        }
        Err(_) => eprintln!("TLS handshake timed out."),
    }
}
