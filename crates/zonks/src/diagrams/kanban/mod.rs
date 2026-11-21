//! Mermaid's kanban diagram: `kanban.jison`, `kanbanDb.ts` and
//! `kanbanRenderer.ts` with the `kanbanSection` cluster and the
//! `kanbanItem` shape.
pub(crate) mod db;
mod parser;

use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{LabelBox, Measure};
use crate::diagrams::graph::paint::{append_html_label, append_sketch, document, style_sketch_paths};
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::{common::number as n, path::union};
use anyhow::{Context, Result, bail, ensure};
use db::{DataNode, KanbanDb};
use serde_json::Value;

/// The section and item gap (`const padding = 10`).
const PADDING: f64 = 10.0;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// `Rect` union that starts empty (Blink skips empty containers).
fn grow(acc: &mut Option<Rect>, b: Rect) {
    *acc = Some(match *acc {
        None => b,
        Some(a) => union(a, b),
    });
}

/// `colorFromPriority(priority)`: `None` writes no `stroke`.
fn priority_color(priority: &Value) -> Option<&'static str> {
    match priority.as_str()? {
        "Very High" => Some("red"),
        "High" => Some("orange"),
        "Low" => Some("blue"),
        "Very Low" => Some("lightblue"),
        _ => None,
    }
}

/// A label `g` (`labelHelper`/`insertLabel` with HTML labels), outside the
/// tree, and its box in the item's coordinates.
fn label_group(dom: &mut Dom, label: &LabelBox, style: &str, tx: f64, ty: f64, background: bool) -> Result<(NodeId, Rect)> {
    let g = dom.detached_with(
        "g",
        &[
            ("class", "label"),
            ("style", style),
            ("transform", &format!("translate({}, {})", n(tx), n(ty))),
        ],
    );
    dom.append(g, "rect");
    let background = if background {
        crate::output::svg_text::Background::Rect
    } else {
        crate::output::svg_text::Background::None
    };
    append_html_label(dom, g, label, "nodeLabel", background, style)?;
    // The empty `<rect>` and the label box, both at the origin.
    let inner = union(Rect::default(), rect(0.0, 0.0, label.width, label.height));
    Ok((g, inner.translated(tx, ty)))
}

struct Item {
    /// The item's group, outside the tree.
    element: NodeId,
    /// `nodeEl.node().getBBox()` (unpositioned).
    bbox: Rect,
    /// `kanbanNode.height` afterwards.
    height: f64,
}

