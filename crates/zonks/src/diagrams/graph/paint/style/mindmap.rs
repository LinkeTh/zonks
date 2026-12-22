//! Mindmaps' rules (`diagrams/mindmap/styles.ts`,
//! `theme/stylesheet/families/mindmap.rs`) per element kind: one colour
//! section per scale colour (`section-<n>`, from `-1`), and the root's.
use super::state::StatePlace;
use super::{Layers, Paint, Style, has};
use crate::theme::stylesheet::{Options, filled};
use crate::theme::vars::{Key, Res, nullish, number, to_string, upto};

/// One section's rules (`genSections`).
#[derive(Default)]
struct Section {
    /// `.section-<n> rect,… path,… circle,… polygon{fill:${cScale<i>}}`.
    shape: Paint,
    /// `.section-<n> text{fill:${cScaleLabel<i>}}`.
    text: Paint,
    /// `.node-icon-<n>{font-size:40px;color:${cScaleLabel<i>}}`.
    icon: Paint,
    /// `.section-edge-<n>{stroke:${cScale<i>}}`.
    edge: Paint,
    /// `.edge-depth-<n>{stroke-width:${width}}`.
    depth: Paint,
    /// `.section-<n> line{stroke:${cScaleInv<i>};stroke-width:3}`.
    line: Paint,
    /// `[data-look].mindmap-node.section-<n> rect,…{fill;stroke;stroke-width}`.
    look_shape: Paint,
    /// `[data-look].section-edge-<n>{stroke}`.
    look_edge: Paint,
    /// `[data-look].mindmap-node.section-<n> text,… span{fill;color}`.
    look_text: Paint,
    /// With a gradient: `[data-look].mindmap-node.section-<n> rect,…{stroke:url(…-gradient);fill:${mainBkg}}`.
    gradient_shape: Paint,
    /// With a gradient: `.section-<n> line{stroke-width:0}`.
    gradient_line: Paint,
}

/// The mindmap rules with their values filled in.
#[derive(Default)]
pub(super) struct MindmapRules {
    /// `.edge{stroke-width:3}`.
    edge_width: Paint,
    /// By section number plus one (`section--1` first).
    sections: Vec<Section>,
    /// `.disabled,.disabled circle,.disabled text{fill:lightgray}`.
    disabled: Paint,
    /// `.disabled text{fill:#efefef}`.
    disabled_text: Paint,
    /// `.section-root rect,… path,… circle,… polygon{fill:${git0}}`.
    root_shape: Paint,
    /// `.section-root text{fill:${gitBranchLabel0}}`.
    root_text: Paint,
    /// `.icon-container{height:100%;display:flex;justify-content:center;align-items:center}`.
    icon_container: Paint,
    /// `.edge{fill:none}`.
    edge_fill: Paint,
    /// `.mindmap-node-label{dy:1em;alignment-baseline:middle;text-anchor:middle;dominant-baseline:middle;text-align:center}`.
    node_label: Paint,
    /// `[data-look].mindmap-node{filter:${shadow}}`.
    look_node: Paint,
    /// `[data-look].mindmap-node.section-root rect,…{fill:${rootFill}}`.
    look_root_shape: Paint,
    /// `[data-look].mindmap-node.section-root .text-inner-tspan,… span{fill;color:${rootLabel}}`.
    look_root_text: Paint,
    /// Whether the gradient rules are in the sheet.
    gradient: bool,
}

