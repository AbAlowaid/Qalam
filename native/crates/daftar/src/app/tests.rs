use super::*;
use crate::engine::style::HAlign;
use std::path::PathBuf;
use std::time::Instant;

struct T {
    h: Harness,
    d: Daftar,
    cx: Cx,
}
impl T {
    fn of(d: Daftar, w: f32, h: f32, dark: bool, ar: bool) -> T {
        let mut t = T {
            h: Harness::new(w, h, Tool::Daftar, dark, ar),
            d,
            cx: Cx {
                ar,
                requests: vec![],
            },
        };
        t.send(Event::None);
        t
    }
    fn new() -> T {
        T::of(templates::build("blank", false), 1280., 760., false, false)
    }
    fn with(rows: &[&str]) -> T {
        let mut t = T::new();
        t.fill("A1", rows);
        t
    }
    fn fill(&mut self, at: &str, rows: &[&str]) {
        let at = parse_cell(at).unwrap();
        self.d.change(|b, i| {
            for (r, l) in rows.iter().enumerate() {
                for (c, x) in l.split('|').enumerate() {
                    b.put(i, at.r + r as u32, at.c + c as u32, x).unwrap();
                }
            }
        });
        self.d.doc.seal();
        self.send(Event::None);
    }
    fn run<R>(&mut self, f: impl FnOnce(&mut Harness, &mut dyn FnMut(&mut Ui)) -> R) -> R {
        let (d, cx) = (&mut self.d, &mut self.cx);
        f(&mut self.h, &mut |ui: &mut Ui| {
            let a = ui.size;
            d.ui(ui, a, cx)
        })
    }
    fn send(&mut self, e: Event) {
        self.run(|h, f| h.send(e, f));
    }
    fn at(&self, name: &str) -> Rect {
        self.d
            .geo()
            .rect(self.d.sheet(), parse_range(name).unwrap())
    }
    fn click(&mut self, name: &str) {
        let c = self.at(name).center();
        self.run(|h, f| h.click(c.x, c.y, f));
    }
    fn click_with(&mut self, name: &str, m: Mods) {
        self.h.mem.mods = m;
        self.click(name);
        self.h.mem.mods = Mods::default();
    }
    fn double(&mut self, name: &str) {
        let c = self.at(name).center();
        self.run(|h, f| h.click(c.x, c.y, &mut *f));
        self.run(|h, f| h.down(c.x, c.y, 2, &mut *f));
        self.run(|h, f| h.up(f));
    }
    fn drag(&mut self, a: Point, b: Point) {
        self.run(|h, f| h.drag(a, b, f));
    }
    fn sweep(&mut self, a: &str, b: &str) {
        self.drag(self.at(a).center(), self.at(b).center());
    }
    fn key(&mut self, k: &str) {
        self.run(|h, f| h.key(k, f));
    }
    fn ty(&mut self, t: &str) {
        self.run(|h, f| h.text(t, f));
    }
    fn press(&mut self, l: &str) {
        self.run(|h, f| h.press(l, f));
    }
    /// Runs a command as the shell would, then paints a frame.
    fn cmd(&mut self, c: &str, arg: &str) {
        assert!(self.d.command(c, arg, &mut self.cx), "unknown command {c}");
        self.send(Event::None);
    }
    fn v(&self, name: &str) -> String {
        let c = parse_cell(name).unwrap();
        self.d.book().text(self.d.sheet(), c.r, c.c)
    }
    fn f(&self, name: &str) -> String {
        let c = parse_cell(name).unwrap();
        self.d
            .sheet()
            .formula(c.r, c.c)
            .map_or(String::new(), |f| f.text.to_string())
    }
    fn sel(&self) -> String {
        self.d
            .sel()
            .ranges
            .iter()
            .map(|g| g.name())
            .collect::<Vec<_>>()
            .join(",")
    }
    fn undo(&mut self) {
        self.cmd("undo", "");
    }
    fn png(&mut self, name: &str) {
        let dir = std::env::var_os("WARRAQ_RENDER_DIR").map_or_else(
            || {
                PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../target/daftar-shots"
                ))
            },
            PathBuf::from,
        );
        std::fs::create_dir_all(&dir).unwrap();
        self.run(|h, f| h.png(&dir.join(format!("{name}.png")), f));
    }
}
fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Default::default()
    }
}
fn shift() -> Mods {
    Mods {
        shift: true,
        ..Default::default()
    }
}

