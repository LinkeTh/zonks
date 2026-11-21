//! Painting the laid-out graph of every graph family as Mermaid's renderer does
//! (`flowRenderer-v3-unified.ts` `draw`, `rendering-util/render.ts`,
//! `layout-algorithms/common` `paintLayoutData`, `rendering-elements`
//! `nodes.ts`, `edges.js`, `insertLookDefs.ts`, `setupViewPortForSVG.ts`):
//! the SVG document. Shapes, label kinds and
//! edge features outside the ported subset fail explicitly.

mod clusters;
mod edges;
mod elements;
mod labels;
mod lanes;
mod markers;
mod nodes;
#[cfg(test)]
mod tests;

use super::data::{LayoutData, LayoutSettings};
use super::measure::{LabelBox, MeasuredNode};
use super::placed::{PlacedEdge, PlacedNode};
use crate::diagnostics::{At, Site};
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, anyhow, bail, ensure};
use elements::root_content;
use markers::{clone_marker, marker_assets};
use nodes::{gradient_defs, paint_block};
use serde_json::Value;

/// For the marker envelope check (`layout::markers`).
#[cfg(test)]
pub(crate) use edges::{marker_id, marker_offset};
pub(crate) use labels::{append_html_label, append_svg_text_lines, node_label_text_style, svg_text_lines};
pub(crate) use nodes::{color_slot, paint_node};

/// Everything painting reads.
pub(crate) struct Painting<'a> {
    pub(crate) id: &'a str,
    /// `getConfig()`.
    pub(crate) config: &'a Value,
    /// The generated `<style>` text.
    pub(crate) stylesheet: &'a str,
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
    pub(crate) title: &'a str,
    pub(crate) acc_title: &'a str,
    /// The title's `getBBox()` at `x = 0` (`Measure::title_box`).
    pub(crate) title_box: Option<Rect>,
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
            markers: include_str!("../../../assets/mermaid-default/agentflow-markers.svg"),
        },
        "usecase" => Chrome {
            svg_class: "usecaseDiagram",
            title_class: "usecaseDiagramTitleText",
            title_font_size: None,
            section: "usecase",
            markers: include_str!("../../../assets/mermaid-default/usecase-markers.svg"),
        },
        "flowchart-v2" => Chrome {
            svg_class: "flowchart",
            title_class: "flowchartTitleText",
            title_font_size: Some(18.0),
            section: "flowchart",
            markers: include_str!("../../../assets/mermaid-default/markers.svg"),
        },
        // Swimlanes reuse the flowchart renderer (`createFlowDiagram`).
        "swimlane" => Chrome {
            svg_class: "flowchart",
            title_class: "flowchartTitleText",
            title_font_size: Some(18.0),
            section: "flowchart",
            markers: include_str!("../../../assets/mermaid-default/markers.svg"),
        },
        "classDiagram" => Chrome {
            svg_class: "classDiagram",
            title_class: "classDiagramTitleText",
            title_font_size: Some(18.0),
            section: "state",
            markers: include_str!("../../../assets/mermaid-default/class-markers.svg"),
        },
        "er" => Chrome {
            svg_class: "erDiagram",
            title_class: "erDiagramTitleText",
            title_font_size: None,
            section: "er",
            markers: include_str!("../../../assets/mermaid-default/er-markers.svg"),
        },
        "requirement" => Chrome {
            svg_class: "requirementDiagram",
            title_class: "requirementDiagramTitleText",
            title_font_size: None,
            section: "state",
            markers: include_str!("../../../assets/mermaid-default/requirement-markers.svg"),
        },
        "mindmap" => Chrome {
            svg_class: "mindmapDiagram",
            title_class: "mindmapTitleText",
            title_font_size: None,
            section: "mindmap",
            markers: include_str!("../../../assets/mermaid-default/mindmap-markers.svg"),
        },
        "stateDiagram" => Chrome {
            svg_class: "statediagram",
            title_class: "statediagramTitleText",
            title_font_size: Some(18.0),
            section: "state",
            // `barbNeo` for the neo look, `barb` otherwise (`draw`).
            markers: include_str!("../../../assets/mermaid-default/state-markers.svg"),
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
        ("flowchart-v2" | "swimlane", Some(v)) if crate::config::js::truthy(v) => v.as_f64().context("numeric flowchart.titleTopMargin")?,
        ("flowchart-v2" | "swimlane", _) => 0.0,
        // `conf?.titleTopMargin ?? 0`.
        ("agentflow", None | Some(Value::Null)) => 0.0,
        // `insertTitle(svg, 'usecaseDiagramTitleText', 0, title)`.
        ("usecase", _) => 0.0,
        (_, None | Some(Value::Null)) => 25.0,
        (_, Some(v)) => v.as_f64().with_context(|| format!("numeric {section}.titleTopMargin"))?,
    })
}

/// A box translated by `(x, y)`, as a child box maps through a translation.
fn translated(b: Rect, x: f64, y: f64) -> Rect {
    b.translated(x, y)
}

