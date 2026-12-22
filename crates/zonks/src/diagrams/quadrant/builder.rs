//! `QuadrantBuilder`: the configuration, the space of title, axes and
//! quadrants, and the points, quadrants, axis labels and borders.

use super::{Anchor, Db, Label, theme};
use anyhow::Result;
use serde_json::Value;

/// `QuadrantBuilderConfig` from `quadrantChart`.
pub(super) struct Config {
    pub(super) chart_width: f64,
    pub(super) chart_height: f64,
    pub(super) title_padding: f64,
    pub(super) title_font_size: f64,
    quadrant_padding: f64,
    x_axis_label_padding: f64,
    y_axis_label_padding: f64,
    x_axis_label_font_size: f64,
    y_axis_label_font_size: f64,
    quadrant_label_font_size: f64,
    quadrant_text_top_padding: f64,
    pub(super) point_text_padding: f64,
    point_label_font_size: f64,
    point_radius: f64,
    x_axis_position: String,
    y_axis_position: String,
    internal_border: f64,
    external_border: f64,
}

impl Config {
    /// Reads `quadrantChart`.
    pub(super) fn new(qc: &Value) -> Result<Self> {
        // A value of the wrong type is the default.
        let n = |key: &str, default: f64| crate::config::number_or(qc.get(key), default);
        let s = |key: &str, default: &str| qc.get(key).and_then(Value::as_str).unwrap_or(default).to_owned();
        let width = n("chartWidth", 500.0);
        let height = n("chartHeight", 500.0);
        Ok(Config {
            chart_width: width,
            chart_height: height,
            title_padding: n("titlePadding", 10.0),
            title_font_size: n("titleFontSize", 20.0),
            quadrant_padding: n("quadrantPadding", 5.0),
            x_axis_label_padding: n("xAxisLabelPadding", 5.0),
            y_axis_label_padding: n("yAxisLabelPadding", 5.0),
            x_axis_label_font_size: n("xAxisLabelFontSize", 16.0),
            y_axis_label_font_size: n("yAxisLabelFontSize", 16.0),
            quadrant_label_font_size: n("quadrantLabelFontSize", 16.0),
            quadrant_text_top_padding: n("quadrantTextTopPadding", 5.0),
            point_text_padding: n("pointTextPadding", 5.0),
            point_label_font_size: n("pointLabelFontSize", 12.0),
            point_radius: n("pointRadius", 5.0),
            x_axis_position: s("xAxisPosition", "top"),
            y_axis_position: s("yAxisPosition", "left"),
            internal_border: n("quadrantInternalBorderStrokeWidth", 1.0),
            external_border: n("quadrantExternalBorderStrokeWidth", 2.0),
        })
    }
}

/// `build()`'s visibility and `calculateSpace`: where the quadrants go.
pub(super) struct Layout<'a> {
    show_x: bool,
    show_y: bool,
    pub(super) show_title: bool,
    x_pos: &'a str,
    y_left_side: bool,
    title_top: f64,
    q_left: f64,
    q_top: f64,
    q_width: f64,
    q_height: f64,
    pub(super) q_half_w: f64,
    pub(super) q_half_h: f64,
}

impl<'a> Layout<'a> {
    pub(super) fn new(db: &Db, c: &'a Config, qc: &Value) -> Self {
        // `this.config.show… && !!(…)` (the configuration merges in).
        let shown = |key: &str| match qc.get(key) {
            None | Some(Value::Null) => true,
            Some(v) => crate::config::js::truthy(v),
        };
        let show_x = shown("showXAxis") && !(db.x_left.is_empty() && db.x_right.is_empty());
        let show_y = shown("showYAxis") && !(db.y_top.is_empty() && db.y_bottom.is_empty());
        let show_title = shown("showTitle") && !db.title.is_empty();
        let x_pos = if db.points.is_empty() { c.x_axis_position.as_str() } else { "bottom" };
        // `calculateSpace`.
        let x_space = c.x_axis_label_padding * 2.0 + c.x_axis_label_font_size;
        let (x_top, x_bottom) = (
            if x_pos == "top" && show_x { x_space } else { 0.0 },
            if x_pos == "bottom" && show_x { x_space } else { 0.0 },
        );
        let y_space = c.y_axis_label_padding * 2.0 + c.y_axis_label_font_size;
        let y_left_side = c.y_axis_position == "left";
        let (y_left, y_right) = (
            if y_left_side && show_y { y_space } else { 0.0 },
            if c.y_axis_position == "right" && show_y { y_space } else { 0.0 },
        );
        let title_top = if show_title { c.title_font_size + c.title_padding * 2.0 } else { 0.0 };
        let q_left = c.quadrant_padding + y_left;
        let q_top = c.quadrant_padding + x_top + title_top;
        let q_width = c.chart_width - c.quadrant_padding * 2.0 - y_left - y_right;
        let q_height = c.chart_height - c.quadrant_padding * 2.0 - x_top - x_bottom - title_top;
        let (q_half_w, q_half_h) = (q_width / 2.0, q_height / 2.0);
        Self {
            show_x,
            show_y,
            show_title,
            x_pos,
            y_left_side,
            title_top,
            q_left,
            q_top,
            q_width,
            q_height,
            q_half_w,
            q_half_h,
        }
    }
}