/// The `kanbanItem` shape for `node` at `width` (`item.width`).
/// `measure` creates the title (`labelHelper` passes the configuration),
/// `plain` the ticket and assignee (`insertLabel` does not); `height` is
/// the node's `height` from an earlier insertion.
fn kanban_item(dom: &mut Dom, measure: &Measure, plain: &Measure, node: &DataNode, width: f64, height: Option<f64>, dom_id: &str) -> Result<Item> {
    let cfg = measure.config;
    // `styles2String` of `cssStyles: ['text-align: left']`.
    let styled = LayoutNode {
        css_styles: Some(vec!["text-align: left".into()]),
        ..LayoutNode::default()
    };
    let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(&styled);
    // `kanbanNode.width - 10` while the labels are created.
    let label_width = width - 10.0;
    ensure!(label_width > 0.0, "kanban sections narrower than their item padding are not implemented");
    let text = |s: &str| measure.resolve_label(s);
    // `labelHelper`: a markdown label (`markdown-node-label`).
    let mut title = measure.create_text(&text(&node.label)?, true, true, label_width, 0.0)?;
    if let Some(markup) = &mut title.html {
        markup.classes = "markdown-node-label";
    }
    // `insertLabel`: plain `createText` (markdown by default).
    let mut ticket = plain.create_text(&text(node.ticket.as_deref().unwrap_or(""))?, true, true, label_width, 0.0)?;
    let mut assigned = plain.create_text(&text(node.assigned.as_deref().unwrap_or(""))?, true, true, label_width, 0.0)?;
    // The `text-align: left` label style starts every line at the label's
    // start (Mermaid 12.2.0, probed), as for a graph node's label.
    for label in [&mut title, &mut ticket, &mut assigned] {
        if let Some(markup) = &mut label.html {
            markup.text.align = crate::output::svg_text::Align::Start;
        }
    }
    let padding = PADDING;
    let total_width = width;
    let height_adj = ticket.height.max(assigned.height) / 2.0;
    let total_height = (title.height + PADDING * 2.0).max(height.unwrap_or(0.0)) + height_adj;
    let (x, y) = (-total_width / 2.0, -total_height / 2.0);
    let background = node.icon.is_some();
    let (title_group, title_box) = label_group(
        dom,
        &title,
        &label_styles,
        padding - total_width / 2.0,
        -height_adj - title.height / 2.0,
        background,
    )?;
    let (ticket_group, ticket_box) = label_group(
        dom,
        &ticket,
        &label_styles,
        padding - total_width / 2.0,
        -height_adj + title.height / 2.0,
        false,
    )?;
    let (assigned_group, assigned_box) = label_group(
        dom,
        &assigned,
        &label_styles,
        padding + total_width / 2.0 - assigned.width - 2.0 * PADDING,
        -height_adj + title.height / 2.0,
        false,
    )?;
    let link = ticket_link(cfg, node)?;
    // `getNodeClasses`: `'node ' + cssClasses + ' '`, trimmed by DOMPurify.
    let g = dom.detached_with("g", &[("class", "node undefined"), ("id", dom_id)]);
    dom.append_with(
        g,
        "rect",
        &[
            ("class", "basic label-container __APA__"),
            ("style", &node_styles),
            ("rx", "5"),
            ("ry", "5"),
            ("x", &n(x)),
            ("y", &n(y)),
            ("width", &n(total_width)),
            ("height", &n(total_height)),
        ],
    );
    let mut bbox = rect(x, y, total_width, total_height);
    if let Some(url) = &link {
        let a = dom.append_with(g, "a", &[("class", "kanban-ticket-link")]);
        link_attributes(dom, a, url);
        dom.adopt(a, ticket_group);
        dom.adopt(g, title_group);
    } else {
        dom.adopt(g, title_group);
        dom.adopt(g, ticket_group);
    }
    dom.adopt(g, assigned_group);
    // `getBBox()` unions the children in document order.
    let order = if link.is_some() {
        [ticket_box, title_box, assigned_box]
    } else {
        [title_box, ticket_box, assigned_box]
    };
    for b in order {
        bbox = union(bbox, b);
    }
    if let Some(priority) = &node.priority {
        let line_x = x + 2.0;
        // `Math.floor(rx / 2)` with `rx` 5.
        let (y1, y2) = (y + 2.0, y + total_height - 2.0);
        let line = dom.append_with(
            g,
            "line",
            &[
                ("x1", &n(line_x)),
                ("y1", &n(y1)),
                ("x2", &n(line_x)),
                ("y2", &n(y2)),
                ("stroke-width", "4"),
            ],
        );
        if let Some(color) = priority_color(priority) {
            dom.attr(line, "stroke", color);
        }
        bbox = union(bbox, rect(line_x, y1, 0.0, y2 - y1));
    }
    Ok(Item {
        element: g,
        bbox,
        height: total_height,
    })
}

/// The ticket link: `kanban.ticketBaseUrl` with `#TICKET#` replaced, when
/// both the URL and the ticket are set.
fn ticket_link(cfg: &Value, node: &DataNode) -> Result<Option<String>> {
    let base_url = cfg.pointer("/kanban/ticketBaseUrl").filter(|v| crate::config::js::truthy(v));
    Ok(match (&node.ticket, base_url) {
        (Some(ticket), Some(url)) => {
            let url = url.as_str().context("string kanban.ticketBaseUrl")?;
            // `String.replace` expands `$` patterns in the replacement.
            ensure!(!ticket.contains('$'), "kanban tickets with `$` are not implemented");
            // The final DOMPurify pass trims attribute values.
            Some(url.replacen("#TICKET#", ticket, 1).trim_matches(crate::parse::js_space).to_owned())
        }
        _ => None,
    })
}

