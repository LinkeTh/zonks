//! Nodes (`insertNode`): the shape markup with its label, gradients and
//! block nodes.
use super::Painting;
use super::labels::append_html_label;
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{MeasuredNode, Painted, RoughKind};
use crate::diagrams::graph::placed::PlacedNode;
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// `themeVariables.nodeShadow`: small nodes take the small drop shadow
/// (only `true` turns it on).
fn node_shadow(config: &Value) -> bool {
    config["themeVariables"]["nodeShadow"] == Value::Bool(true)
}

/// `stampColorSlot`: the `data-color-id` attribute of a coloured element
/// under the redux colour themes.
pub(crate) fn color_slot(config: &Value, color_index: Option<usize>) -> String {
    color_slot_id(config, color_index)
        .map(|c| format!(" data-color-id=\"{c}\""))
        .unwrap_or_default()
}

/// [`color_slot`]'s `data-color-id` value.
pub(crate) fn color_slot_id(config: &Value, color_index: Option<usize>) -> Option<String> {
    let index = color_index?;
    if !matches!(config.get("theme").and_then(Value::as_str), Some("redux-color" | "redux-dark-color")) {
        return None;
    }
    let palette = config.pointer("/themeVariables/borderColorArray")?.as_array()?;
    (!palette.is_empty()).then(|| format!("color-{}", index % palette.len()))
}

/// The number of container colours when `containerColors` is on and the
/// theme names them (`themeVariables.containerBorderColors`: the native
/// themes, or the user's own).
pub(crate) fn container_colors(config: &Value) -> Option<usize> {
    if config.get("containerColors") != Some(&Value::Bool(true)) {
        return None;
    }
    let colors = config.pointer("/themeVariables/containerBorderColors")?.as_array()?;
    (!colors.is_empty()).then_some(colors.len())
}

/// [`color_slot_id`] of a container (a subgraph, lane, composite state,
/// collapsed group or composite block): also the slot `containerColors`
/// gives it.
pub(crate) fn container_slot_id(config: &Value, color_index: Option<usize>) -> Option<String> {
    color_slot_id(config, color_index).or_else(|| Some(format!("color-{}", color_index? % container_colors(config)?)))
}

