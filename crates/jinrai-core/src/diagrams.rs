use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result, anyhow};
use resvg::{tiny_skia, usvg};

use crate::tables::{TableSheet, format_number_compact};

/// Theme-aware color palette for pure-Rust SVG diagrams and charts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramPalette {
    pub bg: String,
    pub surface: String,
    pub fg: String,
    pub muted: String,
    pub border: String,
    pub accent: String,
    pub series: [String; 6],
}

impl DiagramPalette {
    pub fn dark_default() -> Self {
        Self {
            bg: "#1e1f24".into(),
            surface: "#282a32".into(),
            fg: "#e6e8ef".into(),
            muted: "#9aa0b2".into(),
            border: "#3e4252".into(),
            accent: "#56b6c2".into(),
            series: [
                "#56b6c2".into(),
                "#e5c07b".into(),
                "#98c379".into(),
                "#c678dd".into(),
                "#e06c75".into(),
                "#61afef".into(),
            ],
        }
    }

    pub fn light_print() -> Self {
        Self {
            bg: "#ffffff".into(),
            surface: "#f5f7fa".into(),
            fg: "#1a202c".into(),
            muted: "#5a6577".into(),
            border: "#cbd5e1".into(),
            accent: "#0f766e".into(),
            series: [
                "#0f766e".into(),
                "#2563eb".into(),
                "#d97706".into(),
                "#7c3aed".into(),
                "#dc2626".into(),
                "#059669".into(),
            ],
        }
    }

    pub fn fingerprint(&self) -> u64 {
        let mut h = 14695981039346656037u64;
        for s in [
            self.bg.as_str(),
            self.surface.as_str(),
            self.fg.as_str(),
            self.muted.as_str(),
            self.border.as_str(),
            self.accent.as_str(),
        ] {
            for b in s.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(1099511628211);
            }
        }
        h
    }
}

#[derive(Debug, Clone)]
pub struct RenderedSvg {
    pub svg: String,
    pub width: f32,
    pub height: f32,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    Bar,
    Line,
    Area,
    Pie,
    Scatter,
}

impl ChartKind {
    pub const ALL: &'static [ChartKind] = &[
        ChartKind::Bar,
        ChartKind::Line,
        ChartKind::Area,
        ChartKind::Pie,
        ChartKind::Scatter,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bar => "Bar",
            Self::Line => "Line",
            Self::Area => "Area",
            Self::Pie => "Pie",
            Self::Scatter => "Scatter",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bar" | "bars" | "col" | "column" => Some(Self::Bar),
            "line" | "lines" => Some(Self::Line),
            "area" | "areas" => Some(Self::Area),
            "pie" | "donut" => Some(Self::Pie),
            "scatter" | "xy" | "points" => Some(Self::Scatter),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChartPoint {
    pub label: String,
    pub x_num: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct ChartDataset {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub points: Vec<ChartPoint>,
    pub x_is_numeric: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartCommandSpec {
    pub kind: ChartKind,
    pub x_col: Option<String>,
    pub y_col: Option<String>,
}

/// Parses `/chart [bar|line|area|pie|scatter] [x_col] [y_col]`.
pub fn parse_chart_command(raw: &str) -> ChartCommandSpec {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    let mut idx = 0;
    let kind = parts
        .first()
        .and_then(|t| ChartKind::parse(t))
        .map(|k| {
            idx = 1;
            k
        })
        .unwrap_or(ChartKind::Bar);
    let x_col = parts.get(idx).map(|s| s.to_string());
    let y_col = parts.get(idx + 1).map(|s| s.to_string());
    ChartCommandSpec { kind, x_col, y_col }
}

/// Picks sensible default `(x_col_idx, y_col_idx)` for a sheet.
pub fn default_chart_columns(sheet: &TableSheet) -> (usize, usize) {
    if sheet.columns.is_empty() {
        return (0, 0);
    }
    let first_text = sheet
        .columns
        .iter()
        .find(|c| c.avg.is_none() && c.non_empty > 0)
        .map(|c| c.index);
    let numeric_cols: Vec<usize> = sheet
        .columns
        .iter()
        .filter(|c| c.avg.is_some())
        .map(|c| c.index)
        .collect();

    if let Some(x) = first_text {
        let y = numeric_cols
            .iter()
            .copied()
            .find(|&i| i != x)
            .unwrap_or_else(|| if x == 0 && sheet.columns.len() > 1 { 1 } else { 0 });
        (x, y)
    } else if numeric_cols.len() >= 2 {
        (numeric_cols[0], numeric_cols[1])
    } else if numeric_cols.len() == 1 {
        let y = numeric_cols[0];
        let x = if y == 0 && sheet.columns.len() > 1 { 1 } else { 0 };
        (x, y)
    } else {
        (0, usize::from(sheet.columns.len() > 1))
    }
}

/// Builds a clean `ChartDataset` from a `TableSheet` over the active `row_indices` (respecting
/// non-destructive filter & sort!).
pub fn build_chart_dataset_from_sheet(
    sheet: &TableSheet,
    row_indices: &[usize],
    kind: ChartKind,
    x_col: usize,
    y_col: usize,
) -> Option<ChartDataset> {
    if sheet.columns.is_empty() || x_col >= sheet.columns.len() || y_col >= sheet.columns.len() {
        return None;
    }
    let x_label = sheet.columns[x_col].header.clone();
    let y_label = sheet.columns[y_col].header.clone();
    let mut points = Vec::new();
    let mut numeric_x_count = 0usize;

    for (pos, &ri) in row_indices.iter().enumerate() {
        let Some(row) = sheet.rows.get(ri) else {
            continue;
        };
        let Some(y_val) = row.get(y_col).and_then(|c| c.as_number()) else {
            continue;
        };
        if !y_val.is_finite() {
            continue;
        }
        let x_cell = row.get(x_col);
        let raw_lbl = x_cell
            .map(|c| c.display())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("#{}", ri + 1));
        let x_num = if let Some(n) = x_cell.and_then(|c| c.as_number()) {
            numeric_x_count += 1;
            n
        } else {
            pos as f64
        };
        points.push(ChartPoint {
            label: truncate_label(&raw_lbl, 22),
            x_num,
            y: y_val,
        });
    }

    if points.is_empty() {
        return None;
    }

    // For pie charts, roll up small tail slices into "Other" if > 10 slices
    if kind == ChartKind::Pie {
        points.retain(|p| p.y > 0.0);
        if points.is_empty() {
            return None;
        }
        if points.len() > 10 {
            points.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
            let other_sum: f64 = points[9..].iter().map(|p| p.y).sum();
            points.truncate(9);
            if other_sum > 0.0 {
                points.push(ChartPoint {
                    label: "Other".into(),
                    x_num: 9.0,
                    y: other_sum,
                });
            }
        }
    } else if points.len() > 64 {
        points.truncate(64);
    }

    let x_is_numeric = numeric_x_count * 2 >= points.len();
    let title = format!("{} — {} by {}", sheet.name, y_label, x_label);
    Some(ChartDataset {
        title,
        x_label,
        y_label,
        points,
        x_is_numeric,
    })
}

/// Renders a `ChartDataset` into a crisp, theme-aware SVG (used for Scatter preview, Results
/// `/chart`, HTML export inline `<svg>`, and PDF export 2× PNG).
pub fn render_chart_to_svg(
    dataset: &ChartDataset,
    kind: ChartKind,
    palette: &DiagramPalette,
) -> RenderedSvg {
    if kind == ChartKind::Pie {
        let items: Vec<(String, f64)> = dataset
            .points
            .iter()
            .map(|p| (p.label.clone(), p.y.max(0.0)))
            .collect();
        return render_pie_svg(&dataset.title, &items, palette);
    }

    let width = 720.0f32;
    let height = 380.0f32;
    let pad_l = 66.0f32;
    let pad_r = 28.0f32;
    let pad_t = 48.0f32;
    let pad_b = 64.0f32;
    let plot_w = width - pad_l - pad_r;
    let plot_h = height - pad_t - pad_b;

    let mut min_y = dataset
        .points
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min);
    let mut max_y = dataset
        .points
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    if kind != ChartKind::Scatter {
        min_y = min_y.min(0.0);
    }
    if (max_y - min_y).abs() < 1e-9 {
        max_y = min_y + 1.0;
    }
    let y_pad = (max_y - min_y) * 0.08;
    if kind == ChartKind::Scatter {
        min_y -= y_pad;
    }
    max_y += y_pad;

    let map_y = |v: f64| -> f32 {
        let ratio = ((v - min_y) / (max_y - min_y)).clamp(0.0, 1.0) as f32;
        pad_t + plot_h * (1.0 - ratio)
    };

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"##
    );
    let _ = write!(
        svg,
        r##"<rect x="0" y="0" width="{width}" height="{height}" rx="10" fill="{bg}" stroke="{border}" stroke-width="1"/>"##,
        bg = palette.bg,
        border = palette.border
    );
    let _ = write!(
        svg,
        r##"<text x="{pad_l}" y="28" fill="{fg}" font-family="sans-serif" font-size="14" font-weight="600">{title}</text>"##,
        fg = palette.fg,
        title = escape_xml(&dataset.title)
    );

