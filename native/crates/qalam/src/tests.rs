//! The editor in a headless window: gestures, typing, panels, dialogs and saving.
use crate::{
    editor::{Act, Qalam},
    file_tests::{fixture, form_file, simple},
    model::*,
    read::Source,
};
use std::{path::PathBuf, sync::Arc, time::Instant};
use warraq_ui::{
    edit::TextEdit,
    editor::{Cx, Editor, Request},
    theme::*,
    ui::*,
};

/// An editor that also answers background requests.
struct T {
    h: Harness,
    q: Qalam,
    cx: Cx,
}
impl T {
    fn sized(q: Qalam, w: f32, h: f32, dark: bool, ar: bool) -> T {
        let mut t = T {
            h: Harness::new(w, h, Tool::Qalam, dark, ar),
            q,
            cx: Cx {
                ar,
                requests: vec![],
            },
        };
        t.idle();
        t
    }
    fn new(q: Qalam) -> T {
        T::sized(q, 1000., 760., false, false)
    }
    fn blank() -> T {
        T::new(Qalam::new(
            vec![Arc::new(Page::blank(A4.0, A4.1))],
            None,
            false,
        ))
    }
    fn file(bytes: Vec<u8>) -> T {
        T::new(Qalam::from_source(
            Source::open(bytes, None).unwrap(),
            false,
        ))
    }
    fn run<R>(&mut self, f: impl FnOnce(&mut Harness, &mut dyn FnMut(&mut Ui)) -> R) -> R {
        let (q, cx) = (&mut self.q, &mut self.cx);
        let r = f(&mut self.h, &mut |ui: &mut Ui| {
            let a = ui.size;
            q.ui(ui, a, cx)
        });
        self.work();
        r
    }
    fn work(&mut self) {
        for r in std::mem::take(&mut self.cx.requests) {
            match r {
                Request::Work { tag, job } => self.q.finished(tag, job(), &mut self.cx),
                r => self.cx.requests.push(r),
            }
        }
    }
    fn idle(&mut self) {
        self.run(|h, f| h.send(Event::None, f));
    }
    /// Runs frames until pages, thumbnails and searches are ready.
    fn settle(&mut self) {
        for _ in 0..60 {
            self.idle();
            std::thread::sleep(std::time::Duration::from_millis(12))
        }
    }
    fn cmd(&mut self, c: &str, arg: &str) {
        assert!(self.q.command(c, arg, &mut self.cx), "{c}");
        self.work();
        self.idle()
    }
    fn key(&mut self, s: &str) {
        self.run(|h, f| h.key(s, f))
    }
    fn text(&mut self, s: &str) {
        self.run(|h, f| h.text(s, f))
    }
    fn press(&mut self, s: &str) {
        self.run(|h, f| h.press(s, f));
        self.idle()
    }
    fn at(&self, page: usize, x: f32, y: f32) -> Point {
        self.q.on_screen(page, pt(x, y))
    }
    fn click(&mut self, p: Point) {
        self.run(|h, f| h.click(p.x, p.y, f))
    }
    fn double(&mut self, p: Point) {
        self.click(p);
        self.run(|h, f| {
            h.down(p.x, p.y, 2, &mut *f);
            h.up(&mut *f)
        })
    }
    fn drag(&mut self, a: Point, b: Point) {
        self.run(|h, f| h.drag(a, b, f))
    }
    fn objs(&self, page: usize) -> Vec<Arc<Obj>> {
        self.q.st.pages[page].objs.clone()
    }
    fn saved(&mut self) -> Vec<u8> {
        self.q.save("pdf").unwrap()().unwrap()
    }
    fn reopen(&mut self) -> T {
        T::file(self.saved())
    }
    fn png(&mut self, name: &str) {
        self.settle();
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qalam-shots");
        std::fs::create_dir_all(&p).unwrap();
        let p = p.join(format!("{name}.png"));
        self.run(|h, f| h.png(&p, f))
    }
    fn notes(&mut self) -> String {
        self.cx
            .requests
            .drain(..)
            .filter_map(|r| match r {
                Request::Toast(s) | Request::Error(s) => Some(s),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("|")
    }
}
fn notes() -> Qalam {
    Qalam::from_source(
        Source::open(fixture("assets/field-notes.pdf"), None).unwrap(),
        false,
    )
}
#[test]
#[ignore = "writes pictures for review"]
fn shots() {
    for (c, ar) in [
        ("sign", true),
        ("crop", false),
        ("date", true),
        ("numbers", true),
        ("export", false),
    ] {
        let mut t = T::sized(notes(), 640., 480., c == "crop", ar);
        t.cmd(c, "");
        if c == "sign" {
            t.press("كتابة");
            t.press("اسمك");
            t.text("ليلى أحمد")
        }
        t.png(&format!("small-{c}"))
    }
    let mut t = T::sized(notes(), 1000., 700., false, false);
    let p = t.at(0, 60., 473.);
    t.q.reveal(0, rect(40., 440., 300., 80.));
    t.idle();
    let p = pt(p.x, t.at(0, 60., 473.).y);
    t.double(p);
    t.key("End");
    t.text(" الواحة");
    t.png("typing");
    t.key("Esc");
    t.png("typed");
    let mut t = T::sized(
        Qalam::from_source(Source::open(form_file(), None).unwrap(), true),
        1000.,
        700.,
        true,
        true,
    );
    t.key("Tab");
    t.text("ليلى");
    t.png("form");
    let mut t = T::sized(
        Qalam::from_locked(crate::file_tests::locked_file(), true),
        640.,
        480.,
        false,
        true,
    );
    t.text("abc");
    t.png("locked");
}
#[test]
fn text_is_typed_restyled_undone_and_reopened() {
    let mut t = T::blank();
    t.cmd("text", "");
    let p = t.at(0, 120., 150.);
    t.click(p);
    assert!(t.q.typing.is_some());
    t.text("Hello ");
    t.text("مرحبا");
    t.cmd("bold", "");
    t.key("Esc");
    assert_eq!(t.objs(0)[0].text, "Hello مرحبا");
    assert!(t.objs(0)[0].style.bold && t.q.typing.is_none());
    // The whole typing session is one step.
    t.cmd("undo", "");
    assert!(t.objs(0).is_empty() && !t.q.hist.can_undo());
    t.cmd("redo", "");
    let mut n = t.reopen();
    let o = n.objs(0)[0].clone();
    assert_eq!((o.text.as_str(), o.style.bold), ("Hello مرحبا", true));
    let p = n.at(0, o.x + o.w - 3., o.y + o.h / 2.);
    n.double(p);
    assert!(n.q.typing.is_some());
    n.key("Ctrl+A");
    n.text("سلام");
    n.key("Esc");
    assert_eq!(n.objs(0)[0].text, "سلام");
    assert_eq!(n.reopen().objs(0)[0].text, "سلام");
    // Leaving an empty box behind changes nothing.
    n.cmd("text", "");
    let p = n.at(0, 300., 500.);
    let steps = n.q.st.rev;
    n.click(p);
    n.key("Esc");
    assert_eq!((n.objs(0).len(), n.q.st.rev), (1, steps));
}
#[test]
fn objects_move_resize_turn_and_cancel() {
    let mut t = T::blank();
    t.cmd("rect", "");
    let (a, b) = (t.at(0, 100., 100.), t.at(0, 200., 160.));
    t.drag(a, b);
    let o = t.objs(0)[0].clone();
    assert!(
        (o.x - 100.).abs() < 1. && (o.w - 100.).abs() < 1.5 && (o.h - 60.).abs() < 1.5,
        "{o:?}"
    );
    let c = t.at(0, 101., 114.);
    // Hovering changes nothing, a drag is one step.
    let rev = t.q.st.rev;
    t.run(|h, f| h.hover(c.x + 60., c.y, f));
    assert_eq!(t.q.st.rev, rev);
    let to = t.at(0, 181., 234.);
    t.drag(c, to);
    let m = t.objs(0)[0].clone();
    assert!(
        (m.x - o.x - 80.).abs() < 6. && (m.y - o.y - 120.).abs() < 6.,
        "{m:?}"
    );
    t.cmd("undo", "");
    assert_eq!(t.objs(0)[0].x, o.x);
    t.cmd("redo", "");
    // Resize by the lower right handle; the upper left corner stays.
    let (p, q) = (
        t.at(0, m.x + m.w, m.y + m.h),
        t.at(0, m.x + m.w + 40., m.y + m.h + 30.),
    );
    t.drag(p, q);
    let r = t.objs(0)[0].clone();
    assert!(
        (r.x - m.x).abs() < 0.1 && (r.w - m.w - 40.).abs() < 1.5 && (r.h - m.h - 30.).abs() < 1.5
    );
    // Escape during a drag puts everything back.
    let before = t.q.hist.can_redo();
    let p = t.at(0, r.x + 1., r.y + 20.);
    t.run(|h, f| {
        h.down(p.x, p.y, 1, &mut *f);
        h.hover(p.x + 90., p.y + 40., &mut *f);
        h.send(Event::Cancel, &mut *f);
    });
    assert_eq!((t.objs(0)[0].x, t.q.hist.can_redo()), (r.x, before));
    t.cmd("turn", "");
    assert_eq!(t.objs(0)[0].rot, 90.);
    t.key("Right");
    t.key("Right");
    assert!((t.objs(0)[0].x - r.x - 2.).abs() < 0.01);
    t.cmd("undo", "");
    assert_eq!(t.objs(0)[0].x, r.x);
    t.cmd("duplicate", "");
    assert_eq!(t.objs(0).len(), 2);
    t.key("Delete");
    assert_eq!(t.objs(0).len(), 1);
}
#[test]
fn pen_eraser_and_marks() {
    let mut t = T::blank();
    t.cmd("pen", "");
    for y in [100., 140.] {
        let (a, b) = (t.at(0, 80., y), t.at(0, 260., y));
        t.drag(a, b);
    }
    assert_eq!((t.objs(0).len(), t.q.act), (2, Act::Pen));
    t.cmd("eraser", "");
    let (a, b) = (t.at(0, 150., 120.), t.at(0, 150., 160.));
    t.drag(a, b);
    assert_eq!(t.objs(0).len(), 1);
    t.cmd("undo", "");
    assert_eq!(t.objs(0).len(), 2);
    t.cmd("check", "");
    let p = t.at(0, 300., 300.);
    t.click(p);
    assert_eq!(t.objs(0)[2].kind, Kind::Check);
}
#[test]
fn page_text_is_selected_marked_and_edited() {
    let mut t = T::file(fixture("assets/field-notes.pdf"));
    let text = t.q.page_text(0).unwrap();
    let line = |s: &str| {
        let l = text
            .lines
            .iter()
            .find(|l| text.slice(l.bytes.clone()).contains(s));
        l.unwrap_or_else(|| panic!("{s}")).rect
    };
    let r = line("sandstone");
    // The line starts below the window.
    t.q.reveal(0, r);
    t.idle();
    assert_eq!(t.q.view.fit, crate::view::Fit::Width);
    let (a, b) = (
        t.at(0, r.x + 0.5, r.center().y),
        t.at(0, r.right() - 0.5, r.center().y),
    );
    t.drag(a, b);
    assert_eq!(
        t.q.selected_text().as_deref(),
        Some("An oasis among sandstone cliffs.")
    );
    t.cmd("highlight", "");
    assert_eq!(t.objs(0)[0].kind, Kind::Highlight);
    // Opening text without changing it leaves the page alone.
    let rev = t.q.st.rev;
    t.key("Esc");
    let p = t.at(0, r.x + 20., r.center().y);
    t.cmd("undo", "");
    t.double(p);
    assert!(t.q.typing.is_some());
    t.key("Esc");
    assert!(t.objs(0).is_empty() && rev != 0);
    t.double(p);
    t.key("Ctrl+A");
    t.text("A changed sentence.");
    t.key("Esc");
    let o = t.objs(0)[0].clone();
    assert!((o.x - r.x).abs() < 1.5 && !o.replaces.as_ref().unwrap().covered);
    let n = t.reopen();
    let s = n.q.plain_text();
    assert!(
        s.contains("A changed sentence.") && !s.contains("sandstone cliffs"),
        "{s}"
    );
}
#[test]
fn find_and_replace_across_pages() {
    let mut t = T::file(simple(&[
        "BT /F1 14 Tf 60 700 Td (one cat and one dog) Tj 0 -40 Td (no match) Tj ET",
        "BT /F1 14 Tf 60 700 Td (another Cat) Tj ET",
    ]));
    t.cmd("replace", "");
    t.text("cat");
    t.settle();
    assert_eq!((t.q.find.hits.len(), t.q.find.now), (2, Some(0)));
    t.key("Enter");
    assert_eq!((t.q.find.now, t.q.view.page), (Some(1), 1));
    t.q.find.with = TextEdit::new("lion");
    t.press("Replace all");
    let s = t.q.plain_text();
    assert!(
        s.contains("one lion and one dog") && s.contains("another lion") && !s.contains("cat"),
        "{s}"
    );
    assert!(t.notes().contains("Replaced 2 matches."));
    t.settle();
    assert!(t.q.find.hits.is_empty());
    let n = t.reopen();
    assert!(!n.q.plain_text().to_lowercase().contains("cat"));
    t.cmd("undo", "");
    assert!(t.q.plain_text().contains("one cat"));
}
#[test]
fn form_fields_by_mouse_and_keyboard() {
    let mut t = T::file(form_file());
    let s = t.q.main.clone().unwrap();
    use crate::read::FieldKind::*;
    let of = |k| {
        s.fields
            .iter()
            .find(|f| f.kind == k && !f.readonly)
            .unwrap()
            .clone()
    };
    let (text, check) = (of(Text), of(Check));
    // Tab goes through the fields right after opening.
    t.key("Tab");
    assert_eq!(t.q.field_now(), Some((0, 0)));
    t.key("Esc");
    let c = check.rect.center();
    let p = t.at(check.page, c.x, c.y);
    t.click(p);
    let value = |t: &T, f: &crate::read::Field| t.q.st.forms.get(&(s.uid, f.field)).cloned();
    let first = value(&t, &check);
    assert!(first.is_some());
    let c = text.rect.center();
    let p = t.at(text.page, c.x, c.y);
    t.click(p);
    t.key("Ctrl+A");
    t.text("ليلى Ahmed");
    t.key("Tab");
    assert_eq!(value(&t, &text).as_deref(), Some("ليلى Ahmed"));
    assert!(t.q.at_field.is_some() || t.q.typing.is_some());
    t.key("Esc");
    let mut n = t.reopen();
    let f = n.q.main.clone().unwrap();
    assert!(f.fields.iter().any(|f| f.value == "ليلى Ahmed"));
    n.settle();
    t.cmd("undo", "");
    assert_eq!(value(&t, &text), None);
}
#[test]
fn pages_are_picked_dragged_and_changed() {
    let mut t = T::file(simple(&["", "", "", ""]));
    t.settle();
    let ids: Vec<u64> = t.q.st.pages.iter().map(|p| p.id).collect();
    let order = |t: &T| -> Vec<usize> {
        t.q.st
            .pages
            .iter()
            .map(|p| ids.iter().position(|i| *i == p.id).unwrap_or(9))
            .collect()
    };
    let spot = |t: &T, i: usize| {
        let name = format!("Page {}", i + 1);
        let a =
            t.h.mem
                .access
                .iter()
                .find(|a| a.label == name)
                .unwrap_or_else(|| panic!("{name}"));
        a.rect.center()
    };
    let (a, b) = (spot(&t, 0), spot(&t, 1));
    t.drag(a, pt(b.x, b.y + 60.));
    t.idle();
    assert_eq!(order(&t), [1, 0, 2, 3]);
    t.cmd("undo", "");
    assert_eq!(order(&t), [0, 1, 2, 3]);
    let a = spot(&t, 0);
    t.click(a);
    t.q.side.sel = vec![0, 2];
    t.cmd("pagedel", "");
    assert_eq!(order(&t), [1, 3]);
    t.cmd("undo", "");
    t.cmd("pageright", "");
    assert!(t.q.st.pages.iter().any(|p| p.rot == 90));
    t.q.side.sel = vec![1, 2];
    t.cmd("extract", "");
    let made =
        t.cx.requests
            .iter()
            .any(|r| matches!(r, Request::Open { .. }));
    assert!(made);
    t.q.picked(
        "merge",
        "x.pdf".into(),
        fixture("assets/field-notes.pdf"),
        &mut t.cx,
    );
    t.work();
    assert_eq!(t.q.st.pages.len(), 7);
    assert!(t.notes().contains("3 pages added from x.pdf"));
    assert_eq!(t.reopen().q.st.pages.len(), 7);
    t.q.side.sel = (0..7).collect();
    t.cmd("pagedel", "");
    assert_eq!(t.q.st.pages.len(), 7);
    assert!(t.notes().contains("at least one page"));
}
#[test]
fn the_last_page_stays_current_when_it_cannot_reach_the_top() {
    let mut t = T::file(simple(&["", "", ""]));
    t.q.view.fit = crate::view::Fit::Free;
    t.q.view.zoom = 0.2;
    t.idle();
    t.q.goto(2);
    t.idle();
    t.idle();
    assert_eq!(t.q.view.page, 2);
}
#[test]
fn keys_work_after_opening_and_after_the_toolbar() {
    let mut t = T::file(fixture("assets/field-notes.pdf"));
    t.key("P");
    assert_eq!(t.q.act, Act::Pen);
    t.press("Select");
    assert_eq!(t.q.act, Act::Select);
    t.key("H");
    assert!(matches!(t.q.act, Act::Markup(Kind::Highlight)));
    t.key("End");
    t.idle();
    assert_eq!(t.q.view.page, 2);
}
#[test]
fn dialogs_apply_and_cancel() {
    let mut t = T::file(fixture("assets/field-notes.pdf"));
    t.cmd("numbers", "");
    t.press("Add numbers");
    assert!((0..3).all(|i| t.objs(i).last().unwrap().text == (i + 1).to_string()));
    t.cmd("numbers", "");
    t.press("Remove numbers");
    assert!((0..3).all(|i| t.objs(i).is_empty()));
    t.cmd("crop", "");
    t.settle();
    t.press("Fit to content");
    t.press("Crop");
    let c = t.q.st.pages[0].crop.unwrap();
    let v = t.q.st.pages[1].clone();
    assert!(c.w < v.w - 10. && c.w > v.w * 0.5, "{c:?}");
    assert!(t.reopen().q.st.pages[0].size().0 < v.w - 10.);
    t.cmd("uncrop", "");
    assert!(t.q.st.pages[0].crop.is_none());
    t.cmd("qr", "");
    t.text("example.com");
    t.press("Place QR code");
    let o = t.objs(0).last().unwrap().clone();
    assert_eq!((o.kind, o.url.as_str()), (Kind::Qr, "https://example.com"));
    // A cancelled link leaves no empty area and no step behind.
    t.cmd("link", "");
    let (n, rev) = (t.objs(0).len(), t.q.hist.can_redo());
    let (a, b) = (t.at(0, 60., 60.), t.at(0, 160., 90.));
    t.drag(a, b);
    assert_eq!(t.objs(0).len(), n + 1);
    t.idle();
    t.key("Esc");
    t.idle();
    assert_eq!((t.objs(0).len(), t.q.hist.can_redo()), (n, rev));
    t.cmd("note", "");
    let p = t.at(0, 60., 60.);
    t.click(p);
    t.idle();
    t.text("ملاحظة");
    t.press("Save");
    assert_eq!(t.objs(0).last().unwrap().text, "ملاحظة");
}
#[test]
fn signatures_are_drawn_typed_kept_and_removed() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qalam-test/signatures.json");
    let _ = std::fs::remove_file(&path);
    let mut t = T::blank();
    t.cmd("sign", "");
    let pad = |t: &T| {
        let a =
            t.h.mem
                .access
                .iter()
                .find(|a| a.label == "Signature drawing area")
                .unwrap();
        a.rect
    };
    let r = pad(&t);
    t.drag(pt(r.x + 60., r.y + 60.), pt(r.x + 260., r.y + 90.));
    t.press("Keep on this device");
    t.press("Place signature");
    assert_eq!((t.objs(0).len(), t.objs(0)[0].kind), (1, Kind::Sign));
    assert!(path.exists());
    t.cmd("sign", "");
    t.press("Type");
    t.press("Your name");
    t.text("ليلى");
    t.press("Place signature");
    assert!(!t.objs(0)[1].d.is_empty());
    let mut n = t.reopen();
    assert_eq!(n.objs(0).iter().filter(|o| o.kind == Kind::Sign).count(), 2);
    n.cmd("sign", "");
    n.press("Place signature 1");
    assert_eq!(n.objs(0).len(), 3);
    n.cmd("sign", "");
    n.press("Remove saved signature");
    assert_eq!(std::fs::read(&path).unwrap(), b"[]");
}
#[test]
fn exports_and_prints() {
    let mut t = T::file(fixture("assets/field-notes.pdf"));
    let pages = t.q.pages().unwrap();
    assert_eq!(pages.count(), 3);
    let (w, h) = pages.size(0);
    let g = warraq_ui::gfx::gfx();
    let (_, _, px) = g.render(w, h, 1., |p| pages.paint(0, p)).unwrap();
    assert!(px.chunks(4).filter(|c| c[0] < 128).count() > 2000);
    let job = |t: &mut T, press: &[&str]| {
        t.cmd("export", "");
        press.iter().for_each(|p| t.press(p));
        t.press("Export");
        let i =
            t.cx.requests
                .iter()
                .position(|r| matches!(r, Request::SaveFile { .. }))
                .unwrap();
        match t.cx.requests.remove(i) {
            Request::SaveFile { ext, job, .. } => (ext, job().unwrap()),
            _ => unreachable!(),
        }
    };
    let (ext, b) = job(&mut t, &["PNG", "This page"]);
    assert!(ext == "png" && b.starts_with(b"\x89PNG"));
    let (ext, b) = job(&mut t, &["JPG"]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    assert_eq!((ext, z.len()), ("zip", 3));
    assert_eq!(z.by_index(2).unwrap().name().unwrap(), "page-003.jpg");
    let (ext, small) = job(&mut t, &["Smallest"]);
    assert!(ext == "pdf" && small.len() < t.saved().len());
}
#[test]
fn passwords_pictures_and_broken_files() {
    let made = |b: Vec<u8>, e: &str| crate::open(b, e).map(|f| f());
    for b in [
        &b""[..],
        b"%PDF-1.7",
        b"not a pdf at all",
        b"%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj trailer<</Root 1 0 R>>",
    ] {
        assert!(made(b.to_vec(), "pdf").is_err())
    }
    assert!(made(b"nope".to_vec(), "png").is_err());
    let mut e = made(fixture("tests/samples/test.png"), "png").unwrap();
    assert_eq!(e.pages().unwrap().count(), 1);
    assert!(e.save("pdf").unwrap()().unwrap().starts_with(b"%PDF"));
    let mut t = T::new(Qalam::from_locked(crate::file_tests::locked_file(), false));
    t.text("wrong");
    t.key("Enter");
    assert!(t.q.locked.as_ref().unwrap().wrong);
    t.text(crate::file_tests::WORD);
    t.key("Enter");
    assert!(t.q.locked.is_none() && t.q.main.is_some());
}
#[test]
fn long_documents_stay_quick() {
    let pages: Vec<String> = (0..500)
        .map(|i| {
            let mut s = String::from("BT /F1 10 Tf 60 760 Td 12 TL ");
            for l in 0..50 {
                s += &format!("(Page {i} line {l} with some ordinary words to search) Tj T* ");
            }
            s + "ET"
        })
        .collect();
    let bytes = simple(&pages.iter().map(|s| &s[..]).collect::<Vec<_>>());
    let start = Instant::now();
    let mut t = T::file(bytes);
    let opened = start.elapsed();
    t.settle();
    let mut worst = 0f32;
    for i in 0..120 {
        let s = Instant::now();
        let p = pt(500., 400.);
        t.run(|h, f| {
            h.mem.pos = p;
            h.send(Event::Wheel { dx: 0., dy: -900. }, f)
        });
        if i > 5 {
            worst = worst.max(s.elapsed().as_secs_f32() * 1000.)
        }
    }
    let s = Instant::now();
    t.cmd("find", "");
    t.text("line 49");
    let mut slow = 0f32;
    while t.q.find.hits.len() < 500 && s.elapsed().as_secs() < 30 {
        let s = Instant::now();
        t.idle();
        slow = slow.max(s.elapsed().as_secs_f32() * 1000.)
    }
    let found = s.elapsed();
    assert_eq!(t.q.find.hits.len(), 500);
    let s = Instant::now();
    let o = Obj::new(Kind::Rect, rect(50., 50., 90., 40.));
    t.q.add(3, vec![o]);
    let size = t.saved().len();
    let saved = s.elapsed();
    println!("500 pages: open {opened:?}, slowest scroll frame {worst:.1} ms, search {found:?} (slowest frame {slow:.1} ms), save {saved:?}, {size} bytes, cache {} MB", t.q.raster.used() >> 20);
    assert!(opened.as_secs() < 10 && saved.as_secs() < 15 && worst < 400. && slow < 400.);
    assert!(t.q.raster.used() <= crate::raster::CACHE);
}
