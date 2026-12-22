//! Starter workbooks, stored as ordinary files.
use super::*;
use crate::engine::calc::Calc;

/// Identifier, English name and Arabic name.
pub const LIST: &[(&str, &str, &str)] = &[
    ("blank", "Blank", "جدول فارغ"),
    ("budget", "Monthly budget", "الميزانية الشهرية"),
    ("invoice", "Invoice", "فاتورة"),
    ("attendance", "Attendance", "سجل الحضور"),
    ("grades", "Gradebook", "كشف الدرجات"),
    ("loan", "Loan calculator", "حاسبة القرض"),
    ("tracker", "Project tracker", "متابعة المشروع"),
];
macro_rules! file {
    ($n:literal) => {
        (
            $n,
            include_bytes!(concat!("../../assets/templates/", $n, "-en.xlsx")),
            include_bytes!(concat!("../../assets/templates/", $n, "-ar.xlsx")),
        )
    };
}
const FILES: [(&str, &[u8], &[u8]); 6] = [
    file!("budget"),
    file!("invoice"),
    file!("attendance"),
    file!("grades"),
    file!("loan"),
    file!("tracker"),
];

pub fn build(id: &str, ar: bool) -> Daftar {
    if let Some(f) = FILES.iter().find(|f| f.0 == id) {
        if let Ok((mut b, _)) = files::read(if ar { f.2 } else { f.1 }, "xlsx") {
            b.props = Default::default();
            // Dates in a template follow today, so every formula is worked out again.
            let mut calc = Calc::new(&b);
            calc.all(&mut b);
            return Daftar::new(Doc::with(b, calc), "xlsx", ar);
        }
    }
    let mut b = Book::new(if ar { "ورقة1" } else { "Sheet1" });
    b.sheet_mut(0).rtl = ar;
    Daftar::new(Doc::new(b), "xlsx", ar)
}