    // Y gridlines + ticks
    let ticks = 5usize;
    for t in 0..=ticks {
        let frac = t as f64 / ticks as f64;
        let val = min_y + (max_y - min_y) * frac;
        let y = map_y(val);
        let _ = write!(
            svg,
            r##"<line x1="{pad_l}" y1="{y:.1}" x2="{x2:.1}" y2="{y:.1}" stroke="{border}" stroke-dasharray="3,3" stroke-width="1"/>"##,
            x2 = pad_l + plot_w,
            border = palette.border
        );
        let _ = write!(
            svg,
            r##"<text x="{tx:.1}" y="{ty:.1}" text-anchor="end" fill="{muted}" font-family="sans-serif" font-size="11">{lbl}</text>"##,
            tx = pad_l - 8.0,
            ty = y + 4.0,
            muted = palette.muted,
            lbl = escape_xml(&format_number_compact(val))
        );
    }

    // Axes
    let axis_y = pad_t + plot_h;
    let _ = write!(
        svg,
        r##"<line x1="{pad_l}" y1="{pad_t}" x2="{pad_l}" y2="{axis_y}" stroke="{border}" stroke-width="1.2"/>"##,
        border = palette.border
    );
    let _ = write!(
        svg,
        r##"<line x1="{pad_l}" y1="{axis_y}" x2="{x2}" y2="{axis_y}" stroke="{border}" stroke-width="1.2"/>"##,
        x2 = pad_l + plot_w,
        border = palette.border
    );

    let n = dataset.points.len();
    let accent = &palette.series[0];
    match kind {
        ChartKind::Bar => {
            let slot_w = plot_w / n.max(1) as f32;
            let bar_w = (slot_w * 0.64).clamp(6.0, 52.0);
            let zero_y = map_y(0.0);
            let label_step = (n / 10).max(1);
            for (i, pt) in dataset.points.iter().enumerate() {
                let cx = pad_l + slot_w * (i as f32 + 0.5);
                let py = map_y(pt.y);
                let top = py.min(zero_y);
                let h = (py - zero_y).abs().max(2.0);
                let col = &palette.series[i % palette.series.len()];
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{top:.1}" width="{bar_w:.1}" height="{h:.1}" rx="3" fill="{col}"/>"##,
                    x = cx - bar_w * 0.5
                );
                if n <= 12 {
                    let _ = write!(
                        svg,
                        r##"<text x="{cx:.1}" y="{ly:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="10">{val}</text>"##,
                        ly = (top - 5.0).max(pad_t + 8.0),
                        fg = palette.fg,
                        val = escape_xml(&format_number_compact(pt.y))
                    );
                }
                if i % label_step == 0 {
                    let _ = write!(
                        svg,
                        r##"<text x="{cx:.1}" y="{ly:.1}" text-anchor="middle" fill="{muted}" font-family="sans-serif" font-size="10">{lbl}</text>"##,
                        ly = axis_y + 18.0,
                        muted = palette.muted,
                        lbl = escape_xml(&truncate_label(&pt.label, 12))
                    );
                }
            }
        }
        ChartKind::Line | ChartKind::Area => {
            let step_x = if n > 1 { plot_w / (n - 1) as f32 } else { 0.0 };
            let mut coords: Vec<(f32, f32)> = Vec::with_capacity(n);
            for (i, pt) in dataset.points.iter().enumerate() {
                let x = if n > 1 {
                    pad_l + step_x * i as f32
                } else {
                    pad_l + plot_w * 0.5
                };
                coords.push((x, map_y(pt.y)));
            }
            if kind == ChartKind::Area && coords.len() >= 2 {
                let mut area_d = format!("M {:.1} {:.1}", coords[0].0, axis_y);
                for &(x, y) in &coords {
                    let _ = write!(area_d, " L {x:.1} {y:.1}");
                }
                let _ = write!(area_d, " L {:.1} {:.1} Z", coords.last().unwrap().0, axis_y);
                let _ = write!(
                    svg,
                    r##"<path d="{area_d}" fill="{accent}" fill-opacity="0.22"/>"##
                );
            }
            if coords.len() >= 2 {
                let mut d = format!("M {:.1} {:.1}", coords[0].0, coords[0].1);
                for &(x, y) in &coords[1..] {
                    let _ = write!(d, " L {x:.1} {y:.1}");
                }
                let _ = write!(
                    svg,
                    r##"<path d="{d}" fill="none" stroke="{accent}" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round"/>"##
                );
            }
            let label_step = (n / 10).max(1);
            for (i, (&(x, y), pt)) in coords.iter().zip(dataset.points.iter()).enumerate() {
                let _ = write!(
                    svg,
                    r##"<circle cx="{x:.1}" cy="{y:.1}" r="3.8" fill="{bg}" stroke="{accent}" stroke-width="2"/>"##,
                    bg = palette.bg
                );
                if i % label_step == 0 || i + 1 == n {
                    let _ = write!(
                        svg,
                        r##"<text x="{x:.1}" y="{ly:.1}" text-anchor="middle" fill="{muted}" font-family="sans-serif" font-size="10">{lbl}</text>"##,
                        ly = axis_y + 18.0,
                        muted = palette.muted,
                        lbl = escape_xml(&truncate_label(&pt.label, 12))
                    );
                }
            }
        }
        ChartKind::Scatter => {
            let mut min_x = dataset
                .points
                .iter()
                .map(|p| p.x_num)
                .fold(f64::INFINITY, f64::min);
            let mut max_x = dataset
                .points
                .iter()
                .map(|p| p.x_num)
                .fold(f64::NEG_INFINITY, f64::max);
            if (max_x - min_x).abs() < 1e-9 {
                max_x = min_x + 1.0;
            }
            let x_pad = (max_x - min_x) * 0.06;
            min_x -= x_pad;
            max_x += x_pad;

            for t in 0..=4 {
                let frac = t as f64 / 4.0;
                let vx = min_x + (max_x - min_x) * frac;
                let x = pad_l + plot_w * frac as f32;
                let _ = write!(
                    svg,
                    r##"<line x1="{x:.1}" y1="{pad_t}" x2="{x:.1}" y2="{axis_y}" stroke="{border}" stroke-dasharray="3,3" stroke-width="1"/>"##,
                    border = palette.border
                );
                let _ = write!(
                    svg,
                    r##"<text x="{x:.1}" y="{ly:.1}" text-anchor="middle" fill="{muted}" font-family="sans-serif" font-size="10">{lbl}</text>"##,
                    ly = axis_y + 18.0,
                    muted = palette.muted,
                    lbl = escape_xml(&format_number_compact(vx))
                );
            }
            for (i, pt) in dataset.points.iter().enumerate() {
                let rx = ((pt.x_num - min_x) / (max_x - min_x)).clamp(0.0, 1.0) as f32;
                let cx = pad_l + plot_w * rx;
                let cy = map_y(pt.y);
                let col = &palette.series[i % palette.series.len()];
                let _ = write!(
                    svg,
                    r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="5.0" fill="{col}" fill-opacity="0.82" stroke="{bg}" stroke-width="1.2"/>"##,
                    bg = palette.bg
                );
            }
        }
        ChartKind::Pie => unreachable!(),
    }

    // Axis titles
    let _ = write!(
        svg,
        r##"<text x="{cx:.1}" y="{y:.1}" text-anchor="middle" fill="{muted}" font-family="sans-serif" font-size="11">{lbl}</text>"##,
        cx = pad_l + plot_w * 0.5,
        y = height - 14.0,
        muted = palette.muted,
        lbl = escape_xml(&dataset.x_label)
    );
    svg.push_str("</svg>");
    RenderedSvg {
        svg,
        width,
        height,
        title: dataset.title.clone(),
    }
}