/// One node as `insertNode` (or, `bare`, the shape handler called directly:
/// no `data-look` and no position) draws it, outside the tree.
pub(crate) fn paint_node(
    dom: &mut Dom,
    config: &Value,
    id: &str,
    node: &LayoutNode,
    measured: &MeasuredNode,
    placed: &PlacedNode,
    bare: bool,
) -> Result<NodeId> {
    let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
    let dom_id = node.dom_id.as_deref().unwrap_or(&node.id);
    let label = &measured.label;
    // `getNodeClasses`; `stateStart` sets its own.
    let classes = if let Some(class) = &measured.group_class {
        class.clone()
    } else if matches!(
        crate::diagrams::graph::measure::shape_handler(&node.shape),
        Some("stateStart" | "stateEnd")
    ) {
        "node default".to_owned()
    } else {
        // `getNodeClasses(node)`: `extra` is empty; `insertNode` adds
        // `clickable` for nodes with a callback.
        let callback = node.class_box.as_ref().is_some_and(|c| c.have_callback == Some(true));
        ensure!(!callback || node.link.is_none(), "linked out with callbacks are not implemented");
        format!("node {} {}", node.css_classes, if callback { " clickable" } else { "" })
            .trim_matches(crate::parse::js_space)
            .to_owned()
    };
    // `insertNode`: the tooltip is the shape's `title`, decoded to its
    // characters; the final DOMPurify pass keeps what passes its checks of
    // it (`None` when the pass removes it).
    let title = match &node.tooltip {
        Some(t) => crate::text::sanitize::purified_attribute("title", t).map_err(anyhow::Error::msg)?,
        None => None,
    };
    // `squareRect` and `collapsedGroup` stamp the colour slot
    // (`stampColorSlot`).
    let slot = if measured.color_slot && crate::diagrams::graph::measure::shape_handler(&node.shape) == Some("collapsedGroup") {
        container_slot_id(config, node.color_index)
    } else if measured.color_slot {
        color_slot_id(config, node.color_index)
    } else {
        None
    };
    ensure!(!bare || node.link.is_none(), "linked nodes drawn without insertNode are not implemented");
    let translate = format!("translate({}, {})", n(placed.x), n(placed.y));
    let (element, g) = if let Some(link) = &node.link {
        // The shape inside an `<a>` that takes `data-look` and the
        // position (no `target`).
        // The db keeps Mermaid's `formatUrl` value with its entity
        // placeholders: the link is decoded to its characters and checked
        // on them under every security level (`loose` too).
        let href = crate::text::sanitize::checked_link(link);
        let a = dom.detached("a");
        if let Some(href) = href {
            dom.attr(a, "xlink:href", href);
        }
        dom.attrs(a, &[("data-look", look), ("transform", &translate)]);
        let g = dom.append_with(a, "g", &[("class", &classes), ("id", &format!("{id}-{dom_id}"))]);
        if let Some(slot) = &slot {
            dom.attr(g, "data-color-id", slot.as_str());
        }
        if let Some(title) = &title {
            dom.attr(g, "title", title.as_str());
        }
        (a, g)
    } else {
        let g = dom.detached_with("g", &[("class", &classes), ("id", &format!("{id}-{dom_id}"))]);
        if let Some(slot) = &slot {
            dom.attr(g, "data-color-id", slot.as_str());
        }
        if !bare {
            dom.attr(g, "data-look", look);
            if measured.color_slot_after_look
                && let Some(slot) = container_slot_id(config, node.color_index)
            {
                dom.attr(g, "data-color-id", slot);
            }
        }
        if let Some(title) = &title {
            dom.attr(g, "title", title.as_str());
        }
        if !bare {
            dom.attr(g, "transform", translate.as_str());
        }
        (g, g)
    };
    let look = (!bare).then(|| crate::looks::of(config)).filter(|l| !l.rules.is_empty());
    let face = || face_colour(config, &measured.node_styles);
    let from = dom.children(g).len();
    match grown_scale(measured, placed) {
        Some(scale) => paint_grown_shape(dom, g, config, id, node, measured, dom_id, scale)?,
        None => paint_shape(dom, g, config, id, node, measured, dom_id)?,
    }
    if let Some(look) = look {
        super::look::apply(dom, g, from, look, &face(), node.c4.is_none())?;
    }
    let (lx, ly) = measured.label_translate;
    if !measured.labelled {
        unnest_links(dom, element);
        return Ok(element);
    }
    let group = dom.append_with(
        g,
        "g",
        &[
            ("class", measured.label_class),
            ("style", &measured.label_styles),
            (
                "transform",
                &format!("translate({},{}{})", n(lx), if measured.label_tight { "" } else { " " }, n(ly)),
            ),
        ],
    );
    dom.append(group, "rect");
    if let Some(c4) = &label.c4 {
        dom.append_fragment(group, &c4.markup);
    } else {
        append_html_label(dom, group, label, "nodeLabel", measured.label_background, &measured.label_styles)?;
    }
    if let Some(ornament) = &measured.ornament {
        dom.append_fragment(g, ornament);
    }
    if let Painted::Split { after, .. } = &measured.painted {
        let from = dom.children(g).len();
        dom.append_fragment(g, after);
        if let Some(look) = look {
            super::look::apply(dom, g, from, look, &face(), node.c4.is_none())?;
        }
    }
    unnest_links(dom, element);
    Ok(element)
}

/// Links do not nest: in a linked node (`element` an `<a>` with a target)
/// the links of its labels are drawn as their text, with a warning (Mermaid
/// 13's `NESTED_LINK`). A diagram embedded in it keeps its own.
fn unnest_links(dom: &mut Dom, element: NodeId) {
    if dom.get_attr(element, "xlink:href").is_some() && dom.unwrap_links(element) {
        crate::engine::warn(
            crate::engine::WarningKind::UnsupportedMarkup,
            "a link in the label of a linked node is drawn as its text: links do not nest",
        );
    }
}

/// A node's face colour: its own `fill` style, else the theme's `mainBkg`.
fn face_colour(config: &Value, node_styles: &str) -> String {
    node_styles
        .split(';')
        .filter_map(|d| d.split_once(':'))
        .filter(|(k, _)| k.trim() == "fill")
        .map(|(_, v)| v.trim().trim_end_matches("!important").trim().to_owned())
        .next_back()
        .filter(|v| !v.is_empty())
        .or_else(|| config.pointer("/themeVariables/mainBkg").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "white".to_owned())
}

