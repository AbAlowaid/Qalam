//! Only the native picker, launch/drop handler and trusted recent list mint grants.
//! The UI can use or release a grant, but can never request an arbitrary path.
use percent_encoding::percent_decode_str;
use serde::Serialize;
use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    io::{self, Cursor, Read, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{
    State,
    async_runtime::spawn_blocking,
    ipc::{InvokeBody, Request, Response},
};
use tempfile::NamedTempFile;
use tokio::sync::Semaphore;
use uuid::Uuid;

const OPEN: &[&str] = &[
    "warraq", "pdf", "docx", "dotx", "docm", "txt", "text", "md", "markdown", "log", "html", "htm",
    "pptx", "ppsx", "potx", "pptm", "xlsx", "xlsm", "ods", "csv", "tsv", "json", "png", "jpg",
    "jpeg", "webp", "gif", "bmp", "svg", "avif",
];
const SAVE: &[&str] = &[
    "warraq", "pdf", "docx", "pptx", "xlsx", "txt", "csv", "tsv", "html", "zip", "png", "jpg",
    "jpeg", "json",
];
const MAX_BYTES: u64 = 256 << 20;
const MAX_EXPANDED: u64 = 512 << 20;
static WORKERS: Semaphore = Semaphore::const_new(2);
// Two distinct grants can name the same target. Serialize the final comparison
// and rename within this process even across multiple windows.
static COMMIT: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Serialize)]
pub struct FileError {
    version: u8,
    pub code: &'static str,
}
const fn error(code: &'static str) -> FileError {
    FileError { version: 1, code }
}
type Result<T> = std::result::Result<T, FileError>;
const INVALID: FileError = error("invalid");
const LARGE: FileError = error("large");
const IO: FileError = error("io");
const BUSY: FileError = error("busy");
const CONFLICT: FileError = error("conflict");
const PERMISSION: FileError = error("permission");

impl From<io::Error> for FileError {
    fn from(e: io::Error) -> Self {
        #[cfg(windows)]
        if matches!(e.raw_os_error(), Some(32 | 33)) {
            return error("locked");
        }
        match e.kind() {
            io::ErrorKind::NotFound => error("missing"),
            io::ErrorKind::PermissionDenied => PERMISSION,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => error("full"),
            io::ErrorKind::AlreadyExists => CONFLICT,
            io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => INVALID,
            _ => IO,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Grant {
    pub id: String,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    size: u64,
    digest: blake3::Hash,
}

impl Stamp {
    fn new(meta: &Metadata, digest: blake3::Hash) -> Self {
        Self {
            modified: meta.modified().ok(),
            size: meta.len(),
            digest,
        }
    }
    fn matches(&self, meta: &Metadata) -> bool {
        self.size == meta.len() && self.modified == meta.modified().ok()
    }
}

struct Entry {
    path: PathBuf,
    writable: bool,
    baseline: Mutex<Option<Stamp>>,
}

#[derive(Clone)]
pub struct Files {
    entries: Arc<Mutex<HashMap<String, Arc<Entry>>>>,
    project_key: Arc<[u8; 32]>,
}

fn extension(path: &Path) -> Result<String> {
    Ok(path
        .extension()
        .and_then(|v| v.to_str())
        .ok_or(INVALID)?
        .to_ascii_lowercase())
}

fn leaf(path: &Path) -> Result<&str> {
    let name = path.file_name().and_then(|v| v.to_str()).ok_or(INVALID)?;
    if name.contains([':', '/', '\\', '\0']) {
        return Err(INVALID);
    }
    Ok(name)
}

// Windows canonicalize() returns a verbatim path. Retain it for all filesystem
// calls so long Unicode names work, but display the usual drive/UNC notation.
pub fn display_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{rest}");
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return rest.to_owned();
        }
    }
    s.into_owned()
}

fn describe(path: &Path, id: String, meta: &Metadata) -> Result<Grant> {
    Ok(Grant {
        id,
        path: display_path(path),
        name: leaf(path)?.to_owned(),
        size: meta.len(),
        modified: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64),
    })
}

fn inspect(path: &Path) -> Result<Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || path.canonicalize()? != path {
        return Err(INVALID);
    }
    if meta.len() > MAX_BYTES {
        return Err(LARGE);
    }
    Ok(meta)
}

