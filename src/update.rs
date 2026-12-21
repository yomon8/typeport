// Adapted from Markport (MIT).
use crate::Result;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
#[cfg(all(windows, not(feature = "mock")))]
mod windows;
#[cfg(all(windows, not(feature = "mock")))]
pub use windows::run;
fn stable(v: &str) -> bool {
    let Some(v) = v.strip_prefix('v') else {
        return false;
    };
    v.split('.').count() == 3
        && v.split('.').all(|n| {
            !n.is_empty()
                && (n == "0" || !n.starts_with('0'))
                && n.bytes().all(|c| c.is_ascii_digit())
        })
}
fn newer(a: &str, b: &str) -> bool {
    fn parts(v: &str) -> impl Iterator<Item = (usize, &str)> {
        v[1..].split('.').map(|n| (n.len(), n))
    }
    parts(a).gt(parts(b))
}
#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
}
impl Release {
    fn matches(&self, name: &str, digest: &str) -> bool {
        let mut it = self.assets.iter().filter(|a| a.name == name);
        it.next()
            .is_some_and(|a| a.digest.as_deref() == Some(&format!("sha256:{digest}")))
            && it.next().is_none()
    }
}
fn redirect(url: &str) -> bool {
    url.starts_with("https://release-assets.githubusercontent.com/")
        || url.starts_with("https://objects.githubusercontent.com/")
}
fn hash(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
fn replace(target: &Path, stage: tempfile::TempDir, binary: &Path) -> Result<()> {
    let backup = stage.path().join("previous.exe");
    fs::rename(target, &backup).map_err(|_| "Cannot move installed executable.")?;
    if fs::rename(binary, target).is_err() {
        if fs::rename(&backup, target).is_err() {
            let _ = stage.keep();
            eprintln!("Restore {} manually.", backup.display());
            return Err("Rollback failed.");
        }
        return Err("Installation failed. Previous executable restored.");
    }
    if fs::remove_file(&backup).is_err() {
        let _ = stage.keep();
        println!(
            "After previous instances exit, remove {}.",
            backup.display()
        )
    }
    Ok(())
}
fn install(
    path: &Path,
    mut get: impl FnMut(&str, usize) -> Result<Vec<u8>>,
    version: impl Fn(&Path) -> Result<String>,
) -> Result<()> {
    let err = "Cannot verify installation.";
    let dir = path.parent().ok_or(err)?;
    let id = same_file::Handle::from_path(path).map_err(|_| err)?;
    let lock = dir.join(format!(
        ".{}.update.lock",
        path.file_name().ok_or(err)?.to_string_lossy()
    ));
    if lock.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err(err);
    }
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock)
        .map_err(|_| err)?;
    lock.try_lock().map_err(|_| "Cannot lock installation.")?;
    let current = version(path)?;
    if !stable(&current) {
        return Err(err);
    }
    let r: Release = serde_json::from_slice(&get(
        "https://api.github.com/repos/yomon8/typeport/releases/latest",
        2 << 20,
    )?)
    .map_err(|_| "Invalid release.")?;
    let v = &r.tag_name;
    if r.draft || r.prerelease || !stable(v) {
        return Err("Invalid stable release.");
    }
    if !newer(v, &current) {
        println!("No newer stable version available.");
        return Ok(());
    }
    let bin = format!("typeport_{v}_windows_amd64.exe");
    let manifest = format!("checksums_{v}.txt");
    let url = format!("https://github.com/yomon8/typeport/releases/download/{v}/");
    let m = get(&format!("{url}{manifest}"), 64 << 10)?;
    let bad = "Release checksum mismatch.";
    let fields: Vec<_> = std::str::from_utf8(&m)
        .map_err(|_| bad)?
        .split_whitespace()
        .collect();
    if fields.len() != 2
        || fields[1] != bin
        || fields[0].len() != 64
        || !r.matches(&manifest, &hash(&m))
        || !r.matches(&bin, fields[0])
    {
        return Err(bad);
    }
    let bytes = get(&format!("{url}{bin}"), 64 << 20)?;
    if bytes.is_empty() || hash(&bytes) != fields[0] {
        return Err(bad);
    }
    let stage = tempfile::Builder::new()
        .prefix(".typeport-update-")
        .tempdir_in(dir)
        .map_err(|_| err)?;
    let staged = stage.path().join(bin);
    {
        use std::io::Write;
        let mut f = fs::File::create_new(&staged).map_err(|_| err)?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| err)?;
    }
    if version(&staged)? != *v
        || !path.symlink_metadata().is_ok_and(|m| m.is_file())
        || same_file::Handle::from_path(path).map_err(|_| err)? != id
    {
        return Err(err);
    }
    drop(id);
    replace(path, stage, &staged)?;
    println!("Updated Typeport from {current} to {v}. Restart Typeport.");
    Ok(())
}
#[test]
fn update_fixture() {
    assert!(!stable("v01.0.0") && !stable("v1.0.0-rc.1") && newer("v10.0.0", "v9.9.9"));
    assert!(
        !redirect("https://github.com/") && redirect("https://objects.githubusercontent.com/a")
    );
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("typeport.exe");
    fs::write(&p, "old").unwrap();
    let bin = "typeport_v1.0.0_windows_amd64.exe";
    let m = format!("{}  {bin}", hash(b"new"));
    let json = serde_json::json!({
        "tag_name":"v1.0.0", "draft":false, "prerelease":false,
        "assets":[
            {"name":bin,"digest":format!("sha256:{}",hash(b"new"))},
            {"name":"checksums_v1.0.0.txt","digest":format!("sha256:{}",hash(m.as_bytes()))}
        ]
    })
    .to_string();
    for data in ["bad", "new"] {
        let r = install(
            &p,
            |url, _| {
                Ok(if url.ends_with("latest") {
                    json.as_bytes()
                } else if url.ends_with(".txt") {
                    m.as_bytes()
                } else {
                    data.as_bytes()
                }
                .to_vec())
            },
            |f| Ok(if f == p { "v0.1.0" } else { "v1.0.0" }.into()),
        );
        assert_eq!(r.is_ok(), data == "new");
        assert_eq!(
            fs::read_to_string(&p).unwrap(),
            if r.is_ok() { "new" } else { "old" }
        );
    }
    assert!(
        replace(
            &p,
            tempfile::tempdir_in(d.path()).unwrap(),
            Path::new("missing.exe")
        )
        .is_err()
    );
    assert_eq!(fs::read(&p).unwrap(), b"new")
}