/// Renders a declarative ```` ```chart ```` fenced block (either JSON or simple `key: value` lines)
/// into a themed SVG.
pub fn render_chart_fence_to_svg(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        let kind = v
            .get("type")
            .and_then(|t| t.as_str())
            .and_then(ChartKind::parse)
            .unwrap_or(ChartKind::Bar);
        let title = v
            .get("title")
            .and_then(|t| t.as_str())
            .unwrap_or("Chart")
            .to_string();
        let x_label = v
            .get("x_label")
            .or_else(|| v.get("x"))
            .and_then(|t| t.as_str())
            .unwrap_or("Category")
            .to_string();
        let y_label = v
            .get("y_label")
            .or_else(|| v.get("y"))
            .and_then(|t| t.as_str())
            .unwrap_or("Value")
            .to_string();
        let arr = v.get("data").and_then(|d| d.as_array())?;
        let mut points = Vec::new();
        for (i, item) in arr.iter().enumerate() {
            let lbl = item
                .get("label")
                .or_else(|| item.get("x"))
                .and_then(|s| s.as_str().map(str::to_string).or_else(|| s.as_f64().map(|n| n.to_string())))
                .unwrap_or_else(|| format!("{}", i + 1));
            let y = item
                .get("value")
                .or_else(|| item.get("y"))
                .and_then(|n| n.as_f64())?;
            let x_num = item
                .get("x")
                .and_then(|n| n.as_f64())
                .unwrap_or(i as f64);
            points.push(ChartPoint { label: lbl, x_num, y });
        }
        if points.is_empty() {
            return None;
        }
        let ds = ChartDataset {
            title,
            x_label,
            y_label,
            points,
            x_is_numeric: kind == ChartKind::Scatter,
        };
        return Some(render_chart_to_svg(&ds, kind, palette));
    }

    // Simple key: value syntax
    let mut kind = ChartKind::Bar;
    let mut title = "Chart".to_string();
    let mut points = Vec::new();
    for line in trimmed.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"');
        if key.eq_ignore_ascii_case("type") {
            if let Some(ck) = ChartKind::parse(val) {
                kind = ck;
            }
        } else if key.eq_ignore_ascii_case("title") {
            title = val.to_string();
        } else if let Ok(num) = val.replace([',', '$', '%'], "").parse::<f64>() {
            points.push(ChartPoint {
                label: key.trim_matches('"').to_string(),
                x_num: points.len() as f64,
                y: num,
            });
        }
    }
    if points.is_empty() {
        return None;
    }
    let ds = ChartDataset {
        title,
        x_label: String::new(),
        y_label: String::new(),
        points,
        x_is_numeric: false,
    };
    Some(render_chart_to_svg(&ds, kind, palette))
}

