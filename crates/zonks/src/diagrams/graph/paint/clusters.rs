//! Clusters (`insertCluster`): flowchart subgraphs and state composites.
use super::Painting;
use super::labels::append_html_label;
use super::lanes::{swimlane_lane, usecase_boundary};
use super::nodes::color_slot_id;
use crate::output::dom::bbox::grow;
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

/// `insertCluster` with the default `rect` cluster shape, as
/// `paintLayoutNode` calls it after layout.
pub(super) fn cluster(dom: &mut Dom, parent: NodeId, bbox: &mut Option<Rect>, p: &Painting, i: usize) -> Result<()> {
    let node = &p.data.nodes[i];
    let placed = &p.nodes[i];
    let shape = if node.shape.is_empty() { "rect" } else { node.shape.as_str() };
    if matches!(shape, "roundedWithTitle" | "divider" | "noteGroup") {
        return state_cluster(dom, parent, bbox, p, i, shape);
    }
    if shape == "usecaseSystemBoundary" {
        return usecase_boundary(dom, parent, bbox, p, i);
    }
    if shape == "swimlane" {
        return swimlane_lane(dom, parent, bbox, p, i);
    }
    ensure!(matches!(shape, "rect" | "flowGroup"), "cluster shape {shape} is not painted yet");
    // `flowGroup` (agentflow containers): `createContainerGroup` with a
    // rounded, unfilled frame in the container stroke.
    let flow = shape == "flowGroup";
    let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
    let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
    let painted_title = if node.label_type == "markdown" {
        p.measure.markdown_cluster_title(node, placed.width)?
    } else {
        None
    };
    let label = if node.label_type != "markdown" {
        p.group_labels[i].as_ref()
    } else {
        painted_title.as_ref()
    };
    // An empty title (`subgraph A[" "]`) is still painted: `createText` of "".
    let empty;
    let label = match label {
        Some(label) => label,
        None if node.label.is_empty() => {
            empty = p.measure.create_text("", false, true, f64::INFINITY, 0.0)?;
            &empty
        }
        None => bail!("untitled clusters are not painted yet"),
    };
    let padding = node.padding.as_f64().unwrap_or(0.0);
    let (bw, bh) = (label.width, label.height);
    // The frame widens to the title.
    let width = if placed.width <= bw + padding { bw + padding } else { placed.width };
    let height = placed.height;
    let (x, y) = (placed.x - width / 2.0, placed.y - height / 2.0);
    let color = color_slot_id(p.config, node.color_index);
    let top_margin = p
        .config
        .pointer("/flowchart/subGraphTitleMargin/top")
        .map_or(Ok(0.0), |v| v.as_f64().context("numeric subGraphTitleMargin"))?;
    let top_margin = if matches!(p.settings.layout_algorithm.as_str(), "zonks-flow" | "grid") {
        top_margin.max(padding)
    } else {
        top_margin
    };
    let (lx, ly) = (placed.title_centre() - bw / 2.0, placed.y - height / 2.0 + top_margin);
    let dom_id = node.dom_id.as_deref().unwrap_or(&node.id);
    // `flowGroup`'s container stroke.
    let flow_stroke = || -> Result<String> {
        let theme = &p.config["themeVariables"];
        Ok([&theme["flowContainerStroke"], &theme["secondaryBorderColor"]]
            .into_iter()
            .find(|v| crate::config::js::truthy(v))
            .and_then(Value::as_str)
            .context("themeVariables.secondaryBorderColor")?
            .to_owned())
    };
    let frame_box = Rect { x, y, w: width, h: height };
    let frame = if flow {
        let stroke = flow_stroke()?;
        vec![
            ("rx", "10".into()),
            ("ry", "10".into()),
            ("x", n(x)),
            ("y", n(y)),
            ("width", n(width)),
            ("height", n(height)),
            ("fill", "none".into()),
            ("stroke", stroke),
            ("stroke-width", "0.75px".into()),
        ]
    } else {
        vec![
            ("style", node_styles.clone()),
            ("x", n(x)),
            ("y", n(y)),
            ("width", n(width)),
            ("height", n(height)),
        ]
    };
    // The final DOMPurify pass trims the class (`'cluster ' + cssClasses`).
    let class = if flow {
        format!("cluster flow-cluster {}", node.css_classes)
    } else {
        format!("cluster {}", node.css_classes)
    };
    let class = class.trim_matches(crate::parse::js_space);
    let g = dom.append_with(
        parent,
        "g",
        &[("class", class), ("id", &format!("{}-{dom_id}", p.id)), ("data-look", look)],
    );
    if let Some(color) = &color {
        dom.attr(g, "data-color-id", color.as_str());
    }
    let rect = dom.append(g, "rect");
    for (name, value) in frame {
        dom.attr(rect, name, value);
    }
    // `"cluster-label "` (`createContainerGroup`: `"cluster-label"`),
    // trimmed by DOMPurify.
    let title = dom.append_with(
        g,
        "g",
        &[("class", "cluster-label"), ("transform", &format!("translate({}, {})", n(lx), n(ly)))],
    );
    // `span.attr("style", labelStyles)`: the label styles on the text.
    append_html_label(dom, title, label, "nodeLabel", crate::output::svg_text::Background::None, &label_styles)?;
    let mut local_box = None;
    grow(&mut local_box, frame_box);
    grow(
        &mut local_box,
        Rect {
            x: 0.0,
            y: 0.0,
            w: bw,
            h: bh,
        }
        .translated(lx, ly),
    );
    grow(bbox, local_box.context("cluster box")?);
    Ok(())
}

