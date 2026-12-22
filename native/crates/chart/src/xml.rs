//! `c:chartSpace` parts and the small workbook embedded next to PowerPoint charts.
use crate::{numfmt, Axis, Chart, Grouping, Kind, Labels, Legend, Series, Source};
use std::sync::Arc;
use warraq_ooxml::{el, Content, Node, Package};
use warraq_ui::theme::{rgb, Color};

const MAX_POINTS: usize = 200_000;
const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const OFFICE: [u32; 6] = [0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47];

type Theme<'a> = &'a dyn Fn(&str) -> Option<Color>;
fn color(n: &Node, theme: Theme) -> Option<Color> {
    let fill = if n.is("solidFill") {
        n
    } else {
        n.child("solidFill")?
    };
    let c = fill.elements().next()?;
    let mut v = match c.local() {
        "srgbClr" => Color::parse(c.attr("val")?)?,
        "sysClr" => Color::parse(c.attr("lastClr")?)?,
        "schemeClr" => {
            let name = c.attr("val")?;
            theme(name).or_else(|| {
                let i: usize = name.strip_prefix("accent")?.parse().ok()?;
                OFFICE.get(i.wrapping_sub(1)).map(|c| rgb(*c))
            })?
        }
        _ => return None,
    };
    for m in c.elements() {
        let k = m.num("val").unwrap_or(100_000.) as f32 / 1e5;
        match m.local() {
            "lumMod" | "shade" => v = Color::BLACK.mix(v, k.clamp(0., 1.)),
            "lumOff" => v = v.mix(Color::WHITE, k.clamp(0., 1.)),
            "tint" => v = Color::WHITE.mix(v, k.clamp(0., 1.)),
            _ => {}
        }
    }
    Some(v.alpha(1.))
}
fn deep(n: &Node, out: &mut String) {
    if n.is("p") && !out.is_empty() {
        out.push(' ')
    }
    if n.is("t") || n.is("v") {
        out.push_str(&n.text())
    }
    n.elements()
        .filter(|e| !e.is("f"))
        .for_each(|e| deep(e, out))
}
fn title(n: &Node) -> String {
    let mut s = String::new();
    if let Some(t) = n.child("title").and_then(|t| t.child("tx")) {
        deep(t, &mut s)
    }
    s
}
fn source(n: &Node) -> (Option<String>, Option<&Node>) {
    let r = n
        .elements()
        .find(|e| ["numRef", "strRef", "multiLvlStrRef", "numLit", "strLit"].contains(&e.local()));
    let Some(r) = r else { return (None, None) };
    let f = r.child("f").map(|f| f.text()).filter(|f| !f.is_empty());
    let cache = if r.local().ends_with("Lit") {
        Some(r)
    } else {
        r.elements().find(|e| e.local().ends_with("Cache"))
    };
    (f, cache)
}
fn points(cache: &Node) -> Vec<Option<String>> {
    // Multi-level categories keep their innermost level.
    let lvl = cache.child("lvl").unwrap_or(cache);
    let count = cache
        .val("ptCount")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0usize);
    let mut v = vec![None; count.min(MAX_POINTS)];
    for p in lvl.elements().filter(|e| e.is("pt")) {
        let i = p.attr("idx").and_then(|i| i.parse().ok()).unwrap_or(0usize);
        if i >= MAX_POINTS {
            continue;
        }
        if i >= v.len() {
            v.resize(i + 1, None)
        }
        v[i] = p.child("v").map(|v| v.text())
    }
    v
}
fn format_of(cache: &Node) -> String {
    cache
        .child("formatCode")
        .map(|f| f.text())
        .filter(|f| !numfmt::is_general(f))
        .unwrap_or_default()
}
fn labels(n: &Node) -> Labels {
    let Some(d) = n.child("dLbls") else {
        return Labels::default();
    };
    let on = |k| d.flag(k).unwrap_or(false);
    Labels {
        value: on("showVal"),
        percent: on("showPercent"),
        category: on("showCatName"),
        series: on("showSerName"),
    }
}
fn kind_of(n: &Node) -> Option<Kind> {
    Some(match n.local() {
        "barChart" | "bar3DChart" => {
            if n.val("barDir") == Some("bar") {
                Kind::Bar
            } else {
                Kind::Column
            }
        }
        "lineChart" | "line3DChart" | "radarChart" | "stockChart" => Kind::Line,
        "areaChart" | "area3DChart" | "surfaceChart" | "surface3DChart" => Kind::Area,
        "pieChart" | "pie3DChart" | "ofPieChart" => Kind::Pie,
        "doughnutChart" => Kind::Doughnut,
        "scatterChart" | "bubbleChart" => Kind::Scatter,
        _ => return None,
    })
}
fn series(s: &Node, i: usize, kind: Kind, theme: Theme) -> Series {
    let mut o = Series::default();
    if let Some(tx) = s.child("tx") {
        let (f, cache) = source(tx);
        o.name_ref = f;
        o.name = match cache {
            Some(c) => points(c)
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
            None => tx.child("v").map(|v| v.text()).unwrap_or_default(),
        }
    }
    let nums = |n: Option<&Node>| -> (Option<String>, Vec<Option<f64>>, String) {
        let Some((f, c)) = n.map(source) else {
            return Default::default();
        };
        let v = c.map(points).unwrap_or_default();
        let v = v
            .into_iter()
            .map(|v| v?.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect();
        (f, v, c.map(format_of).unwrap_or_default())
    };
    (o.values_ref, o.values, o.format) = nums(s.child("val").or(s.child("yVal")));
    if kind == Kind::Scatter {
        (o.x_ref, o.x, _) = nums(s.child("xVal"))
    }
    if let Some(p) = s.child("spPr") {
        let line = p.child("ln").and_then(|l| color(l, theme));
        o.color = if kind == Kind::Line {
            line.or(color(p, theme))
        } else {
            color(p, theme).or(line)
        };
    }
    if o.color.is_none() || kind == Kind::Scatter {
        o.color = s
            .path(&["marker", "spPr"])
            .and_then(|p| color(p, theme))
            .or(o.color)
            .or_else(|| {
                let idx = s.val("idx").and_then(|v| v.parse().ok()).unwrap_or(i);
                theme(&format!("accent{}", idx % 6 + 1))
            })
    }
    o
}
fn axis(n: &Node) -> Axis {
    let num = |p: &[&str]| n.path(p).and_then(|n| n.num("val"));
    let f = n.child("numFmt");
    Axis {
        title: title(n),
        min: num(&["scaling", "min"]),
        max: num(&["scaling", "max"]),
        major: num(&["majorUnit"]).filter(|v| *v > 0.),
        grid: n.child("majorGridlines").is_some(),
        hidden: n.flag("delete").unwrap_or(false) || n.val("tickLblPos") == Some("none"),
        format: f
            .filter(|f| !matches!(f.attr("sourceLinked"), Some("1" | "true")))
            .and_then(|f| f.attr("formatCode"))
            .filter(|f| !numfmt::is_general(f))
            .unwrap_or("")
            .into(),
    }
}
/// Parses a chart part. `theme` resolves scheme names such as `accent1`; return `None` to use
/// Office defaults. Returns `None` when there is no chart this crate can draw.
pub fn read(xml: &[u8], theme: &dyn Fn(&str) -> Option<Color>) -> Option<Chart> {
    let root = warraq_ooxml::parse(xml).ok()?;
    let mut c = parse(&root, theme)?;
    let text = warraq_ooxml::utf8(xml).ok()?.into_owned();
    c.source = Some(Arc::new(Source {
        xml: text,
        chart: c.clone(),
    }));
    Some(c)
}
fn parse(root: &Node, theme: Theme) -> Option<Chart> {
    let chart = root.child("chart")?;
    let plot = chart.child("plotArea")?;
    let groups: Vec<(&Node, Kind)> = plot
        .elements()
        .filter_map(|n| Some((n, kind_of(n)?)))
        .collect();
    let (first, kind) = *groups.first()?;
    let mut c = Chart {
        kind,
        legend: Legend::None,
        markers: false,
        ..Default::default()
    };
    c.grouping = match first.val("grouping") {
        Some("stacked") => Grouping::Stacked,
        Some("percentStacked") => Grouping::Percent,
        _ => Grouping::Clustered,
    };
    let ids = |n: &Node| -> Vec<String> {
        n.elements()
            .filter(|e| e.is("axId"))
            .filter_map(|e| e.attr("val").map(String::from))
            .collect()
    };
    let axes: Vec<&Node> = plot
        .elements()
        .filter(|n| ["catAx", "dateAx", "valAx", "serAx"].contains(&n.local()))
        .collect();
    let find = |g: &Node, value: bool| {
        let ids = ids(g);
        // Scatter charts have two value axes: the first id is horizontal.
        ids.iter()
            .filter_map(|id| axes.iter().find(|a| a.val("axId") == Some(id)))
            .filter(|a| !a.is("serAx"))
            .nth(value as usize)
            .copied()
    };
    let (mut xa, mut ya) = (find(first, false), find(first, true));
    if kind != Kind::Scatter && xa.is_some_and(|x| x.is("valAx")) {
        std::mem::swap(&mut xa, &mut ya)
    }
    let reversed = |a: Option<&Node>| {
        a.and_then(|a| a.path(&["scaling", "orientation"]))
            .and_then(|o| o.attr("val"))
            == Some("maxMin")
    };
    if let Some(a) = xa {
        c.x = axis(a)
    }
    if let Some(a) = ya {
        c.y = axis(a)
    }
    if kind == Kind::Bar {
        c.rtl = reversed(ya);
        c.top_down = reversed(xa)
    } else {
        c.rtl = reversed(xa)
    }
    let primary = ya.and_then(|a| a.val("axId"));
    for (g, k) in &groups {
        let second = find(g, true).filter(|a| a.val("axId") != primary && a.is("valAx"));
        let secondary = second.is_some() && primary.is_some() && *k != Kind::Scatter;
        if let (true, Some(a)) = (secondary, second) {
            c.y2 = axis(a)
        }
        for s in g.elements().filter(|e| e.is("ser")) {
            if c.series.len() >= 255 {
                break;
            }
            let mut q = series(s, c.series.len(), *k, theme);
            q.kind = (*k != kind).then_some(*k);
            q.secondary = secondary;
            if c.categories.is_empty() {
                if let Some((f, cache)) = s.child("cat").map(source) {
                    c.categories_ref = f;
                    let code = cache.map(format_of).unwrap_or_default();
                    c.categories = cache
                        .map(points)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|v| {
                            let v = v.unwrap_or_default();
                            match v.parse() {
                                Ok(n) if !code.is_empty() => {
                                    numfmt::number_text(n, &code, &Default::default()).text
                                }
                                _ => v,
                            }
                        })
                        .collect()
                }
            }
            for d in s.elements().filter(|e| e.is("dPt")) {
                let i = d
                    .val("idx")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(usize::MAX);
                if let (true, Some(v)) = (i < 5000, d.child("spPr").and_then(|p| color(p, theme))) {
                    if c.points.len() <= i {
                        c.points.resize(i + 1, None)
                    }
                    c.points[i] = Some(v)
                }
            }
            let l = labels(s);
            if l.any() {
                c.labels = l
            }
            c.smooth |= s.flag("smooth").unwrap_or(false);
            c.markers |= s
                .path(&["marker", "symbol"])
                .and_then(|m| m.attr("val"))
                .map_or(*k == Kind::Line && g.flag("marker") == Some(true), |m| {
                    m != "none"
                });
            c.series.push(q)
        }
        let l = labels(g);
        if l.any() {
            c.labels = l
        }
    }
    if kind.round() {
        // Slices without their own colour follow the document theme.
        let n = c.len().min(5000);
        c.points.resize(n.max(c.points.len()), None);
        for (i, p) in c.points.iter_mut().enumerate() {
            *p = p.or_else(|| theme(&format!("accent{}", i % 6 + 1)))
        }
        for s in &mut c.series {
            s.color = None
        }
    }
    if let Some(g) = first.child("gapWidth").and_then(|g| g.num("val")) {
        c.gap = g.clamp(0., 500.) as u16
    }
    if let Some(g) = first.child("holeSize").and_then(|g| g.num("val")) {
        c.hole = g.clamp(10., 90.) as u8
    }
    c.title = title(chart);
    let auto = chart.flag("autoTitleDeleted") != Some(true) && chart.child("title").is_some();
    if c.title.is_empty() && auto && c.series.len() == 1 {
        c.title = c.series[0].name.clone()
    }
    if let Some(l) = chart.child("legend") {
        c.legend = match l.val("legendPos") {
            Some("b") => Legend::Bottom,
            Some("t") => Legend::Top,
            Some("l") => Legend::Left,
            _ => Legend::Right,
        }
    }
    Some(c)
}
fn v(name: &str, val: impl std::fmt::Display) -> Node {
    el(name).with("val", val)
}
fn solid(c: Color) -> Node {
    el("a:solidFill").nest(v("a:srgbClr", c.hex()))
}
fn text_title(s: &str, size: u32, bold: bool, vertical: bool) -> Node {
    let rtl = warraq_ui::text::first_strong(s).unwrap_or(false);
    let body = if vertical {
        el("a:bodyPr").with("rot", -5400000).with("vert", "horz")
    } else {
        el("a:bodyPr")
    };
    let b = bold as u8;
    let mut ppr = el("a:pPr").nest(el("a:defRPr").with("sz", size).with("b", b));
    if rtl {
        ppr.set("rtl", 1)
    }
    let run = el("a:r")
        .nest(
            el("a:rPr")
                .with("lang", if rtl { "ar-SA" } else { "en-US" })
                .with("sz", size)
                .with("b", b),
        )
        .nest(el("a:t").nest_text(s));
    el("c:title")
        .nest(
            el("c:tx").nest(
                el("c:rich")
                    .nest(body)
                    .nest(el("a:lstStyle"))
                    .nest(el("a:p").nest(ppr).nest(run)),
            ),
        )
        .nest(v("c:overlay", 0))
}
fn str_cache(name: &str, items: &[String]) -> Node {
    let mut n = el(name).nest(v("c:ptCount", items.len()));
    for (i, s) in items.iter().enumerate().filter(|x| !x.1.is_empty()) {
        n.push(
            el("c:pt")
                .with("idx", i)
                .nest(el("c:v").nest_text(s.as_str())),
        )
    }
    n
}
fn num_cache(name: &str, items: &[Option<f64>], format: &str) -> Node {
    let f = if format.is_empty() { "General" } else { format };
    let mut n = el(name)
        .nest(el("c:formatCode").nest_text(f))
        .nest(v("c:ptCount", items.len()));
    for (i, x) in items.iter().enumerate() {
        if let Some(x) = x {
            n.push(
                el("c:pt")
                    .with("idx", i)
                    .nest(el("c:v").nest_text(x.to_string())),
            )
        }
    }
    n
}
fn strings(f: &Option<String>, items: &[String]) -> Node {
    match f {
        Some(f) => el("c:strRef")
            .nest(el("c:f").nest_text(f.as_str()))
            .nest(str_cache("c:strCache", items)),
        None => str_cache("c:strLit", items),
    }
}
fn numbers(f: &Option<String>, items: &[Option<f64>], format: &str) -> Node {
    match f {
        Some(f) => el("c:numRef")
            .nest(el("c:f").nest_text(f.as_str()))
            .nest(num_cache("c:numCache", items, format)),
        None => num_cache("c:numLit", items, format),
    }
}
/// Everything except cell data, for deciding whether the source part can be reused.
fn shape(c: &Chart) -> Chart {
    let mut c = Chart {
        source: None,
        categories: vec![],
        ..c.clone()
    };
    c.categories_ref = c.categories_ref.map(|_| String::new());
    if c.kind.round() {
        // Theme colours were filled in per slice, so their count follows the data.
        while c.points.last().is_some_and(|p| p.is_none()) {
            c.points.pop();
        }
    }
    for s in &mut c.series {
        s.values.clear();
        s.x.clear();
        s.format.clear();
        for r in [&mut s.name_ref, &mut s.values_ref, &mut s.x_ref]
            .into_iter()
            .flatten()
        {
            r.clear()
        }
        if s.name_ref.is_some() {
            s.name.clear()
        }
    }
    c
}
fn replace(parent: &mut Node, names: &[&str], new: Node) {
    for k in &mut parent.children {
        if let Content::Node(n) = k {
            if names.contains(&n.local()) {
                *n = new;
                return;
            }
        }
    }
}
/// Updates cell data inside the original markup.
fn patch(c: &Chart, src: &Source) -> Option<Vec<u8>> {
    let old = &src.chart;
    if shape(c) != shape(old) || c.series.len() != old.series.len() {
        return None;
    }
    let same = c.categories == old.categories
        && c.categories_ref == old.categories_ref
        && c.series == old.series;
    if same {
        return Some(src.xml.clone().into_bytes());
    }
    let mut root = warraq_ooxml::parse(src.xml.as_bytes()).ok()?;
    let plot = root.child_mut("chart")?.child_mut("plotArea")?;
    const REFS: [&str; 5] = ["numRef", "strRef", "multiLvlStrRef", "numLit", "strLit"];
    let mut i = 0;
    for g in &mut plot.children {
        let Content::Node(g) = g else { continue };
        if kind_of(g).is_none() {
            continue;
        }
        for s in &mut g.children {
            let Content::Node(s) = s else { continue };
            if !s.is("ser") {
                continue;
            }
            let (Some(new), Some(was)) = (c.series.get(i), old.series.get(i)) else {
                return None;
            };
            i += 1;
            if (&new.name, &new.name_ref) != (&was.name, &was.name_ref) && new.name_ref.is_some() {
                if let Some(t) = s.child_mut("tx") {
                    replace(
                        t,
                        &REFS,
                        strings(&new.name_ref, std::slice::from_ref(&new.name)),
                    )
                }
            }
            if (&c.categories, &c.categories_ref) != (&old.categories, &old.categories_ref) {
                if let Some(t) = s.child_mut("cat") {
                    replace(t, &REFS, strings(&c.categories_ref, &c.categories))
                }
            }
            let key = if s.child("yVal").is_some() {
                "yVal"
            } else {
                "val"
            };
            if let Some(t) = s.child_mut(key) {
                replace(t, &REFS, numbers(&new.values_ref, &new.values, &new.format))
            }
            if new.x_ref.is_some() || !new.x.is_empty() {
                if let Some(t) = s.child_mut("xVal") {
                    replace(t, &REFS, numbers(&new.x_ref, &new.x, ""))
                }
            }
        }
    }
    Some(root.document())
}
/// Writes a complete chart part. An imported chart keeps its original markup when only its data
/// changed. After other edits the part is rebuilt and keeps the text defaults and embedded data.
pub fn write(c: &Chart) -> Vec<u8> {
    if let Some(v) = c.source.as_ref().and_then(|s| patch(c, s)) {
        return v;
    }
    build(c).document()
}
fn labels_xml(l: Labels, round: bool) -> Node {
    let b = |v: bool| v as u8;
    let mut n = el("c:dLbls");
    if round {
        n.push(v("c:dLblPos", "bestFit"))
    }
    n.nest(v("c:showLegendKey", 0))
        .nest(v("c:showVal", b(l.value)))
        .nest(v("c:showCatName", b(l.category)))
        .nest(v("c:showSerName", b(l.series)))
        .nest(v("c:showPercent", b(l.percent)))
        .nest(v("c:showBubbleSize", 0))
}
fn build(c: &Chart) -> Node {
    let old = c
        .source
        .as_ref()
        .and_then(|s| warraq_ooxml::parse(s.xml.as_bytes()).ok());
    let ser = |i: usize, k: Kind| {
        let s = &c.series[i];
        let color = c.series_color(i);
        let mut n = el("c:ser").nest(v("c:idx", i)).nest(v("c:order", i));
        if s.name_ref.is_some() {
            n.push(el("c:tx").nest(strings(&s.name_ref, std::slice::from_ref(&s.name))))
        } else if !s.name.is_empty() {
            n.push(el("c:tx").nest(el("c:v").nest_text(s.name.as_str())))
        }
        let line = || {
            el("a:ln")
                .with("w", 28575)
                .with("cap", "rnd")
                .nest(solid(color))
                .nest(el("a:round"))
        };
        match k {
            Kind::Line => n.push(el("c:spPr").nest(line())),
            Kind::Area => {
                let mut f = solid(color);
                if c.grouping == Grouping::Clustered {
                    f = el("a:solidFill")
                        .nest(v("a:srgbClr", color.hex()).nest(v("a:alpha", 22000)))
                }
                n.push(el("c:spPr").nest(f).nest(line()))
            }
            Kind::Scatter => {
                n.push(el("c:spPr").nest(el("a:ln").with("w", 19050).nest(el("a:noFill"))))
            }
            Kind::Column | Kind::Bar => {
                n.push(el("c:spPr").nest(solid(color)));
                n.push(v("c:invertIfNegative", 0))
            }
            _ => {}
        }
        if matches!(k, Kind::Line | Kind::Scatter) {
            if c.markers || k == Kind::Scatter {
                n.push(
                    el("c:marker")
                        .nest(v("c:symbol", "circle"))
                        .nest(v("c:size", 6))
                        .nest(el("c:spPr").nest(solid(color))),
                )
            } else {
                n.push(el("c:marker").nest(v("c:symbol", "none")))
            }
        }
        let count = if k.round() { c.len() } else { c.points.len() };
        for p in (0..count.min(5000)).filter(|_| k.round() || c.series.len() == 1) {
            if !k.round() && c.points[p].is_none() {
                continue;
            }
            let mut d = el("c:dPt").nest(v("c:idx", p));
            if matches!(k, Kind::Column | Kind::Bar) {
                d.push(v("c:invertIfNegative", 0))
            }
            d.push(v("c:bubble3D", 0));
            let mut sp = el("c:spPr").nest(solid(c.point_color(p)));
            if k.round() {
                sp.push(el("a:ln").with("w", 19050).nest(solid(Color::WHITE)))
            }
            n.push(d.nest(sp))
        }
        let l = if k.round() && !c.labels.any() {
            Labels {
                percent: true,
                ..Default::default()
            }
        } else {
            c.labels
        };
        if l.any() {
            n.push(labels_xml(l, k == Kind::Pie))
        }
        if k == Kind::Scatter {
            if !s.x.is_empty() || s.x_ref.is_some() {
                n.push(el("c:xVal").nest(numbers(&s.x_ref, &s.x, "")))
            }
            n.push(el("c:yVal").nest(numbers(&s.values_ref, &s.values, &s.format)));
            n.push(v("c:smooth", 0))
        } else {
            if !c.categories.is_empty() || c.categories_ref.is_some() {
                n.push(el("c:cat").nest(strings(&c.categories_ref, &c.categories)))
            }
            n.push(el("c:val").nest(numbers(&s.values_ref, &s.values, &s.format)));
            if k == Kind::Line {
                n.push(v("c:smooth", c.smooth as u8))
            }
        }
        n
    };
    let mut plot = el("c:plotArea").nest(el("c:layout"));
    let mixed = matches!(c.kind, Kind::Column | Kind::Line | Kind::Area);
    let kind = |i: usize| match c.series[i].kind {
        Some(k @ (Kind::Column | Kind::Line | Kind::Area)) if mixed => k,
        _ => c.kind,
    };
    let second = |i: usize| mixed && c.series[i].secondary;
    let any_first = (0..c.series.len()).any(|i| !second(i));
    let mut groups: Vec<(Kind, bool)> = vec![(c.kind, false)];
    for i in 0..c.series.len() {
        let g = (kind(i), second(i) && any_first);
        if !groups.contains(&g) {
            groups.push(g)
        }
    }
    let used2 = groups.iter().any(|g| g.1);
    for (gi, g) in groups.iter().enumerate() {
        let members: Vec<usize> = (0..c.series.len())
            .filter(|i| (kind(*i), second(*i) && any_first) == *g)
            .collect();
        if members.is_empty() && gi > 0 {
            continue;
        }
        let mut n = el(match g.0 {
            Kind::Column | Kind::Bar => "c:barChart",
            Kind::Line => "c:lineChart",
            Kind::Area => "c:areaChart",
            Kind::Pie => "c:pieChart",
            Kind::Doughnut => "c:doughnutChart",
            Kind::Scatter => "c:scatterChart",
        });
        let bars = matches!(g.0, Kind::Column | Kind::Bar);
        if bars {
            n.push(v("c:barDir", if g.0 == Kind::Bar { "bar" } else { "col" }))
        }
        if g.0 == Kind::Scatter {
            n.push(v("c:scatterStyle", "lineMarker"))
        } else if !g.0.round() {
            n.push(v(
                "c:grouping",
                match c.grouping {
                    Grouping::Stacked => "stacked",
                    Grouping::Percent => "percentStacked",
                    Grouping::Clustered if bars => "clustered",
                    Grouping::Clustered => "standard",
                },
            ))
        }
        n.push(v("c:varyColors", g.0.round() as u8));
        for i in members {
            n.push(ser(i, g.0))
        }
        match g.0 {
            Kind::Column | Kind::Bar => {
                n.push(v("c:gapWidth", c.gap));
                if c.grouping != Grouping::Clustered {
                    n.push(v("c:overlap", 100))
                }
            }
            Kind::Line => n.push(v("c:marker", 1)),
            Kind::Pie => n.push(v("c:firstSliceAng", 0)),
            Kind::Doughnut => {
                n.push(v("c:firstSliceAng", 0));
                n.push(v("c:holeSize", c.hole))
            }
            _ => {}
        }
        if !g.0.round() {
            let ids = if g.1 {
                [333333, 444444]
            } else {
                [111111, 222222]
            };
            for id in ids {
                n.push(v("c:axId", id))
            }
        }
        plot.push(n)
    }
    if !c.kind.round() {
        let bar = c.kind == Kind::Bar;
        let scatter = c.kind == Kind::Scatter;
        let mut axis =
            |a: &Axis, value: bool, extra: bool| {
                let cat = !value && !scatter;
                let (id, cross) = match (value, extra) {
                    (false, false) => (111111, 222222),
                    (true, false) => (222222, 111111),
                    (false, true) => (333333, 444444),
                    (true, true) => (444444, 333333),
                };
                let reversed = if value {
                    bar && c.rtl
                } else if bar {
                    c.top_down
                } else {
                    c.rtl
                };
                let mut sc = el("c:scaling").nest(v(
                    "c:orientation",
                    if reversed { "maxMin" } else { "minMax" },
                ));
                if let Some(m) = a.max.filter(|_| !cat) {
                    sc.push(v("c:max", m))
                }
                if let Some(m) = a.min.filter(|_| !cat) {
                    sc.push(v("c:min", m))
                }
                let pos = match (value != bar, extra != c.rtl) {
                    (true, false) => "l",
                    (true, true) => "r",
                    _ => "b",
                };
                let mut n = el(if cat { "c:catAx" } else { "c:valAx" })
                    .nest(v("c:axId", id))
                    .nest(sc)
                    .nest(v("c:delete", (a.hidden || (extra && !value)) as u8))
                    .nest(v("c:axPos", pos));
                if a.grid && !extra {
                    n.push(el("c:majorGridlines").nest(
                        el("c:spPr").nest(el("a:ln").with("w", 9525).nest(solid(rgb(0xDEDAD0)))),
                    ))
                }
                if !a.title.is_empty() {
                    n.push(text_title(&a.title, 1000, false, value != bar))
                }
                let f = if a.format.is_empty() {
                    "General"
                } else {
                    &a.format
                };
                n.push(
                    el("c:numFmt")
                        .with("formatCode", f)
                        .with("sourceLinked", a.format.is_empty() as u8),
                );
                n.push(v("c:majorTickMark", "none"));
                n.push(v("c:minorTickMark", "none"));
                n.push(v("c:tickLblPos", "nextTo"));
                n.push(el("c:spPr").nest(el("a:ln").with("w", 9525).nest(solid(rgb(0x928D81)))));
                n.push(v("c:crossAx", cross));
                // With the first bar at the top, crossing at the far end keeps the values at the bottom.
                let far = value && (extra || (bar && c.top_down));
                n.push(v("c:crosses", if far { "max" } else { "autoZero" }));
                if cat {
                    n.push(v("c:auto", 1));
                    n.push(v("c:lblAlgn", "ctr"));
                    n.push(v("c:lblOffset", 100));
                    n.push(v("c:noMultiLvlLbl", 0))
                } else {
                    n.push(v(
                        "c:crossBetween",
                        if scatter { "midCat" } else { "between" },
                    ));
                    if let Some(m) = a.major {
                        n.push(v("c:majorUnit", m))
                    }
                }
                plot.push(n)
            };
        axis(&c.x, false, false);
        axis(&c.y, true, false);
        if used2 {
            axis(&Axis::default(), false, true);
            axis(&c.y2, true, true)
        }
    }
    let mut chart = el("c:chart");
    if !c.title.is_empty() {
        chart.push(text_title(&c.title, 1400, true, false))
    }
    chart.push(v("c:autoTitleDeleted", c.title.is_empty() as u8));
    chart.push(plot);
    let pos = match c.legend {
        Legend::None => "",
        Legend::Top => "t",
        Legend::Bottom => "b",
        Legend::Left => "l",
        Legend::Right => "r",
    };
    if !pos.is_empty() {
        chart.push(
            el("c:legend")
                .nest(v("c:legendPos", pos))
                .nest(v("c:overlay", 0)),
        )
    }
    chart.push(v("c:plotVisOnly", 1));
    chart.push(v("c:dispBlanksAs", "gap"));
    let mut root = el("c:chartSpace")
        .with("xmlns:c", C)
        .with("xmlns:a", A)
        .with("xmlns:r", R)
        .nest(v("c:roundedCorners", 0));
    let keep = |k: &str| -> Option<Node> {
        let o = old.as_ref()?;
        let n = o.child(k)?;
        // Only reuse markup written with the usual prefixes, so names stay bound.
        (o.attr("xmlns:c") == Some(C) && o.attr("xmlns:a") == Some(A) && n.name.starts_with("c:"))
            .then(|| n.clone())
    };
    if let Some(n) = keep("clrMapOvr") {
        root.push(n)
    }
    root.push(chart);
    for k in ["spPr", "txPr", "externalData"] {
        if let Some(n) = keep(k) {
            root.push(n)
        }
    }
    root
}
fn column(mut c: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            return s;
        }
        c = c / 26 - 1
    }
}
impl Chart {
    /// Points every reference at the cells [`workbook`] writes.
    pub fn link(&mut self) {
        let n = self.len().max(1) + 1;
        let scatter = self.kind == Kind::Scatter;
        self.categories_ref = (!scatter).then(|| format!("Sheet1!$A$2:$A${n}"));
        for (i, s) in self.series.iter_mut().enumerate() {
            let c = column(if scatter { i * 2 + 1 } else { i + 1 });
            s.name_ref = Some(format!("Sheet1!${c}$1"));
            s.values_ref = Some(format!("Sheet1!${c}$2:${c}${n}"));
            s.x_ref = scatter.then(|| {
                let x = column(i * 2);
                format!("Sheet1!${x}$2:${x}${n}")
            })
        }
    }
}
/// A one-sheet `.xlsx` holding the chart data: categories in column A, one series per column.
/// Scatter charts use a pair of columns per series.
pub fn workbook(c: &Chart) -> Result<Vec<u8>, String> {
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
    const DOC: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let scatter = c.kind == Kind::Scatter;
    let text = |r: usize, col: usize, s: &str| {
        el("c")
            .with("r", format!("{}{}", column(col), r + 1))
            .with("t", "inlineStr")
            .nest(el("is").nest(el("t").with("xml:space", "preserve").nest_text(s)))
    };
    let num = |r: usize, col: usize, v: f64| {
        el("c")
            .with("r", format!("{}{}", column(col), r + 1))
            .nest(el("v").nest_text(v.to_string()))
    };
    let mut data = el("sheetData");
    for r in 0..=c.len() {
        let mut row = el("row").with("r", r + 1);
        if r > 0 && !scatter {
            row.push(text(r, 0, &c.category(r - 1)))
        }
        for (i, s) in c.series.iter().enumerate() {
            let at = if scatter { i * 2 + 1 } else { i + 1 };
            if r == 0 {
                if scatter {
                    row.push(text(0, at - 1, "X"))
                }
                row.push(text(0, at, &s.name));
                continue;
            }
            if let (true, Some(Some(x))) = (scatter, s.x.get(r - 1)) {
                row.push(num(r, at - 1, *x))
            }
            if let Some(Some(x)) = s.values.get(r - 1) {
                row.push(num(r, at, *x))
            }
        }
        data.push(row)
    }
    let rel = |id: &str, kind: &str, target: &str| {
        el("Relationships")
            .with("xmlns", format!("{PKG}/relationships"))
            .nest(
                el("Relationship")
                    .with("Id", id)
                    .with("Type", format!("{R}/{kind}"))
                    .with("Target", target),
            )
    };
    let over = |p: &str, t: &str| {
        el("Override")
            .with("PartName", p)
            .with("ContentType", format!("{DOC}.{t}+xml"))
    };
    let mut p = Package::default();
    p.set(
        "[Content_Types].xml",
        el("Types")
            .with("xmlns", format!("{PKG}/content-types"))
            .nest(el("Default").with("Extension", "rels").with(
                "ContentType",
                "application/vnd.openxmlformats-package.relationships+xml",
            ))
            .nest(
                el("Default")
                    .with("Extension", "xml")
                    .with("ContentType", "application/xml"),
            )
            .nest(over("/xl/workbook.xml", "sheet.main"))
            .nest(over("/xl/worksheets/sheet1.xml", "worksheet"))
            .document(),
    );
    p.set(
        "_rels/.rels",
        rel("rId1", "officeDocument", "xl/workbook.xml").document(),
    );
    p.set(
        "xl/_rels/workbook.xml.rels",
        rel("rId1", "worksheet", "worksheets/sheet1.xml").document(),
    );
    p.set(
        "xl/workbook.xml",
        el("workbook")
            .with("xmlns", MAIN)
            .with("xmlns:r", R)
            .nest(
                el("sheets").nest(
                    el("sheet")
                        .with("name", "Sheet1")
                        .with("sheetId", 1)
                        .with("r:id", "rId1"),
                ),
            )
            .document(),
    );
    p.set(
        "xl/worksheets/sheet1.xml",
        el("worksheet").with("xmlns", MAIN).nest(data).document(),
    );
    p.write()
}
