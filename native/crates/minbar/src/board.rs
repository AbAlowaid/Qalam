//! The clipboard. Tests use a private one so they never replace what the person copied.
#[cfg(test)]
pub use mock::*;
#[cfg(not(test))]
pub use warraq_ui::clipboard::*;
#[cfg(test)]
mod mock {
    use std::cell::RefCell;
    use std::path::PathBuf;
    pub use warraq_ui::clipboard::Data;
    thread_local!(static BOARD: RefCell<Data> = RefCell::new(Data::default()));
    pub fn set(d: Data) {
        BOARD.with(|b| *b.borrow_mut() = d)
    }
    pub fn text() -> Option<String> {
        BOARD.with(|b| b.borrow().text.clone())
    }
    pub fn custom(name: &str) -> Option<Vec<u8>> {
        BOARD.with(|b| {
            let b = b.borrow();
            b.custom
                .as_ref()
                .filter(|c| c.0 == name)
                .map(|c| c.1.clone())
        })
    }
    pub fn png() -> Option<Vec<u8>> {
        BOARD.with(|b| b.borrow().png.clone())
    }
    pub fn files() -> Vec<PathBuf> {
        vec![]
    }
}
