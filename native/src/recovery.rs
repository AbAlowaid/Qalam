//! Unsaved work. An open lock file marks a draft as owned by a running window.
use crate::document;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Info {
    pub name: String,
    pub path: Option<PathBuf>,
    /// Seconds since 1970.
    pub when: u64,
}
pub struct Draft {
    path: PathBuf,
    lock: Option<File>,
}
fn root() -> io::Result<PathBuf> {
    let dir = crate::settings::home()?.join("Recovery");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
fn side(p: &Path, e: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(e);
    s.into()
}
impl Draft {
    fn acquire(path: PathBuf) -> io::Result<Self> {
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(side(&path, ".lock"))?;
        Ok(Self {
            path,
            lock: Some(lock),
        })
    }
    pub fn new(ext: &str) -> io::Result<Self> {
        let tmp = tempfile::Builder::new()
            .prefix("draft-")
            .rand_bytes(12)
            .tempfile_in(root()?)?;
        let name = side(tmp.path(), &format!(".{ext}"));
        Self::acquire(name)
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn info(&self) -> Info {
        document::read(&side(&self.path, ".info"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| Info {
                // Drafts from the 0.2 preview have no description.
                name: String::new(),
                path: None,
                when: fs::metadata(&self.path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
            })
    }
    pub fn discard(mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(side(&self.path, ".info"));
        self.lock = None;
        let _ = fs::remove_file(side(&self.path, ".lock"));
    }
}
/// Runs on a worker while the window keeps the lock.
pub fn store(path: &Path, bytes: &[u8], info: &Info) -> io::Result<()> {
    document::replace(&side(path, ".info"), &serde_json::to_vec(info)?)?;
    document::replace(path, bytes)
}
/// Drafts left by a crash that no window owns.
pub fn available(known: impl Fn(&Path) -> bool) -> Vec<Draft> {
    let Ok(list) = root().and_then(fs::read_dir) else {
        return vec![];
    };
    list.flatten()
        .map(|f| f.path())
        .filter(|p| {
            !p.extension()
                .is_some_and(|e| e == "lock" || e == "info" || e == "tmp")
                && known(p)
                && p.symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.len() > 0)
        })
        .filter_map(|p| Draft::acquire(p).ok())
        .take(64)
        .collect()
}
#[test]
fn exclusive_recovery() {
    let root = tempfile::tempdir().unwrap();
    let p = root.path().join("draft-1.txt");
    let x = Draft::acquire(p.clone()).unwrap();
    let info = Info {
        name: "نص".into(),
        ..Default::default()
    };
    store(&p, b"edited", &info).unwrap();
    assert!(Draft::acquire(p.clone()).is_err());
    drop(x);
    let r = Draft::acquire(p.clone()).unwrap();
    assert_eq!(r.info().name, "نص");
    assert_eq!(fs::read(&p).unwrap(), b"edited");
    r.discard();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
