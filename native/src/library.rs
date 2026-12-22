//! Only store the last twelve user-opened paths. Never record recovery file paths.
use super::*;
use std::{
    fs,
    io::{self, Write},
};
#[derive(Default)]
pub struct Library {
    pub recent: Vec<PathBuf>,
    pub language: Option<bool>,
}
fn location() -> io::Result<PathBuf> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
        .join("WarraqNative");
    fs::create_dir_all(&root)?;
    Ok(root.join("workspace.json"))
}
impl Library {
    pub fn read() -> Self {
        let Ok(bytes) = location().and_then(|p| document::read(&p)) else {
            return Self::default();
        };
        let Ok((language, mut recent)) =
            serde_json::from_slice::<(Option<bool>, Vec<PathBuf>)>(&bytes)
        else {
            return Self::default();
        };
        recent.retain(|p| p.is_absolute() && p.to_str().is_some_and(|s| !s.contains('\0')));
        recent.truncate(12);
        Self { recent, language }
    }
    pub fn write(&self) -> io::Result<()> {
        let path = location()?;
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(&mut file, &(self.language, &self.recent))?;
        file.flush()?;
        file.persist(path)?;
        Ok(())
    }
    pub fn remember(&mut self, path: &Path) {
        if !path.is_absolute()
            || path.to_str().is_none()
            || self.recent.first().is_some_and(|p| p == path)
        {
            return;
        }
        if location().is_ok_and(|p| path.starts_with(p.parent().unwrap().join("Recovery"))) {
            return;
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(12);
        let _ = self.write();
    }
}
