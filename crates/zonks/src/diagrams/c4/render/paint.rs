//! The C4 paint (Mermaid 13's SVG, jdi #697): the rules of
//! `diagrams/c4/styles.js` ([`crate::theme::stylesheet::families::c4`]) and
//! the shared `styles.ts` rules that reach a C4 element, written by the
//! drawing code on what it creates, each element's own `style` over them
//! ([`crate::output::paint::inline_styles`]); the relationship arrowheads
//! drawn in place.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{EdgeEnd, MarkerSpec, Orient, Paint, arrowhead, inline_styles};
use crate::theme::stylesheet::families::c4::Theme;

fn has(classes: &str, class: &str) -> bool {
    classes.split_ascii_whitespace().any(|c| c == class)
}

/// The rules' paint for one render, by what they select. Without the
/// render id the stylesheet was scoped by (the renderer omits the literal
/// id `id`, which only a native theme restores,
/// [`crate::output::restore_scope_id`]) the rules style nothing: every
/// paint is empty.
#[derive(Default)]
pub(super) struct Paints {
    /// `svg{font-family:${fontFamily};font-size:${fontSize}}`.
    svg: Paint,
    /// `.person{stroke:${personBorder};fill:${personBkg}}`.
    person: Paint,
    /// `.c4-shape .basic,.c4-shape rect,… {stroke-width:2px}`.
    stroke: Paint,
    /// `.c4-shape .label,.c4-shape .label text{color:inherit;fill:currentColor}`.
    label: Paint,
    /// `.c4-shape .label .c4-name{font-weight:bold}`.
    name: Paint,
    /// `.c4-shape .label .c4-type{font-size:0.75em}`.
    kind: Paint,
    /// `.c4-shape .label .c4-descr{font-size:0.82em}`.
    descr: Paint,
    /// `.c4-shape.c4-${type} .label{font-family;font-size;font-weight}`
    /// by element type.
    fonts: Vec<(String, Paint)>,
}

impl Paints {
    pub(super) fn new(t: &Theme, scoped: bool) -> Self {
        if !scoped {
            return Self::default();
        }
        Paints {
            svg: t.shared.svg.clone(),
            person: t.person.clone(),
            stroke: Paint::checked::<&str>(&[("stroke-width", "2px")]),
            label: Paint::checked::<&str>(&[("color", "inherit"), ("fill", "currentColor")]),
            name: Paint::checked::<&str>(&[("font-weight", "bold")]),
            kind: Paint::checked::<&str>(&[("font-size", "0.75em")]),
            descr: Paint::checked::<&str>(&[("font-size", "0.82em")]),
            fonts: t.label_fonts.clone(),
        }
    }

    /// The paint outside the shapes: `svg{…}` for an `<svg>` (a label
    /// icon), `.person{…}`.
    fn outside(&self, tag: &str, classes: &str) -> Paint {
        let mut paint = if tag == "svg" { self.svg.clone() } else { Paint::default() };
        if has(classes, "person") {
            paint.layer(&self.person);
        }
        paint
    }

    /// The paint of an element inside a shape (`.c4-shape X`), inside its
    /// label (`in_label`) or not; `font` is the shape type's label font.
    fn inside(&self, tag: &str, classes: &str, in_label: bool, font: &Paint) -> Paint {
        let mut paint = self.outside(tag, classes);
        if has(classes, "basic") || matches!(tag, "rect" | "path" | "circle" | "ellipse" | "line") {
            paint.layer(&self.stroke);
        }
        let label = has(classes, "label");
        if label || (in_label && tag == "text") {
            paint.layer(&self.label);
        }
        if label {
            paint.layer(font);
        }
        if in_label {
            for (class, rule) in [("c4-name", &self.name), ("c4-type", &self.kind), ("c4-descr", &self.descr)] {
                if has(classes, class) {
                    paint.layer(rule);
                }
            }
        }
        paint
    }

