use crate::editor::*;
use crate::model::*;

use crate::templates;
use std::path::PathBuf;
use std::time::Instant;
use warraq_ui::editor::*;
use warraq_ui::theme::{pt, rect, Point, Rect, Tool};
use warraq_ui::ui::*;

/// An editor in a headless window that also answers background requests.
struct T {
    h: Harness,
    m: Minbar,
    cx: Cx,
}
impl T {
    fn sized(deck: Deck, w: f32, h: f32, dark: bool, ar: bool) -> T {
        let mut t = T {
            h: Harness::new(w, h, Tool::Minbar, dark, ar),
            m: Minbar::new(deck),
            cx: Cx {
                ar,
                requests: vec![],
            },
        };
        t.idle();
        t
    }
    fn new(deck: Deck, ar: bool) -> T {
        T::sized(deck, 1280., 760., false, ar)
    }
    fn run<R>(&mut self, f: impl FnOnce(&mut Harness, &mut dyn FnMut(&mut Ui)) -> R) -> R {
        let (m, cx) = (&mut self.m, &mut self.cx);
        let r = f(&mut self.h, &mut |ui: &mut Ui| {
            let a = ui.size;
            m.ui(ui, a, cx)
        });
        let v = std::mem::take(&mut self.cx.requests);
        for r in v {
            match r {
                Request::Work { tag, job } => self.m.finished(tag, job(), &mut self.cx),
                r => self.cx.requests.push(r),
            }
        }
        r
    }
    fn idle(&mut self) {
        for _ in 0..3 {
            self.run(|h, f| h.send(Event::None, f));
        }
    }
    fn send(&mut self, e: Event) {
        self.run(|h, f| h.send(e, f));
    }
    fn stage(&self) -> Rect {
        let a = &self.h.mem.access;
        let v = a
            .iter()
            .find(|a| a.role == Role::Document && (a.label == "Slide" || a.label == "الشريحة"));
        v.expect("stage").rect
    }
    /// Slide point to window point, from the fitted view.
    fn at(&self, x: f32, y: f32) -> Point {
        let (c, k) = (self.stage().center(), self.m.zoom * 4. / 3.);
        let d = &self.m.deck;
        pt(
            c.x + self.m.pan.x + (x - d.w / 2.) * k,
            c.y + self.m.pan.y + (y - d.h / 2.) * k,
        )
    }
    fn click(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.run(|h, f| h.click(p.x, p.y, f))
    }
    fn drag(&mut self, a: (f32, f32), b: (f32, f32)) {
        let (a, b) = (self.at(a.0, a.1), self.at(b.0, b.1));
        self.run(|h, f| h.drag(a, b, f))
    }
    fn down(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.run(|h, f| h.down(p.x, p.y, 1, f))
    }
    fn hover(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.run(|h, f| h.hover(p.x, p.y, f))
    }
    fn up(&mut self) {
        self.run(|h, f| h.up(f))
    }
    fn key(&mut self, k: &str) {
        self.run(|h, f| h.key(k, f))
    }
    fn text(&mut self, s: &str) {
        self.run(|h, f| h.text(s, f))
    }
    fn press(&mut self, s: &str) {
        self.run(|h, f| h.press(s, f))
    }
    fn cmd(&mut self, c: &str, a: &str) {
        assert!(self.m.command(c, a, &mut self.cx), "command {c}");
        self.idle()
    }
    fn png(&mut self, name: &str) {
        let Some(d) = std::env::var_os("WARRAQ_RENDER_DIR") else {
            return;
        };
        self.idle();
        let f = PathBuf::from(d).join(format!("minbar-{name}.png"));
        self.run(|h, g| h.png(&f, g))
    }
    fn obj(&self, i: usize) -> &Obj {
        &self.m.slide().objs[i]
    }
    fn words(&self, i: usize) -> String {
        self.obj(i).body().expect("text").flow.text()
    }
}
/// A deck with a blank slide holding `n` rectangles in a row.
fn boxes(n: usize) -> Deck {
    let mut d = templates::build("blank", false);
    let s = std::sync::Arc::make_mut(&mut d.slides[0]);
    s.objs.clear();
    for i in 0..n {
        let mut o = shape("rect", rect(60. + i as f32 * 160., 200., 120., 80.));
        o.id = i as u32 + 2;
        s.objs.push(std::sync::Arc::new(o))
    }
    d
}

#[test]
fn renders() {
    for (ar, dark) in [(false, false), (true, true)] {
        let tag = if ar { "ar-dark" } else { "en-light" };
        let mut t = T::sized(templates::build("pitch", ar), 1280., 760., dark, ar);
        t.png(&format!("wide-{tag}"));
        t.m.go(2);
        t.idle();
        let id = t.m.slide().objs.last().expect("object").id;
        t.m.sel = vec![id];
        t.png(&format!("object-{tag}"));
        t.m.tab = 2;
        t.png(&format!("design-{tag}"));
        t.cmd("sorter", "");
        t.png(&format!("sorter-{tag}"));
        let mut t = T::sized(templates::build("lesson", ar), 640., 480., dark, ar);
        t.h.scale = 1.5;
        t.png(&format!("narrow-{tag}"));
    }
}