impl Files {
    /// Native projects contain trusted editor snapshots. Authenticate them
    /// before the frontend sees their contents. This is not encryption.
    pub fn new(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let path = directory.join("project.key");
        if !path.try_exists()? {
            let mut key = [0; 32];
            getrandom::fill(&mut key).map_err(|_| io::Error::other("randomness unavailable"))?;
            let mut temp = NamedTempFile::new_in(directory)?;
            temp.write_all(&key)?;
            temp.as_file().sync_all()?;
            match temp.persist_noclobber(&path) {
                Ok(_) => (),
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.error),
            }
        }
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || meta.len() != 32 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid project key",
            ));
        }
        let mut key = [0; 32];
        File::open(path)?.read_exact(&mut key)?;
        Ok(Self {
            entries: Arc::default(),
            project_key: Arc::new(key),
        })
    }

    fn insert(
        &self,
        path: PathBuf,
        writable: bool,
        baseline: Option<Stamp>,
        meta: &Metadata,
    ) -> Result<Grant> {
        let grant = describe(&path, Uuid::new_v4().to_string(), meta)?;
        let entry = Entry {
            path,
            writable,
            baseline: Mutex::new(baseline),
        };
        self.entries
            .lock()
            .map_err(|_| IO)?
            .insert(grant.id.clone(), Arc::new(entry));
        Ok(grant)
    }

    pub fn grant(&self, path: PathBuf) -> Result<Grant> {
        leaf(&path)?;
        let path = path.canonicalize()?;
        let ext = extension(&path)?;
        if !OPEN.contains(&ext.as_str()) {
            return Err(error("unsupported"));
        }
        let meta = inspect(&path)?;
        // Imported Office files, PDFs, images and text may lose information.
        // They require a fresh native Save As approval.
        let writable =
            ext == "warraq" || leaf(&path)?.to_ascii_lowercase().ends_with(".daftar.json");
        self.insert(path, writable, None, &meta)
    }

    fn get(&self, id: &str) -> Result<Arc<Entry>> {
        self.entries
            .lock()
            .map_err(|_| IO)?
            .get(id)
            .cloned()
            .ok_or(INVALID)
    }

    pub fn path(&self, id: &str) -> Result<PathBuf> {
        Ok(self.get(id)?.path.clone())
    }

    fn release(&self, id: &str) -> Result<()> {
        self.entries.lock().map_err(|_| IO)?.remove(id);
        Ok(())
    }

    fn read(&self, id: &str) -> Result<Vec<u8>> {
        let entry = self.get(id)?;
        let mut baseline = entry.baseline.try_lock().map_err(|_| BUSY)?;
        let before = inspect(&entry.path)?;
        let mut bytes = Vec::with_capacity(before.len() as usize);
        File::open(&entry.path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        let stamp = Stamp::new(&before, blake3::hash(&bytes));
        if before.len() != bytes.len() as u64 || !stamp.matches(&inspect(&entry.path)?) {
            return Err(CONFLICT);
        }
        if extension(&entry.path)? == "warraq" {
            let n = bytes.len().checked_sub(32).ok_or(error("foreign"))?;
            let mac = blake3::keyed_hash(&self.project_key, &bytes[..n]);
            if !constant_time_eq::constant_time_eq(mac.as_bytes(), &bytes[n..]) {
                return Err(error("foreign"));
            }
            bytes.truncate(n);
        }
        validate(&entry.path, &bytes)?;
        *baseline = Some(stamp);
        Ok(bytes)
    }

    fn changed(&self, id: &str) -> Result<bool> {
        let entry = self.get(id)?;
        let baseline = entry.baseline.try_lock().map_err(|_| BUSY)?;
        let Some(stamp) = *baseline else {
            return Err(INVALID);
        };
        // Include the entire on-disk file, even the native authentication tag.
        match inspect(&entry.path) {
            Ok(meta) => {
                Ok(!stamp.matches(&meta) || digest(&mut File::open(&entry.path)?)? != stamp.digest)
            }
            Err(e) if e.code == "missing" => Ok(true),
            Err(e) => Err(e),
        }
    }

    fn overwrite(&self, id: &str, bytes: &[u8]) -> Result<Grant> {
        let entry = self.get(id)?;
        if !entry.writable {
            return Err(PERMISSION);
        }
        let mut baseline = entry.baseline.try_lock().map_err(|_| BUSY)?;
        let expected = baseline.ok_or(INVALID)?;
        let (meta, stamp) = self.write(&entry.path, bytes, Some(expected))?;
        *baseline = Some(stamp);
        describe(&entry.path, id.to_owned(), &meta)
    }

    fn save_as(&self, path: &Path, ext: &str, bytes: &[u8]) -> Result<Grant> {
        // Reject a different extension instead of silently appending one and
        // inadvertently bypassing the dialog's overwrite confirmation.
        if extension(path)? != ext || !SAVE.contains(&ext) {
            return Err(INVALID);
        }
        let path = path
            .parent()
            .ok_or(INVALID)?
            .canonicalize()?
            .join(leaf(path)?);
        let (path, expected) = match fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() => {
                let path = path.canonicalize()?;
                let stamp = fingerprint(&path)?;
                (path, Some(stamp))
            }
            Ok(_) => return Err(INVALID),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (path, None),
            Err(e) => return Err(e.into()),
        };
        let (meta, stamp) = self.write(&path, bytes, expected)?;
        self.insert(path, true, Some(stamp), &meta)
    }

    fn write(
        &self,
        path: &Path,
        bytes: &[u8],
        expected: Option<Stamp>,
    ) -> Result<(Metadata, Stamp)> {
        validate(path, bytes)?;
        if extension(path)? == "warraq" {
            let mac = blake3::keyed_hash(&self.project_key, bytes);
            replace(path, bytes, mac.as_bytes(), expected)
        } else {
            replace(path, bytes, &[], expected)
        }
    }
}