/// Pure-Rust Mermaid diagram parser & SVG renderer supporting:
/// - `flowchart` / `graph` (`TD`, `TB`, `LR`, `BT`, `RL`)
/// - `sequenceDiagram`
/// - `stateDiagram` / `stateDiagram-v2`
/// - `pie`
/// - `mindmap`
///
/// Returns `None` for unsupported Mermaid types so callers fall back cleanly to code blocks.
pub fn render_mermaid_to_svg(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    let first_line = code
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))?;
    let low = first_line.to_ascii_lowercase();
    if low.starts_with("flowchart") || low.starts_with("graph") {
        render_mermaid_flowchart(code, palette)
    } else if low.starts_with("sequencediagram") {
        render_mermaid_sequence(code, palette)
    } else if low.starts_with("statediagram") {
        render_mermaid_state(code, palette)
    } else if low.starts_with("pie") {
        render_mermaid_pie(code, palette)
    } else if low.starts_with("mindmap") {
        render_mermaid_mindmap(code, palette)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlowDir {
    Td,
    Bt,
    Lr,
    Rl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeShape {
    Rect,
    Rounded,
    Stadium,
    Diamond,
    Circle,
    Cylinder,
}

#[derive(Debug, Clone)]
struct FlowNode {
    label: String,
    shape: NodeShape,
    subgraph: Option<String>,
}

#[derive(Debug, Clone)]
struct FlowEdge {
    from: String,
    to: String,
    label: Option<String>,
    dashed: bool,
    thick: bool,
    has_arrow: bool,
}

fn render_mermaid_flowchart(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    let mut dir = FlowDir::Td;
    let mut nodes: Vec<FlowNode> = Vec::new();
    let mut node_idx: HashMap<String, usize> = HashMap::new();
    let mut edges: Vec<FlowEdge> = Vec::new();
    let mut cur_subgraph: Option<String> = None;
    let mut subgraph_titles: HashMap<String, String> = HashMap::new();

    let upsert_node = |id: &str,
                       label: Option<String>,
                       shape: Option<NodeShape>,
                       sg: &Option<String>,
                       nodes: &mut Vec<FlowNode>,
                       node_idx: &mut HashMap<String, usize>| {
        if let Some(&i) = node_idx.get(id) {
            if let Some(l) = label
                && !l.is_empty()
            {
                nodes[i].label = l;
            }
            if let Some(s) = shape {
                nodes[i].shape = s;
            }
            if nodes[i].subgraph.is_none() && sg.is_some() {
                nodes[i].subgraph = sg.clone();
            }
        } else {
            let idx = nodes.len();
            nodes.push(FlowNode {
                label: label.filter(|s| !s.is_empty()).unwrap_or_else(|| id.to_string()),
                shape: shape.unwrap_or(NodeShape::Rect),
                subgraph: sg.clone(),
            });
            node_idx.insert(id.to_string(), idx);
        }
    };

    for (line_no, raw_line) in code.lines().enumerate() {
        let line = raw_line.trim().trim_end_matches(';').trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if line_no == 0 || low.starts_with("flowchart") || low.starts_with("graph") {
            if let Some(d) = line.split_whitespace().nth(1) {
                dir = match d.to_ascii_uppercase().as_str() {
                    "LR" => FlowDir::Lr,
                    "RL" => FlowDir::Rl,
                    "BT" => FlowDir::Bt,
                    _ => FlowDir::Td,
                };
            }
            continue;
        }
        if low.starts_with("subgraph") {
            let rest = line[8..].trim();
            let (sg_id, sg_title) = if let Some((id, br)) = rest.split_once('[') {
                (
                    id.trim().to_string(),
                    br.trim_end_matches(']').trim_matches('"').to_string(),
                )
            } else {
                let clean = rest.trim_matches('"').to_string();
                (clean.clone(), clean)
            };
            if !sg_id.is_empty() {
                subgraph_titles.insert(sg_id.clone(), sg_title);
                cur_subgraph = Some(sg_id);
            }
            continue;
        }
        if low == "end" {
            cur_subgraph = None;
            continue;
        }
        if low.starts_with("classdef ")
            || low.starts_with("class ")
            || low.starts_with("style ")
            || low.starts_with("linkstyle ")
            || low.starts_with("click ")
        {
            continue;
        }

        // Parse edge chain(s): A[Start] -->|Yes| B{Check} -.-> C((End))
        let chain = split_flowchart_chain(line);
        if chain.len() >= 2 {
            let mut prev_id: Option<String> = None;
            for seg in chain {
                let (nid, nlbl, nshape) = parse_flow_node_token(&seg.node_raw);
                if nid.is_empty() {
                    continue;
                }
                upsert_node(&nid, nlbl, nshape, &cur_subgraph, &mut nodes, &mut node_idx);
                if let (Some(from_id), Some(conn)) = (prev_id, seg.incoming) {
                    edges.push(FlowEdge {
                        from: from_id,
                        to: nid.clone(),
                        label: conn.label,
                        dashed: conn.dashed,
                        thick: conn.thick,
                        has_arrow: conn.has_arrow,
                    });
                }
                prev_id = Some(nid);
            }
        } else {
            let (nid, nlbl, nshape) = parse_flow_node_token(line);
            if !nid.is_empty() && nlbl.is_some() {
                upsert_node(&nid, nlbl, nshape, &cur_subgraph, &mut nodes, &mut node_idx);
            }
        }
    }

    if nodes.is_empty() {
        return None;
    }

    // Topological layer assignment (cycle-safe)
    let n = nodes.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for e in &edges {
        if let (Some(&u), Some(&v)) = (node_idx.get(&e.from), node_idx.get(&e.to))
            && u != v
        {
            adj[u].push(v);
            indeg[v] += 1;
        }
    }
    let mut layer = vec![0usize; n];
    let mut q: VecDeque<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut visited = vec![false; n];
    while let Some(u) = q.pop_front() {
        visited[u] = true;
        for &v in &adj[u] {
            layer[v] = layer[v].max(layer[u] + 1);
            indeg[v] = indeg[v].saturating_sub(1);
            if indeg[v] == 0 {
                q.push_back(v);
            }
        }
    }
    // Any nodes inside a cycle get assigned after their visited predecessors
    for i in 0..n {
        if !visited[i] {
            let max_pred = edges
                .iter()
                .filter_map(|e| {
                    let u = *node_idx.get(&e.from)?;
                    let v = *node_idx.get(&e.to)?;
                    (v == i && visited[u]).then_some(layer[u] + 1)
                })
                .max()
                .unwrap_or(0);
            layer[i] = max_pred;
        }
    }

    let max_layer = layer.iter().copied().max().unwrap_or(0);
    if matches!(dir, FlowDir::Bt | FlowDir::Rl) {
        for l in &mut layer {
            *l = max_layer.saturating_sub(*l);
        }
    }
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_layer + 1];
    for (i, &l) in layer.iter().enumerate() {
        layers[l].push(i);
    }

    // Measure nodes
    let mut sizes: Vec<(f32, f32)> = Vec::with_capacity(n);
    for node in &nodes {
        let char_w = 7.4f32;
        let text_w = (node.label.chars().count() as f32 * char_w).max(46.0);
        let (w, h) = match node.shape {
            NodeShape::Diamond => ((text_w + 48.0).max(96.0), 58.0),
            NodeShape::Circle => {
                let d = (text_w + 26.0).clamp(56.0, 118.0);
                (d, d)
            }
            NodeShape::Cylinder => (text_w + 34.0, 48.0),
            _ => (text_w + 32.0, 40.0),
        };
        sizes.push((w.min(240.0), h));
    }

    let horizontal = matches!(dir, FlowDir::Lr | FlowDir::Rl);
    let pad = 32.0f32;
    let gap_main = 64.0f32;
    let gap_cross = 28.0f32;

    let mut layer_main_size: Vec<f32> = Vec::with_capacity(layers.len());
    let mut layer_cross_size: Vec<f32> = Vec::with_capacity(layers.len());
    for group in &layers {
        let main_sz = group
            .iter()
            .map(|&i| if horizontal { sizes[i].0 } else { sizes[i].1 })
            .fold(40.0f32, f32::max);
        let cross_sz: f32 = group
            .iter()
            .map(|&i| if horizontal { sizes[i].1 } else { sizes[i].0 })
            .sum::<f32>()
            + gap_cross * group.len().saturating_sub(1) as f32;
        layer_main_size.push(main_sz);
        layer_cross_size.push(cross_sz);
    }

    let total_main: f32 =
        layer_main_size.iter().sum::<f32>() + gap_main * layers.len().saturating_sub(1) as f32;
    let total_cross: f32 = layer_cross_size.iter().copied().fold(120.0f32, f32::max);

    let (width, height) = if horizontal {
        ((total_main + pad * 2.0).max(320.0), (total_cross + pad * 2.0).max(180.0))
    } else {
        ((total_cross + pad * 2.0).max(320.0), (total_main + pad * 2.0).max(180.0))
    };

    // Place node centers
    let mut centers: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
    let mut cursor_main = pad;
    for (li, group) in layers.iter().enumerate() {
        let l_main = layer_main_size[li];
        let l_cross = layer_cross_size[li];
        let mut cursor_cross = pad + (total_cross - l_cross) * 0.5;
        for &i in group {
            let (w, h) = sizes[i];
            if horizontal {
                centers[i] = (cursor_main + l_main * 0.5, cursor_cross + h * 0.5);
                cursor_cross += h + gap_cross;
            } else {
                centers[i] = (cursor_cross + w * 0.5, cursor_main + l_main * 0.5);
                cursor_cross += w + gap_cross;
            }
        }
        cursor_main += l_main + gap_main;
    }

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"##
    );
    let _ = write!(
        svg,
        r##"<defs><marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="{muted}"/></marker></defs>"##,
        muted = palette.muted
    );
    let _ = write!(
        svg,
        r##"<rect x="0" y="0" width="{width:.0}" height="{height:.0}" rx="10" fill="{bg}" stroke="{border}" stroke-width="1"/>"##,
        bg = palette.bg,
        border = palette.border
    );

    // Subgraph background boxes
    let mut sg_bounds: HashMap<&str, (f32, f32, f32, f32)> = HashMap::new();
    for (i, node) in nodes.iter().enumerate() {
        if let Some(sg) = node.subgraph.as_deref() {
            let (cx, cy) = centers[i];
            let (w, h) = sizes[i];
            let entry = sg_bounds.entry(sg).or_insert((
                cx - w * 0.5,
                cy - h * 0.5,
                cx + w * 0.5,
                cy + h * 0.5,
            ));
            entry.0 = entry.0.min(cx - w * 0.5);
            entry.1 = entry.1.min(cy - h * 0.5);
            entry.2 = entry.2.max(cx + w * 0.5);
            entry.3 = entry.3.max(cy + h * 0.5);
        }
    }
    for (sg_id, (x1, y1, x2, y2)) in sg_bounds {
        let bx = (x1 - 14.0).max(8.0);
        let by = (y1 - 24.0).max(8.0);
        let bw = (x2 - x1 + 28.0).min(width - bx - 8.0);
        let bh = (y2 - y1 + 38.0).min(height - by - 8.0);
        let title = subgraph_titles.get(sg_id).map(String::as_str).unwrap_or(sg_id);
        let _ = write!(
            svg,
            r##"<rect x="{bx:.1}" y="{by:.1}" width="{bw:.1}" height="{bh:.1}" rx="8" fill="{surf}" fill-opacity="0.45" stroke="{border}" stroke-dasharray="4,3" stroke-width="1.2"/>"##,
            surf = palette.surface,
            border = palette.border
        );
        let _ = write!(
            svg,
            r##"<text x="{tx:.1}" y="{ty:.1}" fill="{muted}" font-family="sans-serif" font-size="11" font-weight="600">{lbl}</text>"##,
            tx = bx + 10.0,
            ty = by + 15.0,
            muted = palette.muted,
            lbl = escape_xml(title)
        );
    }

    // Edges
    for e in &edges {
        let (Some(&u), Some(&v)) = (node_idx.get(&e.from), node_idx.get(&e.to)) else {
            continue;
        };
        let (ux, uy) = centers[u];
        let (uw, uh) = sizes[u];
        let (vx, vy) = centers[v];
        let (vw, vh) = sizes[v];
        let (sx, sy, ex, ey, c1x, c1y, c2x, c2y) = if horizontal {
            let forward = vx >= ux;
            let sx = if forward { ux + uw * 0.5 } else { ux - uw * 0.5 };
            let ex = if forward { vx - vw * 0.5 } else { vx + vw * 0.5 };
            let mid_x = (sx + ex) * 0.5;
            (sx, uy, ex, vy, mid_x, uy, mid_x, vy)
        } else {
            let forward = vy >= uy;
            let sy = if forward { uy + uh * 0.5 } else { uy - uh * 0.5 };
            let ey = if forward { vy - vh * 0.5 } else { vy + vh * 0.5 };
            let mid_y = (sy + ey) * 0.5;
            (ux, sy, vx, ey, ux, mid_y, vx, mid_y)
        };
        let dash = if e.dashed {
            r#" stroke-dasharray="5,4""#
        } else {
            ""
        };
        let sw = if e.thick { "2.8" } else { "1.6" };
        let marker = if e.has_arrow {
            r#" marker-end="url(#arr)""#
        } else {
            ""
        };
        let _ = write!(
            svg,
            r##"<path d="M {sx:.1} {sy:.1} C {c1x:.1} {c1y:.1}, {c2x:.1} {c2y:.1}, {ex:.1} {ey:.1}" fill="none" stroke="{muted}" stroke-width="{sw}"{dash}{marker}/>"##,
            muted = palette.muted
        );
        if let Some(lbl) = e.label.as_deref()
            && !lbl.is_empty()
        {
            let mx = (sx + ex) * 0.5;
            let my = (sy + ey) * 0.5;
            let pw = (lbl.chars().count() as f32 * 6.8 + 12.0).max(28.0);
            let _ = write!(
                svg,
                r##"<rect x="{rx:.1}" y="{ry:.1}" width="{pw:.1}" height="18" rx="4" fill="{bg}" stroke="{border}" stroke-width="0.8"/>"##,
                rx = mx - pw * 0.5,
                ry = my - 9.0,
                bg = palette.bg,
                border = palette.border
            );
            let _ = write!(
                svg,
                r##"<text x="{mx:.1}" y="{ty:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="10.5">{t}</text>"##,
                ty = my + 3.5,
                fg = palette.fg,
                t = escape_xml(lbl)
            );
        }
    }

    // Nodes
    for (i, node) in nodes.iter().enumerate() {
        let (cx, cy) = centers[i];
        let (w, h) = sizes[i];
        let x = cx - w * 0.5;
        let y = cy - h * 0.5;
        let stroke = if i == 0 {
            &palette.accent
        } else {
            &palette.series[layer[i] % palette.series.len()]
        };
        match node.shape {
            NodeShape::Rect => {
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="4" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/>"##,
                    surf = palette.surface
                );
            }
            NodeShape::Rounded => {
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="12" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/>"##,
                    surf = palette.surface
                );
            }
            NodeShape::Stadium => {
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{r:.1}" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/>"##,
                    r = h * 0.5,
                    surf = palette.surface
                );
            }
            NodeShape::Diamond => {
                let _ = write!(
                    svg,
                    r##"<polygon points="{cx:.1},{y:.1} {rx:.1},{cy:.1} {cx:.1},{by:.1} {x:.1},{cy:.1}" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/>"##,
                    rx = x + w,
                    by = y + h,
                    surf = palette.surface
                );
            }
            NodeShape::Circle => {
                let _ = write!(
                    svg,
                    r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/>"##,
                    r = w * 0.5,
                    surf = palette.surface
                );
            }
            NodeShape::Cylinder => {
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{ry:.1}" width="{w:.1}" height="{rh:.1}" rx="6" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/><ellipse cx="{cx:.1}" cy="{ry:.1}" rx="{rx:.1}" ry="6" fill="{surf}" stroke="{stroke}" stroke-width="1.6"/>"##,
                    ry = y + 6.0,
                    rh = h - 6.0,
                    rx = w * 0.5,
                    surf = palette.surface
                );
            }
        }
        let _ = write!(
            svg,
            r##"<text x="{cx:.1}" y="{ty:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="12" font-weight="500">{lbl}</text>"##,
            ty = cy + 4.0,
            fg = palette.fg,
            lbl = escape_xml(&truncate_label(&node.label, 30))
        );
    }

    svg.push_str("</svg>");
    Some(RenderedSvg {
        svg,
        width,
        height,
        title: "Mermaid Flowchart".into(),
    })
}