#[test]
fn typing_moves_and_undoes() {
    let mut t = T::new();
    t.click("B2");
    assert_eq!(t.sel(), "B2");
    t.ty("1");
    t.ty("2");
    t.key("Enter");
    assert_eq!((t.v("B2"), t.sel()), ("12".into(), "B3".into()));
    t.ty("=B2*2");
    t.key("Tab");
    assert_eq!(
        (t.v("B3"), t.f("B3"), t.sel()),
        ("24".into(), "B2*2".into(), "C3".into())
    );
    // Enter after Tab returns to the column where typing began.
    t.ty("x");
    t.key("Enter");
    assert_eq!(t.sel(), "B4");
    t.ty("gone");
    t.key("Esc");
    assert_eq!((t.v("B4"), t.d.edit.is_none()), (String::new(), true));
    t.undo();
    t.undo();
    assert_eq!((t.v("B2"), t.v("B3")), ("12".into(), String::new()));
    t.cmd("redo", "");
    assert_eq!(t.v("B3"), "24");
    // Editing keeps the old text and can change it.
    t.double("B2");
    assert_eq!(t.d.edit.as_ref().unwrap().text.text, "12");
    t.key("Backspace");
    t.ty("5");
    t.click("D9");
    assert_eq!(
        (t.v("B2"), t.v("B3"), t.sel()),
        ("15".into(), "30".into(), "D9".into())
    );
    t.click("B2");
    t.cmd("delete", "");
    assert_eq!(t.v("B2"), "");
}
#[test]
fn formula_pointing_and_help() {
    let mut t = T::with(&["1|2", "3|4"]);
    t.click("D1");
    t.ty("=SUM(");
    t.sweep("A1", "B2");
    assert_eq!(t.d.edit.as_ref().unwrap().text.text, "=SUM(A1:B2");
    t.key("Enter");
    // A missing bracket is added.
    assert_eq!((t.v("D1"), t.f("D1")), ("10".into(), "SUM(A1:B2)".into()));
    t.click("D2");
    t.ty("=aver");
    t.key("Tab");
    assert_eq!(t.d.edit.as_ref().unwrap().text.text, "=AVERAGE(");
    t.click("A1");
    t.key("F4");
    assert_eq!(t.d.edit.as_ref().unwrap().text.text, "=AVERAGE($A$1");
    t.key("Esc");
    assert_eq!(t.f("D2"), "");
    // A formula that cannot be read stays open.
    t.ty("=1+*2");
    t.key("Enter");
    assert!(t.d.edit.is_some());
    t.key("Esc");
}
#[test]
fn selecting() {
    let mut t = T::with(&["a|b|c", "1|2|3", "4|5|6"]);
    t.sweep("A1", "B2");
    assert_eq!(t.sel(), "A1:B2");
    t.click_with("D4", ctrl());
    assert_eq!(t.sel(), "A1:B2,D4");
    t.click("B2");
    t.click_with("C3", shift());
    assert_eq!(t.sel(), "B2:C3");
    t.click("A1");
    t.key("Ctrl+Down");
    assert_eq!(t.sel(), "A3");
    t.key("Shift+Right");
    assert_eq!(t.sel(), "A3:B3");
    t.key("Ctrl+Home");
    assert_eq!(t.sel(), "A1");
    t.key("Ctrl+End");
    assert_eq!(t.sel(), "C3");
    let (b, a) = (t.at("B1"), t.d.area);
    t.run(|h, f| h.click(b.center().x, a.y + 10., f));
    assert_eq!(t.sel(), "B:B");
    assert_eq!(t.d.stats().sum, 7.);
    t.cmd("selectall", "");
    // Hover alone never moves the selection.
    let was = t.sel();
    let c = t.at("D8").center();
    t.run(|h, f| h.hover(c.x, c.y, f));
    assert_eq!(t.sel(), was);
}
#[test]
fn copying_cutting_and_filling() {
    let mut t = T::with(&["1|=A1*2", "2|"]);
    t.click("B1");
    t.cmd("copy", "");
    t.click("B2");
    t.cmd("paste", "");
    assert_eq!((t.f("B2"), t.v("B2")), ("A2*2".into(), "4".into()));
    t.click("A1");
    t.cmd("cut", "");
    t.click("D1");
    t.cmd("paste", "");
    assert_eq!(
        (t.v("A1"), t.v("D1"), t.f("B1")),
        (String::new(), "1".into(), "D1*2".into())
    );
    t.undo();
    assert_eq!(
        (t.v("A1"), t.v("D1"), t.f("B1")),
        ("1".into(), String::new(), "A1*2".into())
    );
    // The fill handle continues a series and is one step.
    t.sweep("A1", "A2");
    let r = t.at("A1:A2");
    t.drag(pt(r.right() - 0.5, r.bottom() - 0.5), t.at("A6").center());
    assert_eq!((t.v("A6"), t.sel()), ("6".into(), "A1:A6".into()));
    t.undo();
    assert_eq!((t.v("A6"), t.v("A3")), (String::new(), String::new()));
    // Text from another program, with tabs and lines.
    warraq_ui::clipboard::set_text("x\ty\r\n3\t=1+1");
    t.click("F1");
    t.cmd("paste", "");
    assert_eq!(
        (t.v("F1"), t.v("G1"), t.v("F2"), t.v("G2")),
        ("x".into(), "y".into(), "3".into(), "2".into())
    );
    let clip = clip::read_html(
        "<table><tr><td style='font-weight:bold'>1,200</td><td>b &amp; c</td></tr></table>",
        true,
    )
    .unwrap();
    assert_eq!(clip.cells.len(), 2);
}
#[test]
fn drag_cancel_restores() {
    let mut t = T::with(&["1", "2"]);
    let (b, a) = (t.at("B1"), t.d.area);
    let was = t.d.sheet().widths.get(1);
    t.run(|h, f| h.down(b.right() - 0.5, a.y + 10., 1, f));
    t.run(|h, f| h.hover(b.right() + 60., a.y + 10., f));
    t.send(Event::Cancel);
    assert_eq!(t.d.sheet().widths.get(1), was);
    t.drag(
        pt(b.right() - 0.5, a.y + 10.),
        pt(b.right() + 60., a.y + 10.),
    );
    assert!((t.d.sheet().widths.get(1) - was - 60.).abs() < 2.);
    t.undo();
    assert_eq!(t.d.sheet().widths.get(1), was);
}
#[test]
fn formatting_and_structure() {
    let mut t = T::with(&["1234.5|b", "2|c", "3|d"]);
    t.click("A1");
    t.cmd("bold", "");
    t.cmd("numFormat", "#,##0.00");
    assert!(t.d.style().bold);
    assert_eq!(t.v("A1"), "1,234.50");
    t.cmd("undo", "");
    t.cmd("undo", "");
    assert!(!t.d.style().bold);
    t.click("A2");
    t.cmd("insertRowAbove", "");
    assert_eq!((t.v("A2"), t.v("A3")), (String::new(), "2".into()));
    t.undo();
    t.sweep("A1", "B2");
    t.cmd("mergeAll", "");
    assert_eq!(t.d.sheet().merges.len(), 1);
    t.undo();
    t.cmd("alignCenter", "");
    assert_eq!(t.d.style().halign, HAlign::Center);
}
#[test]
fn every_command_and_menu_item_works() {
    for ar in [false, true] {
        let build = || T::of(templates::build("budget", ar), 1280., 760., false, ar);
        let t = build();
        fn walk(v: &[Item], out: &mut Vec<(String, String)>) {
            for i in v {
                walk(&i.sub, out);
                if i.sub.is_empty() && !i.sep {
                    out.push((i.cmd.clone(), i.arg.clone()));
                }
            }
        }
        let mut all = vec![];
        for (_, m) in t.d.menus(ar) {
            walk(&m, &mut all);
        }
        assert!(all.len() > 80);
        let mut t = build();
        for (c, a) in all {
            if c.is_empty() || ["cut", "copy"].contains(&c.as_str()) {
                continue;
            }
            t.d.select(cell(4, 1));
            assert!(t.d.command(&c, &a, &mut t.cx), "{c} {a} is not handled");
            t.send(Event::None);
            if t.d.dialog.is_some() {
                t.key("Esc");
                assert!(t.d.dialog.is_none(), "{c} does not close");
            }
            t.d.edit = None;
            t.d.find = None;
        }
    }
}
#[test]
fn dialogs_apply() {
    let mut t = T::with(&["Name|Score", "b|2", "a|9", "b|2", "c|5"]);
    t.click("A2");
    t.cmd("sortRange", "");
    t.press("Sort");
    assert_eq!(
        (t.v("A1"), t.v("A2"), t.v("B2"), t.v("A5")),
        ("Name".into(), "a".into(), "9".into(), "c".into())
    );
    t.cmd("dedupe", "");
    t.press("Remove");
    assert_eq!((t.v("A4"), t.v("A5")), ("c".into(), String::new()));
    t.undo();
    // Conditional format on the scores.
    t.sweep("B2", "B5");
    t.cmd("conditional", "");
    t.run(|h, f| h.press("Value", f));
    t.ty("4");
    t.key("Enter");
    assert!(t.d.dialog.is_none());
    assert_eq!(t.d.sheet().rules.len(), 1);
    let v = t.d.sheet().value(1, 1);
    let b = t.d.book().clone();
    assert!(t.d.rules().at(&b, 1, 1, &v).unwrap().style.fill.is_some());
    assert!(t.d.rules().at(&b, 2, 1, &Value::Num(2.)).is_none());
    // A list of choices.
    t.click("D2");
    t.cmd("dropdown", "");
    t.press("Choices");
    t.ty("Yes, No");
    t.press("Apply");
    assert_eq!(t.d.list_values(), ["Yes", "No"]);
    t.ty("Maybe");
    t.key("Enter");
    assert_eq!(t.v("D2"), "");
    t.key("Esc");
    // A pivot table on a new sheet.
    t.click("A2");
    t.cmd("pivot", "");
    t.press("Create");
    assert_eq!(t.d.book().sheets.len(), 2);
    assert!(t.d.sheet().pivot.is_some());
    t.undo();
    assert_eq!(t.d.book().sheets.len(), 1);
}
#[test]
fn find_and_replace() {
    let mut t = T::with(&["cat|dog", "Cat x|bird", "|concat"]);
    t.cmd("replace", "");
    t.ty("cat");
    t.key("Enter");
    assert!(t.d.find.is_some());
    t.press("Replace with");
    t.ty("cow");
    t.press("Replace all");
    assert_eq!(
        (t.v("A1"), t.v("A2"), t.v("B3")),
        ("cow".into(), "cow x".into(), "concow".into())
    );
    t.undo();
    assert_eq!(t.v("A1"), "cat");
}
#[test]
fn filters_hide_rows() {
    let mut t = T::with(&["Fruit|Qty", "fig|1", "date|2", "fig|3"]);
    t.click("A1");
    t.cmd("filter", "");
    let r = t.at("A1");
    t.run(|h, f| h.click(r.right() - 12., r.center().y, f));
    assert!(t.d.popup.is_some());
    t.press("date");
    t.press("Apply");
    assert!(t.d.sheet().heights.hidden(2) && !t.d.sheet().heights.hidden(1));
    t.undo();
    assert!(!t.d.sheet().heights.hidden(2));
}
#[test]
fn sheets_and_charts() {
    let mut t = T::with(&["|A|B", "x|1|2", "y|3|4"]);
    t.cmd("addSheet", "");
    assert_eq!((t.d.book().sheets.len(), t.d.i()), (2, 1));
    t.click("A1");
    t.ty("=Sheet1!B2+1");
    t.key("Enter");
    assert_eq!(t.v("A1"), "2");
    t.undo();
    t.undo();
    assert_eq!(t.d.book().sheets.len(), 1);
    t.click("A1");
    t.cmd("chart", "Column");
    assert_eq!(t.d.sheet().objects.len(), 1);
    let (w, at) = (t.d.sheet().objects[0].w, t.d.sheet().objects[0].at);
    assert!(w > 100.);
    // Move it with the pointer, then put it back.
    let g = t.d.geo();
    let r = g.rect(t.d.sheet(), at.into());
    let from = pt(r.x + 40., r.y + 12.);
    t.drag(from, pt(from.x + 220., from.y + 80.));
    assert_ne!(t.d.sheet().objects[0].at, at);
    t.undo();
    assert_eq!(t.d.sheet().objects[0].at, at);
    t.png("chart");
}
#[test]
fn right_to_left_sheets() {
    let mut t = T::of(templates::build("blank", true), 1280., 760., false, true);
    assert!(t.at("A1").x > t.at("B1").x);
    t.click("B1");
    t.ty("مرحبا");
    t.key("Left");
    assert_eq!((t.v("B1"), t.sel()), ("مرحبا".into(), "C1".into()));
    t.ty("١٢٫٥");
    t.key("Enter");
    assert_eq!(t.d.sheet().value(0, 2), Value::Num(12.5));
    t.sweep("A2", "C3");
    assert_eq!(t.sel(), "A2:C3");
}
#[test]
fn saving_and_reopening() {
    let mut t = T::with(&["نص|1", "=SUM(B1:B1)|2024-01-05"]);
    t.d.set_zoom(1.5, None);
    for ext in ["xlsx", "ods", "csv", "tsv"] {
        let bytes = t.d.save(ext).unwrap()().unwrap();
        let mut e = open(bytes, ext).unwrap()();
        let text = e.plain_text();
        assert!(text.contains("نص") && text.contains('1'), "{ext}: {text}");
        assert_eq!(e.formats()[0].ext, "xlsx");
        let again = e.save("xlsx").unwrap()().unwrap();
        assert!(again.len() > 1000);
    }
    let bytes = t.d.save("xlsx").unwrap()().unwrap();
    assert_eq!(files::read(&bytes, "xlsx").unwrap().0.sheets[0].zoom, 1.5);
    assert!(open(b"PK\x03\x04junk".to_vec(), "xlsx").is_err());
    assert!(open(b"junk".to_vec(), "ods").is_err());
}
#[test]
fn printed_pages() {
    let rows: Vec<String> = (0..120).map(|r| format!("{r}|x|y|z|w|v|u|t|s|r")).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mut t = T::with(&rows);
    let fit = t.d.pages().unwrap();
    assert!(fit.count() >= 2 && fit.size(0).0 < fit.size(0).1);
    t.d.change(|b, i| {
        let p = Arc::make_mut(&mut b.sheet_mut(i).page);
        (p.fit, p.headings, p.grid, p.title_rows, p.footer) =
            (Fit::Scale(100), true, true, Some((0, 0)), "&P / &N".into());
    });
    let full = t.d.pages().unwrap();
    assert!(full.count() > fit.count());
    let px = warraq_ui::gfx::gfx()
        .render_png(794., 1123., 1., |p| full.paint(1, p))
        .unwrap();
    std::fs::create_dir_all(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/daftar-shots"
    ))
    .unwrap();
    std::fs::write(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/daftar-shots/print.png"
        ),
        px,
    )
    .unwrap();
    assert_eq!(
        print::header_parts("&L&A&CPage &P of &N&R&\"Arial\"&9done", 2, 5, "S", false),
        ["S".to_string(), "Page 2 of 5".into(), "done".into()]
    );
}
#[test]
fn renders() {
    let mut t = T::of(templates::build("budget", false), 1280., 760., false, false);
    t.click("B4");
    t.png("budget-en");
    let mut t = T::of(templates::build("budget", true), 1280., 760., true, true);
    t.sweep("B4", "C6");
    t.png("budget-ar-dark");
    let mut t = T::of(templates::build("grades", true), 640., 480., false, true);
    t.h.scale = 1.5;
    t.click("B3");
    t.png("grades-ar-small");
}
/// Reports timings: cargo test --release -p warraq-daftar big -- --nocapture
#[test]
fn big_workbook() {
    let mut b = Book::new("Sheet1");
    let s = b.sheet_mut(0);
    const N: u32 = if cfg!(debug_assertions) {
        10_000
    } else {
        100_000
    };
    for c in 0..20 {
        for r in 0..N {
            match c {
                19 => s.set_formula(r, c, Some(Formula::new(&format!("SUM(A{0}:R{0})", r + 1)))),
                3 => s.set_value(r, c, Value::Text(format!("name {}", r % 5000).into())),
                _ => s.set_value(r, c, Value::Num(((r + 1) * (c + 1)) as f64 / 4.)),
            }
        }
    }
    let t0 = Instant::now();
    let mut calc = crate::engine::calc::Calc::new(&b);
    calc.all(&mut b);
    let mut d = Daftar::new(Doc::with(b, calc), "xlsx", false);
    let first = t0.elapsed();
    let t0 = Instant::now();
    let bytes = d.save("xlsx").unwrap()().unwrap();
    let (saved, size) = (t0.elapsed(), bytes.len());
    let t0 = Instant::now();
    let (book, x) = files::read(&bytes, "xlsx").unwrap();
    let read = t0.elapsed();
    let missing = x.1.unwrap();
    assert!(
        missing.is_empty(),
        "{} {:?}",
        missing.len(),
        missing.first()
    );
    let cells = book.sheets[0].cell_bytes();
    let calc = crate::engine::calc::Calc::new(&book);
    let opened = t0.elapsed();
    let mut t = T::of(
        Daftar::new(Doc::with(book, calc), "xlsx", false),
        1280.,
        760.,
        false,
        false,
    );
    let mut worst = 0_f64;
    let (mut sum, mut whole) = (0., 0.);
    for k in 0..60 {
        let t0 = Instant::now();
        t.d.scroll_by(if k % 7 == 0 { 90. } else { 0. }, 800. * k as f64);
        let mut ms = 0.;
        let (d, cx) = (&mut t.d, &mut t.cx);
        t.h.send(Event::Move, |ui| {
            let t0 = Instant::now();
            let a = ui.size;
            d.ui(ui, a, cx);
            ms = t0.elapsed().as_secs_f64() * 1000.;
        });
        whole += t0.elapsed().as_secs_f64() * 1000.;
        worst = worst.max(ms);
        sum += ms;
    }
    t.d.scroll_by(-1e9, -1e9);
    t.click("A1");
    t.ty("777");
    let t0 = Instant::now();
    let was = t.v("T1");
    t.d.commit(&mut t.cx);
    let edit = t0.elapsed();
    assert_ne!(t.v("T1"), was);
    eprintln!("first calc {first:?}, save {saved:?} ({size} bytes), read {read:?}, open {opened:?}, cells {} MB, scroll frame mean {:.2} ms, worst {worst:.2} ms, {:.2} ms with rasterising and read-back, edit and recalc {edit:?}", cells >> 20, sum / 60., whole / 60.);
    assert!(opened.as_secs() < 60 && edit.as_millis() < 500);
}
#[test]
fn dialog_renders() {
    let mut t = T::of(templates::build("budget", false), 1280., 760., false, false);
    t.sweep("B10", "C17");
    t.cmd("formatCells", "");
    t.png("dlg-format");
    t.key("Esc");
    t.cmd("conditional", "");
    t.png("dlg-rules");
    t.key("Esc");
    t.cmd("replace", "");
    t.ty("total");
    t.png("find");
    let mut t = T::of(templates::build("budget", true), 640., 480., true, true);
    t.cmd("pageSetup", "");
    t.png("dlg-page-ar");
    t.key("Esc");
    t.cmd("insertFunction", "");
    t.ty("sum");
    t.png("dlg-fn-ar");
    t.key("Esc");
    t.click("E2");
    t.ty("=SUM(B4");
    t.png("edit-ar");
}
