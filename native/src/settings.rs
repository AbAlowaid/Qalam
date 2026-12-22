//! Preferences, recent files and the last session, kept in one versioned file.
use crate::document;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use warraq_ui::window::Placement;
const VERSION: u32 = 3;
const RECENT: usize = 40;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    #[serde(default)]
    pub pinned: bool,
    /// Seconds since 1970. Zero when unknown.
    #[serde(default)]
    pub when: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub path: PathBuf,
    #[serde(default)]
    pub view: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// Arabic interface. Follows Windows when unset.
    pub arabic: Option<bool>,
    pub look: Look,
    pub scale: f32,
    /// Seconds between recovery copies. Zero turns them off.
    pub autosave: u32,
    pub restore: bool,
    pub keep_recent: bool,
    pub hardware: bool,
    pub recent: Vec<Recent>,
    pub window: Option<Placement>,
    pub session: Vec<Page>,
    pub active: usize,
    /// Values written by newer versions survive a round trip.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: VERSION,
            arabic: None,
            look: Look::System,
            scale: 1.,
            autosave: 15,
            restore: true,
            keep_recent: true,
            hardware: true,
            recent: vec![],
            window: None,
            session: vec![],
            active: 0,
            other: Default::default(),
        }
    }
}
pub fn home() -> io::Result<PathBuf> {
    #[cfg(test)]
    let p = crate::tests::data();
    #[cfg(not(test))]
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?)
        .join("WarraqNative");
    fs::create_dir_all(&p)?;
    Ok(p)
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
impl Settings {
    pub fn load() -> Settings {
        home().map_or_else(|_| Settings::default(), |h| Settings::load_from(&h))
    }
    fn load_from(dir: &Path) -> Settings {
        let p = dir.join("settings.json");
        if let Ok(b) = document::read(&p) {
            match serde_json::from_slice::<Settings>(&b) {
                Ok(s) => return s.checked(),
                Err(_) => {
                    // Keep the damaged file for inspection and start clean.
                    let _ = fs::rename(&p, dir.join("settings.damaged.json"));
                }
            }
        }
        // The 0.2 preview stored (language, recent paths).
        let old = document::read(&dir.join("workspace.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<(Option<bool>, Vec<PathBuf>)>(&b).ok());
        let mut s = Settings::default();
        if let Some((arabic, list)) = old {
            s.arabic = arabic;
            s.recent = list
                .into_iter()
                .map(|path| Recent {
                    path,
                    pinned: false,
                    when: 0,
                })
                .collect()
        }
        s.checked()
    }
    fn checked(mut self) -> Settings {
        let ok = |p: &PathBuf| p.is_absolute() && p.to_str().is_some_and(|s| !s.contains('\0'));
        self.recent.retain(|r| ok(&r.path));
        self.recent.truncate(RECENT);
        self.session.retain(|r| ok(&r.path));
        self.session.truncate(30);
        self.scale = if self.scale.is_finite() {
            self.scale.clamp(0.8, 2.)
        } else {
            1.
        };
        if self.autosave > 0 {
            self.autosave = self.autosave.clamp(5, 3600)
        }
        self.version = self.version.max(VERSION);
        self
    }
    pub fn store(&self) -> io::Result<()> {
        self.store_in(&home()?)
    }
    fn store_in(&self, dir: &Path) -> io::Result<()> {
        document::replace(
            &dir.join("settings.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }
    pub fn remember(&mut self, path: &Path) {
        if !self.keep_recent
            || !path.is_absolute()
            || path.to_str().is_none()
            || home().is_ok_and(|h| path.starts_with(h))
        {
            return;
        }
        let pinned = self.recent.iter().any(|r| r.path == path && r.pinned);
        self.recent.retain(|r| r.path != path);
        self.recent.insert(
            0,
            Recent {
                path: path.into(),
                pinned,
                when: now(),
            },
        );
        while self.recent.len() > RECENT {
            match self.recent.iter().rposition(|r| !r.pinned) {
                Some(i) => {
                    self.recent.remove(i);
                }
                None => break,
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_and_survives_damage() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join("workspace.json"),
            r#"[true,["C:\\ملف.docx","relative.txt"]]"#,
        )
        .unwrap();
        let s = Settings::load_from(d.path());
        assert_eq!((s.arabic, s.recent.len()), (Some(true), 1));
        s.store_in(d.path()).unwrap();
        assert_eq!(Settings::load_from(d.path()), s);
        fs::write(
            d.path().join("settings.json"),
            r#"{"version":9,"scale":99,"future":[1]}"#,
        )
        .unwrap();
        let s = Settings::load_from(d.path());
        assert_eq!((s.scale, s.version), (2., 9));
        s.store_in(d.path()).unwrap();
        assert!(fs::read_to_string(d.path().join("settings.json"))
            .unwrap()
            .contains("future"));
        fs::write(d.path().join("settings.json"), "{oops").unwrap();
        assert_eq!(Settings::load_from(d.path()).recent.len(), 1);
        assert!(d.path().join("settings.damaged.json").exists());
    }
}
