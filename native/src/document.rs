//! Reading and conflict-checked atomic saves.
use std::{
    fs::File,
    hash::Hasher,
    io::{self, Read, Write},
    path::Path,
};
/// Larger files are refused instead of exhausting memory.
pub const LIMIT: u64 = 1 << 30;
/// Identifies file contents, to notice changes made by other programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    hash: u64,
}
pub fn stamp(bytes: &[u8]) -> Stamp {
    let mut h = std::hash::DefaultHasher::new();
    h.write(bytes);
    Stamp {
        len: bytes.len() as u64,
        hash: h.finish(),
    }
}
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let f = File::open(path)?;
    let n = f.metadata()?.len();
    if n > LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut bytes = Vec::with_capacity(n as usize + 1);
    f.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(bytes)
}
fn temporary(path: &Path, bytes: &[u8]) -> io::Result<tempfile::TempPath> {
    let mut tmp = tempfile::Builder::new()
        .prefix(".warraq-")
        .tempfile_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    Ok(tmp.into_temp_path())
}
/// Writes in progress. The process waits for them before it exits.
pub static WRITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Writing;
impl Writing {
    fn begin() -> Writing {
        WRITING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Writing
    }
}
impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}
/// Writes the complete file next to the target and swaps it in, so a crash leaves the old or the new file.
/// With `expected`, refuses with `AlreadyExists` when another program changed the target since.
pub fn save(path: &Path, bytes: &[u8], expected: Option<Stamp>) -> io::Result<Stamp> {
    let _busy = Writing::begin();
    // Save through links instead of replacing them.
    let real = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if real.metadata().is_ok_and(|m| m.permissions().readonly()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let tmp = temporary(&real, bytes)?;
    if let Some(old) = expected {
        match read(&real) {
            Ok(now) if stamp(&now) != old => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    swap(tmp, &real)?;
    Ok(stamp(bytes))
}
fn swap(tmp: tempfile::TempPath, path: &Path) -> io::Result<()> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::*};
    if path.exists() {
        // Keeps permissions, attributes and the creation time of the original.
        let done = unsafe {
            ReplaceFileW(
                &HSTRING::from(path),
                &HSTRING::from(&*tmp),
                None,
                REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS,
                None,
                None,
            )
        };
        if done.is_ok() {
            // Already moved, nothing left to clean up.
            let _ = tmp.keep();
            return Ok(());
        }
    }
    tmp.persist(path).map_err(|e| e.error)
}
/// Replaces an application-owned file.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    temporary(path, bytes)?.persist(path).map_err(|e| e.error)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicts_and_readonly() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("نص.txt");
        let a = save(&p, "وَرَّاق".as_bytes(), None).unwrap();
        let b = save(&p, b"new", Some(a)).unwrap();
        assert_eq!(
            save(&p, b"stale", Some(a)).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(read(&p).unwrap(), b"new");
        let mut m = p.metadata().unwrap().permissions();
        m.set_readonly(true);
        std::fs::set_permissions(&p, m.clone()).unwrap();
        assert!(save(&p, b"x", Some(b)).is_err());
        assert_eq!(read(&p).unwrap(), b"new");
        #[allow(clippy::permissions_set_readonly_false)]
        m.set_readonly(false);
        std::fs::set_permissions(&p, m).unwrap();
        // A deleted original is written again.
        std::fs::remove_file(&p).unwrap();
        save(&p, b"again", Some(b)).unwrap();
        // No temporary files stay behind.
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