    /// The label font of a shape of classes `classes` (`c4-${type}`).
    fn font(&self, classes: &str) -> Paint {
        let mut font = Paint::default();
        for (kind, paint) in &self.fonts {
            if classes.split_ascii_whitespace().any(|c| c.strip_prefix("c4-") == Some(kind.as_str())) {
                font.layer(paint);
            }
        }
        font
    }

    /// What the drawing code appended at `node` (a text, a label with
    /// inline boxes, a relationship line) painted: an `<svg>` and a
    /// `.person` take their rule, each element's own `style` over it.
    pub(super) fn drawn(&self, dom: &mut Dom, node: NodeId) {
        inline_styles(dom, node, &|d, n| {
            let paint = self.outside(d.tag(n).unwrap_or_default(), d.get_attr(n, "class").unwrap_or_default());
            (!paint.is_empty()).then_some(paint)
        });
    }

    /// A shape's node group `node` (`.c4-shape`) and everything in it,
    /// painted as the C4 rules reach each element by its tag, classes and
    /// whether it is inside the shape's `.label`.
    pub(super) fn shape(&self, dom: &mut Dom, node: NodeId) {
        let classes = dom.get_attr(node, "class").unwrap_or_default();
        let font = self.font(classes);
        let mut ruled: rustc_hash::FxHashMap<NodeId, Paint> = Default::default();
        let own = self.outside(dom.tag(node).unwrap_or_default(), classes);
        if !own.is_empty() {
            ruled.insert(node, own);
        }
        // The node's descendants with whether each is in a `.label`.
        let mut stack: Vec<(NodeId, bool)> = dom.children(node).iter().map(|&c| (c, false)).collect();
        while let Some((n, in_label)) = stack.pop() {
            if !dom.is_element(n) {
                continue;
            }
            let classes = dom.get_attr(n, "class").unwrap_or_default();
            let paint = self.inside(dom.tag(n).unwrap_or_default(), classes, in_label, &font);
            let inner = in_label || has(classes, "label");
            stack.extend(dom.children(n).iter().map(|&c| (c, inner)));
            if !paint.is_empty() {
                ruled.insert(n, paint);
            }
        }
        inline_styles(dom, node, &|_, n| ruled.get(&n).cloned());
    }
}

/// A relationship's arrowhead (`arrowhead` at its end, `arrowend` at its
/// start: `insertArrowHead`, `insertArrowEnd`) drawn in place after
/// `edge`, at `(x, y)` along `angle` degrees.
pub(super) fn arrow(dom: &mut Dom, edge: NodeId, marker_path: Option<&Paint>, end: bool, (x, y): (f64, f64), angle: f64) {
    const COMMON: MarkerSpec = MarkerSpec {
        view_box: None,
        reference: (9.0, 5.0),
        size: (12.0, 12.0),
        stroke_units: false,
        orient: Orient::Auto,
        aspect: None,
        bounds: Some((0.0, 0.5, 10.0, 9.5)),
    };
    let (spec, d) = if end {
        (COMMON, "M 0 0.5 L 10 5 L 0 9.5 L 2.5 5 z")
    } else {
        (
            MarkerSpec {
                reference: (1.0, 5.0),
                ..COMMON
            },
            "M 10 0.5 L 0 5 L 10 9.5 L 7.5 5 z",
        )
    };
    // A stroked head (`marker path` under a native theme) reaches past the
    // marker's viewport, which clips it.
    let spec = MarkerSpec {
        bounds: spec.bounds.filter(|_| marker_path.is_none()),
        ..spec
    };
    let at = EdgeEnd { x, y, angle, start: !end };
    let content = arrowhead(dom, edge, "marker", &spec, at, 1.0);
    let path = dom.append(content, "path");
    dom.attr(path, "d", d);
    if let Some(paint) = marker_path {
        paint.write(dom, path, None);
    }
}
