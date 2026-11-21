//! Clusters (`insertCluster`): flowchart subgraphs and state composites.
use super::labels::append_html_label;
use super::lanes::{swimlane_lane, usecase_boundary};
use super::nodes::color_slot_id;
use super::{Painting, append_sketch, style_sketch_paths, translated, unite};
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

/// A cluster's frame, computed before its group is written.
enum Frame {
    /// The handDrawn roughjs drawing and its paths' styles.
    Sketch(Vec<crate::svg::sketch::SketchPath>, [String; 2]),
    /// A handDrawn roughjs drawing without styles.
    Plain(Vec<crate::svg::sketch::SketchPath>),
    /// A `<rect>`'s attributes.
    Rect(Vec<(&'static str, String)>),
}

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
    crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles))?;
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
    let top_margin = if p.settings.layout_algorithm == "zonks-flow" {
        top_margin.max(padding)
    } else {
        top_margin
    };
    let (lx, ly) = (placed.title_centre() - bw / 2.0, placed.y - height / 2.0 + top_margin);
    let dom_id = node.dom_id.as_deref().unwrap_or(&node.id);
    let frame_box;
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
    let frame = if look == "handDrawn" && flow {
        // `createContainerGroup`: `rc.path(createRoundedRectPathD(x, y, w, h,
        // 10))` with `userNodeOverrides(node, {roughness: 0.7, fill: "none",
        // stroke, strokeWidth: 0.75, seed, fillWeight: 0})`: no fill, so
        // only the outline, and `path:nth-child(2)` (the border styles'
        // target) matches nothing.
        let mut paint = crate::diagrams::graph::measure::rough_paint(p.config, node)?;
        paint.fill = "none".into();
        paint.stroke = flow_stroke()?;
        paint.width = 0.75;
        let d = crate::diagrams::graph::measure::rounded_rect_path(x, y, width, height, 10.0);
        // The fill weight only weighs a fill, which `none` skips.
        let (rough, b) = crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Path(&d), &paint, 1.5)?;
        ensure!(rough.len() == 1, "unfilled roughjs paths draw their outline");
        frame_box = b;
        Frame::Plain(rough)
    } else if look == "handDrawn" {
        // `userNodeOverrides(node, {roughness: 0.7, fill: clusterBkg, stroke:
        // clusterBorder, fillWeight: 3, seed})` on a square-cornered path;
        // the paths' styles are the border and background styles.
        let theme = &p.config["themeVariables"];
        let mut paint = crate::diagrams::graph::measure::rough_paint(p.config, node)?;
        paint.fill = theme["clusterBkg"].as_str().context("themeVariables.clusterBkg")?.to_owned();
        paint.stroke = theme["clusterBorder"].as_str().context("themeVariables.clusterBorder")?.to_owned();
        ensure!(
            !paint.fill.is_empty() && !paint.stroke.is_empty(),
            "handDrawn clusters with an empty fill or stroke are not implemented"
        );
        let d = crate::diagrams::graph::measure::rounded_rect_path(x, y, width, height, 0.0);
        let (rough, b) = crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Path(&d), &paint, 3.0)?;
        frame_box = b;
        // The second path (the outline) gets the border styles, the first
        // (the hachure) the background styles with `fill` read as `stroke`.
        let (border, background) = crate::diagrams::graph::measure::border_and_background_styles(node);
        let background = background.join(";").replacen("fill", "stroke", 1);
        Frame::Sketch(rough, [background, border.join(";")])
    } else {
        frame_box = Rect { x, y, w: width, h: height };
        if flow {
            let stroke = flow_stroke()?;
            Frame::Rect(vec![
                ("rx", "10".into()),
                ("ry", "10".into()),
                ("x", n(x)),
                ("y", n(y)),
                ("width", n(width)),
                ("height", n(height)),
                ("fill", "none".into()),
                ("stroke", stroke),
                ("stroke-width", "0.75px".into()),
            ])
        } else {
            Frame::Rect(vec![
                ("style", node_styles.clone()),
                ("x", n(x)),
                ("y", n(y)),
                ("width", n(width)),
                ("height", n(height)),
            ])
        }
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
    match frame {
        Frame::Sketch(paths, styles) => {
            let (_, paths) = append_sketch(dom, g, &paths);
            style_sketch_paths(dom, &paths, &[&styles[0], &styles[1]], "cluster")?;
        }
        Frame::Plain(paths) => {
            append_sketch(dom, g, &paths);
        }
        Frame::Rect(attrs) => {
            let rect = dom.append(g, "rect");
            for (name, value) in attrs {
                dom.attr(rect, name, value);
            }
        }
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
    unite(&mut local_box, frame_box);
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
    // `noteGroup` reads no look: Mermaid draws its plain frame either way.
    let hand_drawn = look == "handDrawn";
    let theme = &p.config["themeVariables"];
    let color = |key: &str| -> Result<String> { Ok(theme[key].as_str().with_context(|| format!("themeVariables.{key}"))?.to_owned()) };
    // A roughjs drawing of the frame: its paths and box.
    let sketch = |shape: crate::svg::sketch::Shape<'_>, paint: &crate::svg::sketch::Paint| {
        crate::diagrams::graph::measure::sketch_paths_weighted(shape, paint, -1.0)
    };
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
            unite(bbox, rect(x, y, w, h));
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
            if hand_drawn {
                // `rc.rectangle(x, y, w, h, {fill: altBackground ??
                // "#efefef", fillStyle: "solid", roughness: 0.5,
                // strokeLineDash: [5], stroke: nodeBorder, seed})`, inserted
                // before the empty group, with the class `divider`.
                let fill = match &theme["altBackground"] {
                    Value::Null => "#efefef".to_owned(),
                    _ => color("altBackground")?,
                };
                let paint = crate::svg::sketch::Paint {
                    fill,
                    fill_style: crate::svg::sketch::FillStyle::Solid,
                    roughness: 0.5,
                    stroke_line_dash: Some(vec![5.0]),
                    stroke: color("nodeBorder")?,
                    ..crate::diagrams::graph::measure::default_paint(p.config)?
                };
                let (paths, b) = sketch(crate::svg::sketch::Shape::Rectangle([x, y, w, h]), &paint)?;
                let (frame, _) = append_sketch(dom, g, &paths);
                dom.attr(frame, "class", "divider");
                dom.append(g, "g");
                unite(bbox, b);
                return Ok(());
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
            unite(bbox, rect(x, y, w, h));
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
            if hand_drawn {
                // The title shape: with `rx` or `ry` `rc.path(
                // createRoundedRectPathD(x, y, w, h, 10), {roughness: 0.7,
                // fill: compositeTitleBackground, fillStyle: "solid", stroke:
                // nodeBorder, seed})`, else `rc.rectangle(x, y, w, h,
                // {seed})`; the body `rc.rectangle(x, innerY, w, innerH,
                // {fill, fillStyle, stroke: nodeBorder, seed})`, hatched in
                // alt composites. The rest are rough.js's defaults.
                let defaults = crate::diagrams::graph::measure::default_paint(p.config)?;
                let rounded = [node.rx, node.ry].iter().any(|r| r.is_some_and(|r| r != 0.0 && !r.is_nan()));
                let (title, title_box) = if rounded {
                    let paint = crate::svg::sketch::Paint {
                        roughness: 0.7,
                        fill: color("compositeTitleBackground")?,
                        fill_style: crate::svg::sketch::FillStyle::Solid,
                        stroke: color("nodeBorder")?,
                        ..defaults.clone()
                    };
                    let d = crate::diagrams::graph::measure::rounded_rect_path(x, y, width, height, 10.0);
                    sketch(crate::svg::sketch::Shape::Path(&d), &paint)?
                } else {
                    sketch(crate::svg::sketch::Shape::Rectangle([x, y, width, height]), &defaults)?
                };
                let alt = node.css_classes.contains("statediagram-cluster-alt");
                let paint = crate::svg::sketch::Paint {
                    fill: color(if alt { "altBackground" } else { "compositeBackground" })?,
                    fill_style: if alt {
                        crate::svg::sketch::FillStyle::Hachure
                    } else {
                        crate::svg::sketch::FillStyle::Solid
                    },
                    stroke: color("nodeBorder")?,
                    ..defaults
                };
                let (body, body_box) = sketch(crate::svg::sketch::Shape::Rectangle([x, inner_y, width, inner_height]), &paint)?;
                // The title shape goes first, then the empty group of the
                // classic frame, the title, the unused `<rect>` and the
                // body.
                let (frame, _) = append_sketch(dom, g, &title);
                dom.attr(frame, "class", "outer");
                dom.append(g, "g");
                let title_group = dom.append_with(
                    g,
                    "g",
                    &[("class", "cluster-label"), ("transform", &format!("translate({}, {})", n(lx), n(ly)))],
                );
                append_html_label(dom, title_group, &label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
                dom.append(g, "rect");
                let (frame, _) = append_sketch(dom, g, &body);
                dom.attr(frame, "class", "inner");
                unite(bbox, title_box);
                unite(bbox, body_box);
                unite(bbox, translated(rect(0.0, 0.0, bw, bh), lx, ly));
                return Ok(());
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
            unite(bbox, rect(x, y, width, height));
            unite(bbox, translated(rect(0.0, 0.0, bw, bh), lx, ly));
            Ok(())
        }
    }
}
