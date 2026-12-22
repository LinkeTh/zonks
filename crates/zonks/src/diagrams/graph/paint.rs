//! Painting the laid-out graph of every graph family as Mermaid's renderer does
//! (`flowRenderer-v3-unified.ts` `draw`, `rendering-util/render.ts`,
//! `layout-algorithms/common` `paintLayoutData`, `rendering-elements`
//! `nodes.ts`, `edges.js`, `insertLookDefs.ts`, `setupViewPortForSVG.ts`):
//! the SVG document. Shapes, label kinds and
//! edge features outside the ported subset fail explicitly.

mod arrowheads;
mod clusters;
mod edges;
mod elements;
mod embed;
mod labels;
mod lanes;
mod look;
pub(super) mod marker_shapes;
mod markers;
mod nodes;
pub(crate) mod style;
#[cfg(test)]
mod tests;

use super::data::{LayoutData, LayoutSettings};
use super::measure::{LabelBox, MeasuredNode};
use super::placed::{PlacedEdge, PlacedNode};
use crate::diagnostics::{At, Site};
use crate::output::dom::bbox::grow;
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use crate::svg::common::number as n;
use anyhow::{Result, anyhow, bail, ensure};
use arrowheads::arrowheads;
use elements::root_content;
use nodes::{gradient_defs, paint_block};
use serde_json::Value;

/// For the marker envelope check (`layout::markers`).
#[cfg(test)]
pub(crate) use edges::{marker_id, marker_offset};
pub(crate) use labels::{append_html_label, append_svg_text_lines, node_label_text_style};
pub(crate) use nodes::{color_slot, container_colors, grown_scale, paint_node};

/// A group's `class` attribute: `base`, a space and `classes`, trimmed at
/// both ends as the final DOMPurify pass trims it (spaces inside stay, as
/// Mermaid writes them). Without classes it is `base` alone, with no
/// trailing space.
pub(crate) fn class_attr(base: &str, classes: &str) -> String {
    format!("{base} {classes}").trim_matches(crate::parse::js_space).to_owned()
}

/// Everything painting reads.
pub(crate) struct Painting<'a> {
    pub(crate) id: &'a str,
    /// `getConfig()`.
    pub(crate) config: &'a Value,
    /// The paint the painter writes itself.
    pub(crate) style: &'a style::Style,
    /// Rendering into a DOM container (adds `xmlns:xlink`).
    pub(crate) data: &'a LayoutData,
    pub(crate) settings: &'a LayoutSettings,
    /// Per node: the measured shape (`None` for groups).
    pub(crate) measured: &'a [Option<MeasuredNode>],
    /// Per node: a group's measured title (`None` otherwise or untitled).
    pub(crate) group_labels: &'a [Option<LabelBox>],
    pub(crate) edge_labels: &'a [Option<LabelBox>],
    pub(crate) terminals: &'a [super::measure::MeasuredTerminals<'a>],
    pub(crate) nodes: &'a [PlacedNode],
    /// The paint order (`orderNodesForElkPaint`).
    pub(crate) order: &'a [usize],
    pub(crate) edges: &'a [PlacedEdge],
    /// Measures what painting lays out itself: SVG cluster titles
    /// (`createLabel`) and markdown cluster titles (`createText` at the
    /// cluster's width).
    pub(crate) measure: &'a super::measure::Measure<'a>,
    /// `db.getDiagramTitle()`, `getAccTitle()`, `getAccDescription()`.
    pub(crate) title: Option<&'a super::measure::Title>,
    pub(crate) acc_title: &'a str,
    pub(crate) acc_description: &'a str,
    /// The swimlane layout's lanes and layout points.
    pub(crate) swimlane: Option<&'a super::lanes::Extras>,
}

/// What a family's renderer (`draw`) sets around the shared `render`.
pub(crate) struct Chrome {
    /// The `setupViewPortForSVG` class (`flowchart`, `classDiagram`).
    pub(crate) svg_class: &'static str,
    /// `insertTitle`'s class.
    pub(crate) title_class: &'static str,
    /// The title class's font size in the family stylesheet (`None`: no
    /// rule, the root's size applies).
    pub(crate) title_font_size: Option<f64>,
    /// The configuration section `draw` reads (`flowchart`, `state`).
    pub(crate) section: &'static str,
    /// The `insertMarkers` output, with `MERMAID_NATIVE_ID` for the id.
    pub(crate) markers: &'static str,
}

