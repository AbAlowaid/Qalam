//! UTF-8 .minbar slide text. Keep slide order changes separate from live Rich Edit undo.
use super::*;
pub struct Deck {
    pub slides: Vec<String>,
    pub dirty: bool,
    history: Vec<(usize, Vec<String>)>,
}
impl Deck {
    pub fn new(slides: Vec<String>) -> Self {
        Self {
            slides,
            dirty: false,
            history: vec![],
        }
    }
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let slides: Vec<String> = serde_json::from_slice(bytes).ok()?;
        if slides.is_empty() || slides.len() > 4096 || slides.iter().any(|s| s.contains('\0')) {
            return None;
        }
        Some(Self::new(slides))
    }
    pub unsafe fn sync(&mut self, view: HWND, index: usize) {
        if SendMessageW(view, EM_GETMODIFY, 0, 0) != 0 {
            self.slides[index] = get(view).replace("\r\n", "\n").replace('\r', "\n");
            self.dirty = true;
        }
    }
    pub fn change(&mut self, index: usize, action: usize) -> usize {
        let n = self.slides.len();
        if action == 46 {
            if let Some((i, undo)) = self.history.pop() {
                self.dirty = true;
                self.slides = undo;
                return i;
            }
            return index;
        }
        let next = match action {
            40 | 41 if n < 4096 => index + 1,
            42 if n > 1 => index.min(n - 2),
            43 if index > 0 => index - 1,
            44 if index + 1 < n => index + 1,
            _ => return index,
        };
        let size = self.slides.iter().map(String::len).sum::<usize>();
        if self.history.len() >= 20
            || self
                .history
                .iter()
                .flat_map(|(_, s)| s)
                .map(String::len)
                .sum::<usize>()
                + size
                > 16 * 1024 * 1024
        {
            self.history.clear()
        }
        self.history.push((index, self.slides.clone()));
        match action {
            40 => self.slides.insert(next, String::new()),
            41 => self.slides.insert(next, self.slides[index].clone()),
            42 => {
                self.slides.remove(index);
            }
            _ => self.slides.swap(index, next),
        }
        self.dirty = true;
        next
    }
}
#[test]
fn edit_roundtrip() {
    let mut d = Deck::new(vec!["وَرَّاق".into(), "Two".into()]);
    assert_eq!(d.change(0, 44), 1);
    assert_eq!(d.change(1, 41), 2);
    assert_eq!(d.change(2, 42), 1);
    assert_eq!(d.change(1, 46), 2);
    let bytes = serde_json::to_vec(&d.slides).unwrap();
    assert_eq!(Deck::read(&bytes).unwrap().slides, ["Two", "وَرَّاق", "وَرَّاق"]);
    assert!(Deck::read(b"[]").is_none());
}
