//! Opening and saving in each format.
use crate::{build::*, docx, html, md, model::*, rtf};
use std::sync::Arc;
use warraq_ui::text::first_strong;
pub type Notes = Vec<(&'static str, &'static str)>;
pub const HTML_NOTE: (&str, &str) = (
    "Only the text, its formatting and embedded pictures were kept from this web page. Scripts and layout were dropped.",
    "حُفظ النص وتنسيقه والصور المضمنة فقط من هذه الصفحة. أُسقطت السكربتات والتخطيط.",
);
pub fn read(b: &[u8], ext: &str) -> Result<(Doc, Notes), String> {
    // Some programs give RTF and HTML files a Word extension.
    if b.starts_with(b"{\\rtf") {
        return rtf::read(b, false);
    }
    match ext {
        "docx" | "docm" | "dotx" => docx::read(b).map(|d| (d, vec![])),
        "rtf" => Err("not an RTF file".into()),
        "html" | "htm" => {
            let (t, _) = decode(b);
            let rtl = html_rtl(&t);
            let mut d = Doc::blank(rtl);
            let mut v = html::read(&mut d, &t);
            if !matches!(v.last(), Some(Block::Para(_))) {
                v.push(text_para(&d, PFmt::default(), ""))
            }
            d.body = Arc::new(v);
            Ok((d, vec![HTML_NOTE]))
        }
        _ => {
            let (t, f) = decode(b);
            let mut d = Doc::blank(first_strong(&t).unwrap_or(false));
            d.text_file = f;
            if ext == "md" || ext == "markdown" {
                return Ok((md::read(&t, d), vec![]));
            }
            d.styles = Arc::new(Styles::builtin("Arial", 12., 1.15, 0.));
            let t = t.strip_suffix('\n').unwrap_or(&t);
            let v = t
                .split('\n')
                .map(|l| text_para(&d, PFmt::default(), &l.replace([OBJ, '\0'], "\u{fffd}")))
                .collect();
            d.body = Arc::new(v);
            Ok((d, vec![]))
        }
    }
}
fn html_rtl(t: &str) -> bool {
    let head: String = t.chars().take(4000).collect::<String>().to_lowercase();
    if let Some(i) = head.find("<html").or_else(|| head.find("<body")) {
        let tag = &head[i..head[i..].find('>').map_or(head.len(), |e| i + e)];
        if tag.contains("rtl") {
            return true;
        }
    }
    head.contains("<body dir=\"rtl\"")
}
/// Lines of text. Cells of a row are separated by tabs.
pub fn text(b: &[Block]) -> String {
    fn walk(b: &[Block], out: &mut Vec<String>) {
        for b in b {
            match b {
                Block::Para(p) => out.push(
                    p.text
                        .chars()
                        .filter(|c| *c != OBJ)
                        .map(|c| if c == LINE_BREAK { '\n' } else { c })
                        .collect(),
                ),
                Block::Table(t) => {
                    for r in &t.rows {
                        let v: Vec<String> = r
                            .cells
                            .iter()
                            .map(|c| {
                                let mut v = vec![];
                                walk(&c.blocks, &mut v);
                                v.join(" ")
                            })
                            .collect();
                        out.push(v.join("\t"))
                    }
                }
                Block::Raw(r) => out.push(r.text.clone()),
            }
        }
    }
    let mut v = vec![];
    walk(b, &mut v);
    v.join("\n")
}
pub fn write(d: &Doc, ext: &str) -> Result<Vec<u8>, String> {
    Ok(match ext {
        "docx" => return plain_docx(docx::write(d)?),
        "docm" | "dotx" => return docx::write(d),
        "rtf" => rtf::write(d, &d.body, true).into_bytes(),
        "html" | "htm" => html::write(d, &d.body, "Midad").into_bytes(),
        "md" | "markdown" => encode(&md::write(d), d.text_file),
        "txt" | "text" => {
            let mut t = text(&d.body);
            if d.text_file.last_newline {
                t.push('\n')
            }
            encode(&t, d.text_file)
        }
        _ => return Err(format!("Midad cannot write .{ext} files.")),
    })
}
/// Word refuses a `.docx` that says it is a template or has macros, as a file opened from those formats does.
fn plain_docx(b: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut p = warraq_ooxml::Package::read(&b)?;
    let Some(t) = p
        .get("[Content_Types].xml")
        .map(|t| String::from_utf8_lossy(t).into_owned())
    else {
        return Ok(b);
    };
    const MAIN: &str =
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
    let mut n = t.clone();
    for k in [
        "application/vnd.ms-word.document.macroEnabled.main+xml",
        "application/vnd.ms-word.template.macroEnabledTemplate.main+xml",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
    ] {
        n = n.replace(k, MAIN)
    }
    if n == t {
        return Ok(b);
    }
    let macros: Vec<String> = p
        .parts
        .keys()
        .filter(|k| k.contains("vbaProject") || k.contains("vbaData"))
        .cloned()
        .collect();
    p.set("[Content_Types].xml", n);
    for m in &macros {
        p.parts.remove(m);
    }
    let rels = warraq_ooxml::rels_path(&p.main_part().unwrap_or_default());
    if let Some(mut x) = p.xml(&rels).filter(|_| !macros.is_empty()) {
        x.children.retain(|c| !matches!(c, warraq_ooxml::Content::Node(n) if n.attr("Target").is_some_and(|t| t.contains("vbaProject"))));
        p.set(&rels, x.document())
    }
    if let Some(mut x) = p.xml("[Content_Types].xml").filter(|_| !macros.is_empty()) {
        x.children.retain(|c| !matches!(c, warraq_ooxml::Content::Node(n) if n.attr("PartName").is_some_and(|t| t.contains("vba"))));
        p.set("[Content_Types].xml", x.document())
    }
    p.write()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_files_are_kept_exactly() {
        let wide = |s: &str| {
            [0xff, 0xfe]
                .into_iter()
                .chain(s.encode_utf16().flat_map(u16::to_le_bytes))
                .collect::<Vec<u8>>()
        };
        for b in [
            b"one\r\n\r\ntwo\r\n".to_vec(),
            "\u{feff}نص\nab\tc".as_bytes().to_vec(),
            vec![],
            b"\n".to_vec(),
            b"a\n\n\n".to_vec(),
            wide("سطر\r\nx"),
            vec![0xc7, 0xe1, b'\n', 0xd3],
            b"page\x0cnext\n".to_vec(),
        ] {
            let (d, _) = read(&b, "txt").unwrap();
            assert_eq!(write(&d, "txt").unwrap(), b);
        }
    }
    #[test]
    fn web_pages() {
        let page = r#"<html dir=rtl><head><style>.big{font-size:20pt}</style><script>x<p>no</script></head><body><h1>عنوان</h1><p class=big>نص <b>عريض</b> &amp; <a href="javascript:alert(1)">bad</a> <a href="https://a.b">good</a><p>two<br>lines<ul><li>a<ul><li>b</ul><li>c</ul><table><tr><td rowspan=2>1<td colspan=2>2<tr><td>3<td>4</table><img src="http://x/y.png">"#;
        let (d, n) = read(page.as_bytes(), "html").unwrap();
        assert!(d.rtl && n.len() == 1);
        assert_eq!(
            d.plain(),
            "عنوان\nنص عريض & bad good\ntwo\nlines\na\nb\nc\n1\n2\n3\n4\n"
        );
        let Block::Para(p) = &d.body[1] else { panic!() };
        assert!(p.runs.iter().all(|r| (r.1.size - 20. * PT).abs() < 0.01));
        assert_eq!(p.runs.iter().filter(|r| r.1.link.is_some()).count(), 1);
        let t = d
            .body
            .iter()
            .find_map(|b| {
                if let Block::Table(t) = b {
                    Some(t)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(t.cols.len(), 3);
        // Our own export opens the same way.
        let (r, _) = read(&write(&d, "html").unwrap(), "html").unwrap();
        assert_eq!(r.plain(), d.plain());
        let _ = read("<table>".repeat(9000).as_bytes(), "html");
        let _ = read("<div><p>".repeat(9000).as_bytes(), "html");
        // Lists pasted from Word.
        let mut d = Doc::blank(false);
        let v = html::read(&mut d, "<p class=MsoListParagraph style='text-indent:-.25in;mso-list:l0 level1 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>1.<span style='font:7.0pt \"Times New Roman\"'>&nbsp; </span></span><![endif]>Item</p>");
        let Block::Para(p) = &v[0] else { panic!() };
        assert_eq!(p.text, "Item");
        assert_eq!(
            &*d.num(p.fmt.list.unwrap().num).unwrap().levels[0].fmt,
            "decimal"
        );
    }
}