struct ChainConn {
    label: Option<String>,
    dashed: bool,
    thick: bool,
    has_arrow: bool,
}

struct ChainSegment {
    incoming: Option<ChainConn>,
    node_raw: String,
}

fn split_flowchart_chain(line: &str) -> Vec<ChainSegment> {
    let bytes = line.as_bytes();
    let mut segs: Vec<ChainSegment> = Vec::new();
    let mut cur_start = 0usize;
    let mut pending_conn: Option<ChainConn> = None;
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut in_quote = false;

    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            in_quote = !in_quote;
            i += 1;
            continue;
        }
        if !in_quote {
            match c {
                b'[' | b'(' | b'{' => {
                    depth += 1;
                    i += 1;
                    continue;
                }
                b']' | b')' | b'}' => {
                    depth = (depth - 1).max(0);
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }
        if depth == 0 && !in_quote {
            let rest = &line[i..];
            let matched = if rest.starts_with("-.->") {
                Some((4usize, true, false, true))
            } else if rest.starts_with("==>") {
                Some((3, false, true, true))
            } else if rest.starts_with("-->") {
                Some((3, false, false, true))
            } else if rest.starts_with("---") {
                Some((3, false, false, false))
            } else {
                None
            };
            if let Some((len, dashed, thick, has_arrow)) = matched {
                let node_raw = line[cur_start..i].trim().to_string();
                segs.push(ChainSegment {
                    incoming: pending_conn.take(),
                    node_raw,
                });
                i += len;
                // Optional |label|
                let mut label = None;
                let after = line[i..].trim_start();
                let ws_skip = line[i..].len() - after.len();
                i += ws_skip;
                if line[i..].starts_with('|')
                    && let Some(end_pipe) = line[i + 1..].find('|')
                {
                    label = Some(line[i + 1..i + 1 + end_pipe].trim().to_string());
                    i += end_pipe + 2;
                }
                pending_conn = Some(ChainConn {
                    label,
                    dashed,
                    thick,
                    has_arrow,
                });
                cur_start = i;
                continue;
            }
            // Handle `-- label -->` syntax
            if rest.starts_with("-- ")
                && let Some(end_arrow) = rest[3..].find("-->")
            {
                let node_raw = line[cur_start..i].trim().to_string();
                segs.push(ChainSegment {
                    incoming: pending_conn.take(),
                    node_raw,
                });
                let lbl = rest[3..3 + end_arrow].trim().to_string();
                pending_conn = Some(ChainConn {
                    label: (!lbl.is_empty()).then_some(lbl),
                    dashed: false,
                    thick: false,
                    has_arrow: true,
                });
                i += 3 + end_arrow + 3;
                cur_start = i;
                continue;
            }
        }
        i += 1;
    }

    let tail = line[cur_start..].trim().to_string();
    if !tail.is_empty() {
        segs.push(ChainSegment {
            incoming: pending_conn,
            node_raw: tail,
        });
    }
    segs
}

fn parse_flow_node_token(raw: &str) -> (String, Option<String>, Option<NodeShape>) {
    let t = raw.trim();
    if t.is_empty() {
        return (String::new(), None, None);
    }
    // Strip trailing `:::className`
    let t = t.split(":::").next().unwrap_or(t).trim();
    let id_end = t
        .find(|c: char| matches!(c, '[' | '(' | '{'))
        .unwrap_or(t.len());
    let id = t[..id_end].trim().to_string();
    let rest = t[id_end..].trim();
    if rest.is_empty() {
        return (id, None, None);
    }
    let clean = |s: &str| s.trim().trim_matches('"').trim_matches('\'').to_string();
    if let Some(inner) = rest.strip_prefix("([").and_then(|s| s.strip_suffix("])")) {
        return (id, Some(clean(inner)), Some(NodeShape::Stadium));
    }
    if let Some(inner) = rest.strip_prefix("[(").and_then(|s| s.strip_suffix(")]")) {
        return (id, Some(clean(inner)), Some(NodeShape::Cylinder));
    }
    if let Some(inner) = rest.strip_prefix("((").and_then(|s| s.strip_suffix("))")) {
        return (id, Some(clean(inner)), Some(NodeShape::Circle));
    }
    if let Some(inner) = rest.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        return (id, Some(clean(inner)), Some(NodeShape::Diamond));
    }
    if let Some(inner) = rest.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        return (id, Some(clean(inner)), Some(NodeShape::Rounded));
    }
    if let Some(inner) = rest.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return (id, Some(clean(inner)), Some(NodeShape::Rect));
    }
    (id, Some(clean(rest)), Some(NodeShape::Rect))
}

enum SeqEvent {
    Msg {
        from: usize,
        to: usize,
        label: String,
        dashed: bool,
    },
    Note {
        col: usize,
        text: String,
    },
    FrameBanner {
        kind: String,
        label: String,
    },
}

