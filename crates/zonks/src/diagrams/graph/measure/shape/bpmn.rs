//! The BPMN element shapes (`bpmn*.ts`, `bpmnShapeCore.ts`). They draw
//! plain in every look.
//!
//! No glyphs: a flowchart vertex with an `icon` becomes an `icon` shape
//! (`getTypeFromVertex`), so `appendGlyph` and the activity's corner icon
//! never run; nor do the activity's `markers`, the data object's
//! `dataDirection`/`isCollection` or the annotation's `attachFace`, which
//! `pickFlowchartLayoutMetadata` drops from the node.
use super::super::geometry::label_origin;
use super::super::style::styles_to_strings;
use super::super::{Measure, Outline, Painted};
use super::{ShapeInput, ShapeState};
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::Result;

const EVENT_DIAMETER: f64 = 36.0;
const GATEWAY_SIZE: f64 = 50.0;
const ACTIVITY_WIDTH: f64 = 100.0;
const ACTIVITY_HEIGHT: f64 = 80.0;
const LABEL_GAP: f64 = 6.0;
const DATA_WIDTH: f64 = 36.0;
const DATA_HEIGHT: f64 = 50.0;
const FOLD: f64 = 10.0;
const STORE_SIZE: f64 = 50.0;

impl Measure<'_> {
    /// `renderBpmnEvent`: one ring (start, end) or two, the end's heavier.
    pub(super) fn bpmn_event(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let (position, rings, stroke) = match input.handler {
            "bpmnStart" => ("start", 1, 1.6),
            "bpmnIntermediate" => ("intermediate", 2, 1.4),
            "bpmnBoundary" => ("boundary", 2, 1.4),
            _ => ("end", 1, 3.4),
        };
        let mut body = Fragment::new();
        let g = body.append_with(
            Fragment::ROOT,
            "g",
            &[("class", "bpmn-event-body"), ("style", &styles_to_strings(input.node).1)],
        );
        for ring in 0..rings {
            body.append_with(
                g,
                "circle",
                &[
                    (
                        "class",
                        if ring == 0 {
                            "bpmn-event-ring"
                        } else {
                            "bpmn-event-ring bpmn-event-ring-inner"
                        },
                    ),
                    ("r", &n(EVENT_DIAMETER / 2.0 - f64::from(ring) * 3.0)),
                    ("style", &format!("stroke-width: {}px;", n(stroke))),
                ],
            );
        }
        let painted = captioned(
            input,
            state,
            &format!("bpmn-event bpmn-event-{position}"),
            body,
            (EVENT_DIAMETER, EVENT_DIAMETER),
        );
        Ok((Outline::Circle(EVENT_DIAMETER / 2.0), painted))
    }

    /// `bpmnGateway`.
    pub(super) fn bpmn_gateway(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let half = n(GATEWAY_SIZE / 2.0);
        let mut body = Fragment::new();
        let g = body.append_with(Fragment::ROOT, "g", &[("class", "bpmn-gateway-body")]);
        body.append_with(
            g,
            "polygon",
            &[
                ("class", "bpmn-gateway-diamond"),
                ("points", &format!("0,-{half} {half},0 0,{half} -{half},0")),
                ("style", &styles_to_strings(input.node).1),
            ],
        );
        let painted = captioned(input, state, "bpmn-gateway", body, (GATEWAY_SIZE, GATEWAY_SIZE));
        Ok((
            Outline::Body {
                w: GATEWAY_SIZE,
                h: GATEWAY_SIZE,
                diamond: true,
            },
            painted,
        ))
    }

    /// `bpmnActivity`: a rounded rect around the label, centred in the
    /// band between the (glyph and marker) insets.
    pub(super) fn bpmn_activity(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, label, bw, bh, .. } = *input;
        // Without an icon or markers both insets are 10.
        let (top_inset, bottom_inset) = (10.0, 10.0);
        let w = f64::max(ACTIVITY_WIDTH, bw + 16.0);
        let h = f64::max(ACTIVITY_HEIGHT, bh + top_inset + bottom_inset);
        let mut body = Fragment::new();
        let g = body.append_with(Fragment::ROOT, "g", &[("class", "bpmn-activity-body")]);
        body.append_with(
            g,
            "rect",
            &[
                ("class", "bpmn-activity-rect"),
                ("x", &n(-w / 2.0)),
                ("y", &n(-h / 2.0)),
                ("width", &n(w)),
                ("height", &n(h)),
                ("rx", "10"),
                ("ry", "10"),
                ("style", &styles_to_strings(node).1),
            ],
        );
        state.bounds.rect(-w / 2.0, -h / 2.0, w, h);
        if bh > 0.0 {
            let centre = ((-h / 2.0 + top_inset) + (h / 2.0 - bottom_inset)) / 2.0;
            below(label, state, centre);
        }
        state.group_class = Some(node_classes(input, "bpmn-activity"));
        Ok((
            Outline::Rect,
            Painted::Split {
                before: body,
                after: Fragment::new(),
            },
        ))
    }

    /// `bpmnDataObject | bpmnDataStore`: a page with a folded corner, or a
    /// cylinder with three rings.
    pub(super) fn bpmn_data(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let style = styles_to_strings(input.node).1;
        let mut body = Fragment::new();
        let g = body.append_with(Fragment::ROOT, "g", &[("class", "bpmn-data-body")]);
        let path = |body: &mut Fragment, class: &str, d: String, style: Option<&str>| {
            let p = body.append_with(g, "path", &[("class", class), ("d", &d)]);
            if let Some(style) = style {
                body.attr(p, "style", style);
            }
        };
        let (class, size) = if input.handler == "bpmnDataObject" {
            let (left, top, right, bottom) = (-DATA_WIDTH / 2.0, -DATA_HEIGHT / 2.0, DATA_WIDTH / 2.0, DATA_HEIGHT / 2.0);
            let (fold_x, fold_y) = (n(right - FOLD), n(top + FOLD));
            let (left, top, right, bottom) = (n(left), n(top), n(right), n(bottom));
            path(
                &mut body,
                "bpmn-data-page",
                format!("M{left},{top} H{fold_x} L{right},{fold_y} V{bottom} H{left} Z"),
                Some(&style),
            );
            path(&mut body, "bpmn-data-fold", format!("M{fold_x},{top} V{fold_y} H{right}"), None);
            ("bpmn-data-object", (DATA_WIDTH, DATA_HEIGHT))
        } else {
            let (half, ry, size) = (STORE_SIZE / 2.0, 6.0, n(STORE_SIZE));
            let (rx, ry_s) = (n(half), n(ry));
            path(
                &mut body,
                "bpmn-store-body",
                format!(
                    "M{},{} a{rx},{ry_s} 0 0 1 {size},0 V{} a{rx},{ry_s} 0 0 1 -{size},0 Z",
                    n(-half),
                    n(-half + ry),
                    n(half - ry)
                ),
                Some(&style),
            );
            for offset in [0.0, 5.0, 10.0] {
                path(
                    &mut body,
                    "bpmn-store-rings",
                    format!("M{},{} a{rx},{ry_s} 0 0 0 {size},0", n(-half), n(-half + ry + offset)),
                    None,
                );
            }
            ("bpmn-data-store", (STORE_SIZE, STORE_SIZE))
        };
        let painted = captioned(input, state, class, body, size);
        Ok((
            Outline::Body {
                w: size.0,
                h: size.1,
                diamond: false,
            },
            painted,
        ))
    }

    /// `bpmnAnnotation`: an open bracket on the left (`attachFace` never
    /// reaches a flowchart node), the label beside it.
    pub(super) fn bpmn_annotation(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { label, bw, bh, .. } = *input;
        let padding = 8.0;
        let h = f64::max(28.0, bh + padding * 2.0);
        let w = bw + padding * 2.0 + 6.0;
        let mut body = Fragment::new();
        let g = body.append_with(Fragment::ROOT, "g", &[("class", "bpmn-annotation-body")]);
        body.append_with(
            g,
            "path",
            &[
                ("class", "bpmn-annotation-bracket"),
                ("d", &format!("M{},{} h-6 V{} h6", n(-w / 2.0 + 6.0), n(-h / 2.0), n(h / 2.0))),
            ],
        );
        let (ox, oy) = label_origin(label);
        let t = (-w / 2.0 + padding + 6.0 - ox, -bh / 2.0 - oy);
        state.bounds.label_at(label, t.0, t.1);
        state.label_translate = Some(t);
        state.label_tight = true;
        let painted = reserve(input, state, "bpmn-annotation", body, (w, h));
        Ok((Outline::Rect, painted))
    }
}