impl MindmapRules {
    pub(super) fn new(o: &Options, svg_id: &str) -> Res<Self> {
        let var = |name: &str| filled(&o.text(Key::name(name)));
        let theme = o.config.get("theme").and_then(|t| t.as_str()).unwrap_or_default().to_owned();
        let redux = theme.contains("redux");
        let exact_redux = theme == "redux" || theme == "redux-dark";
        let stroke = filled(&to_string(&nullish(o.get(Key::name("strokeWidth")), Some(2.into()))))?;
        let gradient_paint = format!("url({svg_id}-gradient)");
        let main = var("mainBkg")?;
        let mut sections = vec![];
        for i in upto(number(&o.get(Key::name("THEME_COLOR_LIMIT")))) {
            let at = |name: &str| filled(&o.text(Key::name(&format!("{name}{i}"))));
            let (scale, label, inv) = (at("cScale")?, at("cScaleLabel")?, at("cScaleInv")?);
            let width = (10 - (i as i64 - 1) * 2).max(2).to_string();
            let section_label = if exact_redux {
                var("nodeBorder")?
            } else if theme == "neutral" {
                var("cScaleLabel1")?
            } else {
                label.clone()
            };
            let section_fill = if exact_redux || theme == "neutral" {
                main.clone()
            } else {
                scale.clone()
            };
            let section_stroke = if exact_redux { var("nodeBorder")? } else { scale.clone() };
            let section_edge = if redux || theme == "neo-dark" {
                var("nodeBorder")?
            } else {
                scale.clone()
            };
            sections.push(Section {
                shape: Paint::rule(&[("fill", &scale)]),
                text: Paint::rule(&[("fill", &label)]),
                icon: Paint::rule(&[("font-size", "40px"), ("color", &label)]),
                edge: Paint::rule(&[("stroke", &scale)]),
                depth: Paint::rule(&[("stroke-width", &width)]),
                line: Paint::rule(&[("stroke", &inv), ("stroke-width", "3")]),
                look_shape: Paint::rule(&[
                    ("fill", &section_fill),
                    ("stroke", &section_stroke),
                    ("stroke-width", &format!("{stroke}px")),
                ]),
                look_edge: Paint::rule(&[("stroke", &section_edge)]),
                look_text: Paint::rule(&[("fill", &section_label), ("color", &section_label)]),
                gradient_shape: Paint::rule(&[("stroke", &gradient_paint), ("fill", &main)]),
                gradient_line: Paint::rule(&[("stroke-width", "0")]),
            });
        }
        let root_label = if redux {
            var("nodeBorder")?
        } else {
            var(if theme == "neutral" { "cScaleLabel1" } else { "cScaleLabel0" })?
        };
        let gradient = o.truthy(Key::name("useGradient")) && o.truthy(Key::name("svgId")) && o.truthy(Key::name("mainBkg"));
        Ok(Self {
            edge_width: Paint::rule(&[("stroke-width", "3")]),
            sections,
            disabled: Paint::rule(&[("fill", "lightgray")]),
            disabled_text: Paint::rule(&[("fill", "#efefef")]),
            root_shape: Paint::rule(&[("fill", &var("git0")?)]),
            root_text: Paint::rule(&[("fill", &var("gitBranchLabel0")?)]),
            icon_container: Paint::rule(&[
                ("height", "100%"),
                ("display", "flex"),
                ("justify-content", "center"),
                ("align-items", "center"),
            ]),
            edge_fill: Paint::rule(&[("fill", "none")]),
            node_label: Paint::rule(&[
                ("dy", "1em"),
                ("alignment-baseline", "middle"),
                ("text-anchor", "middle"),
                ("dominant-baseline", "middle"),
                ("text-align", "center"),
            ]),
            look_node: Paint::rule(&[("filter", &filled(&crate::theme::stylesheet::drop_shadow(o, svg_id)?)?)]),
            look_root_shape: Paint::rule(&[("fill", &if redux { main.clone() } else { var("git0")? })]),
            look_root_text: Paint::rule(&[("fill", &root_label), ("color", &root_label)]),
            gradient,
        })
    }
}

/// The numbered section a class list names with `prefix` (`section-`,
/// `section-edge-`, `edge-depth-`, `node-icon-`).
fn section_of(classes: &str, prefix: &str) -> Option<i64> {
    classes.split_ascii_whitespace().find_map(|c| c.strip_prefix(prefix)?.parse::<i64>().ok())
}