fn render_mermaid_sequence(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    let mut participants: Vec<(String, String)> = Vec::new();
    let mut part_idx: HashMap<String, usize> = HashMap::new();
    let mut events: Vec<SeqEvent> = Vec::new();

    let ensure_part = |id: &str,
                       alias: Option<&str>,
                       parts: &mut Vec<(String, String)>,
                       map: &mut HashMap<String, usize>|
     -> usize {
        if let Some(&i) = map.get(id) {
            if let Some(a) = alias
                && !a.is_empty()
            {
                parts[i].1 = a.to_string();
            }
            return i;
        }
        let idx = parts.len();
        parts.push((id.to_string(), alias.unwrap_or(id).to_string()));
        map.insert(id.to_string(), idx);
        idx
    };

    for raw in code.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if low.starts_with("participant ") || low.starts_with("actor ") {
            let rest = line.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("");
            if let Some((id, alias)) = rest.split_once(" as ") {
                ensure_part(id.trim(), Some(alias.trim()), &mut participants, &mut part_idx);
            } else if !rest.is_empty() {
                ensure_part(rest, None, &mut participants, &mut part_idx);
            }
            continue;
        }
        if low.starts_with("note ") {
            if let Some((head, text)) = line.split_once(':') {
                let target = head
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim();
                let col = part_idx.get(target).copied().unwrap_or(0);
                events.push(SeqEvent::Note {
                    col,
                    text: text.trim().to_string(),
                });
            }
            continue;
        }
        if low.starts_with("alt ")
            || low.starts_with("else")
            || low.starts_with("loop ")
            || low.starts_with("opt ")
        {
            let mut sp = line.splitn(2, ' ');
            let kw = sp.next().unwrap_or("").to_string();
            let lbl = sp.next().unwrap_or("").trim().to_string();
            events.push(SeqEvent::FrameBanner { kind: kw, label: lbl });
            continue;
        }
        if low == "end" || low.starts_with("activate ") || low.starts_with("deactivate ") {
            continue;
        }

        for (arrow, dashed) in [("-->>", true), ("->>", false), ("-->", true), ("->", false)] {
            if let Some(pos) = line.find(arrow) {
                let from_id = line[..pos].trim();
                let rhs = &line[pos + arrow.len()..];
                let (to_raw, msg) = rhs.split_once(':').unwrap_or((rhs, ""));
                let to_id = to_raw.trim().trim_start_matches(['+', '-']);
                if !from_id.is_empty() && !to_id.is_empty() {
                    let f = ensure_part(from_id, None, &mut participants, &mut part_idx);
                    let t = ensure_part(to_id, None, &mut participants, &mut part_idx);
                    events.push(SeqEvent::Msg {
                        from: f,
                        to: t,
                        label: msg.trim().to_string(),
                        dashed,
                    });
                }
                break;
            }
        }
    }

    if participants.is_empty() || events.is_empty() {
        return None;
    }

    let col_w = 165.0f32;
    let pad_x = 36.0f32;
    let header_y = 24.0f32;
    let header_h = 34.0f32;
    let row_h = 42.0f32;
    let width = (participants.len() as f32 * col_w + pad_x * 2.0).max(360.0);
    let body_top = header_y + header_h + 24.0;
    let body_bot = body_top + events.len() as f32 * row_h + 16.0;
    let height = body_bot + header_h + 24.0;

    let col_x = |c: usize| pad_x + col_w * (c as f32 + 0.5);

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"##
    );
    let _ = write!(
        svg,
        r##"<defs><marker id="sarr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="{accent}"/></marker></defs>"##,
        accent = palette.accent
    );
    let _ = write!(
        svg,
        r##"<rect x="0" y="0" width="{width:.0}" height="{height:.0}" rx="10" fill="{bg}" stroke="{border}" stroke-width="1"/>"##,
        bg = palette.bg,
        border = palette.border
    );

    // Lifelines + top/bottom participant boxes
    for (ci, (_, label)) in participants.iter().enumerate() {
        let cx = col_x(ci);
        let bw = (label.chars().count() as f32 * 7.5 + 26.0).clamp(84.0, col_w - 16.0);
        let stroke = &palette.series[ci % palette.series.len()];
        let _ = write!(
            svg,
            r##"<line x1="{cx:.1}" y1="{y1:.1}" x2="{cx:.1}" y2="{body_bot:.1}" stroke="{border}" stroke-dasharray="4,4" stroke-width="1.2"/>"##,
            y1 = header_y + header_h,
            border = palette.border
        );
        for &by in &[header_y, body_bot] {
            let _ = write!(
                svg,
                r##"<rect x="{x:.1}" y="{by:.1}" width="{bw:.1}" height="{header_h:.1}" rx="6" fill="{surf}" stroke="{stroke}" stroke-width="1.5"/>"##,
                x = cx - bw * 0.5,
                surf = palette.surface
            );
            let _ = write!(
                svg,
                r##"<text x="{cx:.1}" y="{ty:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="12" font-weight="600">{lbl}</text>"##,
                ty = by + 21.0,
                fg = palette.fg,
                lbl = escape_xml(&truncate_label(label, 20))
            );
        }
    }

    // Events
    for (ei, ev) in events.iter().enumerate() {
        let y = body_top + ei as f32 * row_h + 14.0;
        match ev {
            SeqEvent::Msg {
                from,
                to,
                label,
                dashed,
            } => {
                let x1 = col_x(*from);
                let x2 = col_x(*to);
                let dash = if *dashed {
                    r#" stroke-dasharray="5,4""#
                } else {
                    ""
                };
                if from == to {
                    let _ = write!(
                        svg,
                        r##"<path d="M {x1:.1} {y:.1} C {c:.1} {y:.1}, {c:.1} {y2:.1}, {x1:.1} {y2:.1}" fill="none" stroke="{accent}" stroke-width="1.6"{dash} marker-end="url(#sarr)"/>"##,
                        c = x1 + 44.0,
                        y2 = y + 18.0,
                        accent = palette.accent
                    );
                    let _ = write!(
                        svg,
                        r##"<text x="{tx:.1}" y="{ty:.1}" fill="{fg}" font-family="sans-serif" font-size="11">{lbl}</text>"##,
                        tx = x1 + 8.0,
                        ty = y - 5.0,
                        fg = palette.fg,
                        lbl = escape_xml(&truncate_label(label, 34))
                    );
                } else {
                    let _ = write!(
                        svg,
                        r##"<line x1="{x1:.1}" y1="{y:.1}" x2="{x2:.1}" y2="{y:.1}" stroke="{accent}" stroke-width="1.6"{dash} marker-end="url(#sarr)"/>"##,
                        accent = palette.accent
                    );
                    let _ = write!(
                        svg,
                        r##"<text x="{mx:.1}" y="{ty:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="11">{lbl}</text>"##,
                        mx = (x1 + x2) * 0.5,
                        ty = y - 6.0,
                        fg = palette.fg,
                        lbl = escape_xml(&truncate_label(label, 38))
                    );
                }
            }
            SeqEvent::Note { col, text } => {
                let cx = col_x(*col);
                let nw = (text.chars().count() as f32 * 6.8 + 20.0).clamp(90.0, 260.0);
                let _ = write!(
                    svg,
                    r##"<rect x="{x:.1}" y="{ry:.1}" width="{nw:.1}" height="24" rx="4" fill="{surf}" stroke="{accent}" stroke-width="1"/>"##,
                    x = (cx - nw * 0.5).clamp(12.0, width - nw - 12.0),
                    ry = y - 14.0,
                    surf = palette.surface,
                    accent = palette.series[1]
                );
                let _ = write!(
                    svg,
                    r##"<text x="{tx:.1}" y="{ty:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="10.5">{t}</text>"##,
                    tx = (cx - nw * 0.5).clamp(12.0, width - nw - 12.0) + nw * 0.5,
                    ty = y + 2.0,
                    fg = palette.fg,
                    t = escape_xml(&truncate_label(text, 34))
                );
            }
            SeqEvent::FrameBanner { kind, label } => {
                let _ = write!(
                    svg,
                    r##"<rect x="18" y="{ry:.1}" width="{w:.1}" height="22" rx="4" fill="{surf}" fill-opacity="0.7" stroke="{border}" stroke-width="1"/>"##,
                    ry = y - 14.0,
                    w = width - 36.0,
                    surf = palette.surface,
                    border = palette.border
                );
                let _ = write!(
                    svg,
                    r##"<text x="28" y="{ty:.1}" fill="{muted}" font-family="sans-serif" font-size="11" font-weight="600">{k} {l}</text>"##,
                    ty = y + 1.0,
                    muted = palette.muted,
                    k = escape_xml(&kind.to_ascii_uppercase()),
                    l = escape_xml(&truncate_label(label, 48))
                );
            }
        }
    }

    svg.push_str("</svg>");
    Some(RenderedSvg {
        svg,
        width,
        height,
        title: "Mermaid Sequence Diagram".into(),
    })
}

fn render_mermaid_state(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    // Translate stateDiagram transitions into clean flowchart syntax
    let mut flow = String::from("flowchart LR\n");
    let mut aliases: HashMap<String, String> = HashMap::new();
    let mut has_edge = false;
    let mut start_idx = 0usize;
    let mut end_idx = 0usize;

    for raw in code.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("state ")
            && let Some((desc, alias)) = rest.split_once(" as ")
        {
            aliases.insert(
                alias.trim().to_string(),
                desc.trim().trim_matches('"').to_string(),
            );
            continue;
        }
        if let Some((lhs, rhs_all)) = line.split_once("-->") {
            let from_raw = lhs.trim();
            let (to_raw, lbl) = rhs_all.split_once(':').unwrap_or((rhs_all, ""));
            let to_raw = to_raw.trim();
            let from_tok = if from_raw == "[*]" {
                start_idx += 1;
                format!("__start{start_idx}((●))")
            } else if let Some(a) = aliases.get(from_raw) {
                format!("{from_raw}(\"{a}\")")
            } else {
                format!("{from_raw}({from_raw})")
            };
            let to_tok = if to_raw == "[*]" {
                end_idx += 1;
                format!("__end{end_idx}((◎))")
            } else if let Some(a) = aliases.get(to_raw) {
                format!("{to_raw}(\"{a}\")")
            } else {
                format!("{to_raw}({to_raw})")
            };
            let lbl = lbl.trim();
            if lbl.is_empty() {
                let _ = writeln!(flow, "  {from_tok} --> {to_tok}");
            } else {
                let _ = writeln!(flow, "  {from_tok} -->|{lbl}| {to_tok}");
            }
            has_edge = true;
        }
    }
    if !has_edge {
        return None;
    }
    let mut res = render_mermaid_flowchart(&flow, palette)?;
    res.title = "Mermaid State Diagram".into();
    Some(res)
}

