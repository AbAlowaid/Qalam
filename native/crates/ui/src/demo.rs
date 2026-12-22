//! Widget regression checks. Set WARRAQ_RENDER_DIR to keep the frames.
use crate::{edit::TextEdit, text::*, theme::*, ui::*};
use std::rc::Rc;
#[derive(Default)]
struct Demo {
    on: bool,
    seg: usize,
    zoom: f32,
    name: TextEdit,
    notes: TextEdit,
    font: String,
    log: Vec<String>,
    dialog: bool,
}
impl Demo {
    fn new() -> Demo {
        Demo {
            zoom: 1.,
            font: "Cairo".into(),
            name: TextEdit::new("تقرير Q4"),
            notes: TextEdit::multi("Line one\nسطر ثانٍ طويل بما يكفي للالتفاف داخل الحقل"),
            ..Default::default()
        }
    }
    fn ui(&mut self, ui: &mut Ui) {
        let (bar, _) = ui.size.top(40.);
        ui.p.fill(bar, ui.t.paper);
        let fonts = Rc::new(
            ["Amiri", "Cairo", "Tajawal", "Tinos"]
                .map(String::from)
                .to_vec(),
        );
        let b = |c: &str, l: &str, i| ToolItem::Button(item(c, l).icon(i));
        let mut items = vec![
            b("undo", "Undo", "undo"),
            b("redo", "Redo", "redo"),
            ToolItem::Sep,
            ToolItem::Combo {
                cmd: "font".into(),
                tip: "Font".into(),
                value: self.font.clone(),
                width: 130.,
                options: fonts,
                fonts: true,
            },
            ToolItem::Button(
                item("bold", "Bold")
                    .icon("bold")
                    .key("Ctrl+B")
                    .check(self.on),
            ),
            ToolItem::Color {
                cmd: "color".into(),
                tip: "Text color".into(),
                icon: "textColor",
                value: Some(rgb(0xc00000)),
                clearable: true,
            },
            ToolItem::Menu(Item {
                sub: vec![
                    item("left", "Left").icon("alignLeft"),
                    separator(),
                    submenu("More", vec![item("deep", "Deep item").key("Ctrl+D")]),
                ],
                ..item("", "Align").icon("alignLeft")
            }),
        ];
        items.extend((0..14).map(|i| b(&format!("x{i}"), &format!("Extra {i}"), "grid")));
        if let Some((c, a)) = ui.toolbar("bar", bar.inset(8., 0.), &items) {
            if c == "bold" {
                self.on = !self.on
            }
            if c == "font" {
                self.font = a.clone()
            }
            self.log.push(format!("{c}:{a}"))
        }
        let y = 60.;
        ui.checkbox(rect(20., y, 200., 28.), "Check me", &mut self.on);
        ui.segments(
            "seg",
            rect(240., y, 240., 32.),
            &["One", "Two", "Three"],
            &mut self.seg,
        );
        ui.text_box(
            "name",
            rect(20., 110., 220., 34.),
            "Name",
            "Type a name",
            &mut self.name,
        );
        ui.text_box(
            "notes",
            rect(260., 110., 220., 80.),
            "Notes",
            "",
            &mut self.notes,
        );
        if ui.button(rect(20., 160., 130., 36.), "Open", "folder", true, true) {
            self.dialog = true
        }
        if let Some(i) = ui.select(
            "sel",
            rect(20., 210., 160., 34.),
            "Pick",
            &["Red", "Green"],
            self.seg,
        ) {
            self.seg = i
        }
        ui.scroll("list", rect(260., 210., 220., 100.), 600., |ui, a| {
            for i in 0..20 {
                ui.label(
                    rect(a.x + 8., a.y + i as f32 * 30., a.w - 20., 30.),
                    &format!("Row {i}"),
                    13.,
                    400,
                    ui.t.ink,
                    Align::Start,
                )
            }
        });
        let foot = rect(ui.size.w - 220., ui.size.h - 30., 210., 28.);
        ui.zoom_control(foot, &mut self.zoom, (0.25, 4.));
        if self.dialog {
            let (close, ok) = ui.modal("dlg", 360., 200., "Dialog", |ui, r| {
                ui.text_box(
                    "inner",
                    rect(r.x, r.y, r.w, 34.),
                    "Inner",
                    "",
                    &mut self.name,
                );
                ui.button(rect(r.x, r.y + 60., 100., 34.), "OK", "", true, true)
            });
            if close || ok {
                self.dialog = false
            }
        }
    }
}
fn run(ar: bool, dark: bool) {
    let mut d = Demo::new();
    let mut h = Harness::new(560., 420., Tool::Minbar, dark, ar);
    macro_rules! ui {
        () => {
            |u: &mut Ui| d.ui(u)
        };
    }
    let dir = std::env::var_os("WARRAQ_RENDER_DIR").map(std::path::PathBuf::from);
    let shot = |h: &mut Harness, d: &mut Demo, n: &str| {
        if let Some(p) = &dir {
            h.png(&p.join(format!("ui-{n}-{ar}-{dark}.png")), |u| d.ui(u))
        }
    };
    h.press("Bold", ui!());
    assert!(d.on && d.log == ["bold:"]);
    h.press("Check me", ui!());
    assert!(!d.on);
    h.press("Three", ui!());
    assert_eq!(d.seg, 2);
    // Typing goes to the focused box; undo restores it.
    h.press("Name", ui!());
    h.key("Ctrl+A", ui!());
    h.text("Hi", ui!());
    h.text(" نص", ui!());
    assert_eq!(d.name.text, "Hi نص");
    h.key("Ctrl+Z", ui!());
    assert_eq!(d.name.text, "Hi");
    // Menu with a submenu by pointer.
    h.press("Align", ui!());
    shot(&mut h, &mut d, "menu");
    assert!(h.mem.popup_open());
    h.press("More", ui!());
    h.press("Deep item", ui!());
    assert_eq!(d.log.last().unwrap(), "deep:");
    assert!(!h.mem.popup_open());
    // Keyboard only.
    h.press("Align", ui!());
    h.key("Down", ui!());
    h.key("Enter", ui!());
    assert_eq!(d.log.last().unwrap(), "left:");
    // Clicking outside closes without activating what is underneath.
    h.press("Align", ui!());
    h.click(30., 72., ui!());
    assert!(!h.mem.popup_open() && !d.on);
    // Font list filters by typing.
    h.press("Font", ui!());
    h.text("taj", ui!());
    shot(&mut h, &mut d, "combo");
    h.key("Enter", ui!());
    assert_eq!(d.font, "Tajawal");
    h.press("Text color", ui!());
    shot(&mut h, &mut d, "color");
    h.press("#CC0000", ui!());
    assert_eq!(d.log.last().unwrap(), "color:CC0000");
    h.press(
        if ar {
            "أدوات أخرى"
        } else {
            "More tools"
        },
        ui!(),
    );
    shot(&mut h, &mut d, "more");
    h.press("Extra 13", ui!());
    assert_eq!(d.log.last().unwrap(), "x13:");
    h.key("Esc", ui!());
    // A dialog takes focus and gives it back.
    h.press("Open", ui!());
    let back = h.mem.focus;
    shot(&mut h, &mut d, "dialog");
    h.key("Ctrl+A", ui!());
    h.text("Z", ui!());
    assert_eq!(d.name.text, "Z");
    h.key("Esc", ui!());
    assert!(!d.dialog);
    h.send(Event::None, ui!());
    assert_ne!(h.mem.focus, 0);
    let _ = back;
    h.hover(300., 250., ui!());
    h.send(Event::Wheel { dx: 0., dy: -120. }, ui!());
    h.press(if ar { "تكبير" } else { "Zoom in" }, ui!());
    assert!((d.zoom - 1.1).abs() < 0.011, "{}", d.zoom);
    shot(&mut h, &mut d, "main");
}
#[test]
fn widgets() {
    run(false, false);
    run(true, true);
}