/// How the layout grew a node beyond its measured outline to give each
/// connector end its own port (zonks-flow's node growth), as factors of
/// width and height; `None` where it kept the size.
pub(crate) fn grown_scale(measured: &MeasuredNode, placed: &PlacedNode) -> Option<(f64, f64)> {
    use super::super::measure::Outline;
    // The outline the layout grew (`flow::graph`): circles and ellipses
    // keep the margins around theirs.
    let (ow, oh) = match measured.outline {
        Outline::Circle(r) => (r * 2.0, r * 2.0),
        Outline::Ellipse { rx, ry } => (rx * 2.0, ry * 2.0),
        Outline::BodyPolygon { w, h, .. } => (w, h),
        _ => (measured.width, measured.height),
    };
    let (sx, sy) = (grown_factor(placed.grown.0, ow), grown_factor(placed.grown.1, oh));
    (sx != 1.0 || sy != 1.0).then_some((sx, sy))
}

/// The factor an outline `outline` long grew by `grown`. Only the layout's
/// growth scales, which is at least one port pitch (half a clearance): a
/// placed size that differs from the painted one by a fraction of a pixel
/// (a state end) stays as measured.
pub(super) fn grown_factor(grown: f64, outline: f64) -> f64 {
    if outline > 0.0 && grown > 0.5 {
        (outline + grown) / outline
    } else {
        1.0
    }
}

/// [`paint_shape`] for a node the layout grew by `(sx, sy)`: a rectangle
/// takes the grown size, any other shape its geometry scaled about the
/// node's centre ([`scale_geometry`]), so strokes keep their width in every
/// renderer. A shape that cannot be scaled so (markup, text, a transform
/// other than a translation) takes a scale transform under which every
/// element keeps its stroke width in browsers. The label is painted apart
/// and keeps its size.
#[expect(clippy::too_many_arguments)] // `paint_shape`'s inputs and the scale
fn paint_grown_shape(
    dom: &mut Dom,
    g: NodeId,
    config: &Value,
    id: &str,
    node: &LayoutNode,
    measured: &MeasuredNode,
    dom_id: &str,
    (sx, sy): (f64, f64),
) -> Result<()> {
    // A block's frame grows; its diagram keeps its natural size.
    if let Painted::Embed(e) = &measured.painted {
        let mut grown = measured.clone();
        grown.painted = Painted::Embed(Box::new(crate::diagrams::graph::measure::EmbedPaint {
            w: e.w * sx,
            h: e.h * sy,
            ..(**e).clone()
        }));
        return paint_shape(dom, g, config, id, node, &grown, dom_id);
    }
    if let Painted::Rect { w, h, rx, dash, class } = &measured.painted {
        let mut grown = measured.clone();
        grown.painted = Painted::Rect {
            w: w * sx,
            h: h * sy,
            rx: *rx,
            dash: *dash,
            class,
        };
        return paint_shape(dom, g, config, id, node, &grown, dom_id);
    }
    let inner = dom.append_with(g, "g", &[("transform", &format!("scale({},{})", n(sx), n(sy)))]);
    paint_shape(dom, inner, config, id, node, measured, dom_id)?;
    if let Some(edits) = scaled_geometry(dom, inner, (sx, sy)) {
        for edit in edits {
            if let Some(tag) = edit.tag {
                dom.set_tag(edit.node, tag);
            }
            for name in edit.removed {
                dom.remove_attr(edit.node, name);
            }
            for (name, value) in edit.attrs {
                dom.attr(edit.node, name, value);
            }
        }
        // The scaled shape in place of the scale group.
        for child in dom.children(inner).to_vec() {
            dom.adopt(g, child);
        }
        dom.remove(inner);
        return Ok(());
    }
    // `vector-effect` is not inherited: every element under the scale, not
    // only the shape's own (a sketch's or a wrapper group's paths).
    for child in dom.descendants(inner) {
        dom.attr(child, "vector-effect", "non-scaling-stroke");
    }
    Ok(())
}