pub(crate) fn chrome(diagram_type: &str) -> Result<Chrome> {
    Ok(match diagram_type {
        "agentflow" => Chrome {
            svg_class: "agentflow",
            title_class: "agentflowTitleText",
            title_font_size: Some(18.0),
            section: "agentflow",
            markers: marker_shapes::AGENTFLOW,
        },
        "usecase" => Chrome {
            svg_class: "usecaseDiagram",
            title_class: "usecaseDiagramTitleText",
            title_font_size: None,
            section: "usecase",
            markers: marker_shapes::USECASE,
        },
        "flowchart-v2" => Chrome {
            svg_class: "flowchart",
            title_class: "flowchartTitleText",
            title_font_size: Some(18.0),
            section: "flowchart",
            markers: marker_shapes::FLOWCHART,
        },
        // Swimlanes reuse the flowchart renderer (`createFlowDiagram`).
        "swimlane" => Chrome {
            svg_class: "flowchart",
            title_class: "flowchartTitleText",
            title_font_size: Some(18.0),
            section: "flowchart",
            markers: marker_shapes::FLOWCHART,
        },
        "classDiagram" => Chrome {
            svg_class: "classDiagram",
            title_class: "classDiagramTitleText",
            title_font_size: Some(18.0),
            section: "state",
            markers: marker_shapes::CLASS,
        },
        "er" => Chrome {
            svg_class: "erDiagram",
            title_class: "erDiagramTitleText",
            title_font_size: None,
            section: "er",
            markers: marker_shapes::ER,
        },
        "requirement" => Chrome {
            svg_class: "requirementDiagram",
            title_class: "requirementDiagramTitleText",
            title_font_size: None,
            section: "state",
            markers: marker_shapes::REQUIREMENT,
        },
        "mindmap" => Chrome {
            svg_class: "mindmapDiagram",
            title_class: "mindmapTitleText",
            title_font_size: None,
            section: "mindmap",
            markers: marker_shapes::MINDMAP,
        },
        "stateDiagram" => Chrome {
            svg_class: "statediagram",
            title_class: "statediagramTitleText",
            title_font_size: Some(18.0),
            section: "state",
            markers: marker_shapes::STATE,
        },
        other => bail!("diagram type {other} is not painted by the shared renderer"),
    })
}

/// `insertTitle`'s top margin: flowcharts `flowchart.titleTopMargin || 0`,
/// class diagrams `state.titleTopMargin ?? 25`.
pub(crate) fn title_top_margin(diagram_type: &str, config: &Value) -> Result<f64> {
    let section = chrome(diagram_type)?.section;
    let value = config.pointer(&format!("/{section}/titleTopMargin"));
    Ok(match (diagram_type, value) {
        ("flowchart-v2" | "swimlane", Some(v)) if crate::config::js::truthy(v) => crate::config::number_or(Some(v), 0.0),
        ("flowchart-v2" | "swimlane", _) => 0.0,
        // `conf?.titleTopMargin ?? 0`.
        ("agentflow", None | Some(Value::Null)) => 0.0,
        // `insertTitle(svg, 'usecaseDiagramTitleText', 0, title)`.
        ("usecase", _) => 0.0,
        (_, v) => crate::config::number_or(v, 25.0),
    })
}

