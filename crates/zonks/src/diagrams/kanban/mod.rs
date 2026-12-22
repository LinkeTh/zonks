//! Mermaid's kanban diagram: `kanban.jison`, `kanbanDb.ts` and
//! `kanbanRenderer.ts` with the `kanbanSection` cluster and the
//! `kanbanItem` shape.
pub(crate) mod db;
mod parser;

use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{LabelBox, Measure};
use crate::diagrams::graph::paint::append_html_label;
use crate::output::dom::bbox::{grow, rect};
use crate::output::dom::{Dom, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::{common::number as n, path::union};
use anyhow::{Context, Result, bail, ensure};
use db::{DataNode, KanbanDb};
use serde_json::Value;

/// The section and item gap (`const padding = 10`).
const PADDING: f64 = 10.0;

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
    // `kanbanNode.width - 10` while the labels are created, read as
    // `width || flowchart.wrappingWidth` (`createText`'s default 200 when
    // that is unset). A negative width writes an invalid `max-width` the
    // browser drops: the labels keep their natural width (probed).
    let mut label_width = width - 10.0;
    if label_width == 0.0 {
        label_width = match cfg.pointer("/flowchart/wrappingWidth") {
            Some(v) if crate::config::js::truthy(v) => crate::config::number_or_default(Some(v), "flowchart.wrappingWidth"),
            _ => 200.0,
        };
    }
    if label_width < 0.0 {
        label_width = f64::INFINITY;
    }
    let text = |s: &str| measure.resolve_label(s);
    let markdown = crate::config::markdown_always_on(measure.config, "kanban");
    // `labelHelper`: a markdown label (`markdown-node-label`).
    let mut title = measure.create_text(&text(&node.label)?, markdown, true, label_width, 0.0)?;
    if let Some(markup) = &mut title.html {
        markup.classes = "markdown-node-label";
    }
    // `insertLabel`: plain `createText` (markdown by default).
    let mut ticket = plain.create_text(&text(node.ticket.as_deref().unwrap_or(""))?, markdown, true, label_width, 0.0)?;
    let mut assigned = plain.create_text(&text(node.assigned.as_deref().unwrap_or(""))?, markdown, true, label_width, 0.0)?;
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
    // Mermaid's `cssClasses` is undefined (`node undefined`); zonks writes
    // no class for it.
    let g = dom.detached_with("g", &[("class", "node"), ("id", dom_id)]);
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
    // Only the four priorities with a colour draw a bar (Mermaid 13, D375;
    // Mermaid 12 drew an invisible line without a stroke for the others).
    if let Some(color) = node.priority.as_ref().and_then(priority_color) {
        let line_x = x + 2.0;
        // `Math.floor(rx / 2)` with `rx` 5.
        let (y1, y2) = (y + 2.0, y + total_height - 2.0);
        dom.append_with(
            g,
            "line",
            &[
                ("x1", &n(line_x)),
                ("y1", &n(y1)),
                ("x2", &n(line_x)),
                ("y2", &n(y2)),
                ("stroke-width", "4"),
                ("stroke", color),
            ],
        );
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
            // The final DOMPurify pass trims attribute values.
            Some(js_replace(url, "#TICKET#", ticket).trim_matches(crate::parse::js_space).to_owned())
        }
        _ => None,
    })
}

