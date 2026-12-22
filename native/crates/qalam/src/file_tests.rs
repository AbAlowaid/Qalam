//! Reading and writing files, without the interface.
use crate::{model::*, raster, read::*, write::*};
use lopdf::{dictionary, Document, Object, Stream};
use std::{path::PathBuf, sync::Arc};
use warraq_ui::{gfx::gfx, theme::*};

pub fn fixture(name: &str) -> Vec<u8> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    std::fs::read(root.join(name)).unwrap()
}
pub fn out(name: &str, bytes: &[u8]) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qalam-out");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap()
}
fn open(bytes: Vec<u8>) -> (Arc<Source>, State) {
    let s = Arc::new(Source::open(bytes, None).unwrap());
    let st = State {
        pages: Arc::new(s.state()),
        forms: Arc::default(),
        rev: 0,
    };
    (s, st)
}
fn blank() -> State {
    State {
        pages: Arc::new(vec![Arc::new(Page::blank(A4.0, A4.1))]),
        forms: Arc::default(),
        rev: 0,
    }
}
pub fn shot(name: &str, bytes: &[u8], page: usize, size: (f32, f32)) {
    let b = raster::render_file(Arc::new(bytes.to_vec()), vec![(page, size)], 1.5)
        .unwrap()
        .remove(0);
    out(name, &gfx().encode(b.w, b.h, &b.px, false).unwrap())
}
/// A small file made of raw content, for exact checks.
pub fn simple(contents: &[&str]) -> Vec<u8> {
    let mut d = Document::with_version("1.5");
    let pages = d.new_object_id();
    let font = d.add_object(
        dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"},
    );
    let kids: Vec<Object> = contents
        .iter()
        .map(|c| {
            let c = d.add_object(Stream::new(dictionary! {}, c.as_bytes().to_vec()));
            d.add_object(dictionary! {"Type" => "Page", "Parent" => pages, "Contents" => c})
                .into()
        })
        .collect();
    d.objects.insert(
        pages,
        dictionary! {
            "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids,
            "MediaBox" => vec![0.into(), 0.into(), 400.into(), 300.into()],
            "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}}
        }
        .into(),
    );
    let info = d.add_object(dictionary! {"Title" => Object::string_literal("Kept title")});
    d.trailer.set("Info", info);
    let c = d.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages});
    d.trailer.set("Root", c);
    let mut b = vec![];
    d.save_to(&mut b).unwrap();
    b
}
pub fn sample_objects() -> Vec<Obj> {
    let mut v = vec![];
    let mut add = |k, r, f: &dyn Fn(&mut Obj)| {
        let mut o = Obj::new(k, r);
        f(&mut o);
        crate::draw::fit(&mut o);
        v.push(o)
    };
    add(Kind::Text, rect(40., 40., 200., 20.), &|o| {
        o.text = "Hello, native Qalam! AV office fi".into();
        o.auto = true;
        o.style.underline = true
    });
    add(Kind::Text, rect(300., 40., 250., 20.), &|o| {
        o.text = "وَرَّاق محرر المستندات 2026 مع English داخل السطر العربي الطويل".into();
        o.style.size = 18.;
        o.style.family = "Noto Naskh Arabic".into();
        o.style.color = rgb(0x1b4f9b)
    });
    add(Kind::Text, rect(300., 130., 200., 20.), &|o| {
        o.text = "Amiri: السلام عليكم".into();
        o.style.family = "Amiri".into();
        o.style.size = 24.;
        o.rot = 12.
    });
    add(Kind::Text, rect(40., 80., 200., 20.), &|o| {
        o.text = "Bold italic Tinos\nsecond line".into();
        (o.style.bold, o.style.italic) = (true, true);
        o.style.family = "Tinos".into()
    });
    for (i, k) in [Kind::Rect, Kind::Ellipse, Kind::Triangle]
        .iter()
        .enumerate()
    {
        add(*k, rect(40. + i as f32 * 130., 200., 110., 80.), &|o| {
            o.color = rgb(0xbf3b24);
            o.fill = Some(rgb(0xffe08a));
            o.width = 3.;
            o.text = "نص text".into();
            o.opacity = if i == 1 { 0.5 } else { 1. };
            o.rot = if i == 0 { 20. } else { 0. }
        })
    }
    add(Kind::Arrow, rect(0., 0., 1., 1.), &|o| {
        o.width = 4.;
        o.set_paths(&[vec![pt(440., 270.), pt(540., 200.)]])
    });
    add(Kind::Ink, rect(0., 0., 1., 1.), &|o| {
        o.color = rgb(0x1b7a53);
        o.set_paths(&[(0..40)
            .map(|i| pt(40. + i as f32 * 6., 330. + (i as f32 * 0.5).sin() * 15.))
            .collect()])
    });
    for (i, k) in [Kind::Highlight, Kind::Underline, Kind::Strike]
        .iter()
        .enumerate()
    {
        add(*k, rect(40. + i as f32 * 40., 40., 38., 17.), &|o| {
            o.color = rgb(if i == 0 { 0xffe14d } else { 0xe53935 });
            o.rects = vec![Rect2(0., 0., 38., 17.)]
        })
    }
    for (i, k) in [Kind::Check, Kind::Cross, Kind::Dot, Kind::Dash, Kind::Note]
        .iter()
        .enumerate()
    {
        add(*k, rect(320. + i as f32 * 40., 320., 24., 24.), &|o| {
            if *k == Kind::Note {
                o.color = rgb(0xffd54a);
                o.text = "ملاحظة".into()
            }
        })
    }
    add(Kind::Sign, rect(40., 380., 200., 60.), &|o| {
        let (d, a) = crate::draw::outline("Warraq", "Great Vibes").unwrap();
        o.d = d;
        o.width = 0.;
        o.w = o.h * a
    });
    add(Kind::Qr, rect(320., 380., 80., 80.), &|o| {
        o.url = "https://example.com".into()
    });
    add(Kind::Link, rect(320., 380., 80., 80.), &|o| {
        o.url = "https://example.com".into();
        o.width = 0.
    });
    add(Kind::Image, rect(440., 380., 80., 80.), &|o| {
        o.asset = crate::picture::load(&fixture("tests/samples/test.png")).map(Arc::new);
        o.rot = 90.
    });
    add(Kind::Whiteout, rect(45., 210., 30., 30.), &|_| {});
    v
}
#[test]
fn objects_survive_save_and_reopen() {
    let mut s = blank();
    let objs = sample_objects();
    s.page_mut(0).unwrap().objs = objs.iter().cloned().map(Arc::new).collect();
    let (b, r) = save(&s, None, &Options::default()).unwrap();
    assert_eq!(r, Report::default());
    out("objects.pdf", &b);
    shot("objects.png", &b, 0, A4);
    let mut img = std::collections::HashMap::new();
    let (w, h, px) = gfx()
        .render(A4.0, A4.1, 1.5, |p| {
            p.fill(rect(0., 0., A4.0, A4.1), Color::WHITE);
            for o in &objs {
                let ready = crate::draw::Ready::new(&Arc::new(o.clone()), &mut |a| {
                    let k = Arc::as_ptr(a) as usize;
                    img.entry(k)
                        .or_insert_with(|| warraq_ui::gfx::Image::decode(&a.bytes, 2000))
                        .clone()
                });
                ready.paint(p, false)
            }
        })
        .unwrap();
    out(
        "objects-screen.png",
        &gfx().encode(w, h, &px, false).unwrap(),
    );
    let (_, t) = open(b);
    let back = &t.pages[0].objs;
    assert_eq!(back.len(), objs.len());
    for (a, b) in objs.iter().zip(back.iter()) {
        let mut c = (**b).clone();
        assert!(c.origin.is_some());
        (c.id, c.origin, c.native) = (a.id, None, false);
        if a.kind == Kind::Image {
            let px = |o: &Obj| {
                let i = warraq_ui::gfx::Image::decode(&o.asset.as_ref().unwrap().bytes, 4000);
                i.unwrap().pixels().to_vec()
            };
            assert_eq!(px(a), px(&c));
            c.asset = a.asset.clone()
        }
        assert_eq!(*a, c)
    }
}
#[test]
fn unchanged_files_keep_their_objects() {
    for f in ["assets/field-notes.pdf", "tests/samples/sample1.pdf"] {
        let bytes = fixture(f);
        let (src, s) = open(bytes);
        let (b, _) = save(&s, Some(&src), &Options::default()).unwrap();
        let (again, _) = open(b);
        assert_eq!(src.pages.len(), again.pages.len());
        for (id, o) in &src.doc.objects {
            if src
                .doc
                .trailer
                .get(b"Info")
                .and_then(Object::as_reference)
                .ok()
                != Some(*id)
            {
                let same = again.doc.objects.get(id).map(|x| format!("{x:?}"));
                let kind = o.type_name().unwrap_or_default();
                if kind != b"XRef" && kind != b"ObjStm" {
                    assert_eq!(same, Some(format!("{o:?}")), "{f} {id:?}")
                }
            }
        }
        for i in 0..src.pages.len() {
            assert_eq!(src.text(i).text, again.text(i).text);
        }
    }
}
#[test]
fn removed_text_leaves_the_file() {
    let c = "BT /F1 12 Tf 50 200 Td (Secret code 42) Tj 0 -20 Td [(Pub) -10 (lic line)] TJ ET 0.5 g 10 10 50 20 re f";
    let (src, mut s) = open(simple(&[c, c]));
    let t = src.text(0);
    assert_eq!(t.text, "Secret code 42\nPublic line\n");
    let mut o = Obj::new(Kind::Text, rect(50., 88., 100., 15.));
    o.text = "بديل Replacement".into();
    o.auto = true;
    o.replaces = Some(Arc::new(Replaces {
        regions: vec![t.lines[0].rect.into()],
        cover: Color::WHITE,
        covered: false,
        original: "Secret code 42".into(),
    }));
    s.page_mut(0).unwrap().objs.push(Arc::new(o));
    let (b, r) = save(&s, Some(&src), &Options::default()).unwrap();
    assert_eq!(r.covered, 0);
    out("replaced.pdf", &b);
    let (src2, _) = open(b);
    let t = &src2.text(0).text;
    assert!(!t.contains("Secret") && t.contains("Public line"), "{t}");
    assert!(t.contains("Replacement") && t.contains("بديل"), "{t}");
    assert!(src2.text(1).text.contains("Secret"));
    assert!(!src2.content(0).windows(6).any(|w| w == b"Secret"));
    let title = src2
        .doc
        .trailer
        .get_deref(b"Info", &src2.doc)
        .unwrap()
        .as_dict()
        .unwrap();
    assert_eq!(
        string(&src2.doc, title, b"Title").as_deref(),
        Some("Kept title")
    );
}
#[test]
fn redaction_removes_or_paints_over() {
    let c = "BT /F1 12 Tf 50 200 Td (Secret code 42) Tj 0 -20 Td (Public line) Tj ET";
    let (src, mut s) = open(simple(&[c]));
    let l = src.text(0).lines[0].rect;
    let boxed = Obj::new(Kind::Redact, rect(l.x - 2., l.y, 38., l.h));
    s.page_mut(0).unwrap().objs.push(Arc::new(boxed.clone()));
    let mut note = Obj::new(Kind::Note, rect(l.x, l.y, 10., 10.));
    note.text = "secret note".into();
    s.page_mut(0).unwrap().objs.push(Arc::new(note));
    let (b, r) = save(&s, Some(&src), &Options::default()).unwrap();
    assert_eq!(r.pictures, 0);
    out("redacted.pdf", &b);
    shot("redacted.png", &b, 0, (400., 300.));
    let (src2, t2) = open(b);
    assert!(t2.pages[0].objs.is_empty());
    let t = src2.text(0).text.clone();
    assert!(
        !t.contains("Secret") && t.contains("code 42") && t.contains("Public"),
        "{t}"
    );
    let all: Vec<u8> = src2
        .doc
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok()?.get_plain_content().ok())
        .flatten()
        .collect();
    assert!(!String::from_utf8_lossy(&all).contains("Secret"));
    // An image under the box cannot be split, so the page becomes a picture.
    let mut s3 = blank();
    let mut i = Obj::new(Kind::Image, rect(50., 50., 200., 200.));
    i.asset = crate::picture::load(&fixture("tests/samples/test.png")).map(Arc::new);
    let p = s3.page_mut(0).unwrap();
    p.objs.push(Arc::new(i));
    p.objs
        .push(Arc::new(Obj::new(Kind::Redact, rect(100., 100., 60., 60.))));
    assert_eq!(picture_pages(&s3), 1);
    let (b, r) = save(&s3, None, &Options::default()).unwrap();
    assert_eq!(r.pictures, 1);
    shot("redacted-image.png", &b, 0, A4);
    let (src4, s4) = open(b);
    assert!(s4.pages[0].objs.is_empty() && src4.text(0).text.is_empty());
}
#[test]
fn pages_reorder_merge_duplicate_and_crop() {
    let text = |s: &str| format!("BT /F1 12 Tf 50 200 Td ({s}) Tj ET");
    let (a, s) = open(simple(&[&text("one"), &text("two"), &text("three")]));
    let (_b, t) = open(simple(&[&text("other")]));
    let mut pages = vec![
        s.pages[2].clone(),
        t.pages[0].clone(),
        s.pages[0].clone(),
        s.pages[2].clone(),
    ];
    let p = Arc::make_mut(&mut pages[2]);
    p.rot = 90;
    p.crop = Some(rect(40., 80., 200., 60.));
    pages.push(Arc::new(Page::blank(200., 100.)));
    pages.push(t.pages[0].clone());
    let n = State {
        pages: Arc::new(pages),
        ..s
    };
    let (b, _) = save(&n, Some(&a), &Options::default()).unwrap();
    let (r, _) = open(b);
    let words: Vec<_> = (0..r.pages.len())
        .map(|i| r.text(i).text.trim().to_owned())
        .collect();
    assert_eq!(words, ["three", "other", "one", "three", "", "other"]);
    assert_eq!((r.pages[2].w, r.pages[2].h), (60., 200.));
    assert_eq!((r.pages[4].w, r.pages[4].h), (200., 100.));
    // The deleted page is gone, not only hidden.
    assert!(
        !r.doc.objects.values().any(|o| o.as_stream().is_ok_and(|s| s
            .get_plain_content()
            .is_ok_and(|b| b.windows(3).any(|w| w == b"two"))))
    );
    let only = Options {
        pages: Some(vec![1]),
        flatten: true,
        ..Default::default()
    };
    let (b, _) = save(&n, Some(&a), &only).unwrap();
    assert_eq!(open(b).0.text(0).text.trim(), "other");
}
pub fn form_file() -> Vec<u8> {
    let mut d = Document::load_mem(&simple(&["", ""])).unwrap();
    let pages: Vec<_> = d.page_iter().collect();
    let font = d.add_object(
        dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"},
    );
    let da = Object::string_literal("/Helv 0 Tf 0 0 0.6 rg");
    let r = |a: i64, b: i64, c: i64, e: i64| vec![a.into(), b.into(), c.into(), e.into()];
    let name = d.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "T" => Object::string_literal("name"),
        "Rect" => r(50, 200, 250, 222), "DA" => da.clone(), "P" => pages[0],
        "MK" => dictionary! {"BC" => vec![0.into(), 0.into(), 0.into()], "BG" => vec![Object::Real(0.95)]}
    });
    let off = d.add_object(Stream::new(
        dictionary! {"Subtype" => "Form", "BBox" => r(0, 0, 14, 14)},
        vec![],
    ));
    let on = d.add_object(Stream::new(
        dictionary! {"Subtype" => "Form", "BBox" => r(0, 0, 14, 14)},
        b"2 2 10 10 re f".to_vec(),
    ));
    let agree = d.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Btn", "T" => Object::string_literal("agree"),
        "Rect" => r(50, 160, 64, 174), "AS" => "Off",
        "AP" => dictionary! {"N" => dictionary! {"Yes" => on, "Off" => off}}
    });
    let parent = d.new_object_id();
    let kid = |x: i64, on_name: &str| {
        dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "Rect" => r(x, 130, x + 14, 144), "Parent" => parent,
            "AS" => "Off", "AP" => dictionary! {"N" => dictionary! {on_name => on, "Off" => off}}
        }
    };
    let (k1, k2) = (kid(50, "A"), kid(90, "B"));
    let (k1, k2) = (d.add_object(k1), d.add_object(k2));
    d.objects.insert(
        parent,
        dictionary! {
            "FT" => "Btn", "Ff" => 1 << 15, "T" => Object::string_literal("size"),
            "Kids" => vec![k1.into(), k2.into()]
        }
        .into(),
    );
    let pick = d.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Ch", "Ff" => 1 << 17,
        "T" => Object::string_literal("city"), "Rect" => r(50, 90, 200, 110), "DA" => da,
        "Opt" => vec![
            Object::Array(vec![Object::string_literal("ruh"), lopdf::text_string("الرياض")]),
            Object::Array(vec![Object::string_literal("jed"), lopdf::text_string("جدة")]),
        ]
    });
    d.get_dictionary_mut(pages[0]).unwrap().set(
        "Annots",
        vec![name.into(), agree.into(), k1.into(), k2.into(), pick.into()],
    );
    let form = d.add_object(dictionary! {
        "Fields" => vec![name.into(), agree.into(), parent.into(), pick.into()],
        "DR" => dictionary! {"Font" => dictionary! {"Helv" => font}}
    });
    d.catalog_mut().unwrap().set("AcroForm", form);
    let mut b = vec![];
    d.save_to(&mut b).unwrap();
    b
}
#[test]
fn forms_fill_duplicate_and_merge() {
    let (src, mut s) = open(form_file());
    assert_eq!(src.fields.len(), 5);
    let set = |s: &mut State, n: &str, v: &str| {
        let f = src.fields.iter().find(|f| f.name == n).unwrap();
        Arc::make_mut(&mut s.forms).insert((src.uid, f.field), v.into());
    };
    set(&mut s, "name", "محمد Ali");
    set(&mut s, "agree", "Yes");
    set(&mut s, "size", "B");
    set(&mut s, "city", "jed");
    let edit = PageEdit::of(&s, &s.pages[0]).unwrap().1;
    let one = page_file(&src, 0, &edit).unwrap();
    shot("form.png", &one, 0, (400., 300.));
    let mut pages = s.pages.to_vec();
    pages.push(pages[0].clone());
    let (other, _) = open(form_file());
    pages.push(other.state()[0].clone());
    s.pages = Arc::new(pages);
    let (b, _) = save(&s, Some(&src), &Options::default()).unwrap();
    out("form.pdf", &b);
    let (r, _) = open(b);
    let get = |p: usize, n: &str| {
        r.fields
            .iter()
            .filter(|f| f.page == p && f.name == n)
            .map(|f| f.value.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(get(0, "name"), ["محمد Ali"]);
    assert_eq!(get(0, "agree"), ["Yes"]);
    assert_eq!(get(0, "size"), ["B", "B"]);
    assert_eq!(get(0, "city"), ["jed"]);
    assert_eq!(get(2, "name_3"), ["محمد Ali"]);
    assert_eq!(get(2, "size"), ["B", "B"]);
    assert_eq!(get(3, "name_2"), [""]);
    assert_eq!(get(3, "size_2"), ["", ""]);
    // Deleting the page takes its fields along.
    s.pages = Arc::new(vec![s.pages[1].clone()]);
    let (b, _) = save(&s, Some(&src), &Options::default()).unwrap();
    assert!(!String::from_utf8_lossy(&b).contains("agree"));
    let flat = Options {
        flatten: true,
        ..Default::default()
    };
    s.pages = Arc::new(src.state());
    let (b, _) = save(&s, Some(&src), &flat).unwrap();
    shot("form-flat.png", &b, 0, (400., 300.));
    let (r, _) = open(b);
    assert!(r.fields.is_empty());
}
pub const WORD: &str = "user";
pub fn locked_file() -> Vec<u8> {
    let mut d = Document::load_mem(&simple(&["BT /F1 12 Tf 50 200 Td (Locked) Tj ET"])).unwrap();
    d.trailer.set(
        "ID",
        vec![
            Object::string_literal("0123456789abcdef"),
            Object::string_literal("0123456789abcdef"),
        ],
    );
    let v = lopdf::EncryptionVersion::V2 {
        document: &d,
        owner_password: "owner",
        user_password: WORD,
        key_length: 128,
        permissions: lopdf::Permissions::all(),
    };
    let st = lopdf::EncryptionState::try_from(v).unwrap();
    d.encrypt(&st).unwrap();
    let mut b = vec![];
    d.save_to(&mut b).unwrap();
    b
}
#[test]
fn passwords_and_damage() {
    let b = locked_file();
    assert!(matches!(
        Source::open(b.clone(), None),
        Err(OpenError::Password)
    ));
    assert!(matches!(
        Source::open(b.clone(), Some("no")),
        Err(OpenError::Password)
    ));
    let s = Arc::new(Source::open(b, Some("user")).unwrap());
    assert!(s.decrypted);
    assert_eq!(s.text(0).text.trim(), "Locked");
    let r = raster::render_file(Arc::new(s.bytes.clone()), vec![(0, (400., 300.))], 1.).unwrap();
    assert!(r[0].px.chunks(4).any(|c| c[0] < 100));
    let good = fixture("tests/samples/sample1.pdf");
    // Cut and scrambled files must fail or open, never panic.
    for n in 1..24 {
        let cut = good[..good.len() * n / 24].to_vec();
        if let Ok(s) = Source::open(cut, None) {
            let s = Arc::new(s);
            (0..s.pages.len()).for_each(|i| drop(s.text(i)));
            s.state();
        }
        let mut bad = good.clone();
        for i in (n * 37..bad.len()).step_by(997) {
            bad[i] = bad[i].wrapping_add(n as u8)
        }
        if let Ok(s) = Source::open(bad, None) {
            let s = Arc::new(s);
            (0..s.pages.len()).for_each(|i| drop(s.text(i)));
            let st = State {
                pages: Arc::new(s.state()),
                forms: Arc::default(),
                rev: 0,
            };
            let _ = save(
                &st,
                Some(&s),
                &Options {
                    flatten: true,
                    ..Default::default()
                },
            );
        }
    }
    assert!(matches!(
        Source::open(b"hello".to_vec(), None),
        Err(OpenError::Damaged)
    ));
}
#[test]
fn pictures_get_smaller() {
    let (w, h) = (1800u32, 1200u32);
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let n = (x * 7 + y * 13) % 23;
            [(x / 8) as u8, (y / 5) as u8, (n + 90) as u8, 255]
        })
        .collect();
    let png = gfx().encode(w, h, &px, false).unwrap();
    let mut s = blank();
    let mut o = Obj::new(Kind::Image, rect(50., 50., 300., 200.));
    o.asset = crate::picture::load(&png).map(Arc::new);
    s.page_mut(0).unwrap().objs.push(Arc::new(o));
    let (a, _) = save(&s, None, &Options::default()).unwrap();
    let small = Options {
        compress: Some((1200, 0.55)),
        ..Default::default()
    };
    let (b, r) = save(&s, None, &small).unwrap();
    assert_eq!(r.smaller, 1);
    assert!(b.len() < a.len() / 2, "{} {}", b.len(), a.len());
    shot("compressed.png", &b, 0, A4);
}
#[test]
fn page_text_reads_in_order() {
    let s = Source::open(fixture("assets/field-notes.pdf"), None).unwrap();
    let t = s.text(1);
    let want =
        "في الصباح الباكر، تتسلّل أشعّة الشمس بين سعف\nالنخيل، وتنعكس على جدران البيوت الطينية.\n";
    assert!(t.text.contains(want), "{}", t.text);
    let s = Source::open(fixture("tests/samples/sample1.pdf"), None).unwrap();
    let t = &s.text(1).text;
    assert!(
        t.contains("المبلغ المستحق: 1,250 ريال سعودي بتاريخ 2026/03/15 (شامل الضريبة)."),
        "{t}"
    );
    assert!(
        t.contains("Mixed line: اللغة العربية and English together 2026."),
        "{t}"
    );
    assert!(t.contains("بِسْمِ"), "{t}");
}