// ---- files ----
fn png_bytes() -> Vec<u8> {
    let px: Vec<u8> = (0..64 * 32)
        .flat_map(|i| [(i % 64 * 4) as u8, 90, 200, 255])
        .collect();
    warraq_ui::gfx::gfx()
        .encode(64, 32, &px, false)
        .expect("png")
}
fn out(name: &str, bytes: &[u8]) {
    if let Some(d) = std::env::var_os("MINBAR_OUT") {
        std::fs::write(PathBuf::from(d).join(name), bytes).expect("write")
    }
}
fn again(d: &Deck) -> Deck {
    crate::read::pptx(&crate::write::pptx(d).expect("write")).expect("read")
}
/// A deck with one of everything.
fn full(ar: bool) -> Deck {
    let mut t = T::new(templates::build("report", ar), ar);
    t.cmd("newslide", "6");
    t.cmd("shape", "star5");
    t.m.edit_sel(0, |o| {
        o.rot = 30.;
        o.shadow = true;
        o.opacity = 0.5;
        o.alt = "A <star> & more".into()
    });
    t.cmd("textbox", "");
    t.text(if ar {
        "مرحبا بالعالم"
    } else {
        "Hello world"
    });
    t.key("Enter");
    t.text("second");
    t.cmd("selectall", "");
    t.cmd("bold", "");
    t.cmd("list", "abjad");
    t.key("Esc");
    t.cmd("elbow", "");
    t.m.insert_picture(png_bytes(), "png", None, &mut t.cx);
    t.m.edit_sel(0, |o| {
        if let Kind::Picture(p) = &mut o.kind {
            p.crop = [0.1, 0., 0.2, 0.];
            p.mask = Mask::Ellipse
        }
    });
    t.cmd("table", "3,3");
    t.text("cell");
    t.cmd("table", "right");
    t.key("Esc");
    t.cmd("chart", "Line");
    t.m.dialog = None;
    let n = t.m.slide().objs.len();
    t.m.sel = t.m.slide().objs[n - 2..].iter().map(|o| o.id).collect();
    t.cmd("fliph", "");
    t.cmd("trans", "push");
    t.cmd("hideslide", "");
    t.m.slide_mut().notes = "Say hello\nثم رحب".into();
    t.m.deck.footer = Footer {
        numbers: true,
        text: "Footer".into(),
        first: false,
    };
    t.cmd("newslide", "6");
    t.cmd("shape", "rect");
    t.cmd("shape", "ellipse");
    t.m.sel = t.m.slide().objs.iter().map(|o| o.id).collect();
    t.cmd("group", "");
    t.m.deck
}
/// Differences that matter to a person, as text.
fn diff(a: &Deck, b: &Deck) -> Vec<String> {
    let mut v = vec![];
    if (a.w, a.h, a.rtl) != (b.w, b.h, b.rtl) || a.footer != b.footer {
        v.push(format!("deck {:?} {:?}", a.footer, b.footer))
    }
    if a.masters[0]
        .pal
        .colors
        .iter()
        .zip(&b.masters[0].pal.colors)
        .any(|(a, b)| a.to_rgb() != b.to_rgb())
        || a.masters[0].deco != b.masters[0].deco
        || a.masters[0].pal.head != b.masters[0].pal.head
    {
        v.push("theme".into())
    }
    if a.slides.len() != b.slides.len() {
        v.push("slide count".into())
    }
    fn close(a: Rect, b: Rect) -> bool {
        [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)]
            .iter()
            .all(|(a, b)| (a - b).abs() < 0.02)
    }
    fn objs(a: &[std::sync::Arc<Obj>], b: &[std::sync::Arc<Obj>], at: &str, v: &mut Vec<String>) {
        if a.len() != b.len() {
            v.push(format!("{at}: {} objects became {}", a.len(), b.len()));
            return;
        }
        for (a, b) in a.iter().zip(b) {
            let at = format!("{at} {} {}", a.id, a.name);
            let mut c = (**b).clone();
            c.r = a.r;
            c.rot = a.rot;
            c.opacity = a.opacity;
            if !close(a.r, b.r)
                || (a.rot - b.rot).abs() > 0.01
                || (a.opacity - b.opacity).abs() > 0.001
            {
                v.push(format!("{at}: frame {:?} {:?}", a.r, b.r))
            }
            let mut a = (**a).clone();
            let mut texts = [vec![], vec![]];
            for (o, t) in [&mut a, &mut c].into_iter().zip(&mut texts) {
                o.each_body_mut(&mut |b| {
                    b.levels = None;
                    for p in &mut b.flow.paras {
                        t.push(format!("{:?} {:?} {:?}", p.text, p.fmt, p.runs))
                    }
                    b.flow.paras.clear()
                })
            }
            for (x, y) in texts[0].iter().zip(&texts[1]) {
                if x != y {
                    v.push(format!("{at}: text\n  {x}\n  {y}"))
                }
            }
            match (&a.kind, &c.kind) {
                (Kind::Group(x), Kind::Group(y)) => objs(x, y, &at, v),
                (Kind::Chart(x), Kind::Chart(y)) => {
                    let s = |c: &warraq_chart::Chart| {
                        format!(
                            "{:?} {:?} {:?}",
                            c.kind,
                            c.categories,
                            c.series
                                .iter()
                                .map(|s| (&s.name, &s.values))
                                .collect::<Vec<_>>()
                        )
                    };
                    if s(x) != s(y) {
                        v.push(format!("{at}: chart {} {}", s(x), s(y)))
                    }
                }
                (Kind::Picture(x), Kind::Picture(y)) => {
                    if x.media != y.media
                        || x.mask != y.mask
                        || x.crop.iter().zip(y.crop).any(|(a, b)| (a - b).abs() > 1e-4)
                    {
                        v.push(format!("{at}: picture"))
                    }
                }
                (Kind::Table(x), Kind::Table(y)) => {
                    let s = |t: &Table| {
                        let c: Vec<_> = t
                            .rows
                            .iter()
                            .flat_map(|r| &r.cells)
                            .map(|c| (c.cols, c.rows, c.merged, c.body.anchor))
                            .collect();
                        format!("{c:?} {} {} {} {}", t.header, t.band, t.rtl, t.look.id)
                    };
                    if s(x) != s(y) {
                        v.push(format!("{at}: table {} {}", s(x), s(y)))
                    }
                }
                (x, y) if x != y => v.push(format!("{at}:\n  {x:?}\n  {y:?}")),
                _ => {}
            }
            if (&a.name, &a.alt, a.flip_h, a.lock, a.shadow, &a.ph)
                != (&c.name, &c.alt, c.flip_h, c.lock, c.shadow, &c.ph)
            {
                v.push(format!("{at}: properties {:?} {:?}", a.ph, c.ph))
            }
        }
    }
    for (i, (a, b)) in a.slides.iter().zip(&b.slides).enumerate() {
        if (&a.bg, &a.notes, a.trans, a.hide, a.layout)
            != (&b.bg, &b.notes, b.trans, b.hide, b.layout)
        {
            v.push(format!(
                "slide {i}: {:?} {:?}",
                (&a.notes, a.trans, a.hide, a.layout),
                (&b.notes, b.trans, b.hide, b.layout)
            ))
        }
        objs(&a.objs, &b.objs, &format!("slide {i}"), &mut v)
    }
    v.truncate(6);
    v
}
#[test]
fn new_decks_survive_saving() {
    for ar in [false, true] {
        let d = full(ar);
        out(
            if ar { "full-ar.pptx" } else { "full-en.pptx" },
            &crate::write::pptx(&d).expect("write"),
        );
        let b = again(&d);
        let v = diff(&d, &b);
        assert!(v.is_empty(), "{}", v.join("\n"));
        // Saving an opened file again changes nothing either.
        let v = diff(&b, &again(&b));
        assert!(v.is_empty(), "second save\n{}", v.join("\n"))
    }
}
#[test]
fn opened_files_keep_their_parts() {
    let Some(dir) = std::env::var_os("MINBAR_IN") else {
        return;
    };
    for f in std::fs::read_dir(dir).expect("folder").flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".pptx") {
            continue;
        }
        let bytes = std::fs::read(f.path()).expect("read");
        let t0 = Instant::now();
        let d = crate::read::pptx(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        println!(
            "{name}: {} slides in {:?}, losses {:?}",
            d.slides.len(),
            t0.elapsed(),
            d.losses
        );
        let saved = crate::write::pptx(&d).expect("write");
        let (a, b) = (
            warraq_ooxml::Package::read(&bytes).expect("a"),
            warraq_ooxml::Package::read(&saved).expect("b"),
        );
        for (k, v) in &a.parts {
            let same = b.parts.get(k) == Some(v);
            assert!(
                same || k == "[Content_Types].xml"
                    || k.contains("presentation.xml")
                    || k.contains("tableStyles"),
                "{name}: {k} changed"
            );
        }
        // An edit rewrites one slide and leaves the rest alone.
        let mut t = T::new(d.clone(), false);
        t.png(&format!("in-{name}"));
        t.m.sel = t.m.slide().objs.iter().take(1).map(|o| o.id).collect();
        t.key("Right");
        t.cmd("dupslide", "");
        let e = again(&t.m.deck);
        out(
            &format!("edited-{name}"),
            &crate::write::pptx(&t.m.deck).expect("write"),
        );
        let v = diff(&t.m.deck, &e);
        assert!(v.is_empty(), "{name}: {}", v.join("\n"));
        for i in 1..e.slides.len() {
            t.m.go(i);
            t.png(&format!("in-{name}-{i}"))
        }
    }
}
#[test]
fn damaged_files_fail_cleanly() {
    let good = crate::write::pptx(&full(true)).expect("write");
    assert!(crate::read::pptx(b"").is_err());
    assert!(crate::read::pptx(&good[..good.len() / 2]).is_err());
    assert!(crate::read::legacy(b"{").is_err());
    // Cut and corrupt the XML inside an otherwise valid package.
    let pkg = warraq_ooxml::Package::read(&good).expect("package");
    let names: Vec<_> = pkg
        .parts
        .keys()
        .filter(|k| k.ends_with(".xml") || k.ends_with(".rels"))
        .cloned()
        .collect();
    for (i, n) in names.iter().enumerate() {
        for how in 0..3 {
            let mut p = pkg.clone();
            let b = p.parts.get_mut(n).expect("part");
            match how {
                0 => b.truncate(b.len() / 2),
                1 => {
                    let s = String::from_utf8_lossy(b)
                        .replace("=\"1", "=\"-99999999999")
                        .replace("rId", "x");
                    *b = s.into_bytes()
                }
                _ => {
                    p.parts.remove(n);
                }
            }
            if let Ok(d) = crate::read::pptx(&p.write().expect("zip")) {
                let _ = crate::write::pptx(&d);
                if i % 5 == 0 {
                    let mut t = T::sized(d, 640., 480., false, false);
                    t.idle()
                }
            }
        }
    }
}
#[test]
fn old_native_files_open() {
    let d = crate::read::legacy(
        serde_json::to_string(&["عنوان\nسطر", "Second\na\nb"])
            .expect("json")
            .as_bytes(),
    )
    .expect("read");
    assert!(d.rtl && d.slides.len() == 2);
    assert_eq!(d.slides[1].title(), "Second");
}

