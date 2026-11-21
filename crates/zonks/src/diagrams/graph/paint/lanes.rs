//! Swimlane lanes and use-case system boundaries.
use super::clusters::rotated_minus_90;
use super::labels::append_html_label;
use super::nodes::color_slot_id;
use super::{Painting, append_sketch, style_sketch_paths, translated, unite};
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use zonks_num::math::max as js_max;

/// A lane's body or title band, computed before its group is written.
enum Band {
    /// A handDrawn roughjs rectangle in a group with the class; the
    /// title's paths take the background and border styles.
    Sketch {
        class: &'static str,
        paths: Vec<crate::svg::sketch::SketchPath>,
        styles: Option<[String; 2]>,
    },
    /// A `<rect>`'s attributes.
    Rect(Vec<(&'static str, String)>),
}

impl Band {
    fn append(self, dom: &mut Dom, parent: NodeId) -> Result<()> {
        match self {
            Band::Sketch { class, paths, styles } => {
                let (g, paths) = append_sketch(dom, parent, &paths);
                dom.attr(g, "class", class);
                if let Some([background, border]) = &styles {
                    style_sketch_paths(dom, &paths, &[background, border], "swimlane")?;
                }
            }
            Band::Rect(attrs) => {
                let rect = dom.append(parent, "rect");
                for (name, value) in attrs {
                    dom.attr(rect, name, value);
                }
            }
        }
        Ok(())
    }
}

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
    let hand_drawn = look == Some("handDrawn");
    let theme = &p.config["themeVariables"];
    let fill = theme["clusterBkg"].as_str().context("themeVariables.clusterBkg")?;
    let stroke = theme["clusterBorder"].as_str().context("themeVariables.clusterBorder")?;
    crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles))?;
    let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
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
    // `rc.rectangle(x, y, w, h, userNodeOverrides(node, {roughness: 0.7,
    // fill, stroke, seed, fillWeight?}))` in a group with the class; the
    // title's hachure takes the background styles (`fill` read as
    // `stroke`), its outline the border styles.
    let rough = |class: &'static str, x: f64, y: f64, w: f64, h: f64, fill: &str, weight: f64| -> Result<(Band, Rect)> {
        let mut paint = crate::diagrams::graph::measure::rough_paint(p.config, node)?;
        paint.roughness = 0.7;
        paint.fill = fill.to_owned();
        paint.stroke = stroke.to_owned();
        let (paths, b) = crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Rectangle([x, y, w, h]), &paint, weight)?;
        let styles = (class == "swimlane-title").then(|| {
            let (border, background) = crate::diagrams::graph::measure::border_and_background_styles(node);
            [background.join(";").replacen("fill", "stroke", 1), border.join(";")]
        });
        Ok((Band::Sketch { class, paths, styles }, b))
    };
    let rect = |class: &'static str, x: f64, y: f64, w: f64, h: f64, fill: &str, weight: f64| -> Result<(Band, Rect)> {
        if hand_drawn {
            return rough(class, x, y, w, h, fill, weight);
        }
        Ok((
            Band::Rect(vec![
                ("class", class.into()),
                ("style", node_styles.clone()),
                ("x", n(x)),
                ("y", n(y)),
                ("width", n(w)),
                ("height", n(h)),
                ("fill", fill.into()),
                ("stroke", stroke.into()),
            ]),
            Rect { x, y, w, h },
        ))
    };
    let ((body, body_box), (title, title_rect_box), transform, label_box) = if lr {
        let title_width = js_max(desired, bh + 2.0 * title_padding);
        let body_x = lane_left + title_width;
        let body_width = js_max(0.0, width - title_width);
        let (cx, cy) = (lane_left + title_width / 2.0, placed.y);
        let local = translated(title_box, -bw / 2.0, -bh / 2.0);
        (
            rect("swimlane-body", body_x, lane_top, body_width, height, "none", 1.5)?,
            // The LR title keeps roughjs's fill weight.
            rect("swimlane-title", lane_left, lane_top, title_width, height, fill, 1.5)?,
            format!(
                "translate({}, {}) rotate(-90) translate({}, {})",
                n(cx),
                n(cy),
                n(-bw / 2.0),
                n(-bh / 2.0)
            ),
            translated(rotated_minus_90(local), cx, cy),
        )
    } else {
        let header = js_max(0.0, content_top - lane_top);
        let title_height = desired.min(header);
        let body_y = lane_top + title_height;
        let content_height = js_max(0.0, lane_bottom - body_y);
        let x = placed.x - width / 2.0;
        let (lx, ly) = (placed.title_centre() - bw / 2.0, lane_top + (title_height - bh) / 2.0);
        (
            rect("swimlane-body", x, body_y, width, content_height, "none", 1.5)?,
            rect("swimlane-title", x, lane_top, width, title_height, fill, 3.0)?,
            format!("translate({}, {})", n(lx), n(ly)),
            translated(title_box, lx, ly),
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
    body.append(dom, g)?;
    title.append(dom, g)?;
    let title_group = dom.append_with(g, "g", &[("class", "cluster-label swimlane-label"), ("transform", &transform)]);
    append_html_label(dom, title_group, &label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
    ensure!(label_styles.is_empty(), "styled HTML swimlane titles are not implemented");
    let mut local = None;
    unite(&mut local, body_box);
    unite(&mut local, title_rect_box);
    unite(&mut local, label_box);
    unite(bbox, local.context("lane box")?);
    Ok(())
}

/// `usecaseSystemBoundary` (`clusters.js`): a body rect, for `package`
/// boundaries under a tab holding the title.
pub(super) fn usecase_boundary(dom: &mut Dom, parent: NodeId, bbox: &mut Option<Rect>, p: &Painting, i: usize) -> Result<()> {
    let node = &p.data.nodes[i];
    let placed = &p.nodes[i];
    let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
    // `userNodeOverrides(node, { fill: stylesMap fill || clusterBkg, stroke:
    // stylesMap stroke || clusterBorder, strokeWidth: stylesMap stroke-width
    // || 1, seed: handDrawnSeed })` under the handDrawn look.
    let paint = if look == "handDrawn" {
        let styles = crate::diagrams::graph::measure::styles_map(node);
        let style = |key: &str| styles.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
        let theme = &p.config["themeVariables"];
        let theme_color = |key: &str| -> Result<String> { Ok(theme[key].as_str().with_context(|| format!("themeVariables.{key}"))?.to_owned()) };
        let mut paint = crate::diagrams::graph::measure::rough_paint(p.config, node)?;
        paint.fill = match style("fill") {
            Some(fill) => fill,
            None => theme_color("clusterBkg")?,
        };
        paint.stroke = match style("stroke") {
            Some(stroke) => stroke,
            None => theme_color("clusterBorder")?,
        };
        if style("stroke-width").is_none() {
            paint.width = 1.0;
        }
        ensure!(
            !paint.fill.is_empty() && !paint.stroke.is_empty(),
            "handDrawn use-case boundaries with an empty fill or stroke are not implemented"
        );
        Some(paint)
    } else {
        None
    };
    crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles))?;
    let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
    ensure!(label_styles.is_empty(), "styled use-case boundary titles are not implemented");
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
    // A `<rect>`, or `rc.rectangle` with only the class; its box.
    let rect = |dom: &mut Dom, class: &str, ry: f64, w: f64, h: f64| -> Result<Rect> {
        if let Some(paint) = &paint {
            let (paths, b) = crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Rectangle([x, ry, w, h]), paint, 1.5)?;
            crate::diagrams::graph::measure::sketch_into(dom, g, &paths, &[("class", Some(class))], None);
            return Ok(b);
        }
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
        Ok(Rect { x, y: ry, w, h })
    };
    let mut local_box = None;
    // Mermaid draws the body first (each drawing restarts the seeded
    // stream) and inserts the tab before it.
    if package {
        let tab = rect(dom, "boundary-tab system-boundary-package-tab label-container", y, tab_width, tab_height)?;
        unite(&mut local_box, tab);
    }
    let body = rect(dom, "boundary-body label-container", y + tab_height, width, height - tab_height)?;
    unite(&mut local_box, body);
    let title = dom.append_with(
        g,
        "g",
        &[
            ("class", "cluster-label system-boundary-title"),
            ("transform", &format!("translate({}, {})", n(lx), n(ly))),
        ],
    );
    append_html_label(dom, title, label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
    unite(
        &mut local_box,
        translated(
            Rect {
                x: 0.0,
                y: 0.0,
                w: bw,
                h: bh,
            },
            lx,
            ly,
        ),
    );
    unite(bbox, local_box.context("cluster box")?);
    Ok(())
}