fn digest(file: &mut File) -> Result<blake3::Hash> {
    let mut hasher = blake3::Hasher::new();
    if io::copy(&mut file.take(MAX_BYTES + 1), &mut hasher)? > MAX_BYTES {
        return Err(LARGE);
    }
    Ok(hasher.finalize())
}

fn fingerprint(path: &Path) -> Result<Stamp> {
    let meta = inspect(path)?;
    if meta.permissions().readonly() {
        return Err(PERMISSION);
    }
    Ok(Stamp::new(&meta, digest(&mut File::open(path)?)?))
}

fn replace(
    path: &Path,
    bytes: &[u8],
    trailer: &[u8],
    expected: Option<Stamp>,
) -> Result<(Metadata, Stamp)> {
    let size = (bytes.len() + trailer.len()) as u64;
    if size > MAX_BYTES {
        return Err(LARGE);
    }
    let dir = path.parent().ok_or(INVALID)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.write_all(trailer)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.rewind()?;
    let hash = blake3::Hasher::new()
        .update(bytes)
        .update(trailer)
        .finalize();
    if digest(temp.as_file_mut())? != hash {
        return Err(IO);
    }
    let _commit = COMMIT.lock().map_err(|_| IO)?;
    let saved = if let Some(stamp) = expected {
        if fingerprint(path)? != stamp {
            return Err(CONFLICT);
        }
        #[cfg(unix)]
        temp.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
        temp.persist(path).map_err(|e| FileError::from(e.error))?
    } else {
        temp.persist_noclobber(path)
            .map_err(|e| FileError::from(e.error))?
    };
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    drop(saved);
    let meta = inspect(path)?;
    if meta.len() != size {
        return Err(IO);
    }
    let stamp = Stamp::new(&meta, hash);
    Ok((meta, stamp))
}

fn validate(path: &Path, bytes: &[u8]) -> Result<()> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(LARGE);
    }
    match extension(path)?.as_str() {
        "warraq" if !matches!(bytes, [b'W', b'R', b'Q', b'1', 0..=3, _, ..]) => {
            return Err(INVALID);
        }
        "pdf"
            if !bytes[..bytes.len().min(1024)]
                .windows(5)
                .any(|s| s == b"%PDF-") =>
        {
            return Err(INVALID);
        }
        "docx" | "dotx" | "docm" => validate_zip(bytes, "word/document.xml")?,
        "xlsx" | "xlsm" => validate_zip(bytes, "xl/workbook.xml")?,
        "pptx" | "ppsx" | "potx" | "pptm" => validate_zip(bytes, "ppt/presentation.xml")?,
        "ods" => validate_zip(bytes, "content.xml")?,
        "zip" => validate_zip(bytes, "")?,
        "json" if leaf(path)?.to_ascii_lowercase().ends_with(".daftar.json") => {
            #[derive(serde::Deserialize)]
            struct Backup {
                app: String,
                version: u32,
                #[serde(rename = "data")]
                _data: serde::de::IgnoredAny,
            }
            let envelope: Backup = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
            if envelope.app != "daftar" || envelope.version != 1 {
                return Err(INVALID);
            }
        }
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "avif" => {
            let size = imagesize::blob_size(bytes).map_err(|_| INVALID)?;
            if size.width.saturating_mul(size.height) > 80_000_000 {
                return Err(LARGE);
            }
        }
        _ => {}
    }
    Ok(())
}

