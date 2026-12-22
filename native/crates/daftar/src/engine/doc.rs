//! A workbook being edited: every change is one undo step and is followed by a recalculation.
use super::book::Book;
use super::calc::Calc;
use warraq_ui::edit::History;

pub struct Doc {
    pub book: Book,
    pub calc: Calc,
    history: History<Book>,
    revision: u64,
}
impl Doc {
    pub fn new(book: Book) -> Doc {
        Doc {
            calc: Calc::new(&book),
            book,
            history: History::default(),
            revision: 0,
        }
    }
    pub fn with(book: Book, calc: Calc) -> Doc {
        Doc {
            calc,
            book,
            history: History::default(),
            revision: 0,
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Runs a change as one undo step.
    pub fn edit<T>(&mut self, f: impl FnOnce(&mut Book) -> T) -> T {
        self.join(0, f)
    }
    /// Consecutive changes with the same key, such as stepping a font size, become one undo step.
    pub fn join<T>(&mut self, key: u64, f: impl FnOnce(&mut Book) -> T) -> T {
        let before = self.book.clone();
        let out = f(&mut self.book);
        self.calc.update(&before, &mut self.book);
        self.history.push(before, key);
        self.revision += 1;
        out
    }
    /// Runs a change that may turn out to be impossible. Nothing is kept then.
    pub fn attempt<T, E>(&mut self, f: impl FnOnce(&mut Book) -> Result<T, E>) -> Result<T, E> {
        let before = self.book.clone();
        match f(&mut self.book) {
            Ok(v) => {
                self.calc.update(&before, &mut self.book);
                self.history.push(before, 0);
                self.revision += 1;
                Ok(v)
            }
            Err(e) => {
                self.book = before;
                Err(e)
            }
        }
    }
    /// Adds to the latest step without a new one, for sizes that follow the content.
    pub fn amend(&mut self, f: impl FnOnce(&mut Book)) {
        f(&mut self.book);
        self.revision += 1;
    }
    /// Works out every formula again, for the ones that read the time or chance.
    pub fn recalc(&mut self) {
        self.calc.all(&mut self.book);
        self.revision += 1;
    }
    pub fn seal(&mut self) {
        self.history.seal();
    }
    fn step(&mut self, back: bool) -> bool {
        let now = self.book.clone();
        let r = if back {
            self.history.undo(now.clone())
        } else {
            self.history.redo(now.clone())
        };
        let Ok(mut b) = r else { return false };
        // The step shows on the sheet it changed, not on the one that was open before it.
        if b.sheets.len() == now.sheets.len()
            && b.sheets
                .get(b.active)
                .zip(now.sheets.get(b.active))
                .is_some_and(|(x, y)| std::sync::Arc::ptr_eq(x, y))
        {
            if let Some(i) = (0..b.sheets.len())
                .find(|i| !std::sync::Arc::ptr_eq(&b.sheets[*i], &now.sheets[*i]))
            {
                b.active = i;
            }
        }
        self.calc.sync(&now, &b);
        self.book = b;
        self.revision += 1;
        true
    }
    pub fn undo(&mut self) -> bool {
        self.step(true)
    }
    pub fn redo(&mut self) -> bool {
        self.step(false)
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }
}
