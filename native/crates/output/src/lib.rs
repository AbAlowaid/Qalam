//! Printing, print preview and vector PDF export for any [`Pages`] document.
mod dialog;
mod job;
mod pdf;
pub mod printer;
pub mod sheet;
#[cfg(test)]
mod tests;

pub use dialog::{PrintAction, PrintDialog};
pub use job::print;
pub use sheet::{parse_range, Duplex, Orientation, Paper, PrintOptions, Scaling, Sheets};
use warraq_ui::editor::Pages;

/// Document properties stored in an exported PDF.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub title: String,
    pub author: String,
    /// Language tag such as "ar" or "en-US". Also selects the language of error messages.
    pub language: String,
}
/// Exports every page. Page sizes follow the document, text stays searchable.
pub fn pdf(pages: &dyn Pages, meta: &Meta) -> Result<Vec<u8>, String> {
    export(pages, meta, false)
}
fn export(pages: &dyn Pages, meta: &Meta, gray: bool) -> Result<Vec<u8>, String> {
    let ar = meta.language.starts_with("ar");
    if pages.count() == 0 {
        return Err(if ar {
            "لا توجد صفحات للتصدير."
        } else {
            "There are no pages to export."
        }
        .into());
    }
    pdf::write(pages, meta, gray).map_err(|e| {
        if ar {
            format!("تعذّر إنشاء ملف PDF. ({})", e.message())
        } else {
            format!("Could not create the PDF. ({})", e.message())
        }
    })
}
/// Exports with the page range, layout, scaling and grey choices of the print dialog.
pub fn pdf_with(pages: &dyn Pages, meta: &Meta, o: &PrintOptions) -> Result<Vec<u8>, String> {
    // One page per sheet keeps the document's own page sizes. Several share a real paper size.
    let a4 = Paper::a4();
    let default = (o.per_sheet > 1).then_some(&a4);
    let own = PrintOptions {
        orientation: if o.per_sheet > 1 || o.paper.is_some() {
            o.orientation
        } else {
            Orientation::Auto
        },
        // A file has no edges the printer cannot reach.
        paper: o.paper.clone().map(|p| Paper {
            margin: [0.; 4],
            ..p
        }),
        ..o.clone()
    };
    export(&Sheets::new(pages, &own, &[], default), meta, !o.color)
}