/// The ticket link's `xlink:href` on `a` (no `target`).
fn link_attributes(dom: &mut Dom, a: NodeId, url: &str) {
    // The link decoded to the characters it stands for first; the link
    // policy (which Mermaid does not apply here) checks that value under
    // every security level.
    if let Some(href) = crate::text::sanitize::checked_link(url) {
        dom.attr(a, "xlink:href", href);
    }
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<String> {
    let cfg = &config.resolved.config;
    let nodes = parse(&*config.code_for(source)?, cfg)?;
    let measure = Measure {
        config: cfg,
        fonts: fonts.book()?,
        icons,
        merged_svg: false,
        stylesheet: None,
    };
    // `conf?.kanban?.sectionWidth || 200`.
    let section_width = match cfg.pointer("/kanban/sectionWidth") {
        Some(v) if crate::config::js::truthy(v) => v.as_f64().context("numeric kanban.sectionWidth")?,
        _ => 200.0,
    };
    ensure!(
        section_width.is_finite() && section_width > 0.0 && section_width <= 1e5,
        "kanban.sectionWidth outside the supported range"
    );
    let look = cfg.get("look").and_then(Value::as_str).unwrap_or("classic");
    let subgraph_top = match cfg.pointer("/flowchart/subGraphTitleMargin/top") {
        None | Some(Value::Null) => 0.0,
        Some(v) => v.as_f64().context("numeric subGraphTitleMargin.top")?,
    };
    // `createText` without its configuration argument keeps the default
    // `markdownAutoWrap`.
    let mut title_config = Value::clone(cfg);
    if let Some(object) = title_config.as_object_mut() {
        object.remove("markdownAutoWrap");
    }
    let title_measure = Measure {
        config: &title_config,
        ..measure
    };
    let sections: Vec<&DataNode> = nodes.iter().filter(|n| n.is_group).collect();
    // `insertCluster(sectionsElem, section)` for each section.
    let mut placed = vec![];
    let mut max_label_height = 25.0_f64;
    for (cnt, section) in sections.iter().enumerate() {
        let cnt = (cnt + 1) as f64;
        let x = section_width * cnt + ((cnt - 1.0) * PADDING) / 2.0;
        let label = title_measure.create_text(
            &crate::diagrams::graph::measure::decode_entities(&section.label),
            true,
            true,
            section_width,
            0.0,
        )?;
        max_label_height = max_label_height.max(label.height);
        placed.push(Section { x, label });
    }
    let mut dom = Dom::new("svg");
    let sections_group = dom.detached_with("g", &[("class", "sections")]);
    let items_group = dom.detached_with("g", &[("class", "items")]);
    let mut board = Board {
        id,
        cfg,
        section_width,
        look,
        subgraph_top,
        max_label_height,
        top: -section_width * 3.0 / 2.0 + max_label_height,
        dom,
        sections: sections_group,
        items: items_group,
        sections_box: None,
        items_box: None,
        heights: vec![None; nodes.len()],
        dom_ids: crate::svg::ids::Ids::new(),
    };
    for reserved in [id.to_owned(), format!("chart-desc-{id}"), format!("chart-title-{id}")] {
        board.dom_ids.reserve(reserved);
    }
    for node in &nodes {
        board.dom_ids.reserve(format!("{id}-{}", node.id));
    }
    for (k, section) in sections.iter().enumerate() {
        let y = board.insert_items(&measure, &title_measure, &nodes, section, placed[k].x)?;
        board.insert_section(k, section, &placed[k], y)?;
    }
    board.svg(config)
}

/// The database of a kanban source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &Value) -> Result<KanbanDb> {
    ensure!(code.title.is_none(), "kanban diagram titles are not implemented");
    let mut db = KanbanDb::new(cfg.clone());
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// Parses the preprocessed `code` into the kanban data nodes.
fn parse(code: &crate::config::Preprocessed, cfg: &Value) -> Result<Vec<DataNode>> {
    parse_db_with(code, cfg)?.data().map_err(anyhow::Error::msg)
}

/// A section's centre x and title label.
struct Section {
    x: f64,
    label: LabelBox,
}

/// The board being drawn: the section geometry and the `sections` and
/// `items` groups with their boxes, unioned in document order.
struct Board<'a> {
    id: &'a str,
    cfg: &'a Value,
    section_width: f64,
    look: &'a str,
    subgraph_top: f64,
    max_label_height: f64,
    /// The first item's top.
    top: f64,
    /// The document and its (detached) `sections` and `items` groups.
    dom: Dom,
    sections: NodeId,
    items: NodeId,
    sections_box: Option<Rect>,
    items_box: Option<Rect>,
    /// Each data node's `height` (sections that share an id insert the
    /// same nodes again).
    heights: Vec<Option<f64>>,
    /// The SVG's id allocator (every node's own id reserved).
    dom_ids: crate::svg::ids::Ids,
}