/// The SVG document.
pub(crate) fn paint(p: &Painting) -> Result<Dom> {
    let id = p.id;
    let data = p.data;
    ensure!(
        p.measured.len() == data.nodes.len() && p.group_labels.len() == data.nodes.len(),
        "one measurement per node required"
    );
    // Every number the painting writes derives from the placed geometry: a
    // non-finite one (where Mermaid writes `NaN` or `Infinity`) fails here,
    // explicitly, naming the node or edge of the source.
    let finite = |v: f64| v.is_finite();
    for (i, n) in p.nodes.iter().enumerate() {
        if ![n.x, n.y, n.width, n.height].into_iter().all(finite) {
            let id = data.nodes.get(i).map_or("?", |n| n.id.as_str());
            return Err(anyhow!(
                "a non-finite position or size (where Mermaid writes NaN or Infinity) is not implemented"
            ))
            .at(Site::Node { id: id.to_owned() });
        }
    }
    for (i, e) in p.edges.iter().enumerate() {
        let points = e.points.iter().chain(e.data_points.iter().flatten());
        let labels = e.terminal_centers.iter().map(|(_, c)| c);
        let placed = points.chain(labels).all(|q| finite(q.x) && finite(q.y)) && e.x.is_none_or(finite) && e.y.is_none_or(finite);
        if !placed {
            let error = anyhow!("a non-finite edge point (where Mermaid writes NaN or Infinity) is not implemented");
            return Err(error).at_some(|| {
                data.edges.get(i).map(|e| Site::Edge {
                    id: e.id.clone(),
                    from: e.start.clone(),
                    to: e.end.clone(),
                })
            });
        }
    }
    let diagram_type = p.settings.diagram_type.as_str();
    let mut dom = Dom::new("svg");
    let groups = p.style.groups(p);
    let (content, mut bbox) = root_content(p, &mut dom, &groups)?;
    if p.settings.layout_algorithm == "block" {
        paint_block(p, &mut dom, &content, bbox)?;
        return Ok(dom);
    }
    // `insertTitle(svg, 'flowchartTitleText', titleTopMargin || 0, title)`:
    // centred on the drawing's box, before the viewport is computed.
    let mut title = None;
    if let Some(measured) = p.title {
        let b = bbox.unwrap_or_default();
        let x = b.x + b.w / 2.0;
        let y = measured.baseline;
        let class = chrome(diagram_type)?.title_class;
        let node = if let Some(laid) = &measured.laid {
            let node = dom.detached_with("g", &[("class", class)]);
            let at = crate::text::inline::Placed {
                color: p.config["themeVariables"]["textColor"].as_str(),
                ..super::measure::Title::place(x, y)
            };
            crate::text::inline::append(&mut dom, node, laid, &at)?;
            node
        } else {
            let node = dom.detached_with("text", &[("text-anchor", "middle"), ("x", &n(x)), ("y", &n(y)), ("class", class)]);
            dom.text(node, &measured.text);
            node
        };
        title = Some((node, measured.laid.is_some()));
        grow(&mut bbox, measured.bounds.translated(x, 0.0));
    }

    // `setupViewPortForSVG(svg, padding, svgClass, useMaxWidth)`.
    let chrome = chrome(diagram_type)?;
    let padding = match diagram_type {
        "flowchart-v2" | "swimlane" => crate::config::number_or(p.config.pointer("/flowchart/diagramPadding"), 8.0),
        // `conf?.diagramPadding ?? 8`.
        "agentflow" => crate::config::number_or(p.config.pointer("/agentflow/diagramPadding"), 8.0),
        // `data4Layout.diagramPadding` (`config.usecase.diagramPadding`).
        "usecase" => crate::config::number_or_default(p.config.pointer("/usecase/diagramPadding"), "usecase.diagramPadding"),
        // `config.mindmap?.padding ?? defaultConfig.mindmap.padding`.
        "mindmap" => crate::config::number_or(p.config.pointer("/mindmap/padding"), 10.0),
        _ => 8.0,
    };
    let b = bbox.unwrap_or_default();
    let (width, height) = (b.w + padding * 2.0, b.h + padding * 2.0);
    ensure!(
        [b.x - padding, b.y - padding, width, height].into_iter().all(f64::is_finite),
        "a non-finite diagram size (where Mermaid writes NaN or Infinity) is not implemented"
    );
    let use_max_width = match p.config.pointer(&format!("/{}/useMaxWidth", chrome.section)) {
        // `conf?.useMaxWidth ?? true` (class diagrams); flowcharts read
        // the value as is.
        None | Some(Value::Null) => !matches!(diagram_type, "flowchart-v2" | "swimlane"),
        Some(v) => crate::config::js::truthy(v),
    };

    let root = Dom::ROOT;
    root_id(&mut dom, id)?;
    // `configureSvgSize` sets the attribute string (no CSSOM).
    if use_max_width {
        dom.attrs(
            root,
            &[
                ("width", "100%"),
                ("xmlns", SVG_NAMESPACE),
                ("class", chrome.svg_class),
                ("style", &format!("max-width: {}px;", n(width))),
            ],
        );
    } else {
        // `configureSvgSize` without `useMaxWidth`: fixed width and height
        // attributes.
        dom.attrs(
            root,
            &[
                ("width", &n(width)),
                ("xmlns", SVG_NAMESPACE),
                ("class", chrome.svg_class),
                ("height", &n(height)),
            ],
        );
    }
    let view_box = format!("{} {} {} {}", n(b.x - padding), n(b.y - padding), n(width), n(height));
    dom.attrs(
        root,
        &[
            ("viewBox", &view_box),
            ("role", "graphics-document document"),
            ("aria-roledescription", diagram_type),
        ],
    );
    // The accessible title and description are written with the root
    // (`mermaid13_root`); only the keyframes an animated edge names stay in
    // a stylesheet.
    let keyframes = p.style.keyframes();
    if !keyframes.is_empty() {
        let style = dom.append(root, "style");
        dom.text(style, &keyframes);
    }
    let g = dom.append(root, "g");
    // The tidy-tree renderer draws straight into the `<g>`.
    let parent = if p.settings.layout_algorithm == "tidy-tree" {
        g
    } else {
        dom.append_with(g, "g", &[("class", "root")])
    };
    groups.root.settled.write(&mut dom, parent);
    for c in content {
        dom.adopt(parent, c);
    }
    drop_shadows(&mut dom, root, id, p.config, p.style);
    gradient_defs(&mut dom, root, p.config, id)?;
    // `mindmapRenderer.draw` appends a second copy of the gradient (same
    // id); the one above serves.
    if let Some((title, laid)) = title {
        if laid {
            let svg = crate::theme::stylesheet::nested_svg_paint(p.config).map_err(anyhow::Error::msg)?;
            crate::output::paint::label(&mut dom, title, &svg);
        } else {
            p.style.paint_title(&mut dom, title);
        }
        dom.adopt(root, title);
    }
    let (name, kind) = crate::diagrams::document::v13_names(diagram_type);
    let class = format!("mermaid mermaid-{name}");
    let scoped = crate::diagrams::document::scoped_without_default_id(id, p.config);
    // The ids follow once the renderer's own annotations are in
    // ([`crate::diagrams::graph::general::finish`]).
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        p.config,
        (id, &class, &kind),
        p.acc_title,
        p.acc_description,
        scoped.then(Paint::default).as_ref(),
    )?;
    Ok(dom)
}