fn render_mermaid_pie(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    let mut title = "Pie Chart".to_string();
    let mut items: Vec<(String, f64)> = Vec::new();
    for raw in code.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if low.starts_with("pie") {
            if let Some(idx) = low.find("title ") {
                title = line[idx + 6..].trim().to_string();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("title ") {
            title = rest.trim().to_string();
            continue;
        }
        if let Some((lhs, rhs)) = line.split_once(':') {
            let lbl = lhs.trim().trim_matches('"').to_string();
            if let Ok(val) = rhs.trim().parse::<f64>()
                && val > 0.0
                && !lbl.is_empty()
            {
                items.push((lbl, val));
            }
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(render_pie_svg(&title, &items, palette))
}

fn render_pie_svg(title: &str, items: &[(String, f64)], palette: &DiagramPalette) -> RenderedSvg {
    let width = 680.0f32;
    let height = 340.0f32;
    let cx = 185.0f32;
    let cy = 182.0f32;
    let r = 112.0f32;
    let inner_r = 46.0f32;
    let total: f64 = items.iter().map(|(_, v)| *v).sum::<f64>().max(1e-9);

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"##
    );
    let _ = write!(
        svg,
        r##"<rect x="0" y="0" width="{width:.0}" height="{height:.0}" rx="10" fill="{bg}" stroke="{border}" stroke-width="1"/>"##,
        bg = palette.bg,
        border = palette.border
    );
    let _ = write!(
        svg,
        r##"<text x="24" y="30" fill="{fg}" font-family="sans-serif" font-size="14" font-weight="600">{t}</text>"##,
        fg = palette.fg,
        t = escape_xml(title)
    );

    let mut angle = -std::f64::consts::FRAC_PI_2;
    for (i, (label, val)) in items.iter().enumerate() {
        let frac = *val / total;
        let sweep = frac * std::f64::consts::TAU;
        let end_angle = angle + sweep;
        let col = &palette.series[i % palette.series.len()];
        if items.len() == 1 || frac > 0.999 {
            let _ = write!(
                svg,
                r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="{col}"/>"##
            );
            let _ = write!(
                svg,
                r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{inner_r:.1}" fill="{bg}"/>"##,
                bg = palette.bg
            );
        } else {
            let x1 = cx + r * angle.cos() as f32;
            let y1 = cy + r * angle.sin() as f32;
            let x2 = cx + r * end_angle.cos() as f32;
            let y2 = cy + r * end_angle.sin() as f32;
            let ix1 = cx + inner_r * end_angle.cos() as f32;
            let iy1 = cy + inner_r * end_angle.sin() as f32;
            let ix2 = cx + inner_r * angle.cos() as f32;
            let iy2 = cy + inner_r * angle.sin() as f32;
            let large = usize::from(sweep > std::f64::consts::PI);
            let _ = write!(
                svg,
                r##"<path d="M {x1:.1} {y1:.1} A {r:.1} {r:.1} 0 {large} 1 {x2:.1} {y2:.1} L {ix1:.1} {iy1:.1} A {inner_r:.1} {inner_r:.1} 0 {large} 0 {ix2:.1} {iy2:.1} Z" fill="{col}" stroke="{bg}" stroke-width="1.5"/>"##,
                bg = palette.bg
            );
        }
        // Legend row
        let ly = 72.0 + i as f32 * 24.0;
        if ly < height - 18.0 {
            let pct = frac * 100.0;
            let _ = write!(
                svg,
                r##"<rect x="348" y="{ry:.1}" width="12" height="12" rx="3" fill="{col}"/>"##,
                ry = ly - 10.0
            );
            let _ = write!(
                svg,
                r##"<text x="368" y="{ly:.1}" fill="{fg}" font-family="sans-serif" font-size="12">{lbl}</text>"##,
                fg = palette.fg,
                lbl = escape_xml(&truncate_label(label, 24))
            );
            let _ = write!(
                svg,
                r##"<text x="{rx:.1}" y="{ly:.1}" text-anchor="end" fill="{muted}" font-family="sans-serif" font-size="11.5">{val_s} ({pct:.1}%)</text>"##,
                rx = width - 22.0,
                muted = palette.muted,
                val_s = escape_xml(&format_number_compact(*val))
            );
        }
        angle = end_angle;
    }

    svg.push_str("</svg>");
    RenderedSvg {
        svg,
        width,
        height,
        title: title.to_string(),
    }
}

struct MindNode {
    label: String,
    depth: usize,
    parent: Option<usize>,
    children: Vec<usize>,
    y: f32,
}

fn render_mermaid_mindmap(code: &str, palette: &DiagramPalette) -> Option<RenderedSvg> {
    let mut nodes: Vec<MindNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (indent, node_idx)

    for raw in code.lines().skip(1) {
        if raw.trim().is_empty() || raw.trim_start().starts_with("%%") {
            continue;
        }
        let indent = raw.chars().take_while(|c| c.is_whitespace()).count();
        let clean = raw
            .trim()
            .trim_start_matches("root")
            .trim()
            .trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"'))
            .trim()
            .to_string();
        if clean.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|&(ind, _)| ind >= indent) {
            stack.pop();
        }
        let parent = stack.last().map(|&(_, idx)| idx);
        let depth = stack.len();
        let idx = nodes.len();
        nodes.push(MindNode {
            label: clean,
            depth,
            parent,
            children: Vec::new(),
            y: 0.0,
        });
        if let Some(p) = parent {
            nodes[p].children.push(idx);
        }
        stack.push((indent, idx));
    }

    if nodes.is_empty() {
        return None;
    }

    // Assign vertical slots bottom-up from leaves
    let row_gap = 40.0f32;
    let mut next_leaf_y = 44.0f32;
    fn layout_y(idx: usize, nodes: &mut [MindNode], next_y: &mut f32, row_gap: f32) -> f32 {
        let kids = nodes[idx].children.clone();
        if kids.is_empty() {
            let y = *next_y;
            *next_y += row_gap;
            nodes[idx].y = y;
            y
        } else {
            let mut sum = 0.0f32;
            for k in &kids {
                sum += layout_y(*k, nodes, next_y, row_gap);
            }
            let y = sum / kids.len() as f32;
            nodes[idx].y = y;
            y
        }
    }
    let roots: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| n.parent.is_none().then_some(i))
        .collect();
    for r in roots {
        layout_y(r, &mut nodes, &mut next_leaf_y, row_gap);
    }

    let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
    let col_step = 180.0f32;
    let width = ((max_depth + 1) as f32 * col_step + 70.0).max(380.0);
    let height = (next_leaf_y + 24.0).max(160.0);

    let node_x = |d: usize| 32.0 + d as f32 * col_step;
    let node_w = |lbl: &str| (lbl.chars().count() as f32 * 7.2 + 24.0).clamp(64.0, 156.0);

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"##
    );
    let _ = write!(
        svg,
        r##"<rect x="0" y="0" width="{width:.0}" height="{height:.0}" rx="10" fill="{bg}" stroke="{border}" stroke-width="1"/>"##,
        bg = palette.bg,
        border = palette.border
    );

    // Curved branches
    for node in &nodes {
        if let Some(pi) = node.parent {
            let p = &nodes[pi];
            let sx = node_x(p.depth) + node_w(&p.label);
            let sy = p.y;
            let ex = node_x(node.depth);
            let ey = node.y;
            let mx = (sx + ex) * 0.5;
            let col = &palette.series[node.depth % palette.series.len()];
            let _ = write!(
                svg,
                r##"<path d="M {sx:.1} {sy:.1} C {mx:.1} {sy:.1}, {mx:.1} {ey:.1}, {ex:.1} {ey:.1}" fill="none" stroke="{col}" stroke-width="1.8" stroke-opacity="0.8"/>"##
            );
        }
    }

    // Pill nodes
    for node in &nodes {
        let x = node_x(node.depth);
        let w = node_w(&node.label);
        let h = 28.0f32;
        let y = node.y - h * 0.5;
        let col = &palette.series[node.depth % palette.series.len()];
        let rx = if node.depth == 0 { 14.0 } else { 8.0 };
        let _ = write!(
            svg,
            r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{rx:.1}" fill="{surf}" stroke="{col}" stroke-width="1.6"/>"##,
            surf = palette.surface
        );
        let _ = write!(
            svg,
            r##"<text x="{tx:.1}" y="{ty:.1}" text-anchor="middle" fill="{fg}" font-family="sans-serif" font-size="11.5" font-weight="{fw}">{lbl}</text>"##,
            tx = x + w * 0.5,
            ty = node.y + 4.0,
            fg = palette.fg,
            fw = if node.depth == 0 { "600" } else { "500" },
            lbl = escape_xml(&truncate_label(&node.label, 20))
        );
    }

    svg.push_str("</svg>");
    Some(RenderedSvg {
        svg,
        width,
        height,
        title: "Mermaid Mindmap".into(),
    })
}

fn shared_fontdb() -> Arc<usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTDB
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            // Ensure generic "sans-serif" & "monospace" resolve to an actually installed face on
            // every Linux/macOS/Windows system so SVG <text> never rasterizes blank!
            let preferred_sans = [
                "Adwaita Sans",
                "Inter",
                "Noto Sans",
                "Liberation Sans",
                "DejaVu Sans",
                "SF Pro",
                "Helvetica Neue",
                "Helvetica",
                "Segoe UI",
                "Cantarell",
                "Roboto",
                "Arial",
            ];
            let chosen_sans = preferred_sans
                .iter()
                .find(|&&name| {
                    db.faces().any(|f| {
                        f.families
                            .iter()
                            .any(|(fam, _)| fam.eq_ignore_ascii_case(name))
                    })
                })
                .map(|s| (*s).to_string())
                .or_else(|| {
                    db.faces()
                        .find_map(|f| f.families.first().map(|(fam, _)| fam.clone()))
                });
            if let Some(fam) = chosen_sans {
                db.set_sans_serif_family(fam);
            }
            let preferred_mono = [
                "JetBrainsMono Nerd Font",
                "JetBrains Mono",
                "Adwaita Mono",
                "Noto Sans Mono",
                "Liberation Mono",
                "DejaVu Sans Mono",
                "SF Mono",
                "Menlo",
                "Monaco",
                "Cascadia Mono",
                "Consolas",
                "Courier New",
            ];
            if let Some(&fam) = preferred_mono.iter().find(|&&name| {
                db.faces().any(|f| {
                    f.families
                        .iter()
                        .any(|(fam, _)| fam.eq_ignore_ascii_case(name))
                })
            }) {
                db.set_monospace_family(fam);
            }
            Arc::new(db)
        })
        .clone()
}