/// `getNodeClasses(node, extra)`, trimmed by DOMPurify.
fn node_classes(input: &ShapeInput<'_>, extra: &str) -> String {
    let look = if input.hand_drawn { "rough-node" } else { "node" };
    format!("{look} {} {extra}", input.node.css_classes)
        .trim_matches(crate::parse::js_space)
        .to_owned()
}

/// `positionLabelBelow(label, bbox, centre)`.
fn below(label: &super::super::LabelBox, state: &mut ShapeState, centre: f64) {
    let (ox, oy) = label_origin(label);
    let t = (-label.width / 2.0 - ox, centre - label.height / 2.0 - oy);
    state.bounds.label_at(label, t.0, t.1);
    state.label_translate = Some(t);
    state.label_tight = true;
}

/// A `drawn` body with its caption below (`positionLabelBelow`) and an
/// empty band of the same height above, so the body stays centred in the
/// reserved box (`reserveBounds`).
fn captioned(input: &ShapeInput<'_>, state: &mut ShapeState, class: &str, body: Fragment, (dw, dh): (f64, f64)) -> Painted {
    let (bw, bh) = (input.bw, input.bh);
    let labelled = bh > 0.0 && !input.node.label.is_empty();
    let band = if labelled { LABEL_GAP + bh } else { 0.0 };
    if labelled {
        below(input.label, state, dh / 2.0 + LABEL_GAP + bh / 2.0);
    }
    let w = f64::max(dw, if labelled { bw } else { 0.0 });
    reserve(input, state, class, body, (w, dh + 2.0 * band))
}

/// `reserveBounds`: the invisible `rect.bpmn-bounds` the node's size is
/// read from, inserted before the body.
fn reserve(input: &ShapeInput<'_>, state: &mut ShapeState, class: &str, body: Fragment, (w, h): (f64, f64)) -> Painted {
    let mut before = Fragment::new();
    before.append_with(
        Fragment::ROOT,
        "rect",
        &[
            ("class", "bpmn-bounds"),
            ("x", &n(-w / 2.0)),
            ("y", &n(-h / 2.0)),
            ("width", &n(w)),
            ("height", &n(h)),
            ("opacity", "0"),
            ("aria-hidden", "true"),
        ],
    );
    before.append_fragment(Fragment::ROOT, &body);
    state.bounds.rect(-w / 2.0, -h / 2.0, w, h);
    state.group_class = Some(node_classes(input, class));
    Painted::Split {
        before,
        after: Fragment::new(),
    }
}

#[cfg(test)]
mod tests;