/// One element's change in [`scaled_geometry`].
struct Edit {
    node: NodeId,
    tag: Option<&'static str>,
    removed: Vec<&'static str>,
    attrs: Vec<(&'static str, String)>,
}

/// The changes that scale the elements below `root` by `(sx, sy)` about
/// the origin in their own geometry (paths made absolute, arcs as curves;
/// a circle scaled unevenly becomes an ellipse); `None` where an element
/// is one that cannot be scaled so.
fn scaled_geometry(dom: &Dom, root: NodeId, (sx, sy): (f64, f64)) -> Option<Vec<Edit>> {
    let num = |node: NodeId, name: &str| -> Option<Option<f64>> {
        match dom.get_attr(node, name) {
            None => Some(None),
            Some(v) => v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(Some),
        }
    };
    let mut edits = vec![];
    for node in std::iter::once(root).chain(dom.descendants(root)) {
        // Text and verbatim markup are not looked into.
        if dom.children(node).iter().any(|&c| dom.tag(c).is_none()) {
            return None;
        }
        let mut edit = Edit {
            node,
            tag: None,
            removed: vec![],
            attrs: vec![],
        };
        if node != root
            && let Some(t) = dom.get_attr(node, "transform")
        {
            // Only translations commute with the scale: (sx·tx, sy·ty).
            let (mut tx, mut ty) = (0.0, 0.0);
            for token in svgtypes::TransformListParser::from(t) {
                let svgtypes::TransformListToken::Translate { tx: x, ty: y } = token.ok()? else {
                    return None;
                };
                (tx, ty) = (tx + x, ty + y);
            }
            edit.attrs.push(("transform", format!("translate({}, {})", n(tx * sx), n(ty * sy))));
        }
        let mut scale = |names: &[&'static str], s: f64| -> Option<()> {
            for &name in names {
                if let Some(v) = num(node, name)? {
                    edit.attrs.push((name, n(v * s)));
                }
            }
            Some(())
        };
        match dom.tag(node)? {
            "g" | "a" => {}
            "rect" => {
                scale(&["x", "width", "rx"], sx)?;
                scale(&["y", "height", "ry"], sy)?;
                // A corner radius given once stands for both.
                match (num(node, "rx")?, num(node, "ry")?) {
                    (Some(r), None) => edit.attrs.push(("ry", n(r * sy))),
                    (None, Some(r)) => edit.attrs.push(("rx", n(r * sx))),
                    _ => {}
                }
            }
            "ellipse" | "circle" | "line" => {
                scale(&["cx", "rx", "x1", "x2"], sx)?;
                scale(&["cy", "ry", "y1", "y2"], sy)?;
                if let Some(r) = num(node, "r")? {
                    if (sx - sy).abs() <= 1e-9 {
                        edit.attrs.push(("r", n(r * sx)));
                    } else {
                        edit.tag = Some("ellipse");
                        edit.removed.push("r");
                        edit.attrs.extend([("rx", n(r * sx)), ("ry", n(r * sy))]);
                    }
                }
            }
            "polygon" | "polyline" => {
                let values: Vec<f64> = dom
                    .get_attr(node, "points")?
                    .split(|c: char| c == ',' || c.is_ascii_whitespace())
                    .filter(|v| !v.is_empty())
                    .map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite()))
                    .collect::<Option<_>>()?;
                let points: Vec<String> = values
                    .chunks(2)
                    .map(|p| (p.len() == 2).then(|| format!("{},{}", n(p[0] * sx), n(p[1] * sy))))
                    .collect::<Option<_>>()?;
                edit.attrs.push(("points", points.join(" ")));
            }
            "path" => edit.attrs.push(("d", scaled_path(dom.get_attr(node, "d")?, (sx, sy))?)),
            _ => return None,
        }
        edits.push(edit);
    }
    Some(edits)
}

/// Path data `d` scaled by `(sx, sy)`, in absolute `M`/`L`/`C`/`Q`/`Z`
/// commands (`None` for invalid data).
pub(super) fn scaled_path(d: &str, (sx, sy): (f64, f64)) -> Option<String> {
    use svgtypes::SimplePathSegment as S;
    let p = |x: f64, y: f64| format!("{} {}", n(x * sx), n(y * sy));
    let mut out = vec![];
    for segment in svgtypes::SimplifyingPathParser::from(d) {
        out.push(match segment.ok()? {
            S::MoveTo { x, y } => format!("M {}", p(x, y)),
            S::LineTo { x, y } => format!("L {}", p(x, y)),
            S::CurveTo { x1, y1, x2, y2, x, y } => format!("C {} {} {}", p(x1, y1), p(x2, y2), p(x, y)),
            S::Quadratic { x1, y1, x, y } => format!("Q {} {}", p(x1, y1), p(x, y)),
            S::ClosePath => "Z".to_owned(),
        });
    }
    Some(out.join(" "))
}

