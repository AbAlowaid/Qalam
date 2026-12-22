use super::book::*;
use super::calc::Calc;
use super::doc::Doc;
use super::edit::*;
use super::sheet::*;
use super::style::*;
use super::value::*;
use super::{xlsx_read, xlsx_write};
use std::path::PathBuf;
use std::sync::Arc;
use warraq_chart::{Chart, Kind};

pub fn g(s: &str) -> Range {
    parse_range(s).unwrap()
}
pub fn rich() -> Book {
    let mut d = Doc::new(Book::new("Data"));
    d.edit(|b| {
        b.add_sheet(1, "ملخص O'Neil", true);
        let rows = [
            ["Item", "Qty", "Price", "Total", "When"],
            ["قلم", "3", "2.5", "=B2*C2", "2024-03-05"],
            ["دفتر", "10", "4", "=B3*C3", "2024-04-06"],
            ["Ink & <co>", "1", "9.99", "=B4*C4", "2025-01-01"],
            ["Sum", "=SUM(B2:B4)", "", "=SUM(D2:D4)", ""],
        ];
        for (r, row) in rows.iter().enumerate() {
            for (c, t) in row.iter().enumerate() {
                b.put(0, r as u32, c as u32, t).unwrap();
            }
        }
        for (at, t) in [
            ("G1", "=UNIQUE(B2:B4)"),
            ("H1", "=LET(x,2,LAMBDA(y,x*y)(4))"),
            ("I1", "=SUM(G1#)"),
            ("J1", "=1/0"),
            ("K1", "TRUE"),
            ("L1", "=TEXTJOIN(\"-\",TRUE,A2:A3)"),
            ("M1", "=Tax*2"),
        ] {
            let c = parse_cell(at).unwrap();
            b.put(0, c.r, c.c, t).unwrap();
        }
        assert!(b.set_name("Tax", "Data!$C$2", None));
        b.put(1, 0, 0, "=Data!D5").unwrap();
        b.put(1, 2, 0, "  space\nline").unwrap();
        b.restyle(0, &[g("A1:E1")], |s| {
            s.bold = true;
            s.fill = Some(0xD7EADF);
            s.color = Some(0x123456);
            s.font = Some("Amiri".into());
            s.size = 28;
            s.halign = HAlign::Center;
            s.valign = VAlign::Middle;
            s.wrap = true;
        });
        b.restyle(0, &[g("D2:D5")], |s| s.set_format("#,##0.00 \"SAR\""));
        b.restyle(0, &[g("A2")], |s| {
            s.rotation = -30;
            s.underline = 2;
            s.italic = true;
            s.strike = true;
            s.rtl = Some(true);
        });
        b.restyle(0, &[range(0, 13, MAX_ROWS - 1, 13)], |s| {
            s.fill = Some(0xFFEEDD)
        });
        b.border(
            0,
            g("A1:E5"),
            Edges::All,
            Some(Border {
                line: Line::Double,
                color: Some(0xAA0000),
            }),
        );
        b.merge(1, g("B2:C3"), Join::All);
        let s = b.sheet_mut(0);
        s.freeze = cell(1, 1);
        s.tab = Some(0x1B7A53);
        s.zoom = 1.25;
        Arc::make_mut(&mut s.widths).edit([1], |_, z| z.size = 180.);
        Arc::make_mut(&mut s.heights).edit([2], |_, z| {
            z.size = 44.;
            z.fixed = true;
        });
        Arc::make_mut(&mut s.heights).edit([30], |_, z| z.hidden = true);
        s.links = Arc::new(
            [
                (
                    cell(3, 0),
                    Link {
                        url: "https://example.com/?a=1&b=2".into(),
                        tip: "Go".into(),
                    },
                ),
                (
                    cell(4, 0),
                    Link {
                        url: "#Data!A1".into(),
                        tip: "".into(),
                    },
                ),
            ]
            .into(),
        );
        s.notes = Arc::new(
            [(
                cell(1, 1),
                Note {
                    text: "ملاحظة & more".into(),
                    author: "Noura".into(),
                },
            )]
            .into(),
        );
        let look = |c| Overlay {
            fill: Some(c),
            bold: Some(true),
            ..Default::default()
        };
        let p = |kind, val: &str| Point {
            kind,
            val: val.into(),
            gte: true,
        };
        let r = |t: &str, test, look| Rule {
            ranges: vec![g(t)],
            test,
            look,
            priority: 1,
            stop: false,
        };
        s.rules = Arc::new(vec![
            r(
                "B2:B4",
                Test::Cell {
                    op: Cmp::Greater,
                    a: "2".into(),
                    b: "".into(),
                },
                look(0xFFC7CE),
            ),
            r(
                "A2:A4",
                Test::Text {
                    op: TextOp::Contains,
                    text: "Ink".into(),
                },
                look(0xC6EFCE),
            ),
            r(
                "C2:C4",
                Test::Scale {
                    points: vec![
                        p(PointKind::Min, ""),
                        p(PointKind::Percentile, "50"),
                        p(PointKind::Max, ""),
                    ],
                    colors: vec![0xF8696B, 0xFFEB84, 0x63BE7B],
                },
                Overlay::default(),
            ),
            r(
                "D2:D4",
                Test::Bar {
                    low: p(PointKind::Min, ""),
                    high: p(PointKind::Max, ""),
                    color: 0x638EC6,
                    show: true,
                },
                Overlay::default(),
            ),
            r("E2:E4", Test::When(Period::Today), look(0xFFFF00)),
            r(
                "B2:B4",
                Test::Icons {
                    set: "3Arrows".into(),
                    points: vec![],
                    reverse: false,
                    show: true,
                },
                Overlay::default(),
            ),
        ]);
        s.checks = Arc::new(vec![
            Check {
                ranges: vec![g("A10:A20")],
                kind: CheckKind::List,
                a: "\"a,b,c\"".into(),
                prompt: "Pick".into(),
                ..Default::default()
            },
            Check {
                ranges: vec![g("B10:B20")],
                kind: CheckKind::Whole,
                op: Cmp::Between,
                a: "1".into(),
                b: "9".into(),
                stop: false,
                ..Default::default()
            },
        ]);
        s.sparks = Arc::new(vec![Spark {
            at: cell(6, 0),
            sheet: None,
            src: g("B2:B4"),
            kind: SparkKind::Column,
            color: Some(0xC2410C),
        }]);
        s.page = Arc::new(Page {
            area: Some(g("A1:E5")),
            landscape: true,
            fit: Fit::Pages(1, 0),
            title_rows: Some((0, 0)),
            title_cols: Some((0, 1)),
            center: true,
            grid: true,
            footer: "&P / &N".into(),
            ..Default::default()
        });
        let mut c = Chart::sample(Kind::Column, false);
        c.categories_ref = Some("Data!$A$2:$A$4".into());
        c.series.truncate(1);
        c.series[0].values_ref = Some("Data!$B$2:$B$4".into());
        c.series[0].name_ref = Some("Data!$B$1".into());
        let png = warraq_ui::gfx::gfx()
            .render_png(8., 8., 1., |p| {
                p.fill(
                    warraq_ui::theme::rect(0., 0., 8., 8.),
                    warraq_ui::theme::rgb(0xFF0000),
                )
            })
            .unwrap();
        s.objects = Arc::new(vec![
            Object {
                id: 1,
                at: cell(7, 2),
                dx: 10.,
                dy: 5.,
                w: 400.,
                h: 240.,
                kind: ObjectKind::Chart(Arc::new(c)),
            },
            Object {
                id: 2,
                at: cell(7, 8),
                dx: 0.,
                dy: 0.,
                w: 80.,
                h: 80.,
                kind: ObjectKind::Image {
                    data: png.into(),
                    ext: "png".into(),
                    alt: "Red".into(),
                },
            },
        ]);
        let id = b.sheets[0].id;
        for (c, t) in ["Name", "Score", "Ali", "7", "Mona", "9"]
            .chunks(2)
            .enumerate()
            .flat_map(|(r, x)| x.iter().enumerate().map(move |(c, t)| ((r, c), *t)))
        {
            b.put(0, 20 + c.0 as u32, 6 + c.1 as u32, t).unwrap();
        }
        Arc::make_mut(&mut b.tables).push(Table {
            name: "People".into(),
            sheet: id,
            range: g("G21:H23"),
            headers: true,
            totals: false,
            style: "TableStyleMedium7".into(),
            stripes: true,
            col_stripes: false,
            first: false,
            last: false,
        });
        let mut hide = std::collections::HashSet::new();
        hide.insert(Arc::from("قلم"));
        let s = b.sheet_mut(1);
        s.filter = None;
        b.sheet_mut(0).filter = Some(Arc::new(Filter {
            range: g("A1:E4"),
            cols: [(0, FilterBy::Hide(hide))].into(),
        }));
        b.filter(0);
    });
    d.book.clone()
}
pub fn reopen(bytes: &[u8]) -> Book {
    let (mut b, missing) = xlsx_read::read(bytes).unwrap();
    Calc::new(&b).some(&mut b, &missing);
    b
}
pub fn folder() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/daftar-files");
    std::fs::create_dir_all(&p).unwrap();
    p
}
pub fn same(a: &Book, b: &Book) {
    assert_eq!(a.sheets.len(), b.sheets.len());
    for (i, (x, y)) in a.sheets.iter().zip(&b.sheets).enumerate() {
        assert_eq!(x.name, y.name);
        x.each_cell(range(0, 0, 200, 40), |r, c| {
            let at = format!("{} {}", x.name, cell_name(r, c));
            assert_eq!(a.text(x, r, c), b.text(y, r, c), "{at}");
            assert_eq!(
                x.formula(r, c).map(|f| f.text.to_string()),
                y.formula(r, c).map(|f| f.text.to_string()),
                "{at}"
            );
            let (mut p, q) = (
                (*a.style_at(x, r, c)).clone(),
                (*b.style_at(y, r, c)).clone(),
            );
            // The default font is written out by name.
            if p.font.is_none() {
                p.font = q.font.clone();
            }
            if p.size == 0 {
                p.size = q.size;
            }
            assert_eq!(p, q, "{at}");
        });
        assert_eq!(
            (x.merges.clone(), x.freeze, x.rtl, x.tab, x.zoom),
            (y.merges.clone(), y.freeze, y.rtl, y.tab, y.zoom),
            "sheet {i}"
        );
        assert_eq!(
            (&x.links, &x.notes, &x.filter, &x.page, &x.checks),
            (&y.links, &y.notes, &y.filter, &y.page, &y.checks)
        );
        assert_eq!(x.sparks, y.sparks);
        assert_eq!(
            x.rules
                .iter()
                .map(|r| (&r.ranges, &r.look))
                .collect::<Vec<_>>(),
            y.rules
                .iter()
                .map(|r| (&r.ranges, &r.look))
                .collect::<Vec<_>>()
        );
        for k in 0..40 {
            assert!(
                (x.widths.get(k) - y.widths.get(k)).abs() < 0.6,
                "column {k}: {} {}",
                x.widths.get(k),
                y.widths.get(k)
            );
            assert!(
                (x.heights.get(k) - y.heights.get(k)).abs() < 0.7,
                "row {k}: {} {}",
                x.heights.get(k),
                y.heights.get(k)
            );
        }
        assert_eq!(x.objects.len(), y.objects.len());
        for (o, p) in x.objects.iter().zip(y.objects.iter()) {
            assert_eq!((o.at, o.w, o.h, o.dx), (p.at, p.w, p.h, p.dx));
        }
    }
    assert_eq!(
        a.names
            .values()
            .map(|n| (&n.name, &n.text))
            .collect::<Vec<_>>(),
        b.names
            .values()
            .map(|n| (&n.name, &n.text))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        a.tables
            .iter()
            .map(|t| (&t.name, t.range, &t.style))
            .collect::<Vec<_>>(),
        b.tables
            .iter()
            .map(|t| (&t.name, t.range, &t.style))
            .collect::<Vec<_>>()
    );
}
#[test]
fn xlsx_round_trip() {
    let b = rich();
    let bytes = xlsx_write::write(&b, "Tester").unwrap();
    std::fs::write(folder().join("rich.xlsx"), &bytes).unwrap();
    let r = reopen(&bytes);
    same(&b, &r);
    assert!(r.lost.is_empty(), "{:?}", r.lost);
    assert_eq!(
        b.sheets[0]
            .rules
            .iter()
            .map(|r| &r.test)
            .collect::<Vec<_>>()[..5],
        r.sheets[0]
            .rules
            .iter()
            .map(|r| &r.test)
            .collect::<Vec<_>>()[..5]
    );
    let ObjectKind::Chart(c) = &r.sheets[0].objects[0].kind else {
        panic!()
    };
    assert_eq!(
        (c.series[0].values.clone(), c.categories.len()),
        (vec![Some(10.), Some(1.)], 2),
        "hidden rows are left out"
    );
    // Saving again gives the same workbook.
    same(&r, &reopen(&xlsx_write::write(&r, "Tester").unwrap()));
}
#[test]
fn damaged_files_are_refused_quietly() {
    let good = xlsx_write::write(&rich(), "").unwrap();
    for n in [0, 4, 100, good.len() / 2, good.len() - 30] {
        assert!(xlsx_read::read(&good[..n]).is_err());
    }
    let mut seed = 7u32;
    for _ in 0..60 {
        let mut p = warraq_ooxml::Package::read(&good).unwrap();
        let names: Vec<String> = p.parts.iter().map(|x| x.0.to_string()).collect();
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % n.max(1)
        };
        let name = &names[next(names.len())];
        let mut data = p.get(name).unwrap().to_vec();
        for _ in 0..6 {
            let n = next(data.len());
            data[n] = b"<>\"/9-& A"[next(9)];
        }
        p.set(name, data);
        // Anything may come back except a crash.
        if let Ok((mut b, m)) = xlsx_read::read(&p.write().unwrap()) {
            Calc::new(&b).some(&mut b, &m);
        }
    }
}
/// Reads a file made by another program when the checker made one.
#[test]
fn reads_openpyxl_files() {
    let Ok(bytes) = std::fs::read(folder().join("openpyxl.xlsx")) else {
        return;
    };
    let b = reopen(&bytes);
    let s = &b.sheets[0];
    assert_eq!(b.text(s, 0, 0), "Region");
    assert_eq!(b.text(s, 3, 1), "30", "no stored result");
    assert_eq!(
        (
            s.merges.len(),
            s.objects.len(),
            s.rules.len(),
            s.checks.len(),
            b.tables.len(),
            s.notes.len()
        ),
        (1, 1, 2, 1, 1, 1)
    );
    assert!(b.style_at(s, 0, 0).bold);
    same(&b, &reopen(&xlsx_write::write(&b, "").unwrap()));
}
#[test]
fn ods_round_trip() {
    let mut a = rich();
    let mut calc = super::calc::Calc::new(&a);
    calc.all(&mut a);
    let bytes = super::ods::write(&a).unwrap();
    std::fs::write(folder().join("rich.ods"), &bytes).unwrap();
    let mut b = super::ods::read(&bytes).unwrap();
    super::calc::Calc::new(&b).all(&mut b);
    assert_eq!(a.sheets.len(), b.sheets.len());
    let mut wrong = vec![];
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        assert_eq!(
            (&x.name, x.rtl, x.freeze, x.grid, x.hidden),
            (&y.name, y.rtl, y.freeze, y.grid, y.hidden)
        );
        assert_eq!(x.merges.len(), y.merges.len());
        assert_eq!(x.notes.len(), y.notes.len());
        assert_eq!(x.links.len(), y.links.len());
        for (r, c) in x.cells_in(range(0, 0, 200, 60)) {
            let (p, q) = (x.value(r, c), y.value(r, c));
            let near = matches!((p.num(), q.num()), (Some(p), Some(q)) if (p - q).abs() < 1e-6);
            if p != q && !near {
                wrong.push(format!(
                    "{}!{} {p:?} {q:?} {:?}",
                    x.name,
                    cell_name(r, c),
                    y.formula(r, c).map(|f| f.text.to_string())
                ));
            }
            let (s, t) = (a.style_at(x, r, c), b.style_at(y, r, c));
            if (s.bold, s.italic, s.fill, s.wrap, s.halign)
                != (t.bold, t.italic, t.fill, t.wrap, t.halign)
            {
                wrong.push(format!("{}!{} style", x.name, cell_name(r, c)));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Damaged files give an error, never a crash.
    for k in (0..bytes.len()).step_by(bytes.len() / 60 + 1) {
        let mut cut = bytes.clone();
        cut[k] ^= 0x55;
        let _ = super::ods::read(&cut);
        let _ = super::ods::read(&bytes[..k]);
    }
}
/// A file made by odfpy, kept as bytes so the test needs nothing else.
#[test]
fn reads_odfpy_files() {
    let b = super::ods::read(include_bytes!("../../assets/odfpy.ods")).unwrap();
    let s = &b.sheets[0];
    assert_eq!((&*s.name, s.extent()), ("بيانات", (4, 4)));
    assert_eq!(
        (b.text(s, 0, 0), s.value(0, 3)),
        ("اسم".into(), Value::Num(2.5))
    );
    assert_eq!(&*s.formula(3, 0).unwrap().text, "SUM(B1:D1)");
    assert_eq!(s.value(3, 1), Value::Num(45351.));
    let k = b.style_at(s, 0, 0);
    assert_eq!(
        (k.bold, k.color, s.widths.get(0)),
        (true, Some(0xFF0000), 192.)
    );
}
