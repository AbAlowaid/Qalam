//! What saving in the source format would drop or change.
use crate::{editor::Midad, md, model::*};
use warraq_ui::text::Align;
#[derive(Default)]
struct Seen {
    pictures: bool,
    notes: bool,
    tables: bool,
    merged: bool,
    look: bool,
    align: bool,
    nested: bool,
    raw: bool,
    webp: bool,
    revisions: bool,
}
fn walk(d: &Doc, b: &[Block], deep: bool, s: &mut Seen) {
    for b in b {
        match b {
            Block::Para(p) => {
                let base = d.styles.get(p.fmt.style_id());
                if !md::is_code(p) {
                    s.align |= p.fmt.align.is_some_and(|a| a != Align::Start)
                        || p.fmt.before.is_some()
                        || p.fmt.first.is_some()
                        || p.fmt.line.is_some()
                        || p.fmt.shade.is_some();
                    for r in &p.runs {
                        let (x, y) = (&r.1, &base.latin);
                        s.look |= (x.underline && x.link.is_none())
                            || (x.color != y.color && x.link.is_none())
                            || x.highlight.is_some()
                            || x.script != 0
                            || ((x.size - y.size).abs() > 0.1
                                && (x.size - base.cs.size).abs() > 0.1)
                            || (x.family != y.family
                                && x.family != base.cs.family
                                && &*x.family != crate::build::MONO)
                    }
                }
                for r in p.runs.iter().filter(|r| r.1.object != 0) {
                    match d.obj(r.1.object).map(|o| &**o) {
                        Some(Obj::Picture(p)) => {
                            s.pictures = true;
                            s.webp |= !matches!(p.ext, "png" | "jpeg")
                        }
                        Some(Obj::Footnote(_)) => s.notes = true,
                        Some(Obj::Raw { .. }) => s.raw = true,
                        Some(Obj::Ext {
                            change: Some(_), ..
                        }) => s.revisions = true,
                        _ => {}
                    }
                }
            }
            Block::Table(t) => {
                s.tables = true;
                s.nested |= deep;
                for c in t.rows.iter().flat_map(|r| &r.cells) {
                    s.merged |= c.span > 1 || c.merge != VMerge::None;
                    walk(d, &c.blocks, true, s)
                }
            }
            Block::Raw(_) => s.raw = true,
        }
    }
}
pub fn list(e: &Midad, ar: bool) -> Vec<String> {
    let d = &e.doc;
    let mut v: Vec<String> = e
        .notes
        .iter()
        .map(|n| if ar { n.1 } else { n.0 }.to_owned())
        .collect();
    if matches!(e.ext.as_str(), "docx" | "docm" | "dotx") {
        return v;
    }
    let mut s = Seen::default();
    walk(d, &d.body, false, &mut s);
    let mut add = |on: bool, en: &str, a: &str| {
        if on {
            v.push(if ar { a } else { en }.to_owned())
        }
    };
    let heads = !d.hf.is_empty();
    match e.ext.as_str() {
        "txt" | "text" => {
            let styled = s.look
                || s.align
                || d.body.iter().any(|b| matches!(b, Block::Para(p) if p.fmt.style.is_some() || p.fmt.list.is_some() || p.runs.iter().any(|r| r.1.weight != d.styles.fallback.latin.weight || r.1.italic || r.1.link.is_some())));
            add(
                styled,
                "Formatting is not kept in text files.",
                "التنسيق لا يُحفظ في الملفات النصية.",
            );
            add(
                s.tables,
                "Tables become lines with tabs.",
                "تتحول الجداول إلى أسطر تفصلها علامات جدولة.",
            );
            add(s.pictures, "Pictures are left out.", "تُحذف الصور.");
            add(
                s.notes || heads,
                "Headers, footers and footnotes are left out.",
                "تُحذف الترويسات والتذييلات والحواشي.",
            )
        }
        "md" | "markdown" => {
            add(
                s.look,
                "Markdown has no fonts, sizes, colours or underline.",
                "لا يحفظ ماركداون الخطوط والأحجام والألوان والتسطير.",
            );
            add(
                s.align,
                "Alignment, indents and spacing are left out.",
                "تُحذف المحاذاة والمسافات البادئة والتباعد.",
            );
            add(
                s.merged || s.nested,
                "Merged cells become separate cells.",
                "تصبح الخلايا المدمجة خلايا منفصلة.",
            );
            add(
                s.notes || heads,
                "Headers, footers and footnotes are left out.",
                "تُحذف الترويسات والتذييلات والحواشي.",
            )
        }
        "html" | "htm" => {
            add(
                true,
                "The page is written again from its text. Its own styles and scripts are not kept.",
                "تُكتب الصفحة من جديد من نصها، ولا تُحفظ أنماطها وسكربتاتها.",
            );
            add(
                s.notes || heads,
                "Headers, footers and footnote text are left out.",
                "تُحذف الترويسات والتذييلات ونصوص الحواشي.",
            )
        }
        "rtf" => {
            add(
                s.nested,
                "Tables inside cells become tabbed lines.",
                "تتحول الجداول داخل الخلايا إلى أسطر بعلامات جدولة.",
            );
            add(
                s.webp,
                "Pictures other than PNG and JPEG are left out.",
                "تُحذف الصور غير PNG وJPEG.",
            );
            add(
                s.revisions,
                "Tracked changes are saved as accepted.",
                "تُحفظ التغييرات المتتبعة على أنها مقبولة.",
            );
            add(
                d.sections().len() > 1,
                "Section layouts become one page layout.",
                "تصبح تخطيطات المقاطع تخطيطاً واحداً.",
            )
        }
        _ => {}
    }
    v
}
