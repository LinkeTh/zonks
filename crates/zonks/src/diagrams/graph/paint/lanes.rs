//! Swimlane lanes and use-case system boundaries.
use super::Painting;
use super::clusters::rotated_minus_90;
use super::labels::append_html_label;
use super::nodes::color_slot_id;
use crate::output::dom::bbox::grow;
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use zonks_num::math::max as js_max;

/// The `swimlane` cluster shape (`clusters/swimlane.js`): a body and a
/// title band (on top, or a vertical strip on the left for LR lanes) and
/// the title, rotated for LR.
pub(super) fn swimlane_lane(dom: &mut Dom, parent: NodeId, bbox: &mut Option<Rect>, p: &Painting, i: usize) -> Result<()> {
    let node = &p.data.nodes[i];
    let placed = &p.nodes[i];
    let lane = p
        .swimlane
        .and_then(|s| s.lanes.get(i).cloned().flatten())
        .context("swimlane lanes outside the swimlane layout are not implemented")?;
    let look = node.look.as_ref().and_then(Value::as_str);
    let theme = &p.config["themeVariables"];
    let fill = theme["clusterBkg"].as_str().context("themeVariables.clusterBkg")?;
    let stroke = theme["clusterBorder"].as_str().context("themeVariables.clusterBorder")?;
    let (_, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
    // `createText(labelEl, node.label, {isNode: true, width: node.width})`,
    // measured unwrapped for the layout.
    let label = match lane.title.clone() {
        // An empty title is an empty span in a 0×0 foreignObject.
        None => p.measure.create_text("", true, true, placed.width, 0.0)?,
        Some(label) => label,
    };
    // The div's client rect.
    let title_box = Rect {
        x: 0.0,
        y: 0.0,
        w: label.width,
        h: label.height,
    };
    let (bw, bh) = (title_box.w, title_box.h);
    // The lane keeps its placed box: its neighbours share its borders.
    let width = placed.width;
    let height = placed.height;
    let lane_top = placed.y - height / 2.0;
    let lane_bottom = placed.y + height / 2.0;
    let lane_left = placed.x - width / 2.0;
    let lr = lane.direction.as_deref() == Some("LR");
    let content_top = lane.content_top.unwrap_or(lane_top + height / 3.0);
    let title_padding = if lr { 4.0 } else { 0.0 };
    let desired = bh + 2.0 * title_padding;
    let rect = |class: &'static str, x: f64, y: f64, w: f64, h: f64, fill: &str| -> (Vec<(&'static str, String)>, Rect) {
        (
            vec![
                ("class", class.into()),
                ("style", node_styles.clone()),
                ("x", n(x)),
                ("y", n(y)),
                ("width", n(w)),
                ("height", n(h)),
                ("fill", fill.into()),
                ("stroke", stroke.into()),
            ],
            Rect { x, y, w, h },
        )
    };
    let ((body, body_box), (title, title_rect_box), transform, label_box) = if lr {
        let title_width = js_max(desired, bh + 2.0 * title_padding);
        let body_x = lane_left + title_width;
        let body_width = js_max(0.0, width - title_width);
        let (cx, cy) = (lane_left + title_width / 2.0, placed.y);
        let local = title_box.translated(-bw / 2.0, -bh / 2.0);
        (
            rect("swimlane-body", body_x, lane_top, body_width, height, "none"),
            rect("swimlane-title", lane_left, lane_top, title_width, height, fill),
            format!(
                "translate({}, {}) rotate(-90) translate({}, {})",
                n(cx),
                n(cy),
                n(-bw / 2.0),
                n(-bh / 2.0)
            ),
            rotated_minus_90(local).translated(cx, cy),
        )
    } else {
        let header = js_max(0.0, content_top - lane_top);
        let title_height = desired.min(header);
        let body_y = lane_top + title_height;
        let content_height = js_max(0.0, lane_bottom - body_y);
        let x = placed.x - width / 2.0;
        let (lx, ly) = (placed.title_centre() - bw / 2.0, lane_top + (title_height - bh) / 2.0);
        (
            rect("swimlane-body", x, body_y, width, content_height, "none"),
            rect("swimlane-title", x, lane_top, width, title_height, fill),
            format!("translate({}, {})", n(lx), n(ly)),
            title_box.translated(lx, ly),
        )
    };
    // `node.domId ?? node.id`: subgraphs carry `<diagram id>-<id>`, the
    // synthesised default lane its bare id.
    let dom_id = match &node.dom_id {
        Some(d) => d.clone(),
        None => format!("{}-{}", p.id, node.id),
    };
    let g = dom.append_with(
        parent,
        "g",
        &[
            (
                "class",
                format!("cluster swimlane {}", node.css_classes).trim_matches(crate::parse::js_space),
            ),
            ("id", &dom_id),
            ("data-id", &node.id),
            ("data-et", "cluster"),
        ],
    );
    if let Some(look) = look {
        dom.attr(g, "data-look", look);
    }
    if let Some(color) = color_slot_id(p.config, node.color_index) {
        dom.attr(g, "data-color-id", color);
    }
    for band in [body, title] {
        let rect = dom.append(g, "rect");
        for (name, value) in band {
            dom.attr(rect, name, value);
        }
    }
    let title_group = dom.append_with(g, "g", &[("class", "cluster-label swimlane-label"), ("transform", &transform)]);
    append_html_label(dom, title_group, &label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
    let mut local = None;
    grow(&mut local, body_box);
    grow(&mut local, title_rect_box);
    grow(&mut local, label_box);
    grow(bbox, local.context("lane box")?);
    Ok(())
}

