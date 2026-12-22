//! The radar's paint, written by the painter (Mermaid 13's SVG, jdi #697):
//! the theme values `diagrams/radar/styles.ts` fills in (the theme's
//! `radar` block under the diagram's `radar` options, one curve and legend
//! colour per scale colour), read once per render into [`Theme`], and its
//! rules as one paint per element kind.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{Paint, label};
use crate::theme::stylesheet::{clean_and_merge, default_theme_under_config, field};
use crate::theme::vars::{number, upto};
use anyhow::{Context, Result};
use serde_json::Value;

/// The theme values a radar render reads: the text measurement's and the
/// paint of each element kind.
pub(super) struct Theme {
    /// `themeVariables.fontFamily`, the labels' font.
    pub(super) family: String,
    /// `themeVariables.radar.axisLabelFontSize` (12 unless a number).
    pub(super) axis_label_size: f64,
    /// `themeVariables.radar.legendFontSize` (12 unless a number).
    pub(super) legend_size: f64,
    /// `themeVariables.fontSize` in pixels (16 unless one).
    pub(super) title_size: f64,
    /// `themeVariables.textColor`: the colour of a label with inline boxes.
    pub(super) text_color: Option<String>,
    /// `svg` rule of `styles.ts`: an inline icon's `<svg>`.
    nested_svg: Paint,
    title: Paint,
    axis_line: Paint,
    axis_label: Paint,
    graticule: Paint,
    legend_text: Paint,
    /// One per scale colour (`THEME_COLOR_LIMIT`).
    curves: Vec<Paint>,
    legend_boxes: Vec<Paint>,
}

impl Theme {
    pub(super) fn new(cfg: &Value) -> Result<Self> {
        let tv = &cfg["themeVariables"];
        let radar_vars = &tv["radar"];
        let size = |key: &str| crate::config::number_or(radar_vars.get(key), 12.0);
        let theme = default_theme_under_config(cfg).map_err(anyhow::Error::msg)?;
        let radar = clean_and_merge(theme.get("radar"), tv.get("radar"));
        let r = |key: &str| field(&radar, key);
        let curve_opacity = r("curveOpacity");
        let mut curves = vec![];
        let mut legend_boxes = vec![];
        for i in upto(number(&theme.get("THEME_COLOR_LIMIT").cloned())) {
            let color = field(&theme, &format!("cScale{i}"));
            curves.push(curve(&color, &curve_opacity, &r("curveStrokeWidth"))?);
            legend_boxes.push(legend_box(&color, &curve_opacity)?);
        }
        Ok(Self {
            family: tv["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned(),
            axis_label_size: size("axisLabelFontSize"),
            legend_size: size("legendFontSize"),
            title_size: crate::config::js::parse_font_size(&tv["fontSize"]).unwrap_or(16.0),
            text_color: tv["textColor"].as_str().map(str::to_owned),
            nested_svg: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
            title: title(&field(&theme, "fontSize"), &field(&theme, "titleColor"))?,
            axis_line: Paint::theme(&[("stroke", &r("axisColor")), ("stroke-width", &r("axisStrokeWidth"))]),
            axis_label: axis_label(&r("axisLabelFontSize"), &r("axisColor"))?,
            graticule: graticule(&r("graticuleColor"), &r("graticuleOpacity"), &r("graticuleStrokeWidth"))?,
            legend_text: legend_text(&r("legendFontSize"))?,
            curves,
            legend_boxes,
        })
    }

    /// `.radarTitle` (a `<text>`, or the group of a label with inline boxes).
    pub(super) fn title(&self, dom: &mut Dom, node: NodeId) {
        self.label(dom, node, &self.title);
    }

    /// `.radarAxisLine`.
    pub(super) fn axis_line(&self, dom: &mut Dom, node: NodeId) {
        self.axis_line.write(dom, node, None);
    }

    /// `.radarAxisLabel`.
    pub(super) fn axis_label(&self, dom: &mut Dom, node: NodeId) {
        self.label(dom, node, &self.axis_label);
    }

    /// `.radarGraticule`.
    pub(super) fn graticule(&self, dom: &mut Dom, node: NodeId) {
        self.graticule.write(dom, node, None);
    }

    /// `.radarLegendText`.
    pub(super) fn legend_text(&self, dom: &mut Dom, node: NodeId) {
        self.label(dom, node, &self.legend_text);
    }

    /// `.radarCurve-${i}`: no rule past the scale colours.
    pub(super) fn curve(&self, dom: &mut Dom, node: NodeId, i: usize) {
        if let Some(p) = self.curves.get(i) {
            p.write(dom, node, None);
        }
    }

    /// `.radarLegendBox-${i}`.
    pub(super) fn legend_box(&self, dom: &mut Dom, node: NodeId, i: usize) {
        if let Some(p) = self.legend_boxes.get(i) {
            p.write(dom, node, None);
        }
    }

    /// A label's paint on its element; a label with inline boxes keeps its
    /// own text paint (inline styles of `output::svg_text`, written as
    /// attributes), its icons' `<svg>`s the `svg` rule's.
    fn label(&self, dom: &mut Dom, node: NodeId, paint: &Paint) {
        paint.write(dom, node, None);
        label(dom, node, &self.nested_svg);
    }
}

/// `.radarTitle{font-size:${theme.fontSize};color:${theme.titleColor};dominant-baseline:hanging;text-anchor:middle;}`
fn title(font_size: &str, color: &str) -> Result<Paint> {
    Ok(Paint::theme(&[
        ("font-size", font_size),
        ("color", color),
        ("dominant-baseline", "hanging"),
        ("text-anchor", "middle"),
    ]))
}

/// `.radarAxisLabel{font-size:${axisLabelFontSize}px;color:${axisColor};}`
fn axis_label(font_size: &str, color: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("font-size", &format!("{font_size}px")), ("color", color)]))
}

/// `.radarGraticule{fill:${graticuleColor};fill-opacity:${graticuleOpacity};stroke:${graticuleColor};stroke-width:${graticuleStrokeWidth};}`
fn graticule(color: &str, opacity: &str, width: &str) -> Result<Paint> {
    Ok(Paint::theme(&[
        ("fill", color),
        ("fill-opacity", opacity),
        ("stroke", color),
        ("stroke-width", width),
    ]))
}

/// `.radarLegendText{text-anchor:start;font-size:${legendFontSize}px;dominant-baseline:hanging;}`
fn legend_text(font_size: &str) -> Result<Paint> {
    Ok(Paint::theme(&[
        ("text-anchor", "start"),
        ("font-size", &format!("{font_size}px")),
        ("dominant-baseline", "hanging"),
    ]))
}

/// `.radarCurve-${i}{color:${color};fill:${color};fill-opacity:${curveOpacity};stroke:${color};stroke-width:${curveStrokeWidth};}`
fn curve(color: &str, opacity: &str, width: &str) -> Result<Paint> {
    Ok(Paint::theme(&[
        ("color", color),
        ("fill", color),
        ("fill-opacity", opacity),
        ("stroke", color),
        ("stroke-width", width),
    ]))
}

/// `.radarLegendBox-${i}{fill:${color};fill-opacity:${curveOpacity};stroke:${color};}`
fn legend_box(color: &str, opacity: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("fill", color), ("fill-opacity", opacity), ("stroke", color)]))
}
