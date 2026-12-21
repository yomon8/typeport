use crate::{auth, platform::MODE, server};
use p256::{
    ecdsa::{DerSignature, SigningKey},
    pkcs8::{DecodePrivateKey, EncodePrivateKey},
};
use std::{
    net::{IpAddr, Ipv4Addr},
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};
use x509_cert::{
    Certificate,
    builder::{Builder, CertificateBuilder, Profile},
    der::{Decode, Encode},
    ext::pkix::{SubjectAltName, name::GeneralName},
    spki::SubjectPublicKeyInfoOwned,
};
type Fallible<T> = Result<T, Box<dyn std::error::Error>>;
struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
}
fn identity(dir: &Path, ip: Ipv4Addr) -> Fallible<Identity> {
    let path = dir.join(format!("{MODE}-{ip}.pem"));
    let san = SubjectAltName(vec![GeneralName::from(IpAddr::V4(ip))]);
    let now = SystemTime::now();
    if path.try_exists()? {
        let blocks = pem::parse_many(std::fs::read(&path)?)?;
        let [c, k] = blocks.as_slice() else {
            return Err("invalid PEM".into());
        };
        if c.tag() != "CERTIFICATE" || k.tag() != "PRIVATE KEY" {
            return Err("invalid PEM".into());
        }
        let leaf = Certificate::from_der(c.contents())?.tbs_certificate;
        let key = SigningKey::from_pkcs8_der(k.contents())?;
        if leaf.get::<SubjectAltName>()?.map(|v| v.1).as_ref() != Some(&san)
            || leaf.subject_public_key_info
                != SubjectPublicKeyInfoOwned::from_key(*key.verifying_key())?
            || now < leaf.validity.not_before.to_system_time()
        {
            return Err("invalid identity".into());
        }
        if now < leaf.validity.not_after.to_system_time() {
            return Ok(Identity {
                cert: c.contents().into(),
                key: k.contents().into(),
            });
        }
    }
    let key = SigningKey::random(&mut rand_core::OsRng);
    let subject: x509_cert::name::Name = "CN=Typeport".parse()?;
    let mut b = CertificateBuilder::new(
        Profile::Leaf {
            issuer: subject.clone(),
            enable_key_agreement: false,
            enable_key_encipherment: false,
        },
        x509_cert::serial_number::SerialNumber::new(&auth::random::<16>())?,
        x509_cert::time::Validity {
            not_before: (now - Duration::from_secs(300)).try_into()?,
            not_after: (now + Duration::from_secs(365 * 86400)).try_into()?,
        },
        subject,
        SubjectPublicKeyInfoOwned::from_key(*key.verifying_key())?,
        &key,
    )?;
    b.add_extension(&san)?;
    b.add_extension(&x509_cert::ext::pkix::ExtendedKeyUsage(vec![
        "1.3.6.1.5.5.7.3.1".parse()?,
    ]))?;
    let cert = b.build::<DerSignature>()?.to_der()?;
    let key = key.to_pkcs8_der()?.as_bytes().to_vec();
    auth::save(
        &path,
        pem::encode_many(&[
            pem::Pem::new("CERTIFICATE", cert.clone()),
            pem::Pem::new("PRIVATE KEY", key.clone()),
        ])
        .as_bytes(),
    )?;
    Ok(Identity { cert, key })
}
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Config;
#[cfg(unix)]
type Config = rustls::ServerConfig;
pub struct Endpoint {
    pub mask: Ipv4Addr,
    pub origin: String,
    pub config: Option<Arc<Config>>,
}
pub fn prepare(dir: &Path, ip: Ipv4Addr) -> Fallible<(Arc<Config>, String)> {
    use sha2::{Digest, Sha256};
    let id = identity(dir, ip)?;
    let fingerprint = hex::encode_upper(Sha256::digest(&id.cert));
    #[cfg(unix)]
    let cfg = Config::builder_with_provider(Arc::new(rustls_pure::provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(
            vec![id.cert.into()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(id.key).into(),
        )?;
    #[cfg(windows)]
    let cfg = Config::new(id)?;
    Ok((Arc::new(cfg), fingerprint))
}
pub async fn connect(socket: tokio::net::TcpStream, state: server::State, ep: Arc<Endpoint>) {
    let origin = ep.origin.clone();
    let Some(cfg) = ep.config.clone() else {
        return server::serve(socket, state, origin).await;
    };
    #[cfg(unix)]
    if let Ok(Ok(io)) = tokio::time::timeout(
        Duration::from_secs(5),
        tokio_rustls::TlsAcceptor::from(cfg).accept(socket),
    )
    .await
    {
        server::serve(io, state, origin).await
    }
    #[cfg(windows)]
    windows::connect(socket, state, origin, cfg).await;
}
#[test]
fn reuse() {
    let d = tempfile::tempdir().unwrap();
    let ip = Ipv4Addr::LOCALHOST;
    let a = prepare(d.path(), ip).unwrap();
    assert_eq!(a.1, prepare(d.path(), ip).unwrap().1);
    std::fs::write(d.path().join(format!("{MODE}-{ip}.pem")), b"broken").unwrap();
    assert!(prepare(d.path(), ip).is_err());
}
