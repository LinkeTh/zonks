//! BPMN elements drawn from a look's symbols: the specified body sizes and a
//! caption below the body (the activity and the annotation hold theirs).
use super::super::super::{Measure, Outline, Painted};
use super::super::{ShapeInput, ShapeState};
use super::{fit_label, place_label, position_label};
use crate::looks::Symbol;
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
const STORE_SIZE: f64 = 50.0;

impl Measure<'_> {
    pub(super) fn symbol_bpmn(&self, input: &ShapeInput<'_>, state: &mut ShapeState, symbol: Symbol) -> Result<(Outline, Painted)> {
        let (w, h, class) = match input.handler {
            "bpmnStart" => (EVENT_DIAMETER, EVENT_DIAMETER, "bpmn-event bpmn-event-start"),
            "bpmnIntermediate" => (EVENT_DIAMETER, EVENT_DIAMETER, "bpmn-event bpmn-event-intermediate"),
            "bpmnBoundary" => (EVENT_DIAMETER, EVENT_DIAMETER, "bpmn-event bpmn-event-boundary"),
            "bpmnEnd" => (EVENT_DIAMETER, EVENT_DIAMETER, "bpmn-event bpmn-event-end"),
            "bpmnGateway" => (GATEWAY_SIZE, GATEWAY_SIZE, "bpmn-gateway"),
            "bpmnDataObject" => (DATA_WIDTH, DATA_HEIGHT, "bpmn-data-object"),
            "bpmnDataStore" => (STORE_SIZE, STORE_SIZE, "bpmn-data-store"),
            "bpmnActivity" => {
                let (w, h) = fit_label(input, symbol, ACTIVITY_WIDTH, ACTIVITY_HEIGHT);
                (w, h, "bpmn-activity")
            }
            "bpmnAnnotation" => {
                let (w, h) = fit_label(input, symbol, 22.0, 28.0);
                (w, h, "bpmn-annotation")
            }
            other => anyhow::bail!("shape {other} is not implemented"),
        };
        let (body, points) = self.symbol_layers(input, symbol, w, h)?;
        if input.handler == "bpmnActivity" {
            state.bounds.rect(-w / 2.0, -h / 2.0, w, h);
            place_label(input, state, symbol, w, h);
            state.group_class = Some(node_classes(input, class));
            return Ok((
                Outline::Polygon(points),
                Painted::Split {
                    before: body,
                    after: Fragment::new(),
                },
            ));
        }
        if input.handler == "bpmnAnnotation" {
            place_label(input, state, symbol, w, h);
            return Ok((Outline::Rect, reserve(input, state, class, body, (w, h))));
        }
        let band = if input.bh > 0.0 && !input.node.label.is_empty() {
            LABEL_GAP + input.bh
        } else {
            0.0
        };
        if band > 0.0 {
            position_label(input, state, 0.0, h / 2.0 + LABEL_GAP + input.bh / 2.0);
        }
        let outer_w = if band > 0.0 { w.max(input.bw) } else { w };
        let painted = reserve(input, state, class, body, (outer_w, h + 2.0 * band));
        Ok((Outline::BodyPolygon { w, h, points }, painted))
    }
}

/// `getNodeClasses(node, extra)`, trimmed by DOMPurify.
fn node_classes(input: &ShapeInput<'_>, extra: &str) -> String {
    format!("node {} {extra}", input.node.css_classes)
        .trim_matches(crate::parse::js_space)
        .to_owned()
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