// ---- pointer and keyboard ----
fn frames(m: &Minbar) -> Vec<(u32, Rect, f32)> {
    m.slide().objs.iter().map(|o| (o.id, o.r, o.rot)).collect()
}
#[test]
fn hover_and_click_never_move_or_select_wrongly() {
    let mut t = T::new(boxes(5), false);
    let before = frames(&t.m);
    for x in 0..40 {
        t.hover(x as f32 * 24., 240.)
    }
    assert!(t.m.sel.is_empty() && frames(&t.m) == before);
    // One click selects, and small jitter does not move the object.
    t.down(100., 240.);
    let p = t.at(100., 240.);
    t.run(|h, f| h.hover(p.x + 2., p.y + 1., f));
    t.up();
    assert_eq!(t.m.sel, [2]);
    assert_eq!(frames(&t.m), before);
    for i in 0..5 {
        t.click(80. + i as f32 * 160., 220.);
        assert_eq!(t.m.sel, [i + 2], "box {i} at the first click");
        assert!(t.m.typing.is_none());
    }
    t.click(480., 480.);
    assert!(t.m.sel.is_empty());
    assert_eq!(t.m.revision(), 1, "selection is not an edit");
}
#[test]
fn overlapping_and_rotated_objects_hit_what_is_visible() {
    let mut d = boxes(3);
    let s = std::sync::Arc::make_mut(&mut d.slides[0]);
    for (i, o) in s.objs.iter_mut().enumerate() {
        let o = std::sync::Arc::make_mut(o);
        o.r = rect(300. + i as f32 * 40., 200., 200., 60.);
    }
    std::sync::Arc::make_mut(&mut s.objs[2]).rot = 90.;
    let mut t = T::new(d, false);
    // Box 4 stands upright around (480, 230): its unrotated corner is not part of it.
    t.click(480., 160.);
    assert_eq!(t.m.sel, [4]);
    t.click(400., 230.);
    assert_eq!(t.m.sel, [3], "the box in front of the lower one");
    t.click(310., 230.);
    assert_eq!(t.m.sel, [2]);
    // Unfilled text boxes let a click through their empty part.
    t.key("Esc");
    let mut b = text_box(rect(300., 190., 300., 100.), "Hi", 20.);
    b.id = 9;
    if let Some(b) = b.body_mut() {
        b.fit = Fit::None
    }
    t.m.slide_mut().objs.push(std::sync::Arc::new(b));
    t.click(320., 245.);
    assert_eq!(t.m.sel, [2], "through the empty text box");
    t.click(315., 202.);
    assert_eq!(t.m.sel, [9], "on its letters");
}
#[test]
fn a_drag_is_one_step_and_cancel_restores() {
    let mut t = T::new(boxes(3), false);
    let before = frames(&t.m);
    t.drag((100., 240.), (140., 300.));
    let r = t.m.slide().objs[0].r;
    assert!((r.x - 100.).abs() < 6. && (r.y - 260.).abs() < 6., "{r:?}");
    t.cmd("undo", "");
    assert_eq!(frames(&t.m), before);
    assert_eq!(t.m.revision(), 1);
    t.cmd("redo", "");
    assert_eq!(t.m.slide().objs[0].r, r);
    t.cmd("undo", "");
    for stop in [Event::Cancel, Event::Key(key::ESC)] {
        t.down(100., 240.);
        t.hover(200., 300.);
        t.hover(260., 350.);
        assert_ne!(frames(&t.m), before);
        t.send(stop);
        assert_eq!(frames(&t.m), before);
        t.up();
        t.hover(500., 100.);
        assert_eq!(frames(&t.m), before, "moves after a cancel do nothing");
        assert!(t.m.gesture.is_none() && !t.m.hist.can_undo())
    }
    // Losing the release never leaves the object stuck to the pointer.
    t.down(100., 240.);
    t.hover(200., 300.);
    t.run(|h, f| {
        h.send(Event::Cancel, f);
    });
    t.hover(400., 100.);
    assert_eq!(frames(&t.m), before)
}
#[test]
fn resize_rotate_and_snap() {
    let mut t = T::new(boxes(2), false);
    t.click(100., 240.);
    // Corner with Shift keeps the proportions.
    t.h.mem.mods.shift = true;
    t.drag((180., 280.), (240., 290.));
    t.h.mem.mods.shift = false;
    let r = t.obj(0).r;
    assert!(
        (r.w / r.h - 1.5).abs() < 0.02 && (r.w - 180.).abs() < 4.,
        "{r:?}"
    );
    assert_eq!((r.x, r.y), (60., 200.));
    t.cmd("undo", "");
    // Side handle snaps to the neighbour's edge at x = 220.
    t.drag((180., 240.), (217., 240.));
    assert_eq!(t.obj(0).r, rect(60., 200., 160., 80.));
    t.cmd("undo", "");
    // Ctrl resizes about the centre.
    t.h.mem.mods.ctrl = true;
    t.h.mem.mods.alt = true;
    t.drag((180., 240.), (190., 240.));
    t.h.mem.mods = Mods::default();
    let r = t.obj(0).r;
    assert!(
        (r.center().x - 120.).abs() < 0.01 && (r.w - 140.).abs() < 1.,
        "{r:?}"
    );
    t.cmd("undo", "");
    // The rotate handle floats 24 DIPs above the box.
    let k = 24. / (t.m.zoom * 4. / 3.);
    t.drag((120., 200. - k), (260., 240.));
    assert_eq!(t.obj(0).rot, 90.);
    assert_eq!(t.obj(0).r, rect(60., 200., 120., 80.));
    // A handle follows the pointer on a rotated object while the far side stays put.
    t.h.mem.mods.alt = true;
    let far = turn(pt(60., 240.), pt(120., 240.), 90.);
    t.drag((120., 300.), (120., 340.));
    t.h.mem.mods.alt = false;
    let o = t.obj(0);
    assert!((o.r.w - 160.).abs() < 1.5, "{:?}", o.r);
    let now = turn(pt(o.r.x, o.r.center().y), o.r.center(), 90.);
    assert!((now.x - far.x).abs() < 0.01 && (now.y - far.y).abs() < 0.01);
}
#[test]
fn marquee_group_and_order() {
    let mut t = T::new(boxes(4), false);
    t.drag((30., 180.), (360., 300.));
    assert_eq!(t.m.sel, [2, 3]);
    t.h.mem.mods.shift = true;
    t.click(400., 240.);
    t.h.mem.mods.shift = false;
    assert_eq!(t.m.sel, [2, 3, 4]);
    // Pressing one of several keeps them for a drag, and releasing without a drag narrows.
    t.drag((100., 240.), (100., 300.));
    assert_eq!(t.m.sel, [2, 3, 4]);
    assert!(t.m.slide().objs[..3].iter().all(|o| o.r.y > 240.));
    t.click(100., 300.);
    assert_eq!(t.m.sel, [2]);
    t.cmd("undo", "");
    t.m.sel = vec![2, 3];
    t.key("Ctrl+G");
    t.cmd("group", "");
    assert_eq!(t.m.slide().objs.len(), 3);
    let g = t.m.sel[0];
    t.drag((100., 240.), (100., 340.));
    let Kind::Group(v) = &t.m.slide().find(g).expect("group").kind else {
        panic!("not a group")
    };
    assert!((v[0].r.y - 300.).abs() < 6.);
    t.cmd("ungroup", "");
    assert_eq!(t.m.sel.len(), 2);
    t.m.sel = vec![t.m.slide().objs[0].id];
    let id = t.m.sel[0];
    t.cmd("front", "");
    assert_eq!(t.m.slide().objs.last().map(|o| o.id), Some(id));
    // Locked objects can be selected but not dragged.
    t.cmd("lock", "");
    let f = frames(&t.m);
    let c = t.m.slide().find(id).expect("box").r.center();
    t.key("Esc");
    t.click(c.x, c.y);
    assert_eq!(t.m.sel, [id]);
    t.drag((c.x, c.y), (c.x + 80., c.y + 50.));
    assert_eq!(frames(&t.m), f)
}
#[test]
fn connectors_follow_their_shapes() {
    let mut t = T::new(boxes(2), false);
    t.cmd("line", "");
    let id = t.m.sel[0];
    let (a, b) = t.m.slide().find(id).expect("line").ends();
    // Right side of the first box and the left side of the second.
    t.drag((a.x, a.y), (181., 241.));
    t.drag((b.x, b.y), (219., 239.));
    let ends = |t: &T| t.m.slide().find(id).expect("line").ends();
    assert_eq!(ends(&t), (pt(180., 240.), pt(220., 240.)));
    t.click(280., 215.);
    assert_eq!(t.m.sel, [3]);
    t.key("Shift+Down");
    t.key("Shift+Right");
    assert_eq!(ends(&t).1, pt(230., 250.));
    let d = again(&t.m.deck);
    let Kind::Wire(w) = &d.slides[0].find(id).expect("line").kind else {
        panic!("line")
    };
    assert!(w.from.is_some() && w.to.is_some());
}
/// Many rapid events over many objects: the state stays consistent and nothing sticks.
#[test]
fn rapid_events_over_many_objects() {
    let mut d = boxes(0);
    let s = std::sync::Arc::make_mut(&mut d.slides[0]);
    for i in 0..400u32 {
        let mut o = shape(
            ["rect", "ellipse", "star5", "diamond"][i as usize % 4],
            rect((i % 25) as f32 * 36., (i / 25) as f32 * 32., 60., 50.),
        );
        o.id = i + 2;
        o.rot = (i * 7 % 360) as f32;
        s.objs.push(std::sync::Arc::new(o))
    }
    let mut t = T::new(d, false);
    let mut seed = 7u32;
    let mut rnd = |n: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        seed / 65_536 % n
    };
    let t0 = Instant::now();
    let mut n = 0;
    for _ in 0..60 {
        let (x, y) = (rnd(900) as f32, rnd(500) as f32);
        let before = frames(&t.m);
        let rev = t.m.revision();
        match rnd(6) {
            0 => {
                t.click(x, y);
                assert_eq!(frames(&t.m), before, "a click moved something")
            }
            1 => {
                t.down(x, y);
                t.hover(x + 60., y + 20.);
                t.send(Event::Cancel);
                assert_eq!(frames(&t.m), before)
            }
            2 => t.drag((x, y), (rnd(900) as f32, rnd(500) as f32)),
            3 => {
                t.hover(x, y);
                assert_eq!(t.m.revision(), rev)
            }
            4 => t.cmd("undo", ""),
            _ => t.key("Esc"),
        }
        n += 1;
        assert!(t.m.gesture.is_none(), "a gesture stayed active");
        assert!(t.m.sel.iter().all(|i| t.m.slide().find(*i).is_some()))
    }
    println!("{n} gestures over 400 objects: {:?}", t0.elapsed());
    while t.m.hist.can_undo() {
        t.cmd("undo", "")
    }
    assert_eq!(t.m.revision(), 1)
}
fn thumb(t: &T, i: usize) -> Point {
    let name = format!("Slide {}", i + 1);
    let a = t.h.mem.access.iter().find(|a| {
        a.role == Role::ListItem && (a.label == name || a.label.starts_with(&format!("{name}  ")))
    });
    a.unwrap_or_else(|| panic!("no {name}")).rect.center()
}
#[test]
fn slide_panel_selects_at_the_first_click_and_reorders() {
    let mut d = templates::build("report", false);
    while d.slides.len() < 8 {
        let mut s = (*d.slides[0]).clone();
        s.id = d.new_slide_id();
        d.slides.push(std::sync::Arc::new(s))
    }
    let mut t = T::sized(d, 1280., 900., false, false);
    let ids = |t: &T| t.m.deck.slides.iter().map(|s| s.id).collect::<Vec<_>>();
    let start = ids(&t);
    for i in [3, 1, 4, 0, 2, 5, 1] {
        let p = thumb(&t, i);
        // The press alone switches the slide.
        t.run(|h, f| h.down(p.x, p.y, 1, f));
        assert_eq!(t.m.cur, i);
        t.up();
        assert_eq!((t.m.cur, t.m.film.picked(t.m.cur)), (i, vec![i]));
        assert!(!t.m.film.dragging());
    }
    // Hovering or jitter never reorders.
    let p = thumb(&t, 4);
    t.run(|h, f| h.down(p.x, p.y, 1, f));
    t.run(|h, f| h.hover(p.x + 3., p.y + 3., f));
    t.up();
    for i in 0..6 {
        let p = thumb(&t, i);
        t.run(|h, f| h.hover(p.x, p.y, f))
    }
    assert_eq!((t.m.cur, ids(&t)), (4, start.clone()));
    // Range, toggle and drag of several slides.
    let (a, b) = (thumb(&t, 0), thumb(&t, 1));
    t.run(|h, f| h.click(a.x, a.y, f));
    t.h.mem.mods.shift = true;
    t.run(|h, f| h.click(b.x, b.y, f));
    t.h.mem.mods.shift = false;
    assert_eq!(t.m.film.picked(t.m.cur), [0, 1]);
    let c = thumb(&t, 3);
    t.run(|h, f| h.drag(a, pt(c.x, c.y + 30.), f));
    let mut want = start.clone();
    want.drain(..2);
    want.splice(2..2, [start[0], start[1]]);
    assert_eq!(ids(&t), want);
    assert_eq!(t.m.film.picked(t.m.cur), [2, 3]);
    t.cmd("undo", "");
    assert_eq!(ids(&t), start);
    // A canceled drag changes nothing.
    t.run(|h, f| h.down(a.x, a.y, 1, f));
    t.run(|h, f| h.hover(c.x, c.y, f));
    t.send(Event::Cancel);
    t.run(|h, f| h.hover(b.x, b.y, f));
    assert_eq!(ids(&t), start);
    // Keyboard.
    let p = thumb(&t, 2);
    t.run(|h, f| h.click(p.x, p.y, f));
    t.key("Down");
    assert_eq!(t.m.cur, 3);
    t.key("Alt+Up");
    assert_eq!((t.m.cur, ids(&t)[2]), (2, start[3]));
    t.key("Delete");
    assert_eq!(t.m.deck.slides.len(), 7);
}
#[test]
fn typing_arabic_lists_and_undo() {
    let mut t = T::new(templates::build("blank", true), true);
    let r = t.obj(0).r.center();
    t.click(r.x, r.y);
    assert!(
        t.m.typing.is_some(),
        "one click on an empty placeholder types"
    );
    t.text("مرحبا");
    t.text(" ");
    t.text("بكم");
    assert_eq!(t.words(0), "مرحبا بكم");
    // Backspace removes a vowel mark before its letter.
    t.text("مُ");
    t.key("Backspace");
    assert_eq!(t.words(0), "مرحبا بكمم");
    t.key("Backspace");
    // Left moves forward in Arabic.
    t.key("Home");
    t.key("Left");
    t.text("X");
    assert_eq!(t.words(0), "مXرحبا بكم");
    t.cmd("undo", "");
    t.send(Event::Compose("لا".into()));
    assert!(t.words(0).contains("لا"));
    t.send(Event::Compose(String::new()));
    assert_eq!(t.words(0), "مرحبا بكم");
    t.key("Shift+Enter");
    t.key("Enter");
    assert_eq!(t.obj(0).body().expect("title").flow.paras.len(), 2);
    while t.m.hist.can_undo() {
        t.cmd("undo", "")
    }
    assert_eq!(t.words(0), "");
    // Typing on a selected shape starts editing it.
    let mut t = T::new(boxes(1), false);
    t.click(100., 220.);
    t.text("Hi");
    assert_eq!(t.words(0), "Hi");
    t.key("Ctrl+Backspace");
    assert_eq!(t.words(0), "");
    t.key("Esc");
    assert_eq!((t.m.typing.is_none(), &t.m.sel[..]), (true, &[2u32][..]));
    t.key("Delete");
    assert!(t.m.slide().objs.is_empty());
}
#[test]
fn tables_edit_like_tables() {
    let mut t = T::new(boxes(0), false);
    t.cmd("table", "2,2");
    for s in ["a", "b", "c", "d"] {
        t.text(s);
        t.key("Tab")
    }
    let tb = |t: &T| match &t.obj(0).kind {
        Kind::Table(t) => t.clone(),
        _ => panic!("table"),
    };
    assert_eq!(tb(&t).rows.len(), 3, "Tab after the last cell adds a row");
    t.key("Shift+Tab");
    assert_eq!(t.m.typing.as_ref().and_then(|t| t.cell), Some((1, 1)));
    t.cmd("table", "above");
    t.cmd("table", "after");
    assert_eq!((tb(&t).rows.len(), tb(&t).cols.len()), (4, 3));
    t.cmd("table", "down");
    assert_eq!(tb(&t).rows[1].cells[2].rows, 2);
    t.cmd("table", "delrow");
    assert_eq!(tb(&t).rows.len(), 3);
    assert!(tb(&t)
        .rows
        .iter()
        .all(|r| r.cells.iter().all(|c| c.rows == 1)));
    let v = diff(&t.m.deck, &again(&t.m.deck));
    assert!(v.is_empty(), "{}", v.join("\n"));
}
#[test]
fn inspector_applies_numbers_to_the_right_object() {
    let mut t = T::new(boxes(2), false);
    t.click(100., 220.);
    t.press("Width");
    t.text("300");
    t.key("Enter");
    assert_eq!(t.obj(0).r.w, 300.);
    // Clicking another object commits to the first one, never to the second.
    t.press("Height");
    t.text("44");
    t.click(260. + 100., 215.);
    let f = frames(&t.m);
    assert_eq!((f[0].1.h, f[1].1.h), (44., 80.));
    t.press("Slide");
    t.press("Gradient");
    assert!(matches!(t.m.slide().bg, Some(Fill::Gradient(_))));
    t.press("Design");
    t.press("Night");
    assert_eq!(t.m.deck.masters[0].deco, Deco::Top);
    t.run(|h, f| h.hover(1100., 500., f));
    t.send(Event::Wheel { dx: 0., dy: -4000. });
    t.press("Slide numbers");
    assert!(t.m.deck.footer.numbers);
    t.press("Right to left");
    t.press("Change");
    assert!(t.m.deck.rtl && t.m.dialog.is_none());
    let v = diff(&t.m.deck, &again(&t.m.deck));
    assert!(v.is_empty(), "{}", v.join("\n"));
}
#[test]
fn find_and_replace_fold_arabic() {
    use crate::dialogs::matches;
    assert_eq!(matches("مُحَمَّد وأحمد", "محمد").len(), 1);
    assert_eq!(matches("الإسلام اسلام ISLAM", "اسلام").len(), 2);
    let mut t = T::new(templates::build("pitch", false), false);
    t.cmd("find", "");
    t.text("the");
    t.idle();
    let n = t.m.find.as_ref().expect("find").hits.len();
    assert!(n > 2, "{n}");
    t.key("Enter");
    assert!(t.m.typing.is_some());
    t.key("Enter");
    t.cmd("replace", "");
    let f = t.m.find.as_mut().expect("find");
    (f.query, f.with) = (
        warraq_ui::edit::TextEdit::new("the"),
        warraq_ui::edit::TextEdit::new("THE one"),
    );
    t.idle();
    t.press("Replace all");
    assert_eq!(t.m.plain_text().matches("THE one").count(), n);
    t.cmd("undo", "");
    assert!(!t.m.plain_text().contains("THE one"));
}
#[test]
fn shows_run_from_keys_mouse_and_touch() {
    let mut d = templates::build("pitch", false);
    std::sync::Arc::make_mut(&mut d.slides[1]).hide = true;
    let mut t = T::new(d, false);
    t.cmd("present", "");
    assert!(t
        .cx
        .requests
        .iter()
        .any(|r| matches!(r, Request::Fullscreen(true))));
    let at = |t: &T| t.m.show.as_ref().expect("show").at;
    t.key("Space");
    assert_eq!(at(&t), 2, "hidden slides are skipped");
    t.run(|h, f| h.click(700., 300., f));
    assert_eq!(at(&t), 3);
    t.key("Left");
    assert_eq!(at(&t), 2);
    t.png("show");
    t.key("5");
    t.key("Enter");
    assert_eq!(at(&t), 4);
    t.key("B");
    assert_eq!(
        t.m.show.as_ref().expect("show").cover,
        crate::show::Cover::Black
    );
    t.key("B");
    t.key("P");
    t.run(|h, f| h.drag(pt(300., 300.), pt(500., 350.), f));
    assert_eq!(at(&t), 4, "the pen draws instead of turning");
    assert!(!t.m.show.as_ref().expect("show").ink.is_empty());
    t.key("Esc");
    t.key("N");
    t.png("presenter");
    t.key("N");
    t.key("End");
    t.key("Space");
    t.key("Space");
    assert!(t.m.show.is_none());
    assert!(t
        .cx
        .requests
        .iter()
        .any(|r| matches!(r, Request::Fullscreen(false))));
    assert_eq!(t.m.cur, 5);
}
#[test]
fn dialogs_and_popups_work() {
    for ar in [false, true] {
        let l = |a: &'static str, b: &'static str| if ar { b } else { a };
        let mut t = T::sized(boxes(1), 1280., 760., ar, ar);
        t.press(l("Shapes", "الأشكال"));
        t.png(l("shapes-en", "shapes-ar"));
        t.press(l("Diamond", "معين"));
        assert!(matches!(&t.obj(1).kind, Kind::Shape(s) if &*s.geom == "diamond"));
        t.press(l("Outline", "الحد"));
        t.png(l("colors-en", "colors-ar"));
        t.press(l("Accent 2", "تمييز ٢"));
        assert_eq!(
            crate::inspector::line_of(t.obj(1)).map(|s| s.color),
            Some(slot(ACCENT + 1))
        );
        t.press(l("Table", "جدول"));
        t.press(if ar { "٣ × ٢" } else { "3 × 2" });
        assert!(matches!(&t.obj(2).kind, Kind::Table(t) if t.rows.len() == 3 && t.cols.len() == 2));
        t.cmd("chart", "Column");
        t.png(l("chart-en", "chart-ar"));
        t.press(if ar {
            "القيمة، الصف ١، السلسلة ١"
        } else {
            "Value, row 1, series 1"
        });
        t.key("Ctrl+A");
        t.text("7.25");
        t.press(l("Add series", "إضافة سلسلة"));
        t.press(l("Apply", "تطبيق"));
        let Kind::Chart(c) = &t.obj(3).kind else {
            panic!("chart")
        };
        assert_eq!((c.series.len(), c.series[0].values[0]), (3, Some(7.25)));
        t.cmd("templates", "");
        t.png(l("templates-en", "templates-ar"));
        t.key("Esc");
        assert!(t.m.dialog.is_none());
        t.cmd("link", "");
        t.text("example.com/a");
        t.key("Enter");
        assert_eq!(t.obj(3).link.as_deref(), Some("https://example.com/a"));
    }
}
#[test]
fn pages_and_pictures() {
    use crate::pages::{Paper, Printed};
    let d = templates::build("lesson", true);
    let n = d.slides.len();
    for (p, want) in [
        (Paper::Slides, n),
        (Paper::Handout(6), n.div_ceil(6)),
        (Paper::Handout(3), n.div_ceil(3)),
        (Paper::Notes, n),
    ] {
        let x = Printed::new(d.clone(), p, true);
        assert_eq!(x.count(), want);
        let (w, h) = x.size(0);
        let (w, h, px) = warraq_ui::gfx::gfx()
            .render(w, h, 1., |p| x.paint(0, p))
            .expect("page");
        if let Some(d) = std::env::var_os("WARRAQ_RENDER_DIR") {
            let b = warraq_ui::gfx::gfx().encode(w, h, &px, false).expect("png");
            std::fs::write(
                PathBuf::from(d).join(format!("minbar-page-{p:?}.png").replace(['(', ')'], "")),
                b,
            )
            .expect("write")
        }
    }
    let mut t = T::new(d, true);
    t.cmd("exportpng", "");
    let job = t.cx.requests.drain(..).find_map(|r| match r {
        Request::SaveFile {
            ext: "png", job, ..
        } => Some(job),
        _ => None,
    });
    assert!(job.expect("save")().expect("png").starts_with(b"\x89PNG"));
}
#[test]
fn large_deck_timings() {
    let mut d = templates::build("report", false);
    let base: Vec<_> = d.slides.clone();
    while d.slides.len() < 500 {
        let mut s = (*base[d.slides.len() % base.len()]).clone();
        s.id = d.new_slide_id();
        for i in 0..20 {
            let mut o = shape("rect", rect(i as f32 * 40., 400., 30., 30.));
            o.id = s.next_id();
            s.objs.push(std::sync::Arc::new(o))
        }
        d.slides.push(std::sync::Arc::new(s))
    }
    let t0 = Instant::now();
    let bytes = crate::write::pptx(&d).expect("write");
    let save = t0.elapsed();
    let t0 = Instant::now();
    let d = crate::read::pptx(&bytes).expect("read");
    let open = t0.elapsed();
    let t0 = Instant::now();
    let mut t = T::new(d, false);
    let first = t0.elapsed();
    let t0 = Instant::now();
    for i in 0..60 {
        t.m.go(i * 8);
        t.run(|h, f| h.send(Event::None, f));
    }
    let go = t0.elapsed() / 60;
    t.click(20., 415.);
    t.down(15., 415.);
    let t0 = Instant::now();
    for i in 0..60 {
        t.hover(20. + i as f32 * 5., 300.)
    }
    let drag = t0.elapsed() / 60;
    t.up();
    println!("500 slides: save {save:?}, open {open:?}, first frames {first:?}, slide change {go:?}, drag step {drag:?}, file {} KB", bytes.len() / 1024);
    assert!(
        save.as_secs() < 40
            && open.as_secs() < 40
            && go.as_millis() < 1500
            && drag.as_millis() < 1500
    );
}
#[test]
fn double_click_opens_and_crop_cancels() {
    let mut t = T::new(boxes(1), false);
    let double = |t: &mut T, x: f32, y: f32| {
        t.click(x, y);
        let p = t.at(x, y);
        t.run(|h, f| h.down(p.x, p.y, 2, f));
        t.up()
    };
    double(&mut t, 100., 215.);
    assert!(t.m.typing.is_some());
    t.key("Esc");
    t.m.insert_picture(png_bytes(), "png", None, &mut t.cx);
    let id = t.m.sel[0];
    t.m.edit_sel(0, |o| o.set_frame(rect(300., 300., 240., 120.)));
    let r = t.m.slide().find(id).expect("picture").r;
    double(&mut t, r.center().x, r.center().y);
    assert_eq!(t.m.crop, Some(id));
    let crop = |t: &T| match &t.m.slide().find(id).expect("picture").kind {
        Kind::Picture(p) => p.crop,
        _ => panic!("picture"),
    };
    // The left edge moves in and hides a quarter; the picture itself does not scale.
    let y = r.center().y;
    t.drag((r.x, y), (r.x + r.w / 4., y));
    let c = crop(&t);
    assert!((c[0] - 0.25).abs() < 0.02 && c[1..] == [0.; 3], "{c:?}");
    t.drag((r.right(), y), (r.right() + 60., y));
    assert_eq!(crop(&t)[2], 0., "the frame stops at the picture's edge");
    t.key("Esc");
    assert!(t.m.crop.is_none() && t.m.sel == [id]);
}
/// Animations, extensions and new content types this editor does not model.
#[test]
fn unknown_markup_survives_edits() {
    let mut pkg = warraq_ooxml::Package::read(&crate::write::pptx(&full(false)).expect("write"))
        .expect("package");
    let p = "ppt/slides/slide1.xml";
    let s = String::from_utf8(pkg.parts[p].clone()).expect("utf8");
    let alt = r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="p14"><p:contentPart r:id="rId1"/></mc:Choice><mc:Fallback><p:sp><p:nvSpPr><p:cNvPr id="77" name="Ink"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="1270000"/><a:ext cx="1270000" cy="1270000"/></a:xfrm></p:spPr></p:sp></mc:Fallback></mc:AlternateContent>"#;
    let ext = r#"<p:extLst><p:ext uri="{X}"><v:odd xmlns:v="urn:v" keep="me"/></p:ext></p:extLst>"#;
    let time = r#"<p:timing><p:tnLst><p:par><p:cTn id="1"><p:spTgt spid="2"/></p:cTn></p:par></p:tnLst></p:timing>"#;
    let s = s
        .replace("</p:spTree>", &format!("{alt}{ext}</p:spTree>"))
        .replace("</p:sld>", &format!("{time}</p:sld>"))
        .replacen("<a:bodyPr", r#"<a:bodyPr numCol="2""#, 1);
    pkg.set(p, s);
    let pres = String::from_utf8(pkg.parts["ppt/presentation.xml"].clone()).expect("utf8");
    let list = r#"<p:extLst><p:ext uri="{521415D9-36F7-43E2-AB2F-B90AF26B5E84}"><p14:sectionLst xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"><p14:section name="One" id="{A}"><p14:sldIdLst><p14:sldId id="256"/><p14:sldId id="257"/></p14:sldIdLst></p14:section><p14:section name="Two" id="{B}"><p14:sldIdLst><p14:sldId id="258"/></p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst>"#;
    pkg.set(
        "ppt/presentation.xml",
        pres.replace("</p:presentation>", &format!("{list}</p:presentation>")),
    );
    let d = crate::read::pptx(&pkg.write().expect("zip")).expect("read");
    let mut t = T::new(d, false);
    assert!(t
        .m
        .slide()
        .objs
        .iter()
        .any(|o| o.id == 77 && matches!(o.kind, Kind::Other { .. })));
    let id = t.obj(0).id;
    t.m.sel = vec![id];
    t.key("Down");
    t.m.slide_mut().notes = "New note".into();
    t.cmd("dupslide", "");
    let save = |t: &T| {
        warraq_ooxml::Package::read(&crate::write::pptx(&t.m.deck).expect("write"))
            .expect("package")
    };
    let b = save(&t);
    let s = String::from_utf8(b.parts[p].clone()).expect("utf8");
    for k in ["contentPart", "keep=\"me\"", "<p:timing>", "numCol=\"2\""] {
        assert!(s.contains(k), "{k} was lost")
    }
    let pres = b.xml("ppt/presentation.xml").expect("presentation");
    let sec: Vec<_> = pres
        .find("sectionLst")
        .expect("sections")
        .elements()
        .map(|s| s.child("sldIdLst").map_or(0, |l| l.elements().count()))
        .collect();
    assert_eq!(sec.iter().sum::<usize>(), t.m.deck.slides.len());
    assert!(sec[0] == 3, "the copy joins its neighbour: {sec:?}");
    // Removing the animated object removes the animation that names it.
    t.m.go(0);
    t.m.sel = vec![id];
    t.cmd("delete", "");
    let s = String::from_utf8(save(&t).parts[p].clone()).expect("utf8");
    assert!(!s.contains("<p:timing>") && s.contains("keep=\"me\""));
}
#[test]
fn copied_slides_and_objects_work_in_another_deck() {
    let mut a = T::new(again(&full(false)), false);
    a.m.go(1);
    a.m.sel = a.m.slide().objs.iter().map(|o| o.id).collect();
    a.cmd("copy", "");
    let mut b = T::new(templates::build("blank", true), true);
    b.cmd("paste", "");
    assert!(b.m.slide().objs.len() >= 7);
    let v = diff(&b.m.deck, &again(&b.m.deck));
    assert!(v.is_empty(), "{}", v.join("\n"));
    a.m.sel.clear();
    a.m.film.focused = true;
    a.cmd("copy", "");
    b.m.sel.clear();
    b.cmd("paste", "");
    assert_eq!(b.m.deck.slides.len(), 2);
    let v = diff(&b.m.deck, &again(&b.m.deck));
    assert!(v.is_empty(), "{}", v.join("\n"));
}
#[test]
fn shows_templates_and_macro_files_save_as_plain_presentations() {
    let main = "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
    let plain = crate::write::pptx(&full(false)).expect("write");
    for kind in [
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow.main+xml",
        "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml",
        "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml",
    ] {
        let macros = kind.contains("macro");
        let mut pkg = warraq_ooxml::Package::read(&plain).expect("package");
        let text = |p: &warraq_ooxml::Package, n: &str| {
            String::from_utf8(p.get(n).expect("part").to_vec()).expect("text")
        };
        let types = text(&pkg, "[Content_Types].xml").replace(main, kind);
        assert!(types.contains(kind));
        pkg.set("[Content_Types].xml", types.into_bytes());
        if macros {
            let rels = "ppt/_rels/presentation.xml.rels";
            let with = text(&pkg, rels).replace(
                "</Relationships>",
                "<Relationship Id=\"rIdVba\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>",
            );
            pkg.set(rels, with.into_bytes());
            pkg.set("ppt/vbaProject.bin", vec![1, 2, 3]);
        }
        let deck = crate::read::pptx(&pkg.write().expect("zip")).expect("read");
        assert_eq!(deck.losses.iter().any(|l| l.0.contains("Macros")), macros);
        let out = warraq_ooxml::Package::read(&crate::write::pptx(&deck).expect("write"))
            .expect("package");
        assert!(text(&out, "[Content_Types].xml").contains(main));
        assert!(!text(&out, "[Content_Types].xml").contains(kind));
        assert!(out.get("ppt/vbaProject.bin").is_none());
        assert_eq!(deck.slides.len(), full(false).slides.len());
    }
}
