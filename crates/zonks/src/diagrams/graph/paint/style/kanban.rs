//! Kanban boards' rules (`diagrams/kanban/styles.ts`,
//! `theme/stylesheet/families/kanban.rs`) per element kind: one colour
//! section per scale colour (`section-<n>`, from `-1`).
use super::state::StatePlace;
use super::{Layers, Paint, Style, has};
use crate::output::dom::{Dom, NodeId};
use crate::theme::stylesheet::{Options, filled};
use crate::theme::vars::{Key, Res, darken, lighten, number, to_string, upto};

/// One section's rules.
#[derive(Default)]
struct Section {
    /// `.section-<n> rect,… path,… circle,… polygon{fill:${adjusted};stroke:${adjusted}}`.
    shape: Paint,
    /// `.section-<n> text{fill:${cScaleLabel<i>}}`.
    text: Paint,
    /// `.node-icon-<n>{font-size:40px;color:${cScaleLabel<i>}}`.
    icon: Paint,
    /// `.section-edge-<n>{stroke:${cScale<i>}}`.
    edge: Paint,
    /// `.edge-depth-<n>{stroke-width:${17 - 3i}}`.
    depth: Paint,
    /// `.section-<n> line{stroke:${cScaleInv<i>};stroke-width:3}`.
    line: Paint,
}

/// The kanban rules with their values filled in.
#[derive(Default)]
pub(super) struct KanbanRules {
    /// `.edge{stroke-width:3}`.
    edge_width: Paint,
    sections: Vec<Section>,
    /// `.disabled,.disabled circle,.disabled text{fill:lightgray}`.
    disabled: Paint,
    /// `.disabled text{fill:#efefef}`.
    disabled_text: Paint,
    /// `.node rect,.node circle,.node ellipse,.node polygon,.node path{fill:${background};stroke:${nodeBorder};stroke-width:1px}`.
    node_shape: Paint,
    /// `.kanban-ticket-link{fill:${background};stroke:${nodeBorder};text-decoration:underline}`.
    ticket_link: Paint,
    /// `.section-root rect,…{fill:${git0}}`.
    root_shape: Paint,
    /// `.section-root text{fill:${gitBranchLabel0}}`.
    root_text: Paint,
    /// `.icon-container{height:100%;display:flex;justify-content:center;align-items:center}`.
    icon_container: Paint,
    /// `.edge{fill:none}`.
    edge_fill: Paint,
    /// `.cluster-label,.label{color:${textColor};fill:${textColor}}`.
    label: Paint,
    /// `.kanban-label{dy:1em;alignment-baseline:middle;text-anchor:middle;dominant-baseline:middle;text-align:center}`.
    kanban_label: Paint,
}

impl KanbanRules {
    pub(super) fn new(o: &Options) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let dark = o.truthy(Key::name("darkMode"));
        let native = crate::theme::native_variables(o.config).is_some();
        let background = var("background")?;
        let border = var("nodeBorder")?;
        let mut sections = vec![];
        for i in upto(number(&o.get(Key::name("THEME_COLOR_LIMIT")))) {
            let at = |name: &str| o.get(Key::name(&format!("{name}{i}")));
            let scale = at("cScale");
            let adjusted = filled(&to_string(&if native {
                scale.clone()
            } else if dark {
                darken(&scale, 10.0).unwrap_or_else(|_| scale.clone())
            } else {
                lighten(&scale, 10.0).unwrap_or_else(|_| scale.clone())
            }))?;
            let label = filled(&to_string(&at("cScaleLabel")))?;
            sections.push(Section {
                shape: Paint::rule(&[("fill", &adjusted), ("stroke", &adjusted)]),
                text: Paint::rule(&[("fill", &label)]),
                icon: Paint::rule(&[("font-size", "40px"), ("color", &label)]),
                edge: Paint::rule(&[("stroke", &filled(&to_string(&scale))?)]),
                depth: Paint::rule(&[("stroke-width", &(17 - 3 * i as i64).to_string())]),
                line: Paint::rule(&[("stroke", &filled(&to_string(&at("cScaleInv")))?), ("stroke-width", "3")]),
            });
        }
        let text = var("textColor")?;
        Ok(Self {
            edge_width: Paint::rule(&[("stroke-width", "3")]),
            sections,
            disabled: Paint::rule(&[("fill", "lightgray")]),
            disabled_text: Paint::rule(&[("fill", "#efefef")]),
            node_shape: Paint::rule(&[("fill", &background), ("stroke", &border), ("stroke-width", "1px")]),
            ticket_link: Paint::rule(&[("fill", &background), ("stroke", &border), ("text-decoration", "underline")]),
            root_shape: Paint::rule(&[("fill", &var("git0")?)]),
            root_text: Paint::rule(&[("fill", &var("gitBranchLabel0")?)]),
            icon_container: Paint::rule(&[
                ("height", "100%"),
                ("display", "flex"),
                ("justify-content", "center"),
                ("align-items", "center"),
            ]),
            edge_fill: Paint::rule(&[("fill", "none")]),
            label: Paint::rule(&[("color", &text), ("fill", &text)]),
            kanban_label: Paint::rule(&[
                ("dy", "1em"),
                ("alignment-baseline", "middle"),
                ("text-anchor", "middle"),
                ("dominant-baseline", "middle"),
                ("text-align", "center"),
            ]),
        })
    }
}

