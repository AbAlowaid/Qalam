//! The four editors and the file types they open.
use warraq_ui::{editor::*, theme::Tool};
type Open = fn(Vec<u8>, &str) -> Result<Opened, String>;
pub struct Kind {
    pub tool: Tool,
    pub opens: &'static [&'static str],
    pub blank: fn(bool) -> Box<dyn Editor>,
    pub open: Open,
    /// Starting documents: (id, English name, Arabic name).
    pub templates: fn() -> Vec<(&'static str, &'static str, &'static str)>,
    pub from_template: fn(&str, bool) -> Box<dyn Editor>,
}
#[cfg(not(test))]
pub static KINDS: &[Kind] = &[
    Kind {
        tool: Tool::Qalam,
        opens: warraq_qalam::OPENS,
        blank: warraq_qalam::blank,
        open: warraq_qalam::open,
        templates: Vec::new,
        from_template: |_, ar| warraq_qalam::blank(ar),
    },
    Kind {
        tool: Tool::Daftar,
        opens: warraq_daftar::OPENS,
        blank: warraq_daftar::blank,
        open: warraq_daftar::open,
        templates: warraq_daftar::templates,
        from_template: warraq_daftar::from_template,
    },
    Kind {
        tool: Tool::Midad,
        opens: warraq_midad::OPENS,
        blank: warraq_midad::blank,
        open: warraq_midad::open,
        templates: warraq_midad::templates,
        from_template: warraq_midad::from_template,
    },
    Kind {
        tool: Tool::Minbar,
        opens: warraq_minbar::OPENS,
        blank: warraq_minbar::blank,
        open: warraq_minbar::open,
        templates: warraq_minbar::templates,
        from_template: warraq_minbar::from_template,
    },
];
#[cfg(test)]
pub static KINDS: &[Kind] = &[Kind {
    tool: Tool::Midad,
    opens: &["txt", "docx"],
    blank: |_| Box::new(crate::tests::Note::default()),
    open: |b, _| {
        let s = String::from_utf8(b).map_err(|_| "Not text".to_string())?;
        Ok(Box::new(move || Box::new(crate::tests::Note::new(&s)) as _))
    },
    templates: || vec![("letter", "Letter", "رسالة")],
    from_template: |_, _| Box::new(crate::tests::Note::new("Dear")),
}];
pub fn of(tool: Tool) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.tool == tool)
}
/// The longest matching known ending, so `a.daftar.json` is not just `json`.
pub fn for_name(name: &str) -> Option<(&'static Kind, &'static str)> {
    let n = name.to_lowercase();
    KINDS
        .iter()
        .flat_map(|k| k.opens.iter().map(move |e| (k, *e)))
        .filter(|(_, e)| n.strip_suffix(e).is_some_and(|r| r.ends_with('.')))
        .max_by_key(|(_, e)| e.len())
}
/// Shell command names mean the same everywhere.
pub fn role(tool: Tool, ar: bool) -> (&'static str, &'static str) {
    match (tool, ar) {
        (Tool::Qalam, false) => (
            "PDF editor",
            "Edit text, fill forms, sign and rearrange pages.",
        ),
        (Tool::Qalam, true) => ("محرر PDF", "حرّر النصوص، واملأ النماذج، ووقّع ورتّب الصفحات."),
        (Tool::Daftar, false) => (
            "Spreadsheets",
            "Work with Excel files, formulas, filters and charts.",
        ),
        (Tool::Daftar, true) => (
            "جداول البيانات",
            "اعمل على ملفات Excel والصيغ والفلاتر والرسوم البيانية.",
        ),
        (Tool::Midad, false) => (
            "Documents",
            "A word processor with proper Arabic typography.",
        ),
        (Tool::Midad, true) => ("المستندات", "معالج نصوص بطباعة عربية صحيحة."),
        (Tool::Minbar, false) => (
            "Presentations",
            "Slides that work right-to-left without extra effort.",
        ),
        (Tool::Minbar, true) => ("العروض", "شرائح تعمل من اليمين إلى اليسار بلا جهد إضافي."),
        (Tool::Warraq, _) => ("", ""),
    }
}
