use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("OS randomness unavailable");
    b
}
pub fn save(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or("storage")?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir).map_err(|_| "storage")?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| "storage")?;
    file.write_all(data).map_err(|_| "storage")?;
    file.persist(path).map_err(|_| "storage")?;
    Ok(())
}
pub struct Device {
    path: PathBuf,
    pub code: Option<String>,
    expires: Instant,
    left: u8,
}
fn digest(origin: &str, token: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update(origin)
        .chain_update([0])
        .chain_update(token)
        .finalize()
        .into()
}
impl Device {
    pub fn open(path: PathBuf, pair: bool) -> Result<Self> {
        let code = if pair || !path.try_exists().map_err(|_| "storage")? {
            loop {
                let n = u32::from_le_bytes(random()) & 0xfffff;
                if n < 1000000 {
                    break Some(format!("{n:06}"));
                }
            }
        } else {
            None
        };
        Ok(Self {
            path,
            code,
            expires: Instant::now() + Duration::from_secs(300),
            left: 5,
        })
    }
    pub fn pair(&mut self, origin: &str, code: &str) -> Result<String> {
        if self.left == 0 || Instant::now() >= self.expires {
            return Err("pair_failed");
        }
        self.left -= 1;
        if !self
            .code
            .as_ref()
            .is_some_and(|c| bool::from(c.as_bytes().ct_eq(code.as_bytes())))
        {
            return Err("pair_failed");
        }
        self.code = None;
        let token = hex::encode(random::<32>());
        save(&self.path, &digest(origin, &token))?;
        Ok(token)
    }
    pub fn check(&self, origin: &str, token: &str) -> bool {
        !token.is_empty()
            && fs::read(&self.path).is_ok_and(|b| bool::from(b.ct_eq(&digest(origin, token))))
    }
}
#[test]
fn rotation() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("device");
    let mut d = Device::open(p.clone(), false).unwrap();
    let c = d.code.clone().unwrap();
    let t = d.pair("a", &c).unwrap();
    assert!(d.check("a", &t) && !d.check("b", &t));
    assert!(d.pair("a", &c).is_err());
    let mut d = Device::open(p.clone(), true).unwrap();
    for _ in 0..5 {
        assert!(d.pair("a", "").is_err())
    }
    assert!(d.pair("a", &d.code.clone().unwrap()).is_err());
    assert!(d.check("a", &t));
    let mut d = Device::open(p, true).unwrap();
    d.pair("a", &d.code.clone().unwrap()).unwrap();
    assert!(!d.check("a", &t));
}

#[test]
fn expiry_leading_zero_and_revocation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device");
    let mut d = Device::open(path.clone(), false).unwrap();
    d.code = Some("012345".into());
    assert!(d.pair("a", "12345").is_err());
    let token = d.pair("a", "012345").unwrap();
    let mut d = Device::open(path.clone(), true).unwrap();
    d.expires = Instant::now();
    assert!(d.pair("a", &d.code.clone().unwrap()).is_err());
    assert!(d.check("a", &token));
    fs::remove_file(path).unwrap();
    assert!(!d.check("a", &token));
}
