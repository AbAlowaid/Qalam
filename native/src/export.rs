//! Fresh, macro-free OOXML packages. Editor data is always XML text, never
//! executable formulas, relationship targets, field codes or raw markup.
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};
type Result<T> = std::result::Result<T, String>;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XLS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const PPT: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const LIMIT: usize = 24 << 20;
struct Package {
    zip: ZipWriter<Cursor<Vec<u8>>>,
    types: String,
    remaining: usize,
}
impl Package {
    fn new(main: &str) -> Result<Self> {
        let mut p=Self{
            zip:ZipWriter::new(Cursor::new(Vec::new())),
            types:r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#.into(),
            remaining:48<<20,
        };
        p.rels("_rels/.rels", &relationship(1, "officeDocument", main))?;
        Ok(p)
    }
    fn add(&mut self, path: &str, kind: &str, xml: &str) -> Result<()> {
        if xml.len() > LIMIT || xml.len() > self.remaining {
            return Err("large".into());
        }
        self.remaining -= xml.len();
        if !kind.is_empty() {
            self.types.push_str(&format!(r#"<Override PartName="/{path}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>"#));
        }
        self.zip
            .start_file(
                path,
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .map_err(|_| "io")?;
        self.zip.write_all(xml.as_bytes()).map_err(|_| "io".into())
    }
    fn rels(&mut self, path: &str, links: &str) -> Result<()> {
        self.add(path,"",&format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{links}</Relationships>"#))
    }
    fn finish(mut self) -> Result<Vec<u8>> {
        let mut types = std::mem::take(&mut self.types);
        types.push_str("</Types>");
        self.add("[Content_Types].xml", "", &types)?;
        Ok(self.zip.finish().map_err(|_| "io")?.into_inner())
    }
}
fn relationship(id: usize, kind: &str, target: &str) -> String {
    format!(r#"<Relationship Id="rId{id}" Type="{REL}/{kind}" Target="{target}"/>"#)
}
fn rtl(s: &str) -> bool {
    s.chars().find(|c|c.is_alphabetic() || matches!(*c,'\u{200e}'|'\u{200f}')).is_some_and(|c|matches!(c,'\u{590}'..='\u{8ff}'|'\u{200f}'|'\u{fb1d}'..='\u{fdff}'|'\u{fe70}'..='\u{fefc}'))
}
fn escape(out: &mut String, text: &str) -> Result<()> {
    for c in text.chars() {
        if out.len() > LIMIT {
            return Err("large".into());
        }
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            '\u{fffe}' | '\u{ffff}' => return Err("invalid".into()),
            c if c < ' ' && !matches!(c, '\n' | '\t') => return Err("invalid".into()),
            c => out.push(c),
        }
    }
    Ok(())
}

pub fn docx(text: &str) -> Result<Vec<u8>> {
    if text.len() > 8 << 20 {
        return Err("large".into());
    }
    let mut p = Package::new("word/document.xml")?;
    let mut xml = String::from(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        xml.push_str("<w:p>");
        if rtl(line) {
            xml.push_str(r#"<w:pPr><w:bidi/><w:jc w:val="right"/></w:pPr>"#)
        }
        xml.push_str(r#"<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Arial"/><w:sz w:val="24"/><w:szCs w:val="28"/></w:rPr>"#);
        for (i, part) in line.split('\t').enumerate() {
            if xml.len() > LIMIT {
                return Err("large".into());
            }
            if i != 0 {
                xml.push_str("<w:tab/>")
            }
            xml.push_str(r#"<w:t xml:space="preserve">"#);
            escape(&mut xml, part)?;
            xml.push_str("</w:t>");
        }
        xml.push_str("</w:r></w:p>");
    }
    xml.push_str(r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#);
    p.add("word/document.xml", "wordprocessingml.document.main", &xml)?;
    p.finish()
}

fn column(mut n: usize) -> String {
    let mut result = String::new();
    while n > 0 {
        n -= 1;
        result.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26
    }
    result
}
pub fn xlsx(rows: &[Vec<String>]) -> Result<Vec<u8>> {
    if rows.len() > 1_048_576 {
        return Err("large".into());
    }
    let mut p = Package::new("xl/workbook.xml")?;
    p.add("xl/workbook.xml","spreadsheetml.sheet.main",&format!(r#"<workbook xmlns="{XLS}" xmlns:r="{REL}"><sheets><sheet name="Daftar" sheetId="1" r:id="rId1"/></sheets></workbook>"#))?;
    p.rels(
        "xl/_rels/workbook.xml.rels",
        &relationship(1, "worksheet", "worksheets/sheet1.xml"),
    )?;
    let dir = usize::from(
        rows.iter()
            .flatten()
            .find(|s| s.chars().any(char::is_alphabetic))
            .is_some_and(|s| rtl(s)),
    );
    let mut xml = format!(
        r#"<worksheet xmlns="{XLS}"><sheetViews><sheetView rightToLeft="{dir}" workbookViewId="0"/></sheetViews><sheetFormatPr defaultColWidth="18" defaultRowHeight="18"/><sheetData>"#
    );
    for (i, row) in rows.iter().enumerate() {
        if row.len() > 16384 || xml.len() > LIMIT {
            return Err("large".into());
        }
        let r = i + 1;
        xml.push_str(&format!(r#"<row r="{r}">"#));
        for (j, value) in row.iter().enumerate() {
            if xml.len() > LIMIT || value.encode_utf16().take(32768).count() > 32767 {
                return Err("large".into());
            }
            let col = column(j + 1);
            xml.push_str(&format!(
                r#"<c r="{col}{r}" t="inlineStr"><is><t xml:space="preserve">"#
            ));
            escape(&mut xml, value)?;
            xml.push_str("</t></is></c>");
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    p.add("xl/worksheets/sheet1.xml", "spreadsheetml.worksheet", &xml)?;
    p.finish()
}

fn theme() -> String {
    let mut xml = String::from(
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Warraq"><a:themeElements><a:clrScheme name="Warraq">"#,
    );
    for (name, color) in [
        ("dk1", "202225"),
        ("lt1", "FFFFFF"),
        ("dk2", "4C4844"),
        ("lt2", "FBF8F1"),
        ("accent1", "B8620A"),
        ("accent2", "2D5FA8"),
        ("accent3", "1B7A53"),
        ("accent4", "BF3B24"),
        ("accent5", "6242A1"),
        ("accent6", "218076"),
        ("hlink", "2D5FA8"),
        ("folHlink", "6242A1"),
    ] {
        xml.push_str(&format!(
            r#"<a:{name}><a:srgbClr val="{color}"/></a:{name}>"#
        ));
    }
    xml.push_str(r#"</a:clrScheme><a:fontScheme name="Warraq">"#);
    for kind in ["majorFont", "minorFont"] {
        xml.push_str(&format!(r#"<a:{kind}><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface="Arial"/></a:{kind}>"#));
    }
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let lines = format!(r#"<a:ln w="12700">{fill}</a:ln>"#).repeat(3);
    let fills = fill.repeat(3);
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    xml.push_str(&format!(r#"</a:fontScheme><a:fmtScheme name="Warraq"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#));
    xml
}
const GROUP: &str =
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
fn master(p: &mut Package) -> Result<()> {
    p.add("ppt/theme/theme1.xml", "theme", &theme())?;
    p.add("ppt/slideMasters/slideMaster1.xml","presentationml.slideMaster",&format!(r#"<p:sldMaster {PPT}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FBF8F1"/></a:solidFill></p:bgPr></p:bg><p:spTree>{GROUP}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#))?;
    p.rels(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        &(relationship(1, "slideLayout", "../slideLayouts/slideLayout1.xml")
            + &relationship(2, "theme", "../theme/theme1.xml")),
    )?;
    p.add("ppt/slideLayouts/slideLayout1.xml","presentationml.slideLayout",&format!(r#"<p:sldLayout {PPT} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{GROUP}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#))?;
    p.rels(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        &relationship(1, "slideMaster", "../slideMasters/slideMaster1.xml"),
    )
}
pub fn pptx(slides: &[String]) -> Result<Vec<u8>> {
    if slides.is_empty()
        || slides.len() > 2048
        || slides.iter().map(String::len).sum::<usize>() > 8 << 20
    {
        return Err("large".into());
    }
    let mut p = Package::new("ppt/presentation.xml")?;
    master(&mut p)?;
    let dir = usize::from(
        slides
            .iter()
            .find(|s| !s.trim().is_empty())
            .is_some_and(|s| rtl(s)),
    );
    let mut presentation = format!(
        r#"<p:presentation {PPT} rtl="{dir}"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>"#
    );
    let mut rels = relationship(1, "slideMaster", "slideMasters/slideMaster1.xml");
    for (i, text) in slides.iter().enumerate() {
        let n = i + 1;
        presentation.push_str(&format!(
            r#"<p:sldId id="{}" r:id="rId{}"/>"#,
            i + 256,
            n + 1
        ));
        rels.push_str(&relationship(
            n + 1,
            "slide",
            &format!("slides/slide{n}.xml"),
        ));
        let mut xml = format!(
            r#"<p:sld {PPT}><p:cSld><p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Minbar {n}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="457200"/><a:ext cx="10820400" cy="5943600"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" anchor="ctr"><a:normAutofit/></a:bodyPr><a:lstStyle/>"#
        );
        for (i, line) in text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .split('\n')
            .enumerate()
        {
            if xml.len() > LIMIT {
                return Err("large".into());
            }
            let (dir, align, lang) = if rtl(line) {
                (1, "r", "ar-SA")
            } else {
                (0, "l", "en-US")
            };
            let (size, bold, color) = if i == 0 {
                (3600, 1, "B8620A")
            } else {
                (2400, 0, "202225")
            };
            xml.push_str(&format!(r#"<a:p><a:pPr rtl="{dir}" algn="{align}"/><a:r><a:rPr lang="{lang}" sz="{size}" b="{bold}"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="Calibri"/><a:cs typeface="Arial"/></a:rPr><a:t>"#));
            escape(&mut xml, line)?;
            xml.push_str("</a:t></a:r></a:p>");
        }
        xml.push_str("</p:txBody></p:sp></p:spTree></p:cSld></p:sld>");
        p.add(
            &format!("ppt/slides/slide{n}.xml"),
            "presentationml.slide",
            &xml,
        )?;
        p.rels(
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            &relationship(1, "slideLayout", "../slideLayouts/slideLayout1.xml"),
        )?;
    }
    presentation.push_str(r#"</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#);
    p.add(
        "ppt/presentation.xml",
        "presentationml.presentation.main",
        &presentation,
    )?;
    p.rels("ppt/_rels/presentation.xml.rels", &rels)?;
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    fn part(bytes: Vec<u8>, name: &str) -> String {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    }
    #[test]
    fn formulas_remain_literal_and_indices_cross_z() {
        let mut row = vec!["قلم".to_owned(); 27];
        row[26] = "=A1&\"<f/>\"".into();
        let xml = part(xlsx(&[row]).unwrap(), "xl/worksheets/sheet1.xml");
        assert!(xml.contains(r#"rightToLeft="1""#));
        assert!(xml.contains(r#"r="AA1" t="inlineStr""#));
        assert!(xml.contains("=A1&amp;\"&lt;f/&gt;\""));
        assert!(!xml.contains("<f"));
        assert_eq!(column(16384), "XFD");
    }
    #[test]
    fn preserve_paragraph_direction_and_control_characters() {
        let xml = part(
            docx("Hello\tthere\r\nوَرَّاق & <test>").unwrap(),
            "word/document.xml",
        );
        assert_eq!(xml.matches("<w:p>").count(), 2);
        assert_eq!(xml.matches("<w:bidi/>").count(), 1);
        assert!(xml.contains("<w:tab/>"));
        assert!(xml.contains("وَرَّاق &amp; &lt;test&gt;"));
        let xml = part(
            pptx(&["قلم".into(), "دفتر\nWarraq".into()]).unwrap(),
            "ppt/slides/slide2.xml",
        );
        assert!(xml.contains(r#"rtl="1" algn="r""#));
        assert!(xml.contains(r#"rtl="0" algn="l""#));
    }
    #[test]
    fn refuse_invalid_xml_and_oversized_cells() {
        assert!(docx("a\0b").is_err());
        assert!(pptx(&["\u{b}".into()]).is_err());
        assert!(xlsx(&[vec!["🙌".repeat(16384)]]).is_err());
    }
}