/// The numbered section a class list names with `prefix`.
fn numbered(classes: &str, prefix: &str) -> Option<i64> {
    classes.split_ascii_whitespace().find_map(|c| c.strip_prefix(prefix)?.parse::<i64>().ok())
}

impl Style {
    /// The kanban rules of one element at `place`, in stylesheet order
    /// (the icon styles after them).
    pub(super) fn kanban_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let k = self.rules.kanban.as_deref().expect("kanban rules");
        let r = &self.rules;
        let mut layers = Layers::default();
        let twin = shape.filter(|t| r.reshapes && super::RESHAPED_TAGS.contains(t));
        let on = |layers: &mut Layers<'a>, tags: &[&str], (b, s): (u8, u8), paint: &'a Paint| {
            if tags.contains(&tag) {
                layers.push((b, s), paint);
            }
            if twin.is_some_and(|t| tags.contains(&t)) {
                layers.push((b + 1, s), paint);
            }
        };
        let shapes = ["rect", "path", "circle", "polygon"];
        if has(classes, "edge") {
            layers.push((1, 0), &k.edge_width);
        }
        let disabled = place.under("disabled");
        for (i, s) in k.sections.iter().enumerate() {
            let n = i as i64 - 1;
            if place.section == Some(n) {
                on(&mut layers, &shapes, (1, 1), &s.shape);
                if tag == "text" {
                    layers.push((1, 1), &s.text);
                }
            }
            if numbered(classes, "node-icon-") == Some(n) {
                layers.push((1, 0), &s.icon);
            }
            if numbered(classes, "section-edge-") == Some(n) {
                layers.push((1, 0), &s.edge);
            }
            if numbered(classes, "edge-depth-") == Some(n) {
                layers.push((1, 0), &s.depth);
            }
            if place.section == Some(n) {
                on(&mut layers, &["line"], (1, 1), &s.line);
            }
            if has(classes, "disabled") {
                layers.push((1, 0), &k.disabled);
            }
            if disabled {
                on(&mut layers, &["circle"], (1, 1), &k.disabled);
                if tag == "text" {
                    layers.push((1, 1), &k.disabled);
                    layers.push((1, 1), &k.disabled_text);
                }
            }
            if place.in_node {
                on(&mut layers, &["rect", "circle", "ellipse", "polygon", "path"], (1, 1), &k.node_shape);
            }
            if has(classes, "kanban-ticket-link") {
                layers.push((1, 0), &k.ticket_link);
            }
        }
        if place.section_root {
            on(&mut layers, &shapes, (1, 1), &k.root_shape);
            if tag == "text" {
                layers.push((1, 1), &k.root_text);
            }
        }
        if has(classes, "icon-container") {
            layers.push((1, 0), &k.icon_container);
        }
        if has(classes, "edge") {
            layers.push((1, 0), &k.edge_fill);
        }
        if has(classes, "cluster-label") || has(classes, "label") {
            layers.push((1, 0), &k.label);
        }
        if has(classes, "kanban-label") {
            layers.push((1, 0), &k.kanban_label);
        }
        // `getIconStyles()`.
        if has(classes, "label-icon") {
            layers.push((1, 0), &r.label_icon);
        }
        if place.in_node && tag == "path" && place.in_label_icon {
            layers.push((2, 1), &r.label_icon_path);
        }
        layers
    }

    /// A kanban board's sections and items (each a child of the root).
    pub(crate) fn paint_board(&self, dom: &mut Dom, group: NodeId) {
        self.paint_state_tree(dom, group, StatePlace::default(), None, &Default::default());
    }
}