impl Board<'_> {
    /// The element id of the section or item `node_id`: the diagram's id
    /// and the node's, with `-2`, `-3`, ... when the source repeats an id
    /// (a repeated section draws its items again), never taking an id
    /// another node is written with, so ids stay unique.
    fn dom_id(&mut self, node_id: &str) -> String {
        self.dom_ids.claim(&format!("{}-{node_id}", self.id))
    }

    /// Inserts the items of `section` (centred at `sx`) top to bottom and
    /// returns the y below the last one.
    fn insert_items(&mut self, measure: &Measure, title_measure: &Measure, nodes: &[DataNode], section: &DataNode, sx: f64) -> Result<f64> {
        let mut y = self.top;
        for (index, item) in nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.parent_id.as_deref() == Some(section.id.as_str()))
        {
            if item.is_group {
                bail!("Groups within groups are not allowed in Kanban diagrams");
            }
            let dom_id = self.dom_id(&item.id);
            let shape = kanban_item(
                &mut self.dom,
                measure,
                title_measure,
                item,
                self.section_width - 1.5 * PADDING,
                self.heights[index],
                &dom_id,
            )?;
            self.heights[index] = Some(shape.height);
            let height = shape.bbox.h;
            let item_y = y + height / 2.0;
            // `positionNode`: the transform goes on the shape's group.
            self.dom.attr(shape.element, "transform", format!("translate({}, {})", n(sx), n(item_y)));
            self.dom.adopt(self.items, shape.element);
            grow(&mut self.items_box, shape.bbox.translated(sx, item_y));
            y = item_y + height / 2.0 + PADDING / 2.0;
        }
        Ok(y)
    }

    /// The `k`th section's frame and title; `y` is below its last item.
    fn insert_section(&mut self, k: usize, section: &DataNode, placed: &Section, y: f64) -> Result<()> {
        let Section { x: sx, label } = placed;
        let section_width = self.section_width;
        // The section frame: `node.width` (its padding is undefined), its
        // height set after the items.
        let frame_height = (y - self.top + 3.0 * PADDING).max(50.0) + (self.max_label_height - 25.0);
        let (rx, ry) = (sx - section_width / 2.0, -section_width * 3.0 / 2.0);
        let mut section_box: Option<Rect> = None;
        let frame = if self.look == "handDrawn" {
            Frame::Sketch(hand_drawn_frame(self.cfg, rx, ry, section_width, section_width * 3.0, &mut section_box)?)
        } else {
            grow(&mut section_box, rect(rx, ry, section_width, frame_height));
            Frame::Rect([n(rx), n(ry), n(section_width), n(frame_height)])
        };
        let (lx, ly) = (sx - label.width / 2.0, ry + self.subgraph_top);
        let dom_id = self.dom_id(&section.id);
        let dom = &mut self.dom;
        let g = dom.append_with(
            self.sections,
            "g",
            &[
                ("class", &format!("cluster undefined section-{}", k + 1)),
                ("id", &dom_id),
                ("data-look", self.look),
            ],
        );
        match frame {
            Frame::Sketch(paths) => {
                // `rect.select('path:nth-child(2)')` gets the (empty) border
                // styles, `rect.select('path')` the (empty) background styles:
                // the first two paths, as many as there are (an unfilled
                // frame has only its stroke).
                let (_, paths) = append_sketch(dom, g, &paths);
                let styled = paths.len().min(2);
                style_sketch_paths(dom, &paths[..styled], &["", ""][..styled], "section")?;
            }
            Frame::Rect([x, y, w, h]) => {
                dom.append_with(
                    g,
                    "rect",
                    &[
                        ("style", ""),
                        ("rx", "5"),
                        ("ry", "5"),
                        ("x", &x),
                        ("y", &y),
                        ("width", &w),
                        ("height", &h),
                    ],
                );
            }
        }
        let title = dom.append_with(
            g,
            "g",
            &[("class", "cluster-label"), ("transform", &format!("translate({}, {})", n(lx), n(ly)))],
        );
        append_html_label(dom, title, label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
        grow(&mut section_box, rect(0.0, 0.0, label.width, label.height).translated(lx, ly));
        if let Some(b) = section_box {
            grow(&mut self.sections_box, b);
        }
        Ok(())
    }

    /// The document: `setupGraphViewbox(undefined, svg, mindmap.padding ??
    /// kanban.padding, mindmap.useMaxWidth ?? kanban.useMaxWidth)`.
    fn svg(self, config: &crate::config::RenderConfig) -> Result<String> {
        let (cfg, id) = (self.cfg, self.id);
        let mut bounds = self.sections_box;
        if let Some(b) = self.items_box {
            grow(&mut bounds, b);
        }
        let viewbox_padding = [cfg.pointer("/mindmap/padding"), cfg.pointer("/kanban/padding")]
            .into_iter()
            .flatten()
            .find(|v| !v.is_null())
            .map_or(Ok(8.0), |v| v.as_f64().context("numeric diagram padding"))?;
        let use_max_width = [cfg.pointer("/mindmap/useMaxWidth"), cfg.pointer("/kanban/useMaxWidth")]
            .into_iter()
            .flatten()
            .find(|v| !v.is_null())
            .map_or(Ok(true), |v| v.as_bool().context("boolean useMaxWidth"))?;
        let b = bounds.context("kanban requires a section")?;
        let w = n(b.w + viewbox_padding * 2.0);
        let h = n(b.h + viewbox_padding * 2.0);
        let mut dom = self.dom;
        let root = Dom::ROOT;
        if !crate::svg::common::id_attributes(id)?.is_empty() {
            dom.attr(root, "id", id);
        }
        if use_max_width {
            dom.attrs(root, &[("width", "100%"), ("style", &format!("max-width: {w}px;"))]);
        } else {
            dom.attrs(root, &[("width", &w), ("height", &h)]);
        }
        let view_box = format!("{} {} {w} {h}", n(b.x - viewbox_padding), n(b.y - viewbox_padding));
        dom.attrs(
            root,
            &[
                ("xmlns", "http://www.w3.org/2000/svg"),
                ("viewBox", &view_box),
                ("role", "graphics-document document"),
                ("aria-roledescription", "kanban"),
            ],
        );
        let style = dom.append(root, "style");
        dom.text(style, &config.stylesheet(id)?);
        dom.append(root, "g");
        dom.adopt(root, self.sections);
        dom.adopt(root, self.items);
        Ok(document(dom))
    }
}

