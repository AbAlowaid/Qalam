//! Read-only OOXML text previews. Never extract to disk, dereference external
//! relationships, evaluate formulas or process macros.
use quick_xml::{
    events::{BytesStart, Event},
    Reader,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek},
    path::Path,
};
use zip::ZipArchive;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const XML_LIMIT: usize = 48 << 20;
const TEXT_LIMIT: usize = 8 << 20;
const PAGES: usize = 2048;

pub fn read(path: &Path) -> std::result::Result<Vec<String>, String> {
    let file = File::open(path).map_err(|_| "io")?;
    if file.metadata().map_err(|_| "io")?.len() > 128 << 20 {
        return Err("large".into());
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    preview(file, &ext).map_err(|e| {
        if e.to_string() == "large" {
            "large".into()
        } else {
            "invalid".into()
        }
    })
}

struct Package<R>(ZipArchive<R>, usize);
impl<R: Read + Seek> Package<R> {
    fn xml(&mut self, name: &str) -> Result<String> {
        let mut entry = self.0.by_name(name)?;
        let limit = self.1.min(24 << 20);
        if entry.size() > limit as u64 {
            return Err("large".into());
        }
        let mut xml = String::new();
        entry
            .by_ref()
            .take(limit as u64 + 1)
            .read_to_string(&mut xml)?;
        if xml.len() > limit {
            return Err("large".into());
        }
        self.1 -= xml.len();
        Ok(xml)
    }
}

enum Token<'a> {
    Start(&'a BytesStart<'a>),
    End(&'a [u8]),
    Text(&'a str),
}
fn walk(xml: &str, mut visit: impl FnMut(Token<'_>) -> Result<()>) -> Result<()> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut depth = 0usize;
    let mut root = false;
    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                if depth == 0 && root {
                    return Err("multiple roots".into());
                }
                root = true;
                depth += 1;
                if depth > 128 || e.len() > 65536 {
                    return Err("large".into());
                }
                visit(Token::Start(&e))?;
            }
            Event::End(e) => {
                depth = depth.checked_sub(1).ok_or("missing start")?;
                visit(Token::End(e.local_name().as_ref()))?
            }
            Event::Text(e) => visit(Token::Text(&e.decode()?))?,
            Event::CData(e) => visit(Token::Text(&e.decode()?))?,
            Event::GeneralRef(e) => {
                if let Some(ch) = e.resolve_char_ref()? {
                    visit(Token::Text(ch.encode_utf8(&mut [0; 4])))?
                } else {
                    visit(Token::Text(
                        quick_xml::escape::resolve_predefined_entity(&e.decode()?)
                            .ok_or("unknown entity")?,
                    ))?
                }
            }
            Event::DocType(_) => return Err("DTD".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !root || depth != 0 {
        return Err("incomplete XML".into());
    }
    Ok(())
}
fn attr(e: &BytesStart<'_>, name: &[u8]) -> Result<Option<String>> {
    for a in e.attributes() {
        let a = a?;
        if a.key.local_name().as_ref() == name {
            return Ok(Some(a.unescape_value()?.into_owned()));
        }
    }
    Ok(None)
}
fn push(out: &mut String, s: &str, remaining: &mut usize) -> Result<()> {
    *remaining = remaining.checked_sub(s.len()).ok_or("large")?;
    if s.contains('\0') {
        return Err("nul".into());
    }
    out.push_str(s);
    Ok(())
}

fn prose(xml: &str, word: bool, left: &mut usize) -> Result<Vec<String>> {
    let mut pages = Vec::new();
    let mut text = String::new();
    let mut inside = false;
    let mut deleted = 0;
    walk(xml, |token| {
        match token {
            Token::Start(e) => match e.local_name().as_ref() {
                b"del" | b"moveFrom" => deleted += 1,
                b"t" => inside = true,
                b"tab" if deleted == 0 => push(&mut text, "\t", left)?,
                b"br" if deleted == 0 && word && attr(e, b"type")?.as_deref() == Some("page") => {
                    if pages.len() + 1 >= PAGES {
                        return Err("large".into());
                    }
                    pages.push(std::mem::take(&mut text));
                }
                b"br" | b"cr" if deleted == 0 => push(&mut text, "\r\n", left)?,
                _ => {}
            },
            Token::End(b"del" | b"moveFrom") => deleted -= 1,
            Token::End(b"t") => inside = false,
            Token::End(b"p") if deleted == 0 => push(&mut text, "\r\n", left)?,
            Token::Text(s) if inside && deleted == 0 => push(&mut text, s, left)?,
            _ => {}
        }
        Ok(())
    })?;
    pages.push(text);
    Ok(pages)
}

fn shared_strings(xml: &str) -> Result<Vec<String>> {
    let mut list = Vec::new();
    let mut text = String::new();
    let mut inside = false;
    let mut left = TEXT_LIMIT;
    walk(xml, |token| {
        match token {
            Token::Start(e) if e.local_name().as_ref() == b"t" => inside = true,
            Token::Text(s) if inside => push(&mut text, s, &mut left)?,
            Token::End(b"t") => inside = false,
            Token::End(b"si") => {
                if list.len() >= 250_000 {
                    return Err("large".into());
                }
                list.push(std::mem::take(&mut text))
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(list)
}

fn sheet(xml: &str, strings: &[String], left: &mut usize) -> Result<String> {
    let mut out = String::new();
    let mut col = 0usize;
    let mut row = 0usize;
    let mut kind = None;
    let mut value = String::new();
    let mut formula = String::new();
    let mut content = false;
    let mut in_formula = false;
    walk(xml, |token| {
        match token {
            Token::Start(e) => match e.local_name().as_ref() {
                b"row" => {
                    col = 0;
                    let target = attr(e, b"r")?
                        .map(|r| r.parse::<usize>())
                        .transpose()?
                        .unwrap_or(row + 1);
                    if target <= row || target > 1_048_576 {
                        return Err("invalid row".into());
                    }
                    for _ in row + 1..target {
                        push(&mut out, "\r\n", left)?
                    }
                    row = target;
                }
                b"c" => {
                    let mut target = col + 1;
                    if let Some(address) = attr(e, b"r")? {
                        target = 0;
                        for b in address.bytes().take_while(u8::is_ascii_uppercase) {
                            target = target * 26 + usize::from(b - b'A' + 1);
                            if target > 16384 {
                                return Err("invalid column".into());
                            }
                        }
                    }
                    if target <= col || target > 16384 {
                        return Err("invalid column".into());
                    }
                    for _ in col.max(1)..target {
                        push(&mut out, "\t", left)?
                    }
                    col = target;
                    kind = attr(e, b"t")?;
                    value.clear();
                    formula.clear();
                }
                b"t" | b"v" => content = true,
                b"f" => in_formula = true,
                _ => {}
            },
            Token::End(b"t" | b"v") => content = false,
            Token::End(b"f") => in_formula = false,
            Token::Text(s) if content => value.push_str(s),
            Token::Text(s) if in_formula => formula.push_str(s),
            Token::End(b"c") => {
                if value.is_empty() && !formula.is_empty() {
                    push(&mut out, "=", left)?;
                    push(&mut out, &formula, left)?;
                } else {
                    let s = match kind.as_deref() {
                        Some("s") => strings
                            .get(value.parse::<usize>()?)
                            .ok_or("invalid string index")?
                            .as_str(),
                        Some("b") if value == "1" => "TRUE",
                        Some("b") if value == "0" => "FALSE",
                        _ => &value,
                    };
                    if s.contains(['\t', '\n', '\r', '"']) {
                        push(&mut out, "\"", left)?;
                        push(&mut out, &s.replace('"', "\"\""), left)?;
                        push(&mut out, "\"", left)?;
                    } else {
                        push(&mut out, s, left)?;
                    }
                }
            }
            Token::End(b"row") => push(&mut out, "\r\n", left)?,
            _ => {}
        }
        Ok(())
    })?;
    Ok(out)
}

fn preview(file: impl Read + Seek, ext: &str) -> Result<Vec<String>> {
    let mut pkg = Package(ZipArchive::new(file)?, XML_LIMIT);
    if pkg.0.len() > 32768 {
        return Err("large".into());
    }
    let mut left = TEXT_LIMIT;
    let (base, main, folder, tag) = match ext {
        "docx" | "docm" | "dotx" => return prose(&pkg.xml("word/document.xml")?, true, &mut left),
        "pptx" | "pptm" | "ppsx" | "potx" => ("ppt", "presentation", "slides", b"sldId".as_slice()),
        "xlsx" | "xlsm" => ("xl", "workbook", "worksheets", b"sheet".as_slice()),
        _ => return Err("unsupported".into()),
    };
    let mut rels = HashMap::new();
    walk(&pkg.xml(&format!("{base}/_rels/{main}.xml.rels"))?, |tok| {
        if let Token::Start(e) = tok {
            if e.local_name().as_ref() == b"Relationship"
                && attr(e, b"TargetMode")?.as_deref() != Some("External")
            {
                let target = attr(e, b"Target")?.ok_or("missing target")?;
                let name = target
                    .strip_prefix('/')
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{base}/{target}"));
                if name.starts_with(&format!("{base}/{folder}/"))
                    && name.ends_with(".xml")
                    && !name.contains("..")
                {
                    if rels.len() >= PAGES {
                        return Err("large".into());
                    }
                    rels.insert(attr(e, b"Id")?.ok_or("missing id")?, name);
                }
            }
        }
        Ok(())
    })?;
    let mut order = Vec::new();
    walk(&pkg.xml(&format!("{base}/{main}.xml"))?, |tok| {
        if let Token::Start(e) = tok {
            if e.local_name().as_ref() == tag {
                if order.len() >= PAGES {
                    return Err("large".into());
                }
                for a in e.attributes() {
                    let a = a?;
                    if a.key.as_ref().ends_with(b":id") {
                        order.push(
                            rels.get(a.unescape_value()?.as_ref())
                                .ok_or("missing part")?,
                        );
                        break;
                    }
                }
            }
        }
        Ok(())
    })?;
    if order.is_empty() {
        return Err("no pages".into());
    }
    let strings = if base == "xl" && pkg.0.index_for_name("xl/sharedStrings.xml").is_some() {
        shared_strings(&pkg.xml("xl/sharedStrings.xml")?)?
    } else {
        Vec::new()
    };
    let mut pages = Vec::new();
    for path in order {
        let xml = pkg.xml(path)?;
        if base == "xl" {
            pages.push(sheet(&xml, &strings, &mut left)?)
        } else {
            pages.extend(prose(&xml, false, &mut left)?)
        }
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{write::SimpleFileOptions, ZipWriter};
    fn archive(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, text) in files {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap()
    }
    #[test]
    fn word_mixed_scripts_and_pages() {
        let file = archive(&[(
            "word/document.xml",
            r#"<w:document><w:p><w:t>قلم &amp; English</w:t><w:del><w:t>deleted</w:t></w:del><w:br w:type="page"/><w:t>&#x41;</w:t></w:p></w:document>"#,
        )]);
        assert_eq!(preview(file, "docx").unwrap(), ["قلم & English", "A\r\n"]);
    }
    #[test]
    fn presentation_follows_relationship_order() {
        let file = archive(&[
            (
                "ppt/presentation.xml",
                r#"<p:presentation><p:sldId id="3" r:id="two"/><p:sldId id="4" r:id="one"/></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<Relationships><Relationship Id="one" Target="slides/slide1.xml"/><Relationship Id="two" Target="/ppt/slides/slide2.xml"/></Relationships>"#,
            ),
            ("ppt/slides/slide1.xml", "<a:p><a:t>One</a:t></a:p>"),
            ("ppt/slides/slide2.xml", "<a:p><a:t>Two</a:t></a:p>"),
        ]);
        assert_eq!(preview(file, "pptx").unwrap(), ["Two\r\n", "One\r\n"]);
    }
    #[test]
    fn workbook_sparse_cells_and_rich_strings() {
        let file = archive(&[
            (
                "xl/workbook.xml",
                r#"<workbook><sheet r:id="s"/></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships><Relationship Id="s" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/sharedStrings.xml",
                "<sst><si><r><t>دفتر</t></r><r><t>!</t></r></si></sst>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><row r="2"><c r="B2" t="s"><v>0</v></c><c r="D2"><f>2+2</f><v>4</v></c><c r="E2"><f>D2</f></c></row></worksheet>"#,
            ),
        ]);
        assert_eq!(
            preview(file, "xlsx").unwrap(),
            ["\r\n\tدفتر!\t\t4\t=D2\r\n"]
        );
    }
    #[test]
    fn sheet_delimiters_stay_inside_cells() {
        let xml = "<row><c><v>a\tb\"c</v></c><c><v>two</v></c></row>";
        let tsv = sheet(xml, &[], &mut 99).unwrap();
        assert_eq!(
            crate::grid::tsv_to_csv(&tsv).unwrap(),
            "\"a\tb\"\"c\",two\r\n"
        );
    }
    #[test]
    fn rejects_malformed_and_excessive_data() {
        for xml in [
            "<!DOCTYPE x><x/>",
            "<unclosed>",
            "<x>&bad;</x>",
            "<x><t>too much</t></x>",
        ] {
            assert!(prose(xml, true, &mut 3).is_err());
        }
        assert!(sheet(r#"<row><c r="XFE1"/></row>"#, &[], &mut 100).is_err());
        assert!(sheet(r#"<row><c t="s"><v>8</v></c></row>"#, &[], &mut 100).is_err());
    }
}
