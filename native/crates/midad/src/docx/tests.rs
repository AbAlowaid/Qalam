use super::*;
use crate::{build::*, model::*, ops};
use std::sync::Arc;
use warraq_ooxml::Package;
const HEAD: &str = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="w14">"#;
fn rel(id: &str, kind: &str, target: &str) -> String {
    format!(
        r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#
    )
}
/// A file with the markup the editor has to carry through.
pub fn sample() -> Vec<u8> {
    let w = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
    let rels = |s: String| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{s}</Relationships>"#
        )
    };
    let mut p = Package::default();
    let ct = |part: &str, kind: &str| {
        format!(
            r#"<Override PartName="/word/{part}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"/>"#
        )
    };
    p.set("[Content_Types].xml", format!(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="bin" ContentType="application/octet-stream"/>{}{}{}{}{}{}</Types>"#, ct("document", "document.main"), ct("styles", "styles"), ct("numbering", "numbering"), ct("header1", "header"), ct("footnotes", "footnotes"), ct("comments", "comments")));
    p.set(
        "_rels/.rels",
        rels(rel("rId1", "officeDocument", "word/document.xml")),
    );
    p.set(
        "word/_rels/document.xml.rels",
        rels(
            [
                rel("rId1", "styles", "styles.xml"),
                rel("rId2", "numbering", "numbering.xml"),
                rel("rId3", "header", "header1.xml"),
                rel("rId4", "footnotes", "footnotes.xml"),
                rel("rId5", "comments", "comments.xml"),
            ]
            .concat(),
        ),
    );
    p.set("word/custom.bin", b"keep me".to_vec());
    p.set("word/styles.xml", format!(r#"<w:styles {w}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="28"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="240"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:bCs/><w:color w:val="2F5496"/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style></w:styles>"#));
    p.set("word/numbering.xml", format!(r#"<w:numbering {w}><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="arabicAlpha"/><w:lvlText w:val="%1)"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="7"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#));
    p.set(
        "word/header1.xml",
        format!(r#"<w:hdr {w}><w:p><w:r><w:t>Top</w:t></w:r></w:p></w:hdr>"#),
    );
    p.set("word/footnotes.xml", format!(r#"<w:footnotes {w}><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> A note</w:t></w:r></w:p></w:footnote></w:footnotes>"#));
    p.set("word/comments.xml", format!(r#"<w:comments {w}><w:comment w:id="0" w:author="Sam" w:date="2026-01-02T00:00:00Z"><w:p><w:r><w:t>Check this</w:t></w:r></w:p></w:comment></w:comments>"#));
    p.set("word/document.xml", format!(r#"{HEAD}<w:body>
<w:p w14:paraId="00AA"><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:bookmarkStart w:id="1" w:name="top"/><w:r><w:t>Heading</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>
<w:p><w:pPr><w:framePr w:wrap="around"/><w:bidi/><w:jc w:val="left"/><w:rPr><w:rtl/></w:rPr></w:pPr><w:r><w:rPr><w:b/><w:bCs/><w:rtl/><w:lang w:bidi="ar-SA"/></w:rPr><w:t>نص عربي</w:t></w:r><w:commentRangeStart w:id="0"/><w:r><w:t xml:space="preserve"> and English</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:t>First</w:t></w:r><w:ins w:id="9" w:author="Sam" w:date="2026-01-02T00:00:00Z"><w:r><w:t xml:space="preserve"> added</w:t></w:r></w:ins><w:del w:id="10" w:author="Sam"><w:r><w:delText xml:space="preserve"> gone</w:delText></w:r></w:del></w:p>
<w:sdt><w:sdtPr><w:alias w:val="Box"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>Inside a control</w:t></w:r></w:p></w:sdtContent></w:sdt>
<w:tbl><w:tblPr><w:tblStyle w:val="None"/><w:tblW w:w="6000" w:type="dxa"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:vMerge w:val="restart"/><w:shd w:val="clear" w:color="auto" w:fill="FFEEDD"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:customXml w:element="x"><w:p><w:r><w:t>Odd</w:t></w:r></w:p></w:customXml>
<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:sectPr><w:headerReference w:type="default" r:id="rId3"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:lnNumType w:countBy="5"/></w:sectPr></w:body></w:document>"#));
    p.write().unwrap()
}
pub fn check(name: &str, bytes: &[u8]) {
    // Schema order and an independent reader, when the tools are installed.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/midad-out");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join(name);
    std::fs::write(&f, bytes).unwrap();
    let Ok(py) = std::env::var("MIDAD_PYTHON") else {
        return;
    };
    let tool = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../tests/tools/check-docx.py"
    );
    let o = std::process::Command::new(py)
        .arg(tool)
        .arg(&f)
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{name}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}
fn doc_xml(b: &[u8]) -> String {
    String::from_utf8(
        Package::read(b)
            .unwrap()
            .get("word/document.xml")
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}
#[test]
fn unknown_markup_survives_editing() {
    let src = sample();
    let mut d = read(&src).unwrap();
    assert_eq!(d.comments.len(), 1);
    assert_eq!(d.notes.len(), 1);
    assert!(d.plain().contains("نص عربي and English"), "{}", d.plain());
    let same = write(&d).unwrap();
    check("same.docx", &same);
    let x = doc_xml(&same);
    for k in [
        "w14:paraId=\"00AA\"",
        "framePr",
        "w:alias",
        "w:name=\"top\"",
        "lnNumType",
        "commentRangeStart",
        "w:delText",
        "w:author=\"Sam\"",
        "Odd",
        "tblStyle",
    ] {
        assert!(x.contains(k), "{k} lost");
    }
    // Edit the paragraph with the comment, frame and note.
    let st = d.styles.fallback.latin.clone();
    ops::insert_text(d.story_mut(Story::Body), &at(1, 0), "Edited ", &st);
    ops::insert_text(d.story_mut(Story::Body), &at(2, 0), "X", &st);
    let out = write(&d).unwrap();
    check("edited.docx", &out);
    let x = doc_xml(&out);
    for k in [
        "framePr",
        "commentRangeStart",
        "commentReference",
        "footnoteReference w:id=\"2\"",
        "w:lang w:bidi=\"ar-SA\"",
        "w:ins ",
        "w:delText",
        "numId w:val=\"7\"",
    ] {
        assert!(x.contains(k), "{k} lost in {x}");
    }
    assert_eq!(
        Package::read(&out).unwrap().get("word/custom.bin").unwrap(),
        b"keep me"
    );
    let back = read(&out).unwrap();
    assert!(back.plain().contains("Edited نص عربي and English"));
    assert_eq!(back.body.len(), d.body.len());
    // Deleting one end of a bookmark removes the other.
    let mut d = read(&src).unwrap();
    let a = ops::span(&d.body, &at(0, 0), &at(0, 4));
    ops::delete(d.story_mut(Story::Body), &a);
    let x = doc_xml(&write(&d).unwrap());
    assert_eq!(
        x.matches("bookmarkStart").count(),
        x.matches("bookmarkEnd").count()
    );
}
#[test]
fn new_document_round_trip() {
    let mut d = Doc::blank(true);
    let n = add_list(&mut d, "arabicAlpha");
    let mut v = vec![
        text_para(&d, styled("Heading1"), "عنوان"),
        text_para(&d, PFmt::default(), "نص عربي with English 123"),
    ];
    let f = PFmt {
        list: Some(ListRef { num: n, lvl: 0 }),
        ..Default::default()
    };
    v.push(text_para(&d, f.clone(), "بند"));
    let mut p = empty(
        &d,
        PFmt {
            shade: Some(Some(warraq_ui::theme::rgb(0xeeeeee))),
            tabs: Some(
                vec![Tab {
                    at: 96.,
                    kind: TabKind::End,
                    leader: '.',
                }]
                .into(),
            ),
            before: Some(8.),
            first: Some(-24.),
            start: Some(24.),
            ..Default::default()
        },
    );
    put(&d, &mut p, "bold", |s| s.weight = 700);
    put(&d, &mut p, " link", |s| {
        s.link = Some("https://example.com/a?b=1&c=2".into())
    });
    put(&d, &mut p, "\ttab\u{2028}line", |s| {
        s.highlight = Some(warraq_ui::theme::rgb(0xffff00));
        s.script = 1;
        s.color = Some(warraq_ui::theme::rgb(0x123456));
        s.size = 32.;
    });
    let png = png();
    let pic = picture(png, 500., Some((40., 30.)), "a <b>").unwrap();
    put_picture(
        &mut d,
        &mut p,
        Picture {
            wrap: ImgWrap::Square,
            ..pic
        },
    );
    v.push(Block::Para(Arc::new(p)));
    let mut t = ops::new_table(3, 3, 600., &d.styles.fallback.latin, true);
    ops::merge(
        &mut t,
        &ops::Span::Cells {
            table: vec![4],
            rows: (0, 1),
            cols: (0, 1),
        },
    );
    t.rows[2].header = false;
    t.rows[0].header = true;
    v.push(Block::Table(Arc::new(t)));
    v.push(text_para(
        &d,
        PFmt {
            section: Some(Arc::new(Section {
                w: 1000.,
                h: 700.,
                cols: 2,
                ..Default::default()
            })),
            ..Default::default()
        },
        "end of section",
    ));
    v.push(text_para(&d, PFmt::default(), "last"));
    d.body = Arc::new(v);
    d.hf = Arc::new(vec![Arc::new(HfPart {
        blocks: vec![text_para(&d, PFmt::default(), "رأس")],
        path: None,
        edited: true,
    })]);
    Arc::make_mut(&mut d.section).header[0] = Some(0);
    Arc::make_mut(&mut d.section).first = true;
    let b = write(&d).unwrap();
    check("new.docx", &b);
    let r = read(&b).unwrap();
    assert!(r.rtl);
    assert_eq!(r.plain(), d.plain());
    assert_eq!(r.body.len(), d.body.len());
    let (Block::Para(a), Block::Para(z)) = (&d.body[3], &r.body[3]) else {
        panic!()
    };
    assert_eq!(a.runs.len(), z.runs.len());
    for (x, y) in a.runs.iter().zip(&z.runs) {
        let (mut x, mut y) = (x.1.clone(), y.1.clone());
        (x.object, y.object) = (0, 0);
        assert_eq!(x, y);
    }
    assert_eq!(
        (a.fmt.first, a.fmt.start, a.fmt.shade, a.fmt.tabs.clone()),
        (z.fmt.first, z.fmt.start, z.fmt.shade, z.fmt.tabs.clone())
    );
    let (Block::Table(a), Block::Table(z)) = (&d.body[4], &r.body[4]) else {
        panic!()
    };
    assert!(z.rtl && z.rows[0].header);
    for (x, y) in a.rows.iter().zip(&z.rows) {
        assert_eq!(
            x.cells
                .iter()
                .map(|c| (c.span, c.merge))
                .collect::<Vec<_>>(),
            y.cells
                .iter()
                .map(|c| (c.span, c.merge))
                .collect::<Vec<_>>()
        );
    }
    let s = r.sections();
    assert_eq!((s.len(), s[0].1.cols, s[1].1.first), (2, 2, true));
    assert_eq!(r.hf.len(), 1);
}
pub fn png() -> Vec<u8> {
    unbase64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
}
#[test]
fn damaged_files_do_not_panic() {
    assert!(read(b"not a zip").is_err());
    assert!(read(&[]).is_err());
    let good = sample();
    let x = doc_xml(&good);
    let pkg = Package::read(&good).unwrap();
    // Cut and scrambled markup must open or fail, never crash.
    for i in (0..x.len()).step_by(97) {
        if !x.is_char_boundary(i) {
            continue;
        }
        let mut p = pkg.clone();
        p.set("word/document.xml", x.as_bytes()[..i].to_vec());
        let _ = read(&p.write().unwrap());
        let mut q = pkg.clone();
        q.set(
            "word/document.xml",
            x.replace("w:val=\"", &format!("w:val=\"-{i}9999999"))
                .into_bytes(),
        );
        if i % 970 == 0 {
            if let Ok(d) = read(&q.write().unwrap()) {
                let _ = write(&d);
            }
        }
    }
    let deep = format!(
        "{HEAD}<w:body>{}{}</w:body></w:document>",
        "<w:tbl><w:tr><w:tc>".repeat(3000),
        "</w:tc></w:tr></w:tbl>".repeat(3000)
    );
    let mut p = pkg.clone();
    p.set("word/document.xml", deep.into_bytes());
    let _ = read(&p.write().unwrap());
}