// Validate the actual inflated stream, not just attacker-controlled sizes.
// Never extract archive paths or hand a malformed archive to the JS importers.
fn validate_zip(bytes: &[u8], required: &str) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    if zip.len() > 16_384 {
        return Err(LARGE);
    }
    if zip.has_duplicate_names() || zip.has_overlapping_entries().map_err(|_| INVALID)? {
        return Err(INVALID);
    }
    let mut found = required.is_empty();
    let mut remaining = MAX_EXPANDED;
    for index in 0..zip.len() {
        let part = zip.by_index(index).map_err(|_| INVALID)?;
        let name = part.name().map_err(|_| INVALID)?;
        if part.enclosed_name().is_none()
            || part.is_symlink()
            || part.encrypted()
            || name.split(['/', '\\']).any(|s| s == "..")
        {
            return Err(INVALID);
        }
        found |= name == required;
        let size = part.size();
        if size > MAX_BYTES || size > remaining {
            return Err(LARGE);
        }
        let actual = io::copy(&mut part.take(size + 1), &mut io::sink()).map_err(|_| INVALID)?;
        if actual != size {
            return Err(INVALID);
        }
        remaining -= actual;
    }
    if !found {
        return Err(INVALID);
    }
    Ok(())
}

async fn work<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let permit = WORKERS.acquire().await.map_err(|_| IO)?;
    spawn_blocking(move || {
        let _permit = permit;
        f()
    })
    .await
    .map_err(|_| IO)?
}

#[tauri::command]
pub async fn pick_files(
    window: tauri::WebviewWindow,
    files: State<'_, Files>,
) -> Result<Vec<Grant>> {
    let Some(selected) = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("Warraq · وَرَّاق", OPEN)
        .pick_files()
        .await
    else {
        return Ok(vec![]);
    };
    let files = files.inner().clone();
    work(move || {
        let mut grants: Vec<Grant> = Vec::with_capacity(selected.len());
        for handle in selected {
            match files.grant(handle.path().to_owned()) {
                Ok(grant) => grants.push(grant),
                Err(e) => {
                    for grant in grants {
                        files.release(&grant.id)?;
                    }
                    return Err(e);
                }
            }
        }
        Ok(grants)
    })
    .await
}

#[tauri::command]
pub async fn read_file(id: String, files: State<'_, Files>) -> Result<Response> {
    let files = files.inner().clone();
    work(move || files.read(&id).map(Response::new)).await
}

#[tauri::command]
pub async fn file_changed(id: String, files: State<'_, Files>) -> Result<bool> {
    let files = files.inner().clone();
    work(move || files.changed(&id)).await
}

#[tauri::command]
pub fn release_file(id: String, files: State<'_, Files>) -> Result<()> {
    files.release(&id)
}