impl Style {
    /// The mindmap rules of one element at `place`, in stylesheet order.
    pub(super) fn mindmap_element<'a>(&'a self, tag: &str, classes: &str, shape: Option<&str>, place: StatePlace) -> Layers<'a> {
        let m = self.rules.mindmap.as_deref().expect("mindmap rules");
        let mut layers = Layers::default();
        let twin = shape.filter(|t| self.rules.reshapes && super::RESHAPED_TAGS.contains(t));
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
            layers.push((1, 0), &m.edge_width);
        }
        let section = |n: i64| m.sections.get(usize::try_from(n + 1).ok()?);
        let disabled = place.under("disabled");
        for (k, s) in m.sections.iter().enumerate() {
            let n = k as i64 - 1;
            if place.section == Some(n) {
                on(&mut layers, &shapes, (1, 1), &s.shape);
                if tag == "text" {
                    layers.push((1, 1), &s.text);
                }
            }
            if section_of(classes, "node-icon-") == Some(n) {
                layers.push((1, 0), &s.icon);
            }
            if section_of(classes, "section-edge-") == Some(n) {
                layers.push((1, 0), &s.edge);
            }
            if section_of(classes, "edge-depth-") == Some(n) {
                layers.push((1, 0), &s.depth);
            }
            if place.section == Some(n) {
                on(&mut layers, &["line"], (1, 1), &s.line);
            }
            if has(classes, "disabled") {
                layers.push((1, 0), &m.disabled);
            }
            if disabled {
                on(&mut layers, &["circle"], (1, 1), &m.disabled);
                if tag == "text" {
                    layers.push((1, 1), &m.disabled);
                    layers.push((1, 1), &m.disabled_text);
                }
            }
            if place.look_section == Some(n) {
                on(&mut layers, &shapes, (3, 1), &s.look_shape);
            }
            if place.look_on_element && section_of(classes, "section-edge-") == Some(n) {
                layers.push((2, 0), &s.look_edge);
            }
            if place.look_section == Some(n) && tag == "text" {
                layers.push((3, 1), &s.look_text);
            }
        }
        if place.section_root {
            on(&mut layers, &shapes, (1, 1), &m.root_shape);
            if tag == "text" {
                layers.push((1, 1), &m.root_text);
            }
        }
        if has(classes, "icon-container") {
            layers.push((1, 0), &m.icon_container);
        }
        if has(classes, "edge") {
            layers.push((1, 0), &m.edge_fill);
        }
        if has(classes, "mindmap-node-label") {
            layers.push((1, 0), &m.node_label);
        }
        if place.look_on_element && has(classes, "mindmap-node") {
            layers.push((2, 0), &m.look_node);
        }
        if place.look_section_root {
            on(&mut layers, &shapes, (3, 1), &m.look_root_shape);
            if has(classes, "text-inner-tspan") {
                layers.push((4, 0), &m.look_root_text);
            }
        }
        if m.gradient {
            if let Some(n) = place.look_section
                && let Some(s) = section(n)
            {
                on(&mut layers, &shapes, (3, 1), &s.gradient_shape);
            }
            if let Some(n) = place.section
                && let Some(s) = section(n)
            {
                on(&mut layers, &["line"], (1, 1), &s.gradient_line);
            }
        }
        layers
    }
}

/// A place's section facts for the children of an element with `classes`
/// (`look`: it has `data-look`).
pub(super) fn sections(place: &mut StatePlace, classes: &str, look: bool) {
    let look_node = look && has(classes, "mindmap-node");
    if let Some(section) = section_of(classes, "section-") {
        place.section = Some(section);
        if look_node {
            place.look_section = Some(section);
        }
    }
    if has(classes, "section-root") {
        place.section_root = true;
        place.look_section_root |= look_node;
    }
}
