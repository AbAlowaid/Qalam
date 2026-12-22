//! Chart model, rendering and DrawingML chart XML shared by Daftar and Minbar.
//!
//! Paint with [`Plan::new`] and [`Plan::paint`], or [`render`] when the geometry is not reused.
//! Read and write `chartN.xml` with [`read`] and [`write`]. [`workbook`] builds the small `.xlsx`
//! that PowerPoint embeds next to a chart so its data stays editable.
pub mod date;
pub mod numfmt;
mod render;
mod xml;
pub use render::{render, Hit, Look, Plan};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use warraq_ui::theme::{rgb, Color};
pub use xml::{read, workbook, write};

pub const PALETTE: [u32; 8] = [
    0x2F7D5B, 0xD9822B, 0x3F6FB5, 0xB3445A, 0x7A5CA8, 0x2E9CA6, 0xC2A02E, 0x6B7A3A,
];
pub fn palette(i: usize) -> Color {
    rgb(PALETTE[i % PALETTE.len()])
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
}
impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Column,
        Kind::Bar,
        Kind::Line,
        Kind::Area,
        Kind::Pie,
        Kind::Doughnut,
        Kind::Scatter,
    ];
    pub fn name(self, ar: bool) -> &'static str {
        match (self, ar) {
            (Kind::Column, false) => "Column",
            (Kind::Bar, false) => "Bar",
            (Kind::Line, false) => "Line",
            (Kind::Area, false) => "Area",
            (Kind::Pie, false) => "Pie",
            (Kind::Doughnut, false) => "Doughnut",
            (Kind::Scatter, false) => "Scatter",
            (Kind::Column, true) => "أعمدة",
            (Kind::Bar, true) => "أشرطة",
            (Kind::Line, true) => "خطي",
            (Kind::Area, true) => "مساحي",
            (Kind::Pie, true) => "دائري",
            (Kind::Doughnut, true) => "حلقي",
            (Kind::Scatter, true) => "مبعثر",
        }
    }
    /// Icon in the shared set.
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Column => "chart",
            Kind::Bar => "barH",
            Kind::Line => "chartLine",
            Kind::Area => "area",
            Kind::Pie => "chartPie",
            Kind::Doughnut => "donut",
            Kind::Scatter => "scatter",
        }
    }
    pub fn round(self) -> bool {
        matches!(self, Kind::Pie | Kind::Doughnut)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grouping {
    #[default]
    Clustered,
    Stacked,
    Percent,
}
/// Physical sides, as in Office files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Legend {
    None,
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Labels {
    pub value: bool,
    pub percent: bool,
    pub category: bool,
    pub series: bool,
}
impl Labels {
    pub fn any(&self) -> bool {
        self.value || self.percent || self.category || self.series
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    pub name: String,
    /// Formula of the name cell, for example `Sheet1!$B$1`.
    pub name_ref: Option<String>,
    pub values: Vec<Option<f64>>,
    pub values_ref: Option<String>,
    /// Horizontal positions of scatter points.
    pub x: Vec<Option<f64>>,
    pub x_ref: Option<String>,
    pub color: Option<Color>,
    /// Draws this series as a line, column or area inside a chart of another kind.
    pub kind: Option<Kind>,
    pub secondary: bool,
    /// Number format of the source cells.
    pub format: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Axis {
    pub title: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub major: Option<f64>,
    pub grid: bool,
    pub hidden: bool,
    /// Number format, empty to follow the data.
    pub format: String,
}
/// An imported chart part and the chart it described.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub xml: String,
    pub chart: Chart,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chart {
    pub kind: Kind,
    pub grouping: Grouping,
    pub title: String,
    pub series: Vec<Series>,
    pub categories: Vec<String>,
    pub categories_ref: Option<String>,
    pub legend: Legend,
    /// Categories, or the horizontal values of a scatter chart.
    pub x: Axis,
    /// Values.
    pub y: Axis,
    pub y2: Axis,
    pub labels: Labels,
    pub smooth: bool,
    pub markers: bool,
    /// Mirrors the horizontal axis and the legend order.
    pub rtl: bool,
    /// Bar charts: the first category is at the top.
    pub top_down: bool,
    /// Colours of pie slices or single points, by index.
    pub points: Vec<Option<Color>>,
    /// Space between categories in percent of a bar width.
    pub gap: u16,
    /// Doughnut hole in percent of the radius.
    pub hole: u8,
    /// The chart part this came from. [`write`] reuses it when only the data changed.
    pub source: Option<Arc<Source>>,
}
impl Default for Chart {
    fn default() -> Self {
        Chart {
            kind: Kind::Column,
            grouping: Grouping::Clustered,
            title: String::new(),
            series: vec![],
            categories: vec![],
            categories_ref: None,
            legend: Legend::Bottom,
            x: Axis::default(),
            y: Axis {
                grid: true,
                ..Axis::default()
            },
            y2: Axis::default(),
            labels: Labels::default(),
            smooth: false,
            markers: true,
            rtl: false,
            top_down: true,
            points: vec![],
            gap: 60,
            hole: 58,
            source: None,
        }
    }
}
impl Chart {
    /// Three quarters of two products, for a chart inserted without data.
    pub fn sample(kind: Kind, ar: bool) -> Chart {
        let s = |i: usize, v: &[f64]| Series {
            name: if ar {
                format!("سلسلة {}", i + 1)
            } else {
                format!("Series {}", i + 1)
            },
            values: v.iter().map(|v| Some(*v)).collect(),
            x: if kind == Kind::Scatter {
                [1., 2.5, 3.5, 4.5].map(Some).to_vec()
            } else {
                vec![]
            },
            ..Default::default()
        };
        let mut series = vec![s(0, &[4.3, 2.5, 3.5, 4.5]), s(1, &[2.4, 4.4, 1.8, 2.8])];
        if kind.round() {
            series.truncate(1)
        }
        Chart {
            kind,
            categories: (1..5)
                .map(|i| {
                    if ar {
                        format!("فئة {i}")
                    } else {
                        format!("Category {i}")
                    }
                })
                .collect(),
            series,
            rtl: ar,
            ..Default::default()
        }
    }
    pub fn len(&self) -> usize {
        self.series
            .iter()
            .map(|s| s.values.len())
            .chain([self.categories.len()])
            .max()
            .unwrap_or(0)
    }
    pub fn is_empty(&self) -> bool {
        self.series
            .iter()
            .all(|s| s.values.iter().all(Option::is_none))
    }
    pub fn series_color(&self, i: usize) -> Color {
        self.series
            .get(i)
            .and_then(|s| s.color)
            .unwrap_or_else(|| palette(i))
    }
    pub fn point_color(&self, i: usize) -> Color {
        self.points
            .get(i)
            .copied()
            .flatten()
            .unwrap_or_else(|| palette(i))
    }
    pub fn series_name(&self, i: usize, ar: bool) -> String {
        match self.series.get(i).map(|s| s.name.as_str()) {
            Some(n) if !n.is_empty() => n.into(),
            _ if ar => format!("سلسلة {}", i + 1),
            _ => format!("Series {}", i + 1),
        }
    }
    pub fn category(&self, i: usize) -> String {
        self.categories
            .get(i)
            .cloned()
            .unwrap_or_else(|| (i + 1).to_string())
    }
}
#[cfg(test)]
mod tests;