/// The handDrawn `kanbanSection` frame: `userNodeOverrides(node,
/// {roughness: 0.7, fill: clusterBkg, stroke: clusterBorder, fillWeight: 4,
/// seed})` on a rounded path. Its height stays `WIDTH * 3`: the renderer
/// selects a `rect` that is not there.
fn hand_drawn_frame(cfg: &Value, x: f64, y: f64, width: f64, height: f64, bounds: &mut Option<Rect>) -> Result<Vec<crate::svg::sketch::SketchPath>> {
    use crate::diagrams::graph::measure as m;
    let node = LayoutNode::default();
    let theme = &cfg["themeVariables"];
    let mut paint = m::rough_paint(cfg, &node)?;
    paint.roughness = 0.7;
    paint.fill = theme["clusterBkg"].as_str().context("themeVariables.clusterBkg")?.to_owned();
    paint.stroke = theme["clusterBorder"].as_str().context("themeVariables.clusterBorder")?.to_owned();
    // `generator.path` fills a truthy fill other than `transparent` and
    // `none` and strokes any stroke but `none` (an empty one is written as
    // it is); with neither it draws nothing, an empty group without a box.
    let fills = !matches!(paint.fill.as_str(), "" | "transparent" | "none");
    if !fills && paint.stroke == "none" {
        return Ok(Vec::new());
    }
    let d = m::rounded_rect_path(x, y, width, height, 5.0);
    let (paths, b) = m::sketch_paths_weighted(crate::svg::sketch::Shape::Path(&d), &paint, 4.0)?;
    grow(bounds, b);
    Ok(paths)
}

/// A section's frame, computed before its group is written: the handDrawn
/// roughjs paths, or the rect's `x`, `y`, `width` and `height`.
enum Frame {
    Sketch(Vec<crate::svg::sketch::SketchPath>),
    Rect([String; 4]),
}