fn unite(acc: &mut Option<Rect>, b: Rect) {
    *acc = Some(match *acc {
        None => b,
        Some(a) => crate::svg::path::union(a, b),
    });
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
    // `sandbox` wraps the SVG in an iframe (not painted yet).
    let security = p.config.get("securityLevel").and_then(Value::as_str);
    if !matches!(security, None | Some("strict" | "antiscript" | "loose")) {
        return Err(crate::diagnostics::unsupported_setting("securityLevel", security.unwrap_or_default()));
    }
    let diagram_type = p.settings.diagram_type.as_str();
    let mut dom = Dom::new("svg");
    let (content, mut bbox, clones) = root_content(p, &mut dom)?;
    if p.settings.layout_algorithm == "block" {
        paint_block(p, &mut dom, &content, bbox, &clones)?;
        return Ok(dom);
    }
    // `insertTitle(svg, 'flowchartTitleText', titleTopMargin || 0, title)`:
    // centred on the drawing's box, before the viewport is computed.
    let mut title = None;
    if !p.title.is_empty() {
        let b = bbox.unwrap_or_default();
        let x = b.x + b.w / 2.0;
        let y = -title_top_margin(diagram_type, p.config)?;
        let text = dom.detached_with(
            "text",
            &[
                ("text-anchor", "middle"),
                ("x", &n(x)),
                ("y", &n(y)),
                ("class", chrome(diagram_type)?.title_class),
            ],
        );
        dom.text(text, p.title);
        title = Some(text);
        let text = p.title_box.context("flowchart title box")?;
        unite(&mut bbox, translated(text, x, 0.0));
    }

    // `setupViewPortForSVG(svg, padding, svgClass, useMaxWidth)`.
    let chrome = chrome(diagram_type)?;
    let padding = match diagram_type {
        "flowchart-v2" | "swimlane" => p.config.pointer("/flowchart/diagramPadding").and_then(Value::as_f64).unwrap_or(8.0),
        // `conf?.diagramPadding ?? 8`.
        "agentflow" => match p.config.pointer("/agentflow/diagramPadding") {
            None | Some(Value::Null) => 8.0,
            Some(v) => v.as_f64().context("numeric agentflow.diagramPadding")?,
        },
        // `data4Layout.diagramPadding` (`config.usecase.diagramPadding`).
        "usecase" => p
            .config
            .pointer("/usecase/diagramPadding")
            .and_then(Value::as_f64)
            .context("numeric usecase.diagramPadding")?,
        // `config.mindmap?.padding ?? defaultConfig.mindmap.padding`.
        "mindmap" => p.config.pointer("/mindmap/padding").and_then(Value::as_f64).unwrap_or(10.0),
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
    let markers = match (diagram_type, p.settings.markers) {
        ("stateDiagram", ["barbNeo"]) => {
            include_str!("../../../assets/mermaid-default/state-markers-neo.svg")
        }
        ("requirement", [first, ..]) if first.ends_with("_neo") => {
            include_str!("../../../assets/mermaid-default/requirement-markers-neo.svg")
        }
        ("er", [first, ..]) if first.ends_with("_neo") => {
            include_str!("../../../assets/mermaid-default/er-markers-neo.svg")
        }
        _ => chrome.markers,
    };
    let markers = marker_assets(markers, p.config, id, (diagram_type == "swimlane").then_some(diagram_type))?;
    // `addEdgeMarker` appends coloured clones to the markers' parent.
    let colored = clones.iter().map(|c| clone_marker(&markers, c)).collect::<Result<Vec<_>>>()?;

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
    // `addSVGa11yTitleDescription`: `<title>` before `<desc>`, both ahead
    // of the stylesheet.
    if !p.acc_description.is_empty() {
        dom.attr(root, "aria-describedby", format!("chart-desc-{id}"));
    }
    if !p.acc_title.is_empty() {
        dom.attr(root, "aria-labelledby", format!("chart-title-{id}"));
        let t = dom.append_with(root, "title", &[("id", &format!("chart-title-{id}"))]);
        dom.text(t, &crate::text::sanitize::text_value(p.acc_title));
    }
    if !p.acc_description.is_empty() {
        let d = dom.append_with(root, "desc", &[("id", &format!("chart-desc-{id}"))]);
        dom.text(d, &crate::text::sanitize::text_value(p.acc_description));
    }
    let style = dom.append(root, "style");
    dom.text(style, p.stylesheet);
    let g = dom.append(root, "g");
    dom.append_fragment(g, &markers);
    // The tidy-tree renderer draws straight into the `<g>`.
    let parent = if p.settings.layout_algorithm == "tidy-tree" {
        g
    } else {
        dom.append_with(g, "g", &[("class", "root")])
    };
    for c in content {
        dom.adopt(parent, c);
    }
    for clone in &colored {
        dom.append_fragment(g, clone);
    }
    drop_shadows(&mut dom, root, id, p.config);
    gradient_defs(&mut dom, root, p.config, id)?;
    // `mindmapRenderer.draw` appends a second copy of the gradient (same
    // id); the one above serves.
    if let Some(title) = title {
        dom.adopt(root, title);
    }
    Ok(dom)
}

/// roughjs's `svg` drawing appended to `parent`: its `<g>` and paths.
pub(crate) fn append_sketch(dom: &mut Dom, parent: NodeId, paths: &[crate::svg::sketch::SketchPath]) -> (NodeId, Vec<NodeId>) {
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

/// `selection.attr("style", style)` on the first paths of a roughjs
/// drawing, in order; `what` names the drawing when it has fewer paths.
pub(crate) fn style_sketch_paths(dom: &mut Dom, paths: &[NodeId], styles: &[&str], what: &str) -> Result<()> {
    for (k, style) in styles.iter().enumerate() {
        let path = paths.get(k).with_context(|| format!("roughjs {what} path {k}"))?;
        dom.attr(*path, "style", *style);
    }
    Ok(())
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
fn drop_shadows(dom: &mut Dom, parent: NodeId, id: &str, config: &Value) {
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
}

/// The finished document (see [`Dom::serialize`]).
pub(crate) fn document(dom: Dom) -> String {
    dom.markup(Dom::ROOT)
}