impl Layout<'_> {
    /// The length of axis the axis label `label` belongs to: its half of
    /// the axis when centred on it, else the whole axis (jdi #332).
    pub(super) fn axis_extent(&self, label: &Label) -> f64 {
        match (label.rotation == -90.0, label.anchor == Anchor::Middle) {
            (true, true) => self.q_half_h,
            (true, false) => self.q_height,
            (false, true) => self.q_half_w,
            (false, false) => self.q_width,
        }
    }

    /// The quadrants' area, inside the external border's centre line.
    pub(super) fn quadrant_area(&self) -> crate::svg::Bounds {
        crate::svg::Bounds {
            x: self.q_left,
            y: self.q_top,
            w: self.q_width,
            h: self.q_height,
        }
    }
}

/// A data point: centre, fill, radius, label, stroke and stroke width.
/// A point: x, y, fill, radius, label, stroke (only where a style sets
/// one, Mermaid 13 D231), stroke width.
pub(super) type PointShape = (f64, f64, String, f64, Label, Option<String>, String);

/// `getQuadrantPoints`: `scaleLinear().domain([0, 1]).range([a, b])`,
/// d3-interpolate's `a * (1 - t) + b * t`.
pub(super) fn points(db: &Db, c: &Config, tv: &Value, l: &Layout) -> Result<Vec<PointShape>> {
    let lerp = |a: f64, b: f64, t: f64| a * (1.0 - t) + b * t;
    let sx = |v: f64| lerp(l.q_left, l.q_width + l.q_left, v);
    let sy = |v: f64| lerp(l.q_height + l.q_top, l.q_top, v);
    let point_fill = theme(tv, "quadrantPointFill");
    let mut points = vec![];
    // A point with invalid coordinates (NaN) is left out (Mermaid 13).
    for p in db.points.iter().filter(|p| p.x.is_finite()) {
        // `{...classStyles, ...point}`.
        let mut st = db
            .classes
            .iter()
            .find(|(n, _)| *n == p.class_name)
            .map(|(_, s)| s.clone())
            .unwrap_or_default();
        let own = &p.styles;
        if own.radius.is_some() {
            st.radius = own.radius;
        }
        if own.color.is_some() {
            st.color.clone_from(&own.color);
        }
        if own.stroke_color.is_some() {
            st.stroke_color.clone_from(&own.stroke_color);
        }
        if own.stroke_width.is_some() {
            st.stroke_width.clone_from(&own.stroke_width);
        }
        let (x, y) = (sx(p.x), sy(p.y));
        points.push((
            x,
            y,
            st.color.clone().unwrap_or_else(|| point_fill.clone()),
            st.radius.unwrap_or(c.point_radius),
            Label {
                text: p.text.clone(),
                fill: theme(tv, "quadrantPointTextFill"),
                x,
                y: y + c.point_text_padding,
                font_size: c.point_label_font_size,
                anchor: Anchor::Middle,
                top: true,
                rotation: 0.0,
                lines: vec![],
                stack_up: false,
                boxed: None,
            },
            st.stroke_color.clone(),
            st.stroke_width.clone().unwrap_or_else(|| "0px".into()),
        ));
    }
    Ok(points)
}

/// `getQuadrants`: corner, fill and label of each quadrant.
pub(super) fn quadrants(db: &Db, c: &Config, tv: &Value, l: &Layout) -> Result<Vec<(f64, f64, String, Label)>> {
    let mut quadrants = vec![];
    for (i, (x, y)) in [
        (l.q_left + l.q_half_w, l.q_top),
        (l.q_left, l.q_top),
        (l.q_left, l.q_top + l.q_half_h),
        (l.q_left + l.q_half_w, l.q_top + l.q_half_h),
    ]
    .into_iter()
    .enumerate()
    {
        let (ty, top) = if db.points.is_empty() {
            (y + l.q_half_h / 2.0, false)
        } else {
            (y + c.quadrant_text_top_padding, true)
        };
        quadrants.push((
            x,
            y,
            theme(tv, &format!("quadrant{}Fill", i + 1)),
            Label {
                text: db.quadrants[i].clone(),
                fill: theme(tv, &format!("quadrant{}TextFill", i + 1)),
                x: x + l.q_half_w / 2.0,
                y: ty,
                font_size: c.quadrant_label_font_size,
                anchor: Anchor::Middle,
                top,
                rotation: 0.0,
                lines: vec![],
                stack_up: false,
                boxed: None,
            },
        ));
    }
    Ok(quadrants)
}