/// The shape `insertNode`'s handler painted, appended to the node group
/// `g`.
fn paint_shape(dom: &mut Dom, g: NodeId, config: &Value, id: &str, node: &LayoutNode, measured: &MeasuredNode, dom_id: &str) -> Result<()> {
    let styles = measured.node_styles.as_str();
    match &measured.painted {
        Painted::LabelRect => unreachable!("painted above"),
        Painted::Embed(e) => super::embed::paint(dom, g, styles, e)?,
        Painted::Sketch { svg } => {
            dom.append_fragment(g, svg);
        }
        Painted::StateEnd { body } => {
            let shadow = node_shadow(config);
            let outer = dom.append_with(g, "g", &[("class", "outer-path")]);
            if shadow {
                dom.attr(outer, "style", format!("filter:url(#{id}-drop-shadow-small)"));
            }
            dom.append_fragment(outer, body);
        }
        Painted::StateStart => {
            // Small nodes take the small drop shadow when the theme
            // has node shadows.
            let shadow = node_shadow(config);
            let circle = dom.append_with(g, "circle", &[("class", "state-start"), ("r", "7"), ("width", "14"), ("height", "14")]);
            if shadow {
                dom.attr(circle, "style", format!("filter:url(#{id}-drop-shadow-small)"));
            }
        }
        Painted::Rect { w, h, rx, dash, class } => {
            let rect = dom.append_with(g, "rect", &[("class", class)]);
            // `composite` writes `node.style ?? null`: flowchart vertices
            // (no block preset) have none.
            if !(class.contains("composite") && node.preset.is_none()) {
                dom.attr(rect, "style", styles);
            }
            if let Some(r) = rx {
                dom.attrs(rect, &[("rx", &n(*r)), ("ry", &n(*r))]);
            }
            dom.attrs(rect, &[("x", &n(-w / 2.0)), ("y", &n(-h / 2.0)), ("width", &n(*w)), ("height", &n(*h))]);
            if let Some((a, b)) = dash {
                dom.attr(rect, "stroke-dasharray", format!("{} {}", n(*a), n(*b)));
            }
        }
        Painted::Split { before, .. } => {
            let from = dom.children(g).len();
            dom.append_fragment(g, before);
            let group_id = format!("{id}-{dom_id}");
            let count = dom.children(g).len();
            for i in from..count {
                let node = dom.children(g)[i];
                dom.replace_text(node, crate::diagrams::graph::measure::DOM_ID, &group_id);
            }
        }
        Painted::ShapePath { d, transform } => {
            let d = d.trim_matches(crate::parse::js_space);
            dom.append_with(
                g,
                "path",
                &[("class", "basic label-container"), ("style", styles), ("d", d), ("transform", transform)],
            );
        }
        Painted::PlainPath { d } => {
            dom.append_with(g, "path", &[("d", d), ("class", "basic label-container"), ("style", styles)]);
        }
        Painted::Polygon {
            points,
            translate: (tx, ty),
            spaced,
        } => {
            let polygon = dom.append_with(
                g,
                "polygon",
                &[
                    ("points", &polygon_points(points)),
                    ("class", "label-container"),
                    (
                        "transform",
                        &format!("translate({},{}{})", n(*tx), if *spaced { " " } else { "" }, n(*ty)),
                    ),
                ],
            );
            // Set only when non-empty.
            if !styles.is_empty() {
                dom.attr(polygon, "style", styles);
            }
        }
        Painted::Person {
            rect: (x, y, w, h, r),
            head: (cy, hr),
        } => {
            let group = dom.append_with(g, "g", &[("class", "basic label-container")]);
            dom.append_with(
                group,
                "rect",
                &[
                    ("x", &n(*x)),
                    ("y", &n(*y)),
                    ("width", &n(*w)),
                    ("height", &n(*h)),
                    ("rx", &n(*r)),
                    ("ry", &n(*r)),
                    ("style", styles),
                ],
            );
            dom.append_with(group, "circle", &[("cx", "0"), ("cy", &n(*cy)), ("r", &n(*hr)), ("style", styles)]);
        }
        Painted::BlockArrow {
            points,
            translate: (tx, ty),
            style,
        } => {
            dom.append_with(
                g,
                "polygon",
                &[
                    ("points", &polygon_points(points)),
                    ("class", "label-container"),
                    ("transform", &format!("translate({},{})", n(*tx), n(*ty))),
                    ("style", style),
                ],
            );
        }
        Painted::Path { d, transform } => {
            let path = dom.append_with(g, "path", &[("d", d), ("class", "basic label-container outer-path"), ("style", styles)]);
            dom.attr(path, "transform", transform.as_str());
        }
        Painted::Circle { r } => {
            dom.append_with(
                g,
                "circle",
                &[
                    ("class", "basic label-container"),
                    ("style", styles),
                    ("r", &n(*r)),
                    ("cx", "0"),
                    ("cy", "0"),
                ],
            );
        }
        Painted::DoubleCircle { outer, inner } => {
            let group = dom.append_with(g, "g", &[("class", "basic label-container"), ("style", styles)]);
            for (class, r) in [("outer-circle", outer), ("inner-circle", inner)] {
                dom.append_with(
                    group,
                    "circle",
                    &[("class", class), ("style", styles), ("r", &n(*r)), ("cx", "0"), ("cy", "0")],
                );
            }
        }
        Painted::Rough { paths, group, kind, colors } => {
            // `userNodeOverrides(node, {})` (fill, stroke and stroke
            // width from the styles) with roughness 0 and a solid fill.
            let mut paint = crate::diagrams::graph::measure::rough_paint(config, node)?;
            if let Some((fill, stroke)) = colors {
                (paint.fill, paint.stroke) = (fill.clone(), stroke.clone());
            }
            let (fill, stroke) = (paint.fill.as_str(), paint.stroke.as_str());
            // A fill or stroke of `none` is written like any other, as in
            // Mermaid 13 (roughjs left the path out: the same drawing).
            // `cssStyles` (an array, so truthy even when empty) lands on
            // the paths as its `toString()`, the node styles after it.
            let style = if *kind == RoughKind::ShadedPolygon {
                // The group takes `cssStyles`; the paths the node
                // styles whenever either is set.
                if styles.is_empty() && node.css_styles.is_none() {
                    None
                } else {
                    Some(styles.to_owned())
                }
            } else if styles.is_empty() {
                node.css_styles.as_ref().map(|styles| styles.join(","))
            } else {
                Some(styles.to_owned())
            };
            // roughjs marks polygon fills `evenodd`.
            let rule = matches!(kind, RoughKind::ShadedPolygon | RoughKind::Polygon);
            let outer = dom.append(g, "g");
            for (name, value) in group {
                dom.attr(outer, name, value.as_str());
            }
            for path in paths {
                let (fill_d, stroke_d) = crate::diagrams::graph::measure::rough_path_data(path);
                let style = if path.nested.is_some() && *kind == RoughKind::Children {
                    None
                } else {
                    style.as_deref()
                };
                let styled = |dom: &mut Dom, element: NodeId| {
                    if let Some(style) = style {
                        dom.attr(element, "style", style);
                    }
                };
                if *kind == RoughKind::Merged {
                    // `mergePaths`: one path with the fill path's fill
                    // and the stroke path's stroke.
                    let fill_d = fill_d.context("merged roughjs paths are filled")?;
                    let merged = dom.append(outer, "g");
                    let element = dom.append_with(
                        merged,
                        "path",
                        &[
                            ("d", &format!("{fill_d} {stroke_d}")),
                            ("fill", fill),
                            ("fill-opacity", "1"),
                            ("stroke", stroke),
                            ("stroke-width", &n(paint.width)),
                            ("stroke-opacity", "1"),
                        ],
                    );
                    styled(dom, element);
                    continue;
                }
                let parent = match &path.nested {
                    Some(attrs) => {
                        let nested = dom.append(outer, "g");
                        for (name, value) in attrs {
                            dom.attr(nested, name, value.as_str());
                        }
                        nested
                    }
                    None => outer,
                };
                if let Some(fill_d) = fill_d {
                    let element = dom.append_with(
                        parent,
                        "path",
                        &[("d", &fill_d), ("stroke", "none"), ("stroke-width", "0"), ("fill", fill)],
                    );
                    if rule {
                        dom.attr(element, "fill-rule", "evenodd");
                    }
                    styled(dom, element);
                }
                let element = dom.append_with(
                    parent,
                    "path",
                    &[
                        ("d", &stroke_d),
                        ("stroke", stroke),
                        ("stroke-width", &n(paint.width)),
                        ("fill", "none"),
                        ("stroke-dasharray", &paint.dasharray()),
                    ],
                );
                styled(dom, element);
            }
        }
    }
    Ok(())
}

