//! Contract between the shell and the four editors.
use crate::{gfx::Painter, theme::Tool, ui::*};
use std::path::PathBuf;

/// A format an editor can write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    /// Lowercase extension without the dot.
    pub ext: &'static str,
    pub label: String,
    /// The format keeps everything the editor can edit. Only such formats are saved in place.
    pub full: bool,
}
/// Work moved to a background thread. Produces the complete file.
pub type SaveJob = Box<dyn FnOnce() -> Result<Vec<u8>, String> + Send>;
/// Result of parsing on a background thread. Call it on the UI thread to build the editor.
pub type Opened = Box<dyn FnOnce() -> Box<dyn Editor> + Send>;
/// Fixed pages for print, preview and PDF export. Sizes are DIPs (96 per inch).
pub trait Pages {
    fn count(&self) -> usize;
    fn size(&self, page: usize) -> (f32, f32);
    fn paint(&self, page: usize, p: &Painter);
}
/// Requests an editor makes to the shell. They run after the current frame.
pub enum Request {
    /// Native open dialog. The result arrives through [`Editor::picked`] with the same tag.
    PickFile {
        tag: &'static str,
        title: String,
        /// For example `&["png", "jpg"]`.
        exts: Vec<&'static str>,
    },
    /// Native save dialog followed by a background write.
    SaveFile {
        name: String,
        ext: &'static str,
        job: SaveJob,
    },
    /// Short message at the bottom of the window.
    Toast(String),
    /// Error dialog. Say what failed and what the user can do.
    Error(String),
    /// Opens a new document tab.
    Open {
        name: String,
        editor: Box<dyn Editor>,
    },
    /// Only http, https and mailto links the user clicked. The shell confirms before leaving the app.
    Link(String),
    /// Runs on a worker. The result arrives through [`Editor::finished`] with the same tag.
    Work {
        tag: &'static str,
        job: Box<dyn FnOnce() -> Box<dyn std::any::Any + Send> + Send>,
    },
    /// Hides all shell chrome and gives the editor the whole monitor until turned off.
    Fullscreen(bool),
    /// Runs a shell command such as "save", "print" or "close".
    Command(&'static str),
}
/// Services during a call. Push requests; never open modal windows directly.
#[derive(Default)]
pub struct Cx {
    pub ar: bool,
    pub requests: Vec<Request>,
}
impl Cx {
    pub fn toast(&mut self, s: impl Into<String>) {
        self.requests.push(Request::Toast(s.into()))
    }
    pub fn error(&mut self, s: impl Into<String>) {
        self.requests.push(Request::Error(s.into()))
    }
    pub fn tr<'s>(&self, en: &'s str, ar: &'s str) -> &'s str {
        if self.ar {
            ar
        } else {
            en
        }
    }
}
pub trait Editor {
    fn tool(&self) -> Tool;
    /// Handles `ui.ev` and paints toolbar, document, panels, dialogs and status bar inside `area`.
    /// The shell draws the title row, tabs and menu bar above it.
    fn ui(&mut self, ui: &mut Ui, area: crate::theme::Rect, cx: &mut Cx);
    /// Editor menus between File and Help: (title, items). The shell routes `Item::key` shortcuts
    /// from these to [`Editor::command`], so list every shortcut here.
    fn menus(&self, ar: bool) -> Vec<(String, Vec<Item>)>;
    /// Runs a menu, toolbar, palette or shell command. Returns false when unknown.
    /// The shell sends: undo, redo, cut, copy, paste, selectall, find, replace, zoomin, zoomout, zoomreset.
    fn command(&mut self, cmd: &str, arg: &str, cx: &mut Cx) -> bool;
    /// Changes with every document edit, and returns to an earlier value after undoing to that state
    /// when practical. The shell compares it with the value at the last save.
    fn revision(&self) -> u64;
    /// The first entry is the native format for new documents and recovery and must be `full`.
    fn formats(&self) -> Vec<Format>;
    /// Captures the document now and returns the encoding work for a background thread.
    fn save(&mut self, ext: &str) -> Result<SaveJob, String>;
    /// What a save in the source format would drop or change, in the interface language. Empty when nothing.
    fn losses(&self, _ar: bool) -> Vec<String> {
        vec![]
    }
    /// Pages laid out for printing and PDF export.
    fn pages(&self) -> Option<Box<dyn Pages>> {
        None
    }
    /// Reply to [`Request::PickFile`].
    fn picked(&mut self, _tag: &str, _path: PathBuf, _bytes: Vec<u8>, _cx: &mut Cx) {}
    /// Files dropped on the document that the editor wants, such as images. Return false to open them.
    fn dropped(&mut self, _ext: &str, _bytes: &[u8], _cx: &mut Cx) -> bool {
        false
    }
    /// Reply to [`Request::Work`].
    fn finished(&mut self, _tag: &str, _result: Box<dyn std::any::Any + Send>, _cx: &mut Cx) {}
    /// Called when the tab goes to the background. Release caches here.
    fn suspend(&mut self) {}
    /// Position and view state as a short string for session restore.
    fn view_state(&self) -> String {
        String::new()
    }
    fn restore_view(&mut self, _s: &str) {}
    /// Plain text of the document for search and word counts.
    fn plain_text(&self) -> String {
        String::new()
    }
}