#[tauri::command]
pub async fn reveal_file(id: String, files: State<'_, Files>) -> Result<()> {
    let path = files.path(&id)?;
    work(move || {
        inspect(&path)?;
        #[cfg(windows)]
        let mut command = {
            // Resolve the OS utility explicitly. Never search the document directory.
            let mut cmd = Command::new(
                PathBuf::from(std::env::var_os("SystemRoot").ok_or(IO)?).join("explorer.exe"),
            );
            cmd.arg("/select,").arg(display_path(&path));
            cmd
        };
        #[cfg(target_os = "macos")]
        let mut command = {
            let mut cmd = Command::new("/usr/bin/open");
            cmd.arg("-R").arg(path);
            cmd
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let mut command = {
            let mut cmd = Command::new("xdg-open");
            cmd.arg(path.parent().ok_or(INVALID)?);
            cmd
        };
        command.status()?;
        Ok(())
    })
    .await
}

fn suggestion(encoded: &str) -> Result<(String, String)> {
    if encoded.len() > 4096 {
        return Err(INVALID);
    }
    let name = percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| INVALID)?;
    let ext = extension(Path::new(name.as_ref()))?;
    if !SAVE.contains(&ext.as_str()) {
        return Err(error("unsupported"));
    }
    // A document title is an untrusted suggestion, never a starting directory.
    let safe = name.replace(|c: char| c.is_control()
        || matches!(c, ':' | '/' | '\\' | '<' | '>' | '|' | '?' | '*' | '"' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'), "_");
    Ok((safe, ext))
}

#[tauri::command]
pub async fn save_file(
    window: tauri::WebviewWindow,
    files: State<'_, Files>,
    request: Request<'_>,
) -> Result<Option<Grant>> {
    let InvokeBody::Raw(payload) = request.body() else {
        return Err(INVALID);
    };
    if payload.len() as u64 > MAX_BYTES {
        return Err(LARGE);
    }
    let files = files.inner().clone();
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let id = header("x-file-id").to_owned();
    let selected = if id.is_empty() {
        let (name, ext) = suggestion(header("x-file-name"))?;
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_parent(&window)
            .set_file_name(name)
            .add_filter(ext.to_ascii_uppercase(), &[&ext])
            .save_file()
            .await
        else {
            return Ok(None);
        };
        Some((file.path().to_owned(), ext))
    } else {
        let path = files.path(&id)?;
        let name = header("x-file-name");
        if !name.is_empty() && suggestion(name)?.1 != extension(&path)? {
            return Err(INVALID);
        }
        None
    };
    // IPC owns the borrowed request body until this future returns. Move one
    // binary copy into the blocking pool only after the destination is known.
    let bytes = payload.clone();
    work(move || match selected {
        Some((path, ext)) => files.save_as(&path, &ext, &bytes),
        None => files.overwrite(&id, &bytes),
    })
    .await
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const FIRST: &[u8] = b"WRQ1\x02first";
    const SECOND: &[u8] = b"WRQ1\x02other";

    fn test_files() -> Files {
        Files::new(tempdir().unwrap().path()).unwrap()
    }

    #[test]
    fn project_authentication_survives_restarts_and_rejects_foreign_or_tampered_bytes() {
        let home = tempdir().unwrap();
        let target = home.path().join("report.warraq");
        let created = Files::new(home.path()).unwrap();
        created.save_as(&target, "warraq", FIRST).unwrap();
        let reopened = Files::new(home.path()).unwrap();
        let id = reopened.grant(target.clone()).unwrap().id;
        assert_eq!(reopened.read(&id).unwrap(), FIRST);
        let other = test_files();
        let foreign_id = other.grant(target.clone()).unwrap().id;
        assert_eq!(other.read(&foreign_id).unwrap_err().code, "foreign");
        let mut data = fs::read(&target).unwrap();
        *data.last_mut().unwrap() ^= 1;
        fs::write(&target, data).unwrap();
        assert!(reopened.changed(&id).unwrap());
        assert_eq!(reopened.read(&id).unwrap_err().code, "foreign");
        fs::write(&target, FIRST).unwrap();
        assert_eq!(reopened.read(&id).unwrap_err().code, "foreign");
        fs::write(home.path().join("project.key"), b"broken").unwrap();
        assert!(Files::new(home.path()).is_err());
    }

    #[test]
    fn unicode_project_round_trip_and_revocation() {
        let dir = tempdir().unwrap();
        let name = "تقرير وَرَّاق ١.WARRAQ";
        let target = dir.path().join(name);
        let files = test_files();
        let grant = files.save_as(&target, "warraq", FIRST).unwrap();
        assert_eq!(grant.name, name);
        assert_eq!(grant.size, FIRST.len() as u64 + 32);
        assert_eq!(files.read(&grant.id).unwrap(), FIRST);
        assert!(!files.changed(&grant.id).unwrap());
        let saved = files.overwrite(&grant.id, SECOND).unwrap();
        assert_eq!(saved.id, grant.id);
        assert!(!files.changed(&grant.id).unwrap());
        files.release(&grant.id).unwrap();
        assert!(files.read(&grant.id).is_err());
        assert!(files.read(&grant.path).is_err());
        let reopened = files.grant(target).unwrap();
        assert_ne!(reopened.id, grant.id);
        assert_eq!(files.read(&reopened.id).unwrap(), SECOND);
    }

    #[test]
    fn first_save_requires_read_and_imported_files_require_a_picker() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("old.pdf");
        let files = test_files();
        fs::write(&path, b"%PDF-1.7 old").unwrap();
        let old = files.grant(path.clone()).unwrap();
        files.read(&old.id).unwrap();
        assert_eq!(
            files.overwrite(&old.id, b"%PDF-1.7 new").unwrap_err().code,
            "permission"
        );
        assert_eq!(fs::read(path).unwrap(), b"%PDF-1.7 old");
        let native = dir.path().join("opened.warraq");
        fs::write(&native, FIRST).unwrap();
        let grant = files.grant(native.clone()).unwrap();
        assert!(files.overwrite(&grant.id, SECOND).is_err());
        assert_eq!(fs::read(native).unwrap(), FIRST);
    }

    #[test]
    fn conflict_detects_identical_size_and_timestamp_and_cleans_staging() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("edited.warraq");
        let files = test_files();
        let grant = files.save_as(&target, "warraq", FIRST).unwrap();
        let time = fs::metadata(&target).unwrap().modified().unwrap();
        let mut changed = fs::read(&target).unwrap();
        changed[..SECOND.len()].copy_from_slice(SECOND);
        fs::write(&target, &changed).unwrap();
        File::options()
            .write(true)
            .open(&target)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert_eq!(
            files.overwrite(&grant.id, FIRST).unwrap_err().code,
            "conflict"
        );
        assert_eq!(fs::read(&target).unwrap(), changed);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        fs::remove_file(&target).unwrap();
        assert!(files.changed(&grant.id).unwrap());
        assert_eq!(
            files.overwrite(&grant.id, FIRST).unwrap_err().code,
            "missing"
        );
        assert!(!target.exists());
    }

    #[test]
    fn two_windows_cannot_silently_overwrite_each_other() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("shared.warraq");
        let files = test_files();
        files.save_as(&target, "warraq", FIRST).unwrap();
        let workers = [SECOND, b"WRQ1\x02third"].map(|bytes| {
            let id = files.grant(target.clone()).unwrap().id;
            files.read(&id).unwrap();
            let files = files.clone();
            move || files.overwrite(&id, bytes)
        });
        let results = workers
            .map(std::thread::spawn)
            .map(|thread| thread.join().unwrap());
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter_map(|r| r.as_ref().err())
                .next()
                .unwrap()
                .code,
            "conflict"
        );
    }

    #[test]
    fn read_only_or_corrupt_save_never_replaces_previous_copy() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("draft.warraq");
        let files = test_files();
        let grant = files.save_as(&path, "warraq", FIRST).unwrap();
        assert!(files.overwrite(&grant.id, b"bad").is_err());
        let original = fs::metadata(&path).unwrap().permissions();
        let mut permissions = original.clone();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        let result = files.overwrite(&grant.id, SECOND);
        fs::set_permissions(&path, original).unwrap();
        assert_eq!(result.unwrap_err().code, "permission");
        assert_eq!(files.read(&grant.id).unwrap(), FIRST);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn hostile_names_and_unsupported_formats_do_not_escape_the_picker() {
        let (name, ext) = suggestion("..%2F..%5C%3A%D9%82.pdf").unwrap();
        assert!(!name.contains(['/', '\\', ':']));
        assert!(name.ends_with("ق.pdf"));
        assert_eq!(ext, "pdf");
        assert!(suggestion("bad.pdf.exe").is_err());
        assert!(suggestion("%FF.docx").is_err());
        assert!(validate(Path::new("fake.pdf"), b"not a PDF").is_err());
        assert!(validate(Path::new("fake.png"), b"not a PNG").is_err());
        assert!(validate(Path::new("fake.warraq"), b"WRQ1\x04bad").is_err());
        assert!(validate(Path::new("fake.daftar.json"), b"{}").is_err());
        assert!(
            validate(
                Path::new("data.daftar.json"),
                br#"{"app":"daftar","version":1,"data":{}}"#
            )
            .is_ok()
        );
    }

    #[test]
    fn archive_requires_expected_part_and_safe_valid_streams() {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        writer.write_all(b"<document/>").unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        assert!(validate(Path::new("sample.DoCx"), &bytes).is_ok());
        assert!(validate(Path::new("sample.pptx"), &bytes).is_err());
        assert!(validate(Path::new("sample.docx"), &bytes[..bytes.len() - 10]).is_err());
        let mut malformed = bytes;
        while let Some(index) = malformed.windows(5).position(|window| window == b"word/") {
            malformed[index..index + 5].copy_from_slice(b"../x/");
        }
        assert!(validate_zip(&malformed, "").is_err());
    }
}
