//! Editing through the real interface: every step goes through a frame, like in the window.
use crate::{docx, editor::*, model::*, templates};
use std::{path::PathBuf, time::Instant};
use warraq_ui::{
    editor::{Cx, Editor, Request},
    theme::*,
    ui::*,
};
struct T {
    h: Harness,
    e: Midad,
    cx: Cx,
    size: (f32, f32),
}
impl T {
    fn new(e: Midad, w: f32, h: f32, dark: bool, ar: bool) -> T {
        let mut t = T {
            h: Harness::new(w, h, Tool::Midad, dark, ar),
            e,
            cx: Cx {
                ar,
                requests: vec![],
            },
            size: (w, h),
        };
        t.frame();
        t.frame();
        t
    }
    fn blank(ar: bool) -> T {
        T::new(
            Midad::new(Doc::blank(ar), "docx", vec![]),
            1280.,
            760.,
            false,
            ar,
        )
    }
    fn go(&mut self, f: impl FnOnce(&mut Harness, &mut dyn FnMut(&mut Ui))) {
        let (e, cx, s) = (&mut self.e, &mut self.cx, self.size);
        f(&mut self.h, &mut |ui: &mut Ui| {
            e.ui(ui, rect(0., 0., s.0, s.1), cx)
        });
        self.work()
    }
    /// Runs background jobs at once.
    fn work(&mut self) {
        for r in std::mem::take(&mut self.cx.requests) {
            match r {
                Request::Work { tag, job } => {
                    let v = job();
                    self.e.finished(tag, v, &mut self.cx)
                }
                r => self.cx.requests.push(r),
            }
        }
    }
    fn frame(&mut self) {
        self.go(|h, f| {
            h.send(Event::None, f);
        })
    }
    fn text(&mut self, s: &str) {
        self.go(|h, f| h.text(s, f))
    }
    /// Routes menu shortcuts first, as the shell does.
    fn key(&mut self, k: &str) {
        fn find(v: &[Item], k: &str) -> Option<(String, String)> {
            v.iter().find_map(|i| {
                if i.key == k && i.enabled {
                    Some((i.cmd.clone(), i.arg.clone()))
                } else {
                    find(&i.sub, k)
                }
            })
        }
        let hit = self.e.menus(false).iter().find_map(|m| find(&m.1, k));
        match hit {
            Some((c, a)) => self.run(&c, &a),
            None => self.go(|h, f| h.key(k, f)),
        }
    }
    fn run(&mut self, c: &str, a: &str) {
        assert!(self.e.command(c, a, &mut self.cx), "{c}");
        self.frame()
    }
    fn plain(&self) -> String {
        self.e.plain_text()
    }
    /// Screen point of a place in the text.
    fn at(&mut self, block: usize, byte: usize) -> Point {
        let (i, r) = self
            .e
            .pages
            .clone()
            .caret(
                &mut self.e.eng,
                &self.e.shown,
                Story::Body,
                &at(block, byte),
                0,
            )
            .unwrap();
        self.e.screen(i, r).center()
    }
    fn png(&mut self, name: &str) {
        if let Ok(d) = std::env::var("WARRAQ_RENDER_DIR") {
            std::fs::create_dir_all(&d).unwrap();
            let p = PathBuf::from(d).join(name);
            self.go(|h, f| h.png(&p, f))
        }
    }
    fn para(&self, i: usize) -> &Para {
        match &self.e.doc.body[i] {
            Block::Para(p) => p,
            _ => panic!("not a paragraph"),
        }
    }
    fn table(&self, i: usize) -> &Table {
        match &self.e.doc.body[i] {
            Block::Table(t) => t,
            _ => panic!("not a table"),
        }
    }
}
#[test]
fn typing_undo_and_styles() {
    let mut t = T::blank(false);
    t.text("Hello world");
    t.key("Enter");
    t.text("Second");
    assert_eq!(t.plain(), "Hello world\nSecond");
    t.key("Ctrl+Z");
    assert_eq!(t.plain(), "Hello world\n");
    t.key("Ctrl+Z");
    t.key("Ctrl+Z");
    assert_eq!((t.plain().as_str(), t.e.revision()), ("", 0));
    t.key("Ctrl+Y");
    t.key("Ctrl+Y");
    t.key("Ctrl+Y");
    assert_eq!(t.plain(), "Hello world\nSecond");
    // Bold for what is typed next, then a heading that returns to normal text.
    t.key("Ctrl+B");
    t.text(" bold");
    assert_eq!(t.para(1).runs.last().unwrap().1.weight, 700);
    t.key("Ctrl+Alt+1");
    assert_eq!(t.para(1).fmt.style_id(), "Heading1");
    t.key("Enter");
    t.text("body");
    assert_eq!(t.para(2).fmt.style_id(), "Normal");
    assert_eq!(t.para(2).runs[0].1.weight, 400);
    // Word selection by double click, drag selection, replace by typing.
    let p = t.at(0, 8);
    t.go(|h, mut f| {
        h.down(p.x + 1., p.y, 2, &mut f);
        h.up(&mut f)
    });
    t.text("Warraq");
    assert_eq!(t.para(0).text, "Hello Warraq");
    let (a, b) = (t.at(0, 0), t.at(2, 4));
    t.go(|h, f| h.drag(a, b, f));
    assert!(t.e.has_sel());
    t.key("Ctrl+E");
    assert!((0..3).all(|i| t.para(i).fmt.align == Some(warraq_ui::text::Align::Center)));
    t.key("Backspace");
    assert_eq!(t.plain(), "");
    t.key("Ctrl+Z");
    assert_eq!(t.plain(), "Hello Warraq\nSecond bold\nbody");
}
#[test]
fn composition_and_arabic_movement() {
    let mut t = T::blank(true);
    t.text("مرحبا");
    t.go(|h, f| {
        h.send(Event::Compose("نص".into()), f);
    });
    assert_eq!(t.plain(), "مرحبا");
    t.go(|h, f| {
        h.send(Event::Compose(String::new()), f);
    });
    t.text(" بالعالم abc");
    // Left moves forward in Arabic; Home goes to the right edge.
    t.key("Home");
    t.key("Left");
    assert_eq!(t.e.head.byte, 2);
    t.key("Ctrl+Left");
    assert_eq!(&t.para(0).text[..t.e.head.byte], "مرحبا ");
    t.key("End");
    assert_eq!(t.e.head.byte, t.para(0).len());
    let (a, b) = (t.at(0, 0), t.at(0, t.para(0).len()));
    assert!(a.x > b.x);
    // Lists number with Arabic letters and Tab nests.
    t.run("list", "arabicAlpha");
    t.key("Enter");
    t.text("ثان");
    let labels = &t.e.pages.labels;
    assert_eq!(labels[&(Story::Body, vec![0])], "أ.");
    assert_eq!(labels[&(Story::Body, vec![1])], "ب.");
    t.key("Home");
    t.key("Tab");
    assert_eq!(t.para(1).fmt.list.unwrap().lvl, 1);
    t.key("Backspace");
    assert!(t.para(1).fmt.list.is_none());
}
#[test]
fn tables() {
    let mut t = T::blank(false);
    t.text("before");
    t.run("table", "");
    t.png("dialog-table.png");
    t.go(|h, f| h.press("Insert", f));
    t.text("a");
    t.key("Tab");
    t.text("b");
    assert_eq!(t.plain(), "before\na\nb\n\n\n\n\n\n\n\n");
    t.run("t", "rowBelow");
    t.run("t", "colAfter");
    assert_eq!((t.table(1).rows.len(), t.table(1).cols.len()), (4, 4));
    // Select across cells and merge.
    let c = |e: &mut T, r: u32, c: u32| {
        let a = At {
            path: vec![1, r, c, 0],
            byte: 0,
        };
        let (i, q) =
            e.e.pages
                .clone()
                .caret(&mut e.e.eng, &e.e.shown, Story::Body, &a, 0)
                .unwrap();
        e.e.screen(i, q).center()
    };
    let (a, b) = (c(&mut t, 0, 0), c(&mut t, 1, 1));
    t.go(|h, f| h.drag(a, b, f));
    t.run("shade", "FFEECC");
    assert_eq!(t.table(1).rows[1].cells[1].shade, Some(rgb(0xffeecc)));
    assert_eq!(t.table(1).rows[2].cells[0].shade, None);
    t.run("t", "merge");
    assert_eq!(t.table(1).rows[0].cells[0].span, 2);
    assert_eq!(t.table(1).rows[1].cells[0].merge, VMerge::Continue);
    t.run("t", "split");
    assert_eq!(t.table(1).rows[0].cells.len(), 4);
    // Drag a column border; Escape leaves it alone.
    let w = t.table(1).cols[1];
    let p = c(&mut t, 2, 2);
    let x = p.x - 7.2;
    t.go(|h, mut f| {
        h.down(x, p.y, 1, &mut f);
        h.hover(x + 30., p.y, &mut f);
        h.send(Event::Cancel, &mut f);
    });
    assert_eq!(t.table(1).cols[1], w);
    t.go(|h, f| h.drag(pt(x, p.y), pt(x + 30., p.y), f));
    assert!(
        (t.table(1).cols[1] - w - 30.).abs() < 1.5,
        "{} {w}",
        t.table(1).cols[1]
    );
    t.run("tableProps", "");
    t.png("dialog-tableProps.png");
    t.key("Esc");
    t.frame();
    t.run("t", "delTable");
    assert_eq!(t.plain(), "before\n");
}
#[test]
fn pictures_headers_notes_and_save() {
    let mut t = T::blank(false);
    t.text("Intro");
    t.key("Ctrl+Alt+1");
    t.key("Enter");
    let png = warraq_ui::gfx::gfx()
        .encode(80, 40, &[[200, 120, 40, 255]; 3200].concat(), false)
        .unwrap();
    assert!(t.e.dropped("png", &png, &mut t.cx));
    t.frame();
    let r = t.e.picture_box().unwrap().1;
    assert_eq!((r.w, r.h), (80., 40.));
    // Corner drag keeps proportions, and is one undo step.
    let (i, r) = t.e.picture_box().unwrap();
    let s = t.e.screen(i, r);
    let q = pt(s.right(), s.bottom());
    t.go(|h, f| h.drag(q, pt(q.x + 80., q.y + 40.), f));
    let id = t.e.picture().unwrap().1;
    let p = t.e.doc.picture(id).unwrap();
    assert!((p.w - 160.).abs() < 2. && (p.h - 80.).abs() < 1., "{p:?}");
    t.run("pictureProps", "");
    t.png("dialog-picture.png");
    t.key("Esc");
    t.frame();
    t.png("picture.png");
    t.run("picWrap", "square");
    let (i, r) = t.e.picture_box().unwrap();
    let c = t.e.screen(i, r).center();
    t.go(|h, f| h.drag(c, pt(c.x + 100., c.y + 60.), f));
    let (_, n) = t.e.picture_box().unwrap();
    assert!(
        (n.x - r.x - 100.).abs() < 1.5 && (n.y - r.y - 60.).abs() < 1.5,
        "{r:?} {n:?}"
    );
    t.key("Right");
    t.text("After the picture");
    t.key("Ctrl+Alt+F");
    t.text("The note");
    assert!(matches!(t.e.story, Story::Note(_)));
    t.key("Esc");
    assert_eq!(t.e.story, Story::Body);
    t.run("pageNumber", "");
    assert!(matches!(t.e.story, Story::Hf(_)));
    t.png("header-mode.png");
    t.run("hfClose", "");
    t.run("toc", "");
    assert!(t.plain().starts_with("Intro\t1\n"), "{}", t.plain());
    let n = t.e.doc.body.len();
    t.run("toc", "");
    assert_eq!(t.e.doc.body.len(), n);
    let b = t.e.save("docx").unwrap()().unwrap();
    docx::tests::check("editor.docx", &b);
    let d = docx::read(&b).unwrap();
    assert_eq!(d.plain(), t.plain());
    assert_eq!((d.notes.len(), d.hf.len()), (1, 1));
    assert!(t.e.losses(false).is_empty());
    let pages = t.e.pages().unwrap();
    assert_eq!(pages.count(), 1);
    t.png("mixed.png");
}
#[test]
fn find_replace_and_dialogs() {
    let mut t = T::blank(false);
    t.text("One two one. ONE");
    t.run("replace", "");
    t.text("one");
    t.frame();
    assert_eq!(t.e.find.as_ref().unwrap().hits.len(), 3);
    t.png("find.png");
    let f = t.e.find.as_mut().unwrap();
    f.to = warraq_ui::edit::TextEdit::new("1");
    t.go(|h, f| h.press("All", f));
    assert_eq!(t.plain(), "1 two 1. 1");
    t.key("Ctrl+Z");
    assert_eq!(t.plain(), "One two one. ONE");
    t.run("find", "");
    t.key("Esc");
    assert!(t.e.find.is_none());
    t.run("pageSetup", "");
    t.png("dialog-page.png");
    t.go(|h, f| h.press("Landscape", f));
    t.png("dialog-land.png");
    t.go(|h, f| h.press("Apply", f));
    let s = &t.e.doc.section;
    println!("{} {} {}", s.w, s.h, t.e.dialog.is_none());
    assert!(s.w > s.h && t.e.dialog.is_none());
    t.key("Ctrl+Z");
    assert!(t.e.doc.section.w < t.e.doc.section.h);
    // Cancel changes nothing.
    let rev = t.e.revision();
    for d in [
        "pageSetup",
        "paragraph",
        "link",
        "table",
        "stats",
        "specialChars",
        "shortcuts",
    ] {
        t.run(d, "");
        assert!(t.e.dialog.is_some(), "{d}");
        t.png(&format!("dialog-{d}.png"));
        t.go(|h, f| h.key("Esc", f));
        t.frame();
        assert!(t.e.dialog.is_none(), "{d}");
    }
    assert_eq!(t.e.revision(), rev);
    t.key("Ctrl+A");
    t.run("case", "title");
    assert_eq!(t.plain(), "One Two One. One");
    t.run("digits", "ar");
    t.key("Ctrl+K");
    t.text("example.com");
    t.go(|h, f| h.press("Apply", f));
    assert_eq!(
        t.para(0).runs[0].1.link.as_deref(),
        Some("https://example.com")
    );
}
#[test]
fn clipboard_blocks_between_documents() {
    // Uses the transplant path without touching the system clipboard.
    let src = docx::read(&docx::tests::sample()).unwrap();
    let mut to = Doc::blank(false);
    let v = crate::clip::transplant(&src, &mut to, src.body.to_vec());
    to.body = std::sync::Arc::new(v);
    let b = docx::write(&to).unwrap();
    docx::tests::check("pasted.docx", &b);
    let d = docx::read(&b).unwrap();
    assert!(d.plain().contains("نص عربي and English"));
    assert_eq!(d.notes.len(), 1);
    assert_eq!(&*d.nums[0].levels[0].fmt, "arabicAlpha");
}
#[test]
fn large_document_stays_quick() {
    let mut d = Doc::blank(false);
    let mut v = vec![];
    for i in 0..6000 {
        let s = format!("Paragraph {i}. The quick brown fox jumps over the lazy dog, وهذا نص عربي في وسط السطر, and then some more words follow to fill out several lines on the page of the document.");
        v.push(crate::build::text_para(
            &d,
            crate::build::styled(if i % 40 == 0 { "Heading1" } else { "Normal" }),
            &s,
        ))
    }
    d.body = std::sync::Arc::new(v);
    let t0 = Instant::now();
    let mut t = T::new(Midad::new(d, "docx", vec![]), 1280., 760., false, false);
    let first = t0.elapsed();
    while t.e.dirty {
        t.frame()
    }
    let full = t0.elapsed();
    let n = t.e.pages.list.len();
    t.e.spell.off = true;
    t.key("Ctrl+Home");
    let mut worst = 0f32;
    let mut sum = 0.;
    for i in 0..30 {
        let s = Instant::now();
        t.text(if i % 6 == 5 { " " } else { "x" });
        let ms = s.elapsed().as_secs_f32() * 1000.;
        worst = worst.max(ms);
        sum += ms
    }
    println!("{n} pages, first frames {first:?}, all pages {full:?}, key {:.1} ms mean, {worst:.1} ms worst", sum / 30.);
    assert!(n > 300 && worst < 400.);
}
#[test]
fn renders() {
    if std::env::var("WARRAQ_RENDER_DIR").is_err() {
        return;
    }
    let sample = |ar: bool| {
        let mut e = Midad::new(templates::build("minutes", ar), "docx", vec![]);
        e.panel = Panel::Outline;
        let mut t = T::new(e, 1280., 760., false, ar);
        t.key("Ctrl+End");
        t.text(if ar {
            "هذا نص تجريبي مع English و 123."
        } else {
            "This is corect text with عربي inside and a wrongg word. "
        });
        t.key("Enter");
        t.e
    };
    for (ar, dark, w, h, s) in [
        (false, false, 1280., 760., 1.),
        (true, false, 1280., 760., 1.),
        (true, true, 1280., 760., 1.5),
        (false, true, 640., 480., 1.),
    ] {
        let e = sample(ar);
        let mut t = T {
            h: Harness::new(w, h, Tool::Midad, dark, ar),
            e,
            cx: Cx {
                ar,
                requests: vec![],
            },
            size: (w, h),
        };
        t.h.scale = s;
        t.frame();
        t.frame();
        t.png(&format!(
            "main-{}-{}-{w}.png",
            if ar { "ar" } else { "en" },
            if dark { "dark" } else { "light" }
        ));
    }
    let mut t = T::new(sample(true), 1280., 760., false, true);
    for d in ["paragraph", "pageSetup", "table"] {
        t.run(d, "");
        t.png(&format!("ar-{d}.png"));
        t.key("Esc");
        t.frame()
    }
    let mut t = T::new(sample(false), 1280., 760., false, false);
    t.frame();
    let p = t.at(9, 10);
    t.h.hover(p.x, p.y, |_| {});
    t.go(|h, mut f| {
        h.send(
            Event::Down {
                button: Button::Right,
                clicks: 1,
                touch: false,
            },
            &mut f,
        );
        h.send(
            Event::Up {
                button: Button::Right,
            },
            &mut f,
        );
    });
    t.frame();
    t.png("context.png");
}
#[test]
fn imported_cells_changes_and_comments() {
    let d = docx::read(&docx::tests::sample()).unwrap();
    let mut t = T::new(Midad::new(d, "docx", vec![]), 1280., 760., false, false);
    let i =
        t.e.doc
            .body
            .iter()
            .position(|b| matches!(b, Block::Table(_)))
            .unwrap();
    t.e.go(
        At {
            path: vec![i as u32, 0, 1, 0],
            byte: 0,
        },
        false,
    );
    let mut table = t.table(i).clone();
    let c = &mut table.rows[0].cells[1];
    c.src = Some("<w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/><w:shd w:val=\"clear\" w:fill=\"00FF00\"/><w:textDirection w:val=\"btLr\"/></w:tcPr>".into());
    std::sync::Arc::make_mut(&mut t.e.doc.body)[i] = Block::Table(table.into());
    t.run("shade", "112233");
    t.run("comments", "");
    t.png("comments.png");
    assert!(t.e.has_changes());
    t.run("changes", "accept");
    assert!(!t.e.has_changes());
    assert!(t.plain().contains("First added") && !t.plain().contains("gone"));
    let b = t.e.save("docx").unwrap()().unwrap();
    docx::tests::check("cells.docx", &b);
    let p = warraq_ooxml::Package::read(&b).unwrap();
    let x = String::from_utf8_lossy(p.get("word/document.xml").unwrap()).into_owned();
    for k in ["btLr", "w:fill=\"112233\"", "commentRangeStart"] {
        assert!(x.contains(k), "{k}");
    }
    assert!(!x.contains("w:edited") && !x.contains("w:ins ") && !x.contains("00FF00"));
    t.key("Ctrl+Z");
    assert!(t.e.has_changes());
}
#[test]
fn ruler_header_and_sections() {
    let mut t = T::blank(false);
    t.text("Some text to indent");
    // The lower marker at the start edge moves the whole paragraph.
    let o = t.e.origin(0);
    let y = 40. + crate::view::RULER_H - 5.;
    let x = o.x + 96.;
    t.go(|h, f| h.drag(pt(x, y), pt(x + 96. / 2.54 * 2., y), f));
    let s = t.para(0).fmt.start.unwrap();
    assert!((s - 2. * CM).abs() < 1., "{s}");
    t.key("Ctrl+Z");
    assert_eq!(t.para(0).fmt.start, None);
    // Double click above the text opens the header; Escape returns.
    let p = pt(o.x + 200., o.y + 40.);
    t.go(|h, mut f| {
        h.down(p.x, p.y, 2, &mut f);
        h.up(&mut f)
    });
    assert!(matches!(t.e.story, Story::Hf(_)));
    t.text("My header");
    t.key("Esc");
    assert_eq!(t.e.story, Story::Body);
    t.key("Ctrl+End");
    t.run("section", "next");
    t.text("Second section");
    t.run("pageSetup", "");
    t.go(|h, f| h.press("Apply to all sections", f));
    t.go(|h, f| h.press("Landscape", f));
    t.go(|h, f| h.press("Apply", f));
    t.frame();
    let v: Vec<bool> = t.e.pages.list.iter().map(|p| p.w > p.h).collect();
    assert_eq!(v, [false, true]);
    // The header continues in the new section.
    assert_eq!(t.e.pages.list[1].header, t.e.pages.list[0].header);
    let b = t.e.save("docx").unwrap()().unwrap();
    docx::tests::check("sections.docx", &b);
    assert_eq!(docx::read(&b).unwrap().sections().len(), 2);
    t.run("layoutWeb", "");
    assert_eq!(t.e.pages.list.len(), 1);
    let s = t.e.view_state();
    t.e.restore_view(&s);
    t.frame();
    t.e.restore_view("garbage;x;y;z:q");
    t.frame();
    // Other formats say what they drop.
    t.e.ext = "txt".into();
    assert!(!t.e.losses(true).is_empty());
}