/// A polygon's `points`.
fn polygon_points(points: &[(f64, f64)]) -> String {
    points.iter().map(|(x, y)| format!("{},{}", n(*x), n(*y))).collect::<Vec<_>>().join(" ")
}

/// `insertLookDefs`: the gradient the themed stylesheet refers to.
pub(super) fn gradient_defs(dom: &mut Dom, parent: NodeId, config: &Value, id: &str) -> Result<()> {
    if !config.pointer("/themeVariables/useGradient").is_some_and(crate::config::js::truthy) {
        return Ok(());
    }
    let color = |key: &str| crate::config::js::attr_value(config.pointer(&format!("/themeVariables/{key}")));
    let (start, stop) = (color("gradientStart"), color("gradientStop"));
    let gradient = dom.append_with(
        parent,
        "linearGradient",
        &[
            ("id", &format!("{id}-gradient")),
            ("gradientUnits", "objectBoundingBox"),
            ("x1", "0%"),
            ("y1", "0%"),
            ("x2", "100%"),
            ("y2", "0%"),
        ],
    );
    for (offset, color) in [("0%", start), ("100%", stop)] {
        let stop = dom.append_with(gradient, "stop", &[("offset", offset)]);
        if let Some(color) = color {
            dom.attr(stop, "stop-color", color);
        }
        dom.attr(stop, "stop-opacity", "1");
    }
    Ok(())
}