#[test]
fn stable_gate_and_lock_precede_network() {
    let d = tempfile::tempdir().unwrap();
    let target = d.path().join("typeport.exe");
    fs::write(&target, b"original").unwrap();
    for version in ["dev", "v1.0.0-rc.1", "v1.0.0+build", "v1.0.01"] {
        assert!(
            install(
                &target,
                |_, _| panic!("unexpected request"),
                |_| Ok(version.into())
            )
            .is_err()
        );
    }
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(d.path().join(".typeport.exe.update.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert!(
        install(
            &target,
            |_, _| panic!("unexpected request"),
            |_| panic!("unexpected version probe")
        )
        .is_err()
    );
}

#[test]
fn untrusted_release_never_stages() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("typeport.exe");
    fs::write(&p, "old").unwrap();
    for (draft, pre, version) in [
        (true, false, "v2.0.0"),
        (false, true, "v2.0.0"),
        (false, false, "v2.0.0-beta"),
        (false, false, "v1.0.0"),
    ] {
        let release =
            serde_json::json!({"tag_name":version,"draft":draft,"prerelease":pre,"assets":[]});
        let outcome = install(
            &p,
            |url, _| {
                assert!(url.ends_with("/latest"));
                Ok(release.to_string().into_bytes())
            },
            |f| {
                assert_eq!(f, p);
                Ok("v1.0.0".into())
            },
        );
        assert_eq!(outcome.is_ok(), version == "v1.0.0");
        assert_eq!(fs::read(&p).unwrap(), b"old");
    }
}
