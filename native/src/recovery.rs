//! A separate lock remains open while an editor owns a recovery file.
use std::{
    fs::{self, File},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
pub struct Draft {
    path: PathBuf,
    lock: File,
}
fn root() -> io::Result<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
        .join("WarraqNative")
        .join("Recovery");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
impl Draft {
    fn acquire(path: PathBuf) -> io::Result<Self> {
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(path.with_extension("lock"))?;
        Ok(Self { path, lock })
    }
    pub fn new(suffix: &str) -> io::Result<Self> {
        let tmp = tempfile::Builder::new()
            .prefix("draft-")
            .tempfile_in(root()?)?;
        Self::acquire(tmp.path().with_extension(suffix))
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn store(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > crate::document::LIMIT {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        if crate::document::read(&self.path).is_ok_and(|old| old == bytes) {
            return Ok(());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&self.path)?;
        Ok(())
    }
    pub fn discard(self) {
        let _ = fs::remove_file(&self.path);
        drop(self.lock);
        let _ = fs::remove_file(self.path.with_extension("lock"));
    }
}
pub fn available() -> io::Result<Vec<Draft>> {
    Ok(fs::read_dir(root()?)?
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            matches!(
                crate::ext(p).as_str(),
                "txt" | "csv" | "tsv" | "rtf" | "minbar"
            ) && p.is_file()
                && !p.is_symlink()
        })
        .filter_map(|p| Draft::acquire(p).ok())
        .take(32)
        .collect())
}
#[test]
fn exclusive_recovery() {
    let root = tempfile::tempdir().unwrap();
    let p = root.path().join("draft.txt");
    let x = Draft::acquire(p.clone()).unwrap();
    x.store(b"edited").unwrap();
    assert!(Draft::acquire(p.clone()).is_err());
    drop(x);
    let recovered = Draft::acquire(p.clone()).unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"edited");
    recovered.discard();
    assert!(!p.exists());
}