/// `blockRenderer.draw`'s document: `insertLookDefs`, `insertMarkers` and the
/// `block` group straight in the root, sized from the group's `getBBox()`.
pub(super) fn paint_block(p: &Painting, dom: &mut Dom, content: &[NodeId], bbox: Option<Rect>) -> Result<()> {
    let id = p.id;
    ensure!(
        p.title.is_none() && p.acc_title.is_empty() && p.acc_description.is_empty(),
        "block titles are not implemented"
    );
    // A diagram without blocks (`block` alone, or only `classDef`, `class`
    // and `style` statements) draws an empty document, one whose only block
    // is a composite without blocks or label (`block:a`, `columns 1`,
    // `end`) a box without extent, as Mermaid 13 does.
    let (x, y, w, h) = bbox.map_or((0.0, 0.0, 0.0, 0.0), |b| (b.x, b.y, b.w, b.h));
    ensure!(w.is_finite() && h.is_finite(), "block diagrams without finite bounds are not implemented");
    // `Math.max(1, Math.round(0.125 * (width / height)))`.
    let magic = if h == 0.0 { 1.0 } else { (0.125 * (w / h) + 0.5).floor().max(1.0) };
    let (height, width) = (h + magic + 10.0, w + 10.0);
    let use_max_width = match p.config.pointer("/block/useMaxWidth") {
        None | Some(Value::Null) => false,
        Some(v) => crate::config::js::truthy(v),
    };
    let root = Dom::ROOT;
    super::root_id(dom, id)?;
    if use_max_width {
        dom.attrs(
            root,
            &[
                ("width", "100%"),
                ("xmlns", super::SVG_NAMESPACE),
                ("style", &format!("max-width: {}px;", n(width))),
            ],
        );
    } else {
        dom.attrs(root, &[("width", &n(width)), ("xmlns", super::SVG_NAMESPACE), ("height", &n(height))]);
    }
    let view_box = format!("{} {} {} {}", n(x - 5.0), n(y - 5.0), n(w + 10.0), n(h + 10.0));
    dom.attrs(
        root,
        &[
            ("viewBox", &view_box),
            ("role", "graphics-document document"),
            ("aria-roledescription", "block"),
        ],
    );
    let keyframes = p.style.keyframes();
    if !keyframes.is_empty() {
        let style = dom.append(root, "style");
        dom.text(style, &keyframes);
    }
    dom.append(root, "g");
    super::drop_shadows(dom, root, id, p.config, p.style);
    gradient_defs(dom, root, p.config, id)?;
    for &c in content {
        dom.adopt(root, c);
    }
    let (name, kind) = crate::diagrams::document::v13_names("block");
    let scoped = crate::diagrams::document::scoped_without_default_id(id, p.config);
    crate::diagrams::document::mermaid13_root(
        dom,
        root,
        p.config,
        (id, &format!("mermaid mermaid-{name}"), &kind),
        "",
        "",
        scoped.then(crate::output::paint::Paint::default).as_ref(),
    )?;
    Ok(())
}