pub fn default_diagrams_cache_dir() -> PathBuf {
    directories::ProjectDirs::from("ai", "jinr", "jinrai")
        .map(|d| d.cache_dir().join("diagrams"))
        .unwrap_or_else(|| PathBuf::from("/tmp/jinrai-diagrams"))
}

/// Rasterizes an SVG string into crisp PNG bytes at the given DPI scale (`1.0`..=`2.5`).
pub fn rasterize_svg_to_png_bytes(svg: &str, scale: f32) -> Result<(Vec<u8>, u32, u32)> {
    let scale = scale.clamp(0.5, 3.0);
    let opts = usvg::Options {
        fontdb: shared_fontdb(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(svg, &opts).context("failed to parse SVG")?;
    let sz = tree.size();
    let w = (sz.width() * scale).ceil().clamp(1.0, 2400.0) as u32;
    let h = (sz.height() * scale).ceil().clamp(1.0, 2400.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or_else(|| anyhow!("invalid pixmap size"))?;
    let ts = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, ts, &mut pixmap.as_mut());
    let png = pixmap.encode_png().context("failed to encode SVG PNG")?;
    Ok((png, w, h))
}

fn fnv1a_64(s: &str) -> u64 {
    let mut h = 14695981039346656037u64;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

/// Content-hashed PNG cache for rendered SVG diagrams/charts.
pub fn ensure_cached_diagram_png(svg: &str, cache_dir: &Path, scale: f32) -> Result<PathBuf> {
    std::fs::create_dir_all(cache_dir)?;
    let hash = fnv1a_64(svg);
    let scale_tag = (scale * 10.0).round() as u32;
    let path = cache_dir.join(format!("diag_v2_{hash:016x}_{scale_tag}.png"));
    if path.is_file() {
        return Ok(path);
    }
    let (png, _, _) = rasterize_svg_to_png_bytes(svg, scale)?;
    let tmp = cache_dir.join(format!("diag_v2_{hash:016x}_{scale_tag}.tmp"));
    std::fs::write(&tmp, &png)?;
    let _ = std::fs::rename(&tmp, &path);
    Ok(path)
}

/// Replaces renderable ```` ```mermaid ```` and ```` ```chart ```` fenced blocks in Rich Markdown
/// with cached `![...](file://...)` PNG links so they display cleanly inline in GPUI `TextView`.
/// Unrecognized diagram types remain intact as syntax-highlighted code blocks.
pub fn materialize_markdown_diagrams(
    md: &str,
    cache_dir: &Path,
    palette: &DiagramPalette,
) -> String {
    if !md.contains("```") && !md.contains("~~~") {
        return md.to_string();
    }
    let mut out = String::with_capacity(md.len());
    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0usize;
    let mut active_fence: Option<(char, usize)> = None;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if active_fence.is_none()
            && let Some((fch, flen, info)) = parse_fence_open(trimmed)
        {
            let lang = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if lang == "mermaid" || lang == "chart" {
                let mut body = String::new();
                let mut j = i + 1;
                let mut closed = false;
                while j < lines.len() {
                    let t = lines[j].trim();
                    if t.len() >= flen && t.chars().all(|c| c == fch) {
                        closed = true;
                        break;
                    }
                    if !body.is_empty() {
                        body.push('\n');
                    }
                    body.push_str(lines[j]);
                    j += 1;
                }
                if closed {
                    let rendered = if lang == "mermaid" {
                        render_mermaid_to_svg(&body, palette)
                    } else {
                        render_chart_fence_to_svg(&body, palette)
                    };
                    if let Some(rsvg) = rendered
                        && let Ok(png_path) = ensure_cached_diagram_png(&rsvg.svg, cache_dir, 1.5)
                    {
                        let uri = format!("file://{}", png_path.to_string_lossy());
                        let _ = writeln!(out, "\n![{}]({})\n", rsvg.title, uri);
                        i = j + 1;
                        continue;
                    }
                }
            } else {
                active_fence = Some((fch, flen));
            }
        } else if let Some((fch, flen)) = active_fence {
            let t = line.trim();
            if t.len() >= flen && t.chars().all(|c| c == fch) {
                active_fence = None;
            }
        }
        out.push_str(line);
        out.push('\n');
        i += 1;
    }

    // Deduplicate excessive blank lines if input didn't end with newline
    if !md.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    out
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, &str)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count < 3 {
        return None;
    }
    Some((first, count, trimmed[count..].trim()))
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::CellValue;

    #[test]
    fn renders_all_five_mermaid_diagram_families_to_valid_svg_and_png() {
        let pal = DiagramPalette::dark_default();

        let flow = "flowchart TD\n  A[Start] -->|go| B{Valid?}\n  B -->|Yes| C([Publish])\n  B -.->|No| D[(Retry)]";
        let svg_flow = render_mermaid_to_svg(flow, &pal).expect("flowchart");
        assert!(svg_flow.svg.contains("<svg") && svg_flow.svg.contains("Publish"));

        let seq = "sequenceDiagram\n  participant U as User\n  participant A as Jinrai\n  U->>A: /chart bar\n  A-->>U: SVG + PNG";
        let svg_seq = render_mermaid_to_svg(seq, &pal).expect("sequence");
        assert!(svg_seq.svg.contains("Jinrai") && svg_seq.svg.contains("/chart bar"));

        let state = "stateDiagram-v2\n  [*] --> Draft\n  Draft --> Review : submit\n  Review --> [*]";
        let svg_state = render_mermaid_to_svg(state, &pal).expect("state");
        assert!(svg_state.svg.contains("Review"));

        let pie = "pie title Budget\n  \"R&D\" : 45\n  \"Ops\" : 30\n  \"Sales\" : 25";
        let svg_pie = render_mermaid_to_svg(pie, &pal).expect("pie");
        assert!(svg_pie.svg.contains("R&amp;D") && svg_pie.svg.contains("45"));

        let mind = "mindmap\n  root((Jinrai))\n    Tables\n      Formulas\n      Charts\n    Diagrams\n      Mermaid";
        let svg_mind = render_mermaid_to_svg(mind, &pal).expect("mindmap");
        assert!(svg_mind.svg.contains("Jinrai") && svg_mind.svg.contains("Mermaid"));

        // Unsupported diagram returns None cleanly
        assert!(render_mermaid_to_svg("gitGraph\n  commit", &pal).is_none());

        // Rasterizes cleanly to valid PNG via resvg + tiny-skia, including rendered foreground <text> glyphs!
        let (png, w, h) = rasterize_svg_to_png_bytes(&svg_flow.svg, 1.5).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(w > 100 && h > 100);
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        let bright_pixels = img
            .pixels()
            .filter(|p| p[3] > 200 && p[0] > 180 && p[1] > 180 && p[2] > 180)
            .count();
        assert!(
            bright_pixels > 40,
            "Mermaid SVG <text> must render bright foreground glyphs (got only {bright_pixels} bright pixels)"
        );
    }

    #[test]
    fn builds_table_charts_and_materializes_markdown_diagrams() {
        let sheet = TableSheet::from_raw_rows(
            "Revenue".into(),
            vec![
                vec![CellValue::Text("Month".into()), CellValue::Text("Sales".into())],
                vec![CellValue::Text("Jan".into()), CellValue::Number(120.0)],
                vec![CellValue::Text("Feb".into()), CellValue::Number(185.0)],
                vec![CellValue::Text("Mar".into()), CellValue::Number(240.0)],
            ],
            true,
        );
        let (x, y) = default_chart_columns(&sheet);
        assert_eq!((x, y), (0, 1));
        let rows: Vec<usize> = (0..sheet.rows.len()).collect();
        for kind in ChartKind::ALL {
            let ds = build_chart_dataset_from_sheet(&sheet, &rows, *kind, x, y).unwrap();
            let rendered = render_chart_to_svg(&ds, *kind, &DiagramPalette::light_print());
            assert!(rendered.svg.starts_with("<svg"));
        }

        let dir = tempfile::tempdir().unwrap();
        let md = "Intro\n\n```mermaid\nflowchart LR\n  A[One] --> B[Two]\n```\n\n```chart\ntype: bar\ntitle: Sales\nJan: 10\nFeb: 25\n```\n";
        let mat = materialize_markdown_diagrams(md, dir.path(), &DiagramPalette::dark_default());
        assert!(mat.contains("![Mermaid Flowchart](file://"));
        assert!(mat.contains("![Sales](file://"));
    }
}
