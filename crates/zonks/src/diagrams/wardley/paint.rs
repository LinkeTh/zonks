//! The Wardley map's paint, written by the painter (Mermaid 13's SVG, jdi
//! #697): the theme values `diagrams/wardley/styles.ts` fills in (the
//! theme's `wardley` block under the diagram's `wardley` options), read
//! once per render into [`Paints`], its rules as one paint per element
//! kind, and the arrowheads drawn in place.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{EdgeEnd, MarkerSpec, Orient, Paint, arrowhead, inline_styles};
use crate::theme::stylesheet::{clean_and_merge, default_theme_under_config, field};
use anyhow::Result;
use serde_json::Value;

/// The element kinds whose paint a rule of `styles.ts` gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Background,
    AxisLine,
    AxisLabel,
    StageLabel,
    GridLine,
    NodeCircle,
    NodeLabel,
    Link,
    DashedLink,
    LinkLabel,
    AnnotationLine,
    AnnotationCircle,
    AnnotationText,
    AnnotationsBoxRect,
    AnnotationsBoxText,
    PipelineBox,
    NoteText,
}

/// The paint of each element kind a Wardley render draws.
pub(super) struct Paints {
    /// `svg` rule of `styles.ts`: an inline icon's `<svg>`.
    nested_svg: Paint,
    background: Paint,
    axis_line: Paint,
    axis_text: Paint,
    grid_line: Paint,
    node_circle: Paint,
    node_label: Paint,
    link: Paint,
    dashed: Paint,
    annotation_line: Paint,
    annotation_shape: Paint,
    annotation_text: Paint,
    pipeline_box: Paint,
}

impl Paints {
    pub(super) fn new(cfg: &Value) -> Result<Self> {
        let theme = default_theme_under_config(cfg).map_err(anyhow::Error::msg)?;
        let w = clean_and_merge(theme.get("wardley"), cfg.get("themeVariables").and_then(|v| v.get("wardley")));
        let v = |key: &str| field(&w, key);
        Ok(Self {
            nested_svg: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
            background: fill(&v("backgroundColor"))?,
            axis_line: stroke(&v("axisColor"))?,
            axis_text: fill(&v("axisTextColor"))?,
            grid_line: stroke(&v("gridColor"))?,
            node_circle: shape(&v("componentFill"), &v("componentStroke"))?,
            node_label: fill(&v("componentLabelColor"))?,
            link: stroke(&v("linkStroke"))?,
            dashed: Paint::theme(&[("stroke-dasharray", "4 4")]),
            annotation_line: stroke(&v("annotationStroke"))?,
            annotation_shape: shape(&v("annotationFill"), &v("annotationStroke"))?,
            annotation_text: fill(&v("annotationTextColor"))?,
            pipeline_box: stroke(&v("componentStroke"))?,
        })
    }

    /// The paint of `kind`:
    /// - `.wardley-background{fill:${backgroundColor};}`
    /// - `.wardley-axes line,.wardley-axes path{stroke:${axisColor};}`
    /// - `.wardley-axis-label{fill:${axisTextColor};}`
    /// - `.wardley-stage-label{fill:${axisTextColor};}`
    /// - `.wardley-grid line{stroke:${gridColor};}`
    /// - `.wardley-node circle{fill:${componentFill};stroke:${componentStroke};}`
    /// - `.wardley-node-label{fill:${componentLabelColor};}`
    /// - `.wardley-link{stroke:${linkStroke};}`
    /// - `.wardley-link--dashed{stroke-dasharray:4 4;}` (over `.wardley-link`)
    /// - `.wardley-link-label{fill:${axisTextColor};}`
    /// - `.wardley-annotation-line{stroke:${annotationStroke};}`
    /// - `.wardley-annotation circle{fill:${annotationFill};stroke:${annotationStroke};}`
    /// - `.wardley-annotation text{fill:${annotationTextColor};}`
    /// - `.wardley-annotations-box rect{fill:${annotationFill};stroke:${annotationStroke};}`
    /// - `.wardley-annotations-box text{fill:${annotationTextColor};}`
    /// - `.wardley-pipeline-box{stroke:${componentStroke};}`
    /// - `.wardley-notes text{fill:${axisTextColor};}`
    ///
    /// `.wardley-trend line{stroke:${evolutionStroke};}` selects a line in a
    /// `.wardley-trend` element, which is the line itself: it paints
    /// nothing.
    fn of(&self, kind: Kind) -> Paint {
        match kind {
            Kind::Background => self.background.clone(),
            Kind::AxisLine => self.axis_line.clone(),
            Kind::AxisLabel | Kind::StageLabel | Kind::LinkLabel | Kind::NoteText => self.axis_text.clone(),
            Kind::GridLine => self.grid_line.clone(),
            Kind::NodeCircle => self.node_circle.clone(),
            Kind::NodeLabel => self.node_label.clone(),
            Kind::Link => self.link.clone(),
            Kind::DashedLink => self.link.clone().over(&self.dashed),
            Kind::AnnotationLine => self.annotation_line.clone(),
            Kind::AnnotationCircle | Kind::AnnotationsBoxRect => self.annotation_shape.clone(),
            Kind::AnnotationText | Kind::AnnotationsBoxText => self.annotation_text.clone(),
            Kind::PipelineBox => self.pipeline_box.clone(),
        }
    }