/// `getAxisLabels`.
pub(super) fn axis_labels(db: &Db, c: &Config, tv: &Value, l: &Layout) -> Result<Vec<Label>> {
    let mut axis = vec![];
    let x_middle = !db.x_right.is_empty();
    let y_middle = !db.y_top.is_empty();
    let x_label_y = if l.x_pos == "top" {
        c.x_axis_label_padding + l.title_top
    } else {
        c.x_axis_label_padding + l.q_top + l.q_height + c.quadrant_padding
    };
    let x_fill = theme(tv, "quadrantXAxisTextFill");
    let y_fill = theme(tv, "quadrantYAxisTextFill");
    let quarter = |middle: bool, half: f64| if middle { half / 2.0 } else { 0.0 };
    if !db.x_left.is_empty() && l.show_x {
        axis.push(Label {
            text: db.x_left.clone(),
            fill: x_fill.clone(),
            x: l.q_left + quarter(x_middle, l.q_half_w),
            y: x_label_y,
            font_size: c.x_axis_label_font_size,
            anchor: Anchor::left_or_middle(x_middle),
            top: true,
            rotation: 0.0,
            lines: vec![],
            stack_up: l.x_pos == "top",
            boxed: None,
        });
    }
    if !db.x_right.is_empty() && l.show_x {
        axis.push(Label {
            text: db.x_right.clone(),
            fill: x_fill.clone(),
            x: l.q_left + l.q_half_w + quarter(x_middle, l.q_half_w),
            y: x_label_y,
            font_size: c.x_axis_label_font_size,
            anchor: Anchor::left_or_middle(x_middle),
            top: true,
            rotation: 0.0,
            lines: vec![],
            stack_up: l.x_pos == "top",
            boxed: None,
        });
    }
    let y_label_x = if l.y_left_side {
        c.y_axis_label_padding
    } else {
        c.y_axis_label_padding + l.q_left + l.q_width + c.quadrant_padding
    };
    if !db.y_bottom.is_empty() && l.show_y {
        axis.push(Label {
            text: db.y_bottom.clone(),
            fill: y_fill.clone(),
            x: y_label_x,
            y: l.q_top + l.q_height - quarter(y_middle, l.q_half_h),
            font_size: c.y_axis_label_font_size,
            anchor: Anchor::left_or_middle(y_middle),
            top: true,
            rotation: -90.0,
            lines: vec![],
            stack_up: l.y_left_side,
            boxed: None,
        });
    }
    if !db.y_top.is_empty() && l.show_y {
        axis.push(Label {
            text: db.y_top.clone(),
            fill: y_fill.clone(),
            x: y_label_x,
            y: l.q_top + l.q_half_h - quarter(y_middle, l.q_half_h),
            font_size: c.y_axis_label_font_size,
            anchor: Anchor::left_or_middle(y_middle),
            top: true,
            rotation: -90.0,
            lines: vec![],
            stack_up: l.y_left_side,
            boxed: None,
        });
    }
    Ok(axis)
}

/// `getBorders`: stroke, width and ends of the six border lines.
pub(super) fn borders<'a>(c: &Config, l: &Layout, ext: &'a str, int: &'a str) -> [(&'a str, f64, f64, f64, f64, f64); 6] {
    let half = c.external_border / 2.0;
    [
        (ext, c.external_border, l.q_left - half, l.q_top, l.q_left + l.q_width + half, l.q_top),
        (
            ext,
            c.external_border,
            l.q_left + l.q_width,
            l.q_top + half,
            l.q_left + l.q_width,
            l.q_top + l.q_height - half,
        ),
        (
            ext,
            c.external_border,
            l.q_left - half,
            l.q_top + l.q_height,
            l.q_left + l.q_width + half,
            l.q_top + l.q_height,
        ),
        (ext, c.external_border, l.q_left, l.q_top + half, l.q_left, l.q_top + l.q_height - half),
        (
            int,
            c.internal_border,
            l.q_left + l.q_half_w,
            l.q_top + half,
            l.q_left + l.q_half_w,
            l.q_top + l.q_height - half,
        ),
        (
            int,
            c.internal_border,
            l.q_left + half,
            l.q_top + l.q_half_h,
            l.q_left + l.q_width - half,
            l.q_top + l.q_half_h,
        ),
    ]
}