/// `haystack.replace(pattern, replacement)` with a string pattern: the
/// first match only, and the replacement's `$$`, `$&`, `` $` `` and `$'`
/// expanded (`GetSubstitution`; a string pattern has no captures).
fn js_replace(haystack: &str, pattern: &str, replacement: &str) -> String {
    let Some(at) = haystack.find(pattern) else {
        return haystack.to_owned();
    };
    let (before, after) = (&haystack[..at], &haystack[at + pattern.len()..]);
    let mut out = before.to_owned();
    let mut rest = replacement;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let expansion = match rest.chars().next() {
            Some('$') => "$",
            Some('&') => pattern,
            Some('`') => before,
            Some('\'') => after,
            _ => {
                out.push('$');
                continue;
            }
        };
        out.push_str(expansion);
        rest = &rest[1..];
    }
    out.push_str(rest);
    out.push_str(after);
    out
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
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let (nodes, common) = parse(&*config.code_for(source)?, cfg)?;
    let measure = Measure {
        config: cfg,
        fonts: fonts.book()?,
        icons,
        merged_svg: false,
        mentions: None,
        overrides: Default::default(),
    };
    // `createText` without its configuration argument keeps the default
    // `markdownAutoWrap`.
    let title_measure = Measure {
        overrides: crate::diagrams::graph::measure::Overrides {
            default_markdown_auto_wrap: true,
            ..measure.overrides
        },
        ..measure
    };
    let section_width = if config.explicit().contains("kanban.sectionWidth") {
        // `conf?.kanban?.sectionWidth || 200`.
        match cfg.pointer("/kanban/sectionWidth") {
            Some(v) if crate::config::js::truthy(v) => crate::config::number_or(Some(v), 200.0),
            _ => 200.0,
        }
    } else {
        crate::config::zonks_defaults::kanban_section_width(content_width(&measure, &title_measure, &nodes)?)
    };
    ensure!(
        section_width.is_finite() && section_width > 0.0 && section_width <= 1e5,
        "kanban.sectionWidth outside the supported range"
    );
    let subgraph_top = crate::config::number_or(cfg.pointer("/flowchart/subGraphTitleMargin/top"), 0.0);
    let sections: Vec<&DataNode> = nodes.iter().filter(|n| n.is_group).collect();
    // `insertCluster(sectionsElem, section)` for each section.
    let mut placed = vec![];
    let mut max_label_height = 25.0_f64;
    for (cnt, section) in sections.iter().enumerate() {
        let cnt = (cnt + 1) as f64;
        let x = section_width * cnt + ((cnt - 1.0) * PADDING) / 2.0;
        let label = title_measure.create_text(
            &crate::diagrams::graph::measure::decode_entities(&section.label),
            crate::config::markdown_always_on(title_measure.config, "kanban"),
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
        subgraph_top,
        max_label_height,
        // The items start below the titles, which the title margin moves down.
        top: -section_width * 3.0 / 2.0 + subgraph_top + max_label_height,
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
    board.svg(config, &common)
}

/// The column width the board's content needs unwrapped: each item's
/// title with its insets, or its ticket and assignee side by side with a
/// gap, as an item ([`kanban_item`]'s `width`) plus the column's inset
/// (`1.5 × PADDING`); each section title with an inset on both sides.
fn content_width(measure: &Measure, plain: &Measure, nodes: &[DataNode]) -> Result<f64> {
    let natural = |m: &Measure, s: &str| -> Result<f64> {
        Ok(m.create_text(
            &m.resolve_label(s)?,
            crate::config::markdown_always_on(m.config, "kanban"),
            true,
            f64::INFINITY,
            0.0,
        )?
        .width)
    };
    let mut width = 0.0_f64;
    for node in nodes {
        let needed = if node.is_group {
            natural(plain, &crate::diagrams::graph::measure::decode_entities(&node.label))? + 2.0 * PADDING
        } else {
            let title = natural(measure, &node.label)?;
            let ticket = natural(plain, node.ticket.as_deref().unwrap_or(""))?;
            let assigned = natural(plain, node.assigned.as_deref().unwrap_or(""))?;
            // The title starts `PADDING` in and wraps at `width − 10`; the
            // assignee ends `PADDING` before the right edge.
            (title + 2.0 * PADDING).max(ticket + assigned + 3.0 * PADDING) + 1.5 * PADDING
        };
        width = width.max(needed);
    }
    Ok(width)
}

/// The database of a kanban source.
pub(crate) fn parse_db_with<'a>(code: &crate::config::Preprocessed, cfg: &'a Value) -> Result<KanbanDb<'a>> {
    let mut db = KanbanDb::new(cfg);
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// Parses the preprocessed `code` into the kanban data nodes and the
/// accessible title and description.
fn parse(code: &crate::config::Preprocessed, cfg: &Value) -> Result<(Vec<DataNode>, crate::parse::common::CommonDb)> {
    let db = parse_db_with(code, cfg)?;
    let common = crate::parse::common::populate(&db.statements, None, None)?;
    Ok((db.data().map_err(anyhow::Error::msg)?, common))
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
        let frame_height = (y - self.top + 3.0 * PADDING).max(50.0) + (self.max_label_height - 25.0) + self.subgraph_top;
        let (rx, ry) = (sx - section_width / 2.0, -section_width * 3.0 / 2.0);
        let mut section_box: Option<Rect> = None;
        grow(&mut section_box, rect(rx, ry, section_width, frame_height));
        let (lx, ly) = (sx - label.width / 2.0, ry + self.subgraph_top);
        let dom_id = self.dom_id(&section.id);
        let dom = &mut self.dom;
        let g = dom.append_with(
            self.sections,
            "g",
            &[
                // Mermaid: `cluster undefined section-N` (undefined
                // `cssClasses`); zonks writes no class for it.
                ("class", &format!("cluster section-{}", k + 1)),
                ("id", &dom_id),
                ("data-look", "default"),
            ],
        );
        dom.append_with(
            g,
            "rect",
            &[
                ("style", ""),
                ("rx", "5"),
                ("ry", "5"),
                ("x", &n(rx)),
                ("y", &n(ry)),
                ("width", &n(section_width)),
                ("height", &n(frame_height)),
            ],
        );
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
    fn svg(self, config: &crate::config::RenderConfig, common: &crate::parse::common::CommonDb) -> Result<crate::output::Rendered> {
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
        // A board without columns draws nothing (Mermaid 13 renders it).
        let b = bounds.unwrap_or_else(|| rect(0.0, 0.0, 0.0, 0.0));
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
        let painting = crate::diagrams::graph::paint::style::Style::in_render(config, "kanban", id, &[])?;
        // The paint is written on the elements (`style::kanban`).
        dom.append(root, "g");
        painting.paint_board(&mut dom, self.sections);
        painting.paint_board(&mut dom, self.items);
        dom.adopt(root, self.sections);
        dom.adopt(root, self.items);
        let (name, kind) = crate::diagrams::document::v13_names("kanban");
        crate::diagrams::document::mermaid13_root(
            &mut dom,
            root,
            cfg,
            (id, &format!("mermaid mermaid-{name}"), &kind),
            &common.acc_title,
            &common.acc_description,
            crate::diagrams::document::scoped_without_default_id(id, cfg)
                .then(crate::output::paint::Paint::default)
                .as_ref(),
        )?;
        // The sections' `[data-look].cluster rect` shadow.
        crate::diagrams::graph::paint::theme_shadow(&mut dom, root, id, &config.resolved.config);
        Ok(crate::diagrams::graph::general::finish(dom, id))
    }
}

#[cfg(test)]
mod tests;