/// The bounding box of `b` under `rotate(-90)`: (x, y) maps to (y, -x).
pub(super) fn rotated_minus_90(b: Rect) -> Rect {
    Rect {
        x: b.y,
        y: -(b.x + b.w),
        w: b.h,
        h: b.w,
    }
}

/// The state diagram cluster shapes (`clusters.js`): `roundedWithTitle`
/// (composite states), `divider` (concurrency regions) and `noteGroup`.
fn state_cluster(dom: &mut Dom, parent: NodeId, bbox: &mut Option<Rect>, p: &Painting, i: usize, shape: &str) -> Result<()> {
    let node = &p.data.nodes[i];
    let placed = &p.nodes[i];
    let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
    let dom_id = node.dom_id.as_deref().unwrap_or(&node.id);
    let element_id = format!("{}-{dom_id}", p.id);
    let rect = |x: f64, y: f64, w: f64, h: f64| Rect { x, y, w, h };
    match shape {
        "noteGroup" => {
            let (w, h) = (placed.width, placed.height);
            let (x, y) = (placed.x - w / 2.0, placed.y - h / 2.0);
            let g = dom.append_with(parent, "g", &[("class", "note-cluster"), ("id", &element_id)]);
            dom.append_with(
                g,
                "rect",
                &[("x", &n(x)), ("y", &n(y)), ("width", &n(w)), ("height", &n(h)), ("fill", "none")],
            );
            grow(bbox, rect(x, y, w, h));
            Ok(())
        }
        "divider" => {
            let (w, h) = (placed.width, placed.height);
            let (x, y) = (placed.x - w / 2.0, placed.y - h / 2.0);
            let g = dom.append_with(
                parent,
                "g",
                &[
                    ("class", node.css_classes.trim_matches(crate::parse::js_space)),
                    ("id", &element_id),
                    ("data-look", look),
                ],
            );
            if let Some(color) = color_slot_id(p.config, node.color_index) {
                dom.attr(g, "data-color-id", color);
            }
            let inner = dom.append(g, "g");
            dom.append_with(
                inner,
                "rect",
                &[
                    ("class", "divider"),
                    ("x", &n(x)),
                    ("y", &n(y)),
                    ("width", &n(w)),
                    ("height", &n(h)),
                    ("data-look", look),
                ],
            );
            grow(bbox, rect(x, y, w, h));
            Ok(())
        }
        _ => {
            // `createLabel(label, node.label, labelStyle, undefined, true)`:
            // plain text, unbounded.
            let label = p.measure.plain_title(node)?;
            let (bw, bh) = (label.width, label.height);
            let padding = node.padding.as_f64().unwrap_or(0.0);
            let width = if placed.width <= bw + padding { bw + padding } else { placed.width };
            let height = placed.height;
            let inner_height = placed.height - bh - 6.0;
            let (x, y) = (placed.x - width / 2.0, placed.y - height / 2.0);
            let inner_y = placed.y - placed.height / 2.0 + bh + 2.0;
            let (lx, ly) = (placed.title_centre() - bw / 2.0, y + 1.0);
            let g = dom.append_with(
                parent,
                "g",
                &[
                    ("class", node.css_classes.trim_matches(crate::parse::js_space)),
                    ("id", &element_id),
                    ("data-id", &node.id),
                    ("data-look", look),
                ],
            );
            if let Some(color) = color_slot_id(p.config, node.color_index) {
                dom.attr(g, "data-color-id", color);
            }
            let outer = dom.append(g, "g");
            dom.append_with(
                outer,
                "rect",
                &[
                    ("class", "outer"),
                    ("x", &n(x)),
                    ("y", &n(y)),
                    ("width", &n(width)),
                    ("height", &n(height)),
                    ("data-look", look),
                ],
            );
            let title = dom.append_with(
                g,
                "g",
                &[("class", "cluster-label"), ("transform", &format!("translate({}, {})", n(lx), n(ly)))],
            );
            append_html_label(dom, title, &label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
            dom.append_with(
                g,
                "rect",
                &[
                    ("class", "inner"),
                    ("x", &n(x)),
                    ("y", &n(inner_y)),
                    ("width", &n(width)),
                    ("height", &n(inner_height)),
                ],
            );
            grow(bbox, rect(x, y, width, height));
            grow(bbox, rect(0.0, 0.0, bw, bh).translated(lx, ly));
            Ok(())
        }
    }
}