/// `usecaseSystemBoundary` (`clusters.js`): a body rect, for `package`
/// boundaries under a tab holding the title.
pub(super) fn usecase_boundary(dom: &mut Dom, parent: NodeId, bbox: &mut Option<Rect>, p: &Painting, i: usize) -> Result<()> {
    let node = &p.data.nodes[i];
    let placed = &p.nodes[i];
    let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
    let (_, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
    // `createText(labelEl, node.label, { isNode: true })`: markdown at the
    // default width.
    ensure!(!node.label.is_empty(), "untitled use-case boundaries are not painted yet");
    let label = &p
        .measure
        .create_text(&crate::diagrams::graph::measure::decode_entities(&node.label), true, true, 200.0, 0.0)?;
    let (bw, bh) = (label.width, label.height);
    let padding = node.padding.as_f64().unwrap_or(0.0);
    let kind = node.usecase.as_ref().and_then(|u| u.boundary_type.as_deref()).unwrap_or("rect");
    let package = kind == "package";
    // `getUsecaseSystemBoundaryGeometry`.
    let horizontal = if package { 20.0 } else { padding };
    let tab_height = if package { bh + 10.0 } else { 0.0 };
    let width = placed.width.max(bw + horizontal);
    let height = if package {
        placed.height.max(tab_height + padding * 2.0)
    } else {
        placed.height
    };
    let (x, y) = (placed.x - width / 2.0, placed.y - height / 2.0);
    let tab_width = if package { width.min(80f64.max(bw + 20.0)) } else { 0.0 };
    let (lx, ly) = if package {
        (x + (tab_width - bw) / 2.0, y + (tab_height - bh) / 2.0)
    } else {
        let top_margin = p
            .config
            .pointer("/flowchart/subGraphTitleMargin/top")
            .map_or(Ok(0.0), |v| v.as_f64().context("numeric subGraphTitleMargin"))?;
        (placed.title_centre() - bw / 2.0, y + top_margin)
    };
    let dom_id = node.dom_id.as_deref().unwrap_or(&node.id);
    let g = dom.append_with(
        parent,
        "g",
        &[
            (
                "class",
                &format!("cluster usecase-system-boundary usecase-system-boundary-{kind} {}", node.css_classes),
            ),
            ("id", &format!("{}-{dom_id}", p.id)),
            ("data-boundary-type", kind),
            ("data-look", look),
        ],
    );
    if let Some(color) = color_slot_id(p.config, node.color_index) {
        dom.attr(g, "data-color-id", color);
    }
    // A `<rect>`; its box.
    let rect = |dom: &mut Dom, class: &str, ry: f64, w: f64, h: f64| -> Rect {
        dom.append_with(
            g,
            "rect",
            &[
                ("class", class),
                ("style", &node_styles),
                ("x", &n(x)),
                ("y", &n(ry)),
                ("width", &n(w)),
                ("height", &n(h)),
            ],
        );
        Rect { x, y: ry, w, h }
    };
    let mut local_box = None;
    // The tab goes before the body.
    if package {
        let tab = rect(dom, "boundary-tab system-boundary-package-tab label-container", y, tab_width, tab_height);
        grow(&mut local_box, tab);
    }
    let body = rect(dom, "boundary-body label-container", y + tab_height, width, height - tab_height);
    grow(&mut local_box, body);
    let title = dom.append_with(
        g,
        "g",
        &[
            ("class", "cluster-label system-boundary-title"),
            ("transform", &format!("translate({}, {})", n(lx), n(ly))),
        ],
    );
    append_html_label(dom, title, label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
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
