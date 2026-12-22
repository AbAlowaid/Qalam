//! Opening and saving.
use super::*;
use crate::engine::book::Props;
use crate::engine::calc::Calc;
use crate::engine::{csv, ods, xlsx_read, xlsx_write};

pub const OPENS: &[&str] = &["xlsx", "xlsm", "csv", "tsv", "ods"];

pub fn formats(ar: bool) -> Vec<Format> {
    let f = |ext, en: &str, a: &str, full| Format {
        ext,
        label: if ar { a } else { en }.into(),
        full,
    };
    vec![
        f("xlsx", "Excel workbook", "مصنف Excel", true),
        f(
            "ods",
            "OpenDocument spreadsheet",
            "جدول OpenDocument",
            false,
        ),
        f(
            "csv",
            "CSV, this sheet only",
            "ملف CSV لهذه الورقة فقط",
            false,
        ),
        f(
            "tsv",
            "TSV, this sheet only",
            "ملف TSV لهذه الورقة فقط",
            false,
        ),
    ]
}
/// Parses a file on a worker thread, recalculation included.
pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Opened, String> {
    let (book, ext) = read(&bytes, ext)?;
    let calc = Calc::new(&book);
    let mut book = book;
    let mut calc = calc;
    match ext.1 {
        // This also brings the date and other changing results up to now.
        Some(m) => calc.some(&mut book, &m),
        None => calc.all(&mut book),
    }
    let doc = Doc::with(book, calc);
    let ext = ext.0;
    Ok(Box::new(move || Box::new(Daftar::new(doc, ext, false))))
}
type Missing = Option<Vec<(u32, Cell)>>;
pub fn read(bytes: &[u8], ext: &str) -> Result<(Book, (&'static str, Missing)), String> {
    match ext {
        "xlsx" | "xlsm" => {
            let (mut b, missing) = xlsx_read::read(bytes)?;
            // A macro workbook is saved as a plain one, without its macros.
            if ext == "xlsm" && !b.lost.contains(&xlsx_read::lost::MACROS) {
                Arc::make_mut(&mut b.lost).push(xlsx_read::lost::MACROS);
            }
            Ok((
                b,
                (if ext == "xlsm" { "xlsm" } else { "xlsx" }, Some(missing)),
            ))
        }
        "ods" => ods::read(bytes).map(|b| (b, ("ods", None))),
        "csv" | "tsv" => {
            let text = csv::decode(bytes);
            let d = if ext == "tsv" {
                '\t'
            } else {
                csv::delimiter(&text)
            };
            let mut b = Book::new("Sheet1");
            if !csv::load(&mut b, 0, cell(0, 0), &text, d) {
                return Err("This file has more rows or columns than a sheet can hold.".into());
            }
            Ok((b, (if ext == "tsv" { "tsv" } else { "csv" }, None)))
        }
        _ => Err(format!("Daftar cannot open .{ext} files.")),
    }
}
pub fn losses(d: &Daftar, ar: bool) -> Vec<String> {
    let mut out: Vec<String> = xlsx_write::losses(d.book())
        .iter()
        .map(|x| x[ar as usize].to_string())
        .collect();
    let mut add = |en: &str, a: &str| out.push(if ar { a } else { en }.into());
    let b = d.book();
    match d.ext {
        "csv" | "tsv" => {
            if b.sheets.len() > 1 {
                add("Other sheets", "الأوراق الأخرى");
            }
            let s = d.sheet();
            let mut formulas = false;
            s.each_formula(|_, _, _| formulas = true);
            if formulas {
                add(
                    "Formulas, which are saved as their results",
                    "الصيغ، إذ تُحفظ نتائجها",
                );
            }
            if b.styles.all().len() > 2 || !s.merges.is_empty() {
                add("Formatting", "التنسيق");
            }
            if !s.objects.is_empty() {
                add("Charts and pictures", "الرسوم والصور");
            }
        }
        "ods" => out.extend(ods::losses(b).iter().map(|x| x[ar as usize].to_string())),
        _ => {}
    }
    out
}
impl Daftar {
    /// The workbook with the zoom of each sheet as it is on screen.
    fn snapshot(&self) -> Book {
        let mut b = self.doc.book.clone();
        for i in 0..b.sheets.len() {
            let id = b.sheets[i].id;
            if let Some(z) = self
                .views
                .get(&id)
                .map(|v| v.zoom)
                .filter(|z| *z != b.sheets[i].zoom)
            {
                b.sheet_mut(i).zoom = z;
            }
        }
        b
    }
    pub fn save_as(&mut self, ext: &str) -> Result<SaveJob, String> {
        let mut b = self.snapshot();
        let p: &Props = &b.props;
        if p.application.is_empty() {
            Arc::make_mut(&mut b.props).application = "Warraq Daftar".into();
        }
        let i = b.active;
        match ext {
            "xlsx" => Ok(Box::new(move || xlsx_write::write(&b, ""))),
            "ods" => Ok(Box::new(move || ods::write(&b))),
            "csv" => Ok(Box::new(move || {
                Ok(csv::write(&b, i, ',', true).into_bytes())
            })),
            "tsv" => Ok(Box::new(move || {
                Ok(csv::write(&b, i, '\t', true).into_bytes())
            })),
            _ => Err(format!("Daftar cannot save .{ext} files.")),
        }
    }
}
