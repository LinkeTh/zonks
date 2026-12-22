//! What the groups around the painted elements state for them
//! ([`crate::output::paint::inherit`]): the labels' font on the `g.root`
//! (or a block diagram's `g.block`), and on the groups of the nodes, the
//! edges and the edge labels the paint most of their elements share. Every
//! element without such a value of its own keeps the one it had.
use super::super::Painting;
use super::nodes::{Node, Place};
use super::{Arc, Inherited, Paint, Painted, Style};
use crate::diagrams::graph::measure::{MeasuredNode, Painted as Shape};
use crate::output::paint::inherit::hoist;
use crate::output::svg_text::TextLabel;
use std::borrow::Cow;

/// What a diagram's groups state.
#[derive(Default)]
pub(crate) struct Groups {
    /// The group around the others: the labels' font.
    pub(crate) root: Arc<Painted>,
    /// `g.nodes`: the default shape's fill and stroke, the labels' colour.
    pub(crate) nodes: Arc<Painted>,
    /// `g.edgePaths`: the arrowheads' fill and stroke, the edges' width.
    pub(crate) paths: Arc<Painted>,
    /// `g.edgeLabels`: the labels' fill and stroke.
    pub(crate) labels: Arc<Painted>,
}

/// Whether the user's declarations size text (relative sizes would then
/// refer to another one).
fn sizes_text(p: &Painting) -> bool {
    let sizes = |styles: &str| styles.contains("font-size") || styles.contains("font:");
    let any = |styles: &[String]| styles.iter().any(|s| sizes(s));
    p.data
        .nodes
        .iter()
        .any(|n| any(&n.css_compiled_styles) || n.css_styles.as_deref().is_some_and(any))
        || p.data
            .edges
            .iter()
            .any(|e| any(&e.css_compiled_styles) || any(&e.style) || e.label_style.as_deref().is_some_and(any))
}

impl Style {
    /// The groups' paint of the drawing `p`.
    pub(crate) fn groups(&self, p: &Painting) -> Groups {
        let r = &self.rules;
        // Without the root's rules nothing says what the elements inherit.
        if r.root.is_empty() {
            return Groups::default();
        }
        let font = self.label_font(p);
        let sized = !sizes_text(p);
        let mut key = self.key('g').flag(sized);
        for (name, value) in font.iter().flatten() {
            key = key.text(name).text(value);
        }
        let root = self.memo(key, || {
            let mut font = Paint::of_declarations(font.iter().flatten().map(|(name, value)| (*name, &**value)));
            if !sized {
                font.remove("font-size");
            }
            self.stating(font, &Arc::default())
        });
        // A group that states nothing of its own.
        let below = Arc::new(Painted {
            paint: Paint::default(),
            settled: hoist(&Paint::default(), &r.root, &root.settled.inner),
        });
        if !self.family.flowchart_like() {
            return Groups {
                nodes: below.clone(),
                paths: below.clone(),
                labels: below,
                root,
            };
        }
        let of = |kind: char, values: &dyn Fn() -> Paint| {
            let key = self.key(kind).number(root.settled.inner.id());
            self.memo(key, || self.stating(values(), &root.settled.inner))
        };
        let look = r.look_name.is_some();
        // Icon and image nodes and embedded diagrams have none of it.
        let plain = |n: &&MeasuredNode| n.group_class.is_none() && !matches!(n.painted, Shape::Embed(_) | Shape::Split { .. });
        let shapes = p.measured.iter().flatten().filter(plain).count();
        let shared = shapes * 2 > p.measured.iter().flatten().count();
        Groups {
            nodes: if !shared {
                below
            } else {
                of('N', &|| {
                    let node = Node {
                        classes: "node default",
                        look,
                        this_look: look,
                        slot: None,
                    };
                    let shape = self.node_element("rect", "", None, &node, Place::default()).resolve(None);
                    shape.only(&["fill", "stroke", "stroke-width"])
                })
            },
            paths: of('P', &|| {
                let edge = self.edge_path_rules("edge-thickness-normal edge-pattern-solid path flowchart-link", look);
                r.marker.clone().over(&edge.only(&["stroke-width"]))
            }),
            labels: of('L', &|| {
                let mut text = r.label_text.only(&["fill"]);
                text.layer(&Paint::of(&[("stroke", "none")]));
                text
            }),
            root,
        }
    }

    /// The font most labels are drawn with, as the text states it: the
    /// first label's.
    fn label_font<'p>(&self, p: &'p Painting) -> Option<[(&'static str, Cow<'p, str>); 6]> {
        let nodes = p.measured.iter().flatten().map(|n| &n.label);
        let labels = nodes
            .chain(p.group_labels.iter().flatten())
            .chain(p.edge_labels.iter().flatten())
            .filter_map(|l| l.html.as_ref())
            .map(|h| &h.text)
            .find(|t: &&TextLabel| !t.lines.is_empty());
        labels.map(crate::output::svg_text::font)
    }

    /// `values` stated by a group below `above`.
    fn stating(&self, values: Paint, above: &Arc<Inherited>) -> Painted {
        Painted {
            settled: hoist(&values, &self.rules.root, above),
            paint: values,
        }
    }
}