/// roughjs's `svg` drawing appended to `parent`: its `<g>` and paths.
pub(crate) fn append_sketch(dom: &mut Dom, parent: NodeId, paths: &[crate::diagrams::graph::measure::SketchPath]) -> (NodeId, Vec<NodeId>) {
    let g = dom.append(parent, "g");
    let paths = paths
        .iter()
        .map(|path| {
            let element = dom.append(g, "path");
            for (name, value) in &path.attrs {
                dom.attr(element, name, value.as_str());
            }
            element
        })
        .collect();
    (g, paths)
}

/// The SVG namespace of every document.
const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// The root's `id` (none for the id `id`, as `setupViewPortForSVG` leaves
/// it).
fn root_id(dom: &mut Dom, id: &str) -> Result<()> {
    if !crate::svg::common::id_attributes(id)?.is_empty() {
        dom.attr(Dom::ROOT, "id", id);
    }
    Ok(())
}

/// `insertLookDefs`' drop shadows (a dark theme floods them white).
fn drop_shadows(dom: &mut Dom, parent: NodeId, id: &str, config: &Value, style: &style::Style) {
    let flood = if config.get("theme").and_then(Value::as_str).is_some_and(|t| t.contains("dark")) {
        "#FFFFFF"
    } else {
        "#000000"
    };
    for (suffix, size, d) in [("", "130%", "4"), ("-small", "150%", "2")] {
        let defs = dom.append(parent, "defs");
        let filter = dom.append_with(
            defs,
            "filter",
            &[("id", &format!("{id}-drop-shadow{suffix}")), ("height", size), ("width", size)],
        );
        dom.append_with(
            filter,
            "feDropShadow",
            &[
                ("dx", d),
                ("dy", d),
                ("stdDeviation", "0"),
                ("flood-opacity", "0.06"),
                ("flood-color", flood),
            ],
        );
    }
    theme_shadow(dom, parent, id, config);
    // The look's shadow (its flood colour comes from the look's CSS).
    if let Some(s) = crate::looks::of(config).shadow {
        let flood = shadow_filter(dom, parent, &format!("{id}-look-shadow"), s.dx, s.dy, s.deviation);
        style.paint_look_shadow(dom, flood);
    }
}

/// The theme's CSS `drop-shadow()` as the filter `{id}-theme-shadow` the
/// stylesheet's `[data-look]` rules point at (see `stylesheet::drop_shadow`).
pub(crate) fn theme_shadow(dom: &mut Dom, parent: NodeId, id: &str, config: &Value) {
    if let Some(s) = crate::theme::stylesheet::theme_shadow(config) {
        let filter = shadow_filter(dom, parent, &format!("{id}-theme-shadow"), s.dx, s.dy, s.deviation);
        dom.attr(filter, "flood-color", s.color);
    }
}

/// `<defs><filter id><feDropShadow/></filter></defs>`; returns the `<feDropShadow>`.
fn shadow_filter(dom: &mut Dom, parent: NodeId, id: &str, dx: f64, dy: f64, deviation: f64) -> NodeId {
    let defs = dom.append(parent, "defs");
    let filter = dom.append_with(
        defs,
        "filter",
        &[("id", id), ("x", "-50%"), ("y", "-50%"), ("width", "200%"), ("height", "200%")],
    );
    dom.append_with(filter, "feDropShadow", &[("dx", &n(dx)), ("dy", &n(dy)), ("stdDeviation", &n(deviation))])
}