    /// Writes `kind`'s paint on `node`.
    pub(super) fn paint(&self, dom: &mut Dom, node: NodeId, kind: Kind) {
        self.of(kind).write(dom, node, None);
    }

    /// A label with inline boxes drawn where a text would be: its group
    /// takes the paint of the text's class (`own`), the label's texts that
    /// of a group rule over texts (`texts`), under their own inline styles
    /// (`output::svg_text`, written as attributes); its icons' `<svg>`s the
    /// `svg` rule's.
    pub(super) fn label(&self, dom: &mut Dom, group: NodeId, own: Option<Kind>, texts: Option<Kind>) {
        if let Some(kind) = own {
            self.paint(dom, group, kind);
        }
        let text_paint = texts.map(|k| self.of(k));
        let children: Vec<NodeId> = dom.children(group).to_vec();
        for child in children {
            inline_styles(dom, child, &|dom, n| match dom.tag(n) {
                Some("svg") => Some(self.nested_svg.clone()),
                Some("text") => text_paint.clone(),
                _ => None,
            });
        }
    }
}

/// `fill:${color}`.
fn fill(color: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("fill", color)]))
}

/// `stroke:${color}`.
fn stroke(color: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("stroke", color)]))
}

/// `fill:${fill};stroke:${stroke}`.
fn shape(fill: &str, stroke: &str) -> Result<Paint> {
    Ok(Paint::theme(&[("fill", fill), ("stroke", stroke)]))
}

/// An arrowhead of the map (`wardleyRenderer.ts`'s markers: a 10×10 view
/// box, the reference at (`ref_x`, 5), `size` user units per stroke width).
pub(super) struct Arrow {
    pub(super) size: f64,
    pub(super) ref_x: f64,
    pub(super) path: &'static str,
    pub(super) orient: Orient,
}

/// The trends' arrow (`arrow-<id>`).
pub(super) const TREND_ARROW: Arrow = Arrow {
    size: 6.0,
    ref_x: 9.0,
    path: "M 0 0 L 10 5 L 0 10 z",
    orient: Orient::AutoStartReverse,
};
/// A link's end arrow (`link-arrow-end-<id>`).
pub(super) const LINK_END: Arrow = Arrow {
    size: 5.0,
    ref_x: 9.0,
    path: "M 0 0 L 10 5 L 0 10 z",
    orient: Orient::Auto,
};
/// A link's start arrow (`link-arrow-start-<id>`).
pub(super) const LINK_START: Arrow = Arrow {
    size: 5.0,
    ref_x: 1.0,
    path: "M 10 0 L 0 5 L 10 10 z",
    orient: Orient::Auto,
};

/// Draws `arrow`, filled with `color`, at the start or end of the line
/// `(x1, y1)–(x2, y2)` (stroke width 1) right after the line `after`.
pub(super) fn draw_arrow(dom: &mut Dom, after: NodeId, arrow: &Arrow, color: &str, (x1, y1, x2, y2): (f64, f64, f64, f64), start: bool) {
    let spec = MarkerSpec {
        view_box: Some((0.0, 0.0, 10.0, 10.0)),
        reference: (arrow.ref_x, 5.0),
        size: (arrow.size, arrow.size),
        stroke_units: true,
        orient: arrow.orient,
        aspect: None,
        bounds: Some((0.0, 0.0, 10.0, 10.0)),
    };
    let angle = zonks_num::math::atan2(y2 - y1, x2 - x1).to_degrees();
    let (x, y) = if start { (x1, y1) } else { (x2, y2) };
    let g = arrowhead(dom, after, "marker", &spec, EdgeEnd { x, y, angle, start }, 1.0);
    let p = dom.append(g, "path");
    dom.attr(p, "d", arrow.path);
    dom.attr(p, "fill", color);
    dom.attr(p, "stroke", "none");
}
