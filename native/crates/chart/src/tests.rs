use super::*;
use warraq_ui::{gfx::gfx, theme::*};

fn office(n: &str) -> Option<Color> {
    (n == "accent1").then(|| rgb(0x112233))
}
#[test]
fn xml_round_trip() {
    for kind in Kind::ALL {
        for grouping in [Grouping::Clustered, Grouping::Percent] {
            let mut c = Chart::sample(kind, true);
            c.grouping = if matches!(kind, Kind::Scatter) || kind.round() {
                Grouping::Clustered
            } else {
                grouping
            };
            c.title = "المبيعات & Sales".into();
            c.y.title = "ريال".into();
            c.y.max = (!kind.round()).then_some(10.);
            c.legend = Legend::Right;
            c.series[0].color = (!kind.round()).then(|| rgb(0x336699));
            c.link();
            let r = read(&write(&c), &|_| None).unwrap();
            assert_eq!(
                (r.kind, r.grouping, r.legend),
                (c.kind, c.grouping, c.legend),
                "{kind:?}"
            );
            assert_eq!(r.title, c.title);
            if !kind.round() {
                assert_eq!((&r.y.title, r.y.max, r.rtl), (&c.y.title, c.y.max, true));
                assert_eq!(r.series[0].color, c.series[0].color);
            }
            for (a, b) in r.series.iter().zip(&c.series) {
                assert_eq!((&a.name, &a.values, &a.x), (&b.name, &b.values, &b.x));
                assert_eq!(
                    (&a.name_ref, &a.values_ref, &a.x_ref),
                    (&b.name_ref, &b.values_ref, &b.x_ref)
                );
            }
            if kind != Kind::Scatter {
                assert_eq!(r.categories, c.categories);
            }
        }
    }
}
#[test]
fn keeps_source_markup() {
    let mut c = Chart::sample(Kind::Column, false);
    c.link();
    let xml = String::from_utf8(write(&c)).unwrap().replace(
        "<c:gapWidth val=\"60\"/>",
        "<c:gapWidth val=\"60\"/><c:extLst><c:ext uri=\"x\"/></c:extLst>",
    );
    let mut r = read(xml.as_bytes(), &office).unwrap();
    assert_eq!(write(&r), xml.as_bytes());
    r.series[0].values[1] = Some(99.);
    r.series[0].values_ref = Some("Sheet1!$B$3:$B$6".into());
    let s = String::from_utf8(write(&r)).unwrap();
    assert!(s.contains("extLst") && s.contains("<c:v>99</c:v>") && s.contains("$B$3:$B$6"));
    r.title = "New".into();
    let s = String::from_utf8(write(&r)).unwrap();
    assert!(!s.contains("extLst") && s.contains(">New<"));
}
#[test]
fn combination_and_secondary_axis() {
    let mut c = Chart::sample(Kind::Column, false);
    c.series[1].kind = Some(Kind::Line);
    c.series[1].secondary = true;
    c.y2.title = "Share".into();
    let r = read(&write(&c), &|_| None).unwrap();
    assert_eq!(r.series[1].kind, Some(Kind::Line));
    assert!(r.series[1].secondary && !r.series[0].secondary);
    assert_eq!(r.y2.title, "Share");
}
#[test]
fn malformed() {
    assert!(read(b"", &|_| None).is_none());
    assert!(read(b"<c:chartSpace xmlns:c='x'/>", &|_| None).is_none());
    let x = "<c:chartSpace xmlns:c='x'><c:chart><c:plotArea><c:barChart><c:ser><c:val><c:numLit><c:ptCount val='99999999999'/><c:pt idx='4000000000'><c:v>1</c:v></c:pt><c:pt idx='2'><c:v>NaN</c:v></c:pt></c:numLit></c:val></c:ser></c:barChart></c:plotArea></c:chart></c:chartSpace>";
    let c = read(x.as_bytes(), &|_| None).unwrap();
    Plan::new(&c, 300., 200., &Look::light());
    let mut c = Chart::sample(Kind::Line, false);
    c.series[0].values = vec![Some(f64::MAX), Some(-f64::MAX), None, Some(1e-300)];
    c.y.major = Some(1e-9);
    for (w, h) in [(0., 0.), (1., 1.), (50., 50.), (4000., 100.)] {
        Plan::new(&c, w, h, &Look::light());
    }
}
#[test]
fn hits() {
    let c = Chart::sample(Kind::Column, false);
    let p = Plan::new(&c, 480., 300., &Look::light());
    assert_eq!(p.marks(), 8);
    let hits: Vec<_> = (0..480)
        .filter_map(|x| p.hit(pt(x as f32, p.plot.bottom() - 3.)))
        .collect();
    assert!(hits
        .iter()
        .any(|h| h.series == 1 && h.index == 3 && h.text == "Series 2 · Category 4: 2.8"));
    // Mirrored charts put the first category at the right.
    let r = Plan::new(&Chart { rtl: true, ..c }, 480., 300., &Look::light());
    let first = (0..480)
        .rev()
        .find_map(|x| r.hit(pt(x as f32, r.plot.bottom() - 3.)))
        .unwrap();
    assert_eq!((first.series, first.index), (0, 0));
}
#[test]
fn draws() {
    let mut all = vec![];
    for (i, kind) in Kind::ALL.into_iter().enumerate() {
        for ar in [false, true] {
            let mut c = Chart::sample(kind, ar);
            c.title = if ar {
                "مبيعات الربع الأخير"
            } else {
                "Sales by quarter"
            }
            .into();
            if i % 2 == 1 && !kind.round() && kind != Kind::Scatter {
                c.grouping = Grouping::Stacked
            }
            if kind == Kind::Column {
                c.series[1].kind = ar.then_some(Kind::Line);
                c.series[1].secondary = ar;
                c.labels.value = !ar;
                c.y.title = if ar { "ريال" } else { "Riyals" }.into()
            }
            all.push((c, ar))
        }
    }
    let (w, h) = (1180., 1240.);
    for dark in [false, true] {
        let png = gfx()
            .render_png(w, h, 1., |p| {
                p.clear(rgb(if dark { 0x0E1517 } else { 0xE9E7E1 }));
                for (i, (c, ar)) in all.iter().enumerate() {
                    let look = Look {
                        arabic: *ar,
                        arabic_digits: *ar,
                        ..if dark { Look::dark() } else { Look::light() }
                    };
                    render(
                        p,
                        rect(
                            10. + (i % 4) as f32 * 292.,
                            10. + (i / 4) as f32 * 306.,
                            284.,
                            298.,
                        ),
                        c,
                        &look,
                    )
                }
            })
            .unwrap();
        if let Some(d) = std::env::var_os("WARRAQ_RENDER_DIR") {
            std::fs::write(
                std::path::Path::new(&d).join(format!("chart-{dark}.png")),
                &png,
            )
            .unwrap()
        }
        assert!(png.len() > 20_000);
    }
    let mut b = all[0].0.clone();
    b.link();
    let x = workbook(&b).unwrap();
    assert!(warraq_ooxml::Package::read(&x)
        .unwrap()
        .get("xl/worksheets/sheet1.xml")
        .is_some());
    if let Some(d) = std::env::var_os("WARRAQ_RENDER_DIR") {
        std::fs::write(std::path::Path::new(&d).join("chart-data.xlsx"), &x).unwrap()
    }
}
