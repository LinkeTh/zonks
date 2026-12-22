//! Mermaid's block diagram (`block-beta`): `block.jison`, `blockDB.ts`,
//! `layout.ts`, and `blockRenderer.ts`/`renderHelpers.ts` on the shared
//! shapes (`insertNode`), edges (`insertEdge`) and painting.
pub(crate) mod db;
mod layout;
mod parser;

use crate::config::RenderConfig;
use crate::diagnostics::{At, Site};
use crate::diagrams::graph::data::{LayoutData, LayoutEdge, LayoutNode, LayoutSettings, Preset};
use crate::diagrams::graph::measure::{Measure, MeasuredNode};
use crate::diagrams::graph::placed::{P, PlacedEdge, PlacedNode, intersect_outline};
use anyhow::{Context, Result, bail, ensure};
use db::{Block, BlockDb, ROOT};
use serde_json::Value;
use std::collections::HashMap;

/// `getStylesFromArray(arr)`: text properties to the label style.
fn styles_from_array(arr: &[String]) -> (String, String) {
    let (mut style, mut label) = (String::new(), String::new());
    for element in arr {
        if element.starts_with("color:") || element.starts_with("text-align:") {
            label.push_str(element);
            label.push(';');
        } else {
            style.push_str(element);
            style.push(';');
        }
    }
    (style, label)
}

/// Whether the style `s` changes the label's text metrics.
fn font_metric(s: &str) -> bool {
    let key = s.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
    key.starts_with("font")
        || matches!(
            key.as_str(),
            "letter-spacing" | "word-spacing" | "line-height" | "white-space" | "text-transform"
        )
}

/// `getNodeFromBlock(block, db, positioned)`.
fn node_from_block(block: &Block, db: &BlockDb, positioned: bool, padding: f64, look: &Value) -> Result<LayoutNode> {
    let classes = block.classes.clone().unwrap_or_default();
    let class = if classes.is_empty() { "default".to_owned() } else { classes.join(" ") };
    let class = format!("{class} flowchart-label");
    let mut compiled: Vec<String> = classes
        .iter()
        .flat_map(|c| db.class(c).map(|d| d.styles.clone()).unwrap_or_default())
        .collect();
    // `classDef default` styles a classless block through the stylesheet's
    // `.default>*` and `.default span` rules, which the label's
    // measurement sees: its font styles measure as compiled ones.
    if classes.is_empty()
        && let Some(default) = db.class("default")
    {
        compiled.extend(default.styles.iter().filter(|s| font_metric(s)).cloned());
    }
    let (mut radius, mut shape, mut node_padding) = (0.0, "rect", None);
    match block.kind.as_str() {
        "round" => radius = 5.0,
        "composite" => {
            shape = "composite";
            node_padding = Some(0.0);
        }
        // `""`: an `undefined` type (a chained edge's head).
        "square" | "group" | "na" | "space" | "" => {}
        "diamond" => shape = "question",
        "hexagon" => shape = "hexagon",
        "block_arrow" => shape = "block_arrow",
        "odd" | "rect_left_inv_arrow" => shape = "rect_left_inv_arrow",
        "lean_right" => shape = "lean_right",
        "lean_left" => shape = "lean_left",
        "trapezoid" => shape = "trapezoid",
        "inv_trapezoid" => shape = "inv_trapezoid",
        "circle" => shape = "circle",
        "ellipse" => shape = "ellipse",
        "stadium" => shape = "stadium",
        "subroutine" => shape = "subroutine",
        "cylinder" => shape = "cylinder",
        "doublecircle" => shape = "doublecircle",
        other => bail!("block type {other} is not implemented"),
    }
    let styles = block.styles.clone().unwrap_or_default();
    let (style, label_style) = styles_from_array(&styles);
    let size = block.size.unwrap_or_default();
    let truthy = crate::config::js::number_truthy;
    Ok(LayoutNode {
        id: block.id.clone(),
        label: block.label.clone().unwrap_or_default(),
        label_type: String::new(),
        shape: shape.into(),
        rx: Some(radius),
        ry: Some(radius),
        css_classes: class,
        css_styles: Some(styles),
        css_compiled_styles: compiled,
        dom_id: Some(block.id.clone()),
        padding: Value::from(node_padding.unwrap_or(padding)),
        color_index: block.color_index,
        look: Some(look.clone()),
        preset: Some(Box::new(Preset {
            width: truthy(size.width).then_some(size.width),
            height: truthy(size.height).then_some(size.height),
            positioned,
            wrapping: if truthy(size.width) { size.width } else { f64::INFINITY },
            directions: block.directions.clone().unwrap_or_default(),
            width_in_columns: block.width_in_columns.unwrap_or(1),
            style,
            label_style,
        })),
        ..LayoutNode::default()
    })
}

/// `performOperations`: a block, then its children, depth first (on an
/// explicit stack).
fn walk(db: &BlockDb, i: usize, out: &mut Vec<usize>) {
    let mut stack: Vec<usize> = db.blocks[i].children.iter().rev().copied().collect();
    while let Some(c) = stack.pop() {
        out.push(c);
        stack.extend(db.blocks[c].children.iter().rev());
    }
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let mut db = parse(&*config.code_for(source)?, cfg)?;
    let book = fonts.book()?;
    let measure = Measure {
        config: cfg,
        fonts: book,
        icons,
        merged_svg: false,
        mentions: None,
        overrides: Default::default(),
    };
    // `block.padding` (`getConfig()?.block?.padding`), also the nodes'
    // (`getNodeFromBlock`'s `padding ?? getConfig()?.block?.padding ?? 0`).
    let (padding, node_padding) = block_padding(cfg.pointer("/block/padding"));
    let look = cfg.get("look").cloned().unwrap_or(Value::Null);
    let mut tree = vec![];
    walk(&db, ROOT, &mut tree);
    // `calculateBlockSizes`: each node inserted, its `getBBox()` kept.
    for &i in &tree {
        if db.blocks[i].kind == "group" {
            continue;
        }
        let node = node_from_block(&db.blocks[i], &db, false, node_padding, &look)?;
        let measured = measure
            .shape(&node, None)
            .with_context(|| format!("block {}", db.blocks[i].id))
            .at(Site::Stage("block measurement"))?;
        // The size goes to the block the id names (`getBlock(id)`): not
        // this one where a padded `class` id replaced it.
        let named = db.by_id[&db.blocks[i].id];
        db.blocks[named].size = Some(db::Size {
            width: measured.bbox.w,
            height: measured.bbox.h,
            x: 0.0,
            y: 0.0,
        });
    }
    layout::layout(&mut db, padding).at(Site::Stage("block layout"))?;
    let blocks = insert_blocks(&db, &tree, &measure, node_padding, &look).at(Site::Stage("block layout"))?;
    let edges = insert_edges(&db, &blocks, &measure, cfg, id).at(Site::Stage("block layout"))?;
    let data = LayoutData {
        nodes: blocks.nodes,
        edges: edges.edges,
    };
    let settings = LayoutSettings {
        diagram_type: "block".into(),
        layout_algorithm: "block".into(),
        node_spacing: Value::Null,
        rank_spacing: Value::Null,
        markers: &["point", "circle", "cross"],
        diagram_id: id.to_owned(),
    };
    // `getClasses`: the database's class definitions.
    let class_defs: Vec<crate::theme::classes::ClassDef> = db
        .classes
        .iter()
        .map(|(id, c)| crate::theme::classes::ClassDef {
            id: id.clone(),
            styles: c.styles.clone(),
            text_styles: c.text_styles.clone(),
            comma_split: true,
        })
        .collect();
    let order: Vec<usize> = (0..data.nodes.len()).collect();
    let group_labels = vec![None; data.nodes.len()];
    crate::diagrams::graph::paint::paint(&crate::diagrams::graph::paint::Painting {
        id,
        config: cfg,
        style: &crate::diagrams::graph::paint::style::Style::in_render(config, &settings.diagram_type, id, &class_defs)?,
        data: &data,
        settings: &settings,
        measured: &blocks.measured,
        group_labels: &group_labels,
        edge_labels: &edges.labels,
        terminals: &[],
        nodes: &blocks.placed,
        order: &order,
        edges: &edges.placed,
        measure: &measure,
        title: None,
        acc_title: "",
        acc_description: "",
        swimlane: None,
    })
    .map(|dom| crate::diagrams::graph::general::finish(dom, id))
    .at(Site::Stage("block painting"))
}

/// `block.padding` for the layout and for the nodes as Mermaid 13 reads it
/// (D226, D445): a value that is no finite number of 0 or more lays out at
/// the default 8, one over 1,000 at 1,000, each with a warning. Unset, the
/// layout takes 8 and the nodes 0.
fn block_padding(value: Option<&Value>) -> (f64, f64) {
    const DEFAULT: f64 = 8.0;
    const MAX: f64 = 1_000.0;
    let Some(v) = value.filter(|v| !v.is_null()) else {
        return (DEFAULT, 0.0);
    };
    let p = crate::config::number_at(Some(v), DEFAULT, Some("block.padding"));
    let p = if p < 0.0 {
        crate::config::warn_negative(p, "block.padding", "8 is used");
        DEFAULT
    } else if p > MAX {
        crate::engine::warn(
            crate::engine::WarningKind::OutOfRangeSetting,
            format!("`block.padding` is {p}, over {MAX}; {MAX} is used"),
        );
        MAX
    } else {
        p
    };
    (p, p)
}

/// The database of a block source.
fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<BlockDb<'c>> {
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let mut db = BlockDb::new(cfg);
    parser::parse(&input, &mut db).map_err(|e| crate::parse::located(e, &map))?;
    Ok(db)
}

/// [`parse_db_with`] with `source` preprocessed here (tests; a render
/// passes its own preprocessing).
#[cfg(test)]
pub(crate) fn parse_db<'c>(source: &str, cfg: &'c Value) -> Result<BlockDb<'c>> {
    let code = crate::config::preprocess_diagram(source).map_err(anyhow::Error::msg)?;
    parse_db_with(&code, cfg)
}

/// Parses the preprocessed `code` into a block database.
fn parse<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<BlockDb<'c>> {
    let text = crate::config::render_text(&code.cleaned, cfg).map_err(anyhow::Error::msg)?;
    let diagram_type = crate::config::detect_type(text).context("no diagram type")?;
    ensure!(
        diagram_type == "block",
        "diagram type {diagram_type} is not rendered by the block renderer"
    );
    let db = parse_db_with(code, cfg)?;
    Ok(db)
}

/// The positioned nodes of `insertBlocks`.
struct InsertedBlocks {
    nodes: Vec<LayoutNode>,
    measured: Vec<Option<MeasuredNode>>,
    placed: Vec<PlacedNode>,
    /// Block id to node index.
    index_of: HashMap<String, usize>,
}

/// `insertBlocks`: the positioned nodes, spaces skipped.
fn insert_blocks(db: &BlockDb, tree: &[usize], measure: &Measure<'_>, node_padding: f64, look: &Value) -> Result<InsertedBlocks> {
    let mut out = InsertedBlocks {
        nodes: vec![],
        measured: vec![],
        placed: vec![],
        index_of: HashMap::new(),
    };
    for &i in tree {
        let block = &db.blocks[i];
        // `getBlock(id).type`: the block the id names.
        let named = db.by_id[&block.id];
        if db.blocks[named].kind == "space" {
            continue;
        }
        let node = node_from_block(block, db, true, node_padding, look)?;
        let m = measure.shape(&node, None).with_context(|| format!("block {}", block.id))?;
        let size = block.size.unwrap_or_default();
        // The edges clip at the `intersect` of the block the id names:
        // one a padded `class` id replaced has none.
        if named == i {
            out.index_of.insert(block.id.clone(), out.nodes.len());
        }
        out.placed.push(PlacedNode {
            x: size.x,
            y: size.y,
            width: m.width,
            height: m.height,
            title_x: None,
            grown: (0.0, 0.0),
        });
        out.nodes.push(node);
        out.measured.push(Some(m));
    }
    Ok(out)
}

/// The edges of `insertEdges` with their placements and label boxes.
struct InsertedEdges {
    edges: Vec<LayoutEdge>,
    placed: Vec<PlacedEdge>,
    labels: Vec<Option<crate::diagrams::graph::measure::LabelBox>>,
}

/// `insertEdges`: three points between the centres, clipped by the
/// inserted nodes (`intersect`); spaces have none. The edges draw with
/// `flowchart.curve` as `insertEdge` does (jdi #693): one of the shared
/// renderer's named curves, any other value `basis`; `rounded` skips
/// `fixCorners` and rounds the corners with the default radius.
fn insert_edges(db: &BlockDb, blocks: &InsertedBlocks, measure: &Measure<'_>, cfg: &Value, id: &str) -> Result<InsertedEdges> {
    let curve = cfg
        .pointer("/flowchart/curve")
        .and_then(Value::as_str)
        .and_then(|c| crate::diagrams::graph::layout::CURVES.iter().find(|&&k| k == c).copied())
        .unwrap_or("basis");
    let mut out = InsertedEdges {
        edges: vec![],
        placed: vec![],
        labels: vec![],
    };
    for edge in &db.edges {
        let (Some(start), Some(end)) = (db.get(&edge.start), db.get(&edge.end)) else {
            continue;
        };
        let (Some(s), Some(t)) = (start.size, end.size) else {
            continue;
        };
        let original = [
            P { x: s.x, y: s.y },
            P {
                x: s.x + (t.x - s.x) / 2.0,
                y: s.y + (t.y - s.y) / 2.0,
            },
            P { x: t.x, y: t.y },
        ];
        let clip = |id: &str, point: P| -> Option<Result<P>> {
            let &k = blocks.index_of.get(id)?;
            let m = blocks.measured[k].as_ref()?;
            // A one-point arrow: Mermaid's edge would serialize the node object.
            if matches!(&m.outline, crate::diagrams::graph::measure::Outline::Polygon(p) if p.len() < 2) {
                return Some(Err(anyhow::anyhow!(
                    "edges of block arrows without a known direction are not implemented"
                )));
            }
            Some(Ok(intersect_outline(
                &m.outline,
                blocks.placed[k].x,
                blocks.placed[k].y,
                m.width,
                m.height,
                point,
            )))
        };
        let mid = original[1];
        let points = match (clip(&edge.start, mid).transpose()?, clip(&edge.end, mid).transpose()?) {
            (Some(a), Some(b)) => vec![a, mid, b],
            _ => original.to_vec(),
        };
        let line = if curve == "rounded" { points.clone() } else { fix_corners(&points) };
        let classes = format!(
            "{} {} flowchart-link LS-a1 LE-b1",
            if edge.thickness == "thick" {
                "edge-thickness-thick"
            } else {
                "edge-thickness-normal"
            },
            if edge.pattern == "dotted" {
                "edge-pattern-dotted"
            } else {
                "edge-pattern-solid"
            }
        );
        let layout_edge = LayoutEdge {
            id: format!("{id}-{}", edge.id),
            label_data_id: Some(edge.id.clone()),
            start: edge.start.clone(),
            end: edge.end.clone(),
            label: edge.label.clone(),
            thickness: Some(edge.thickness.clone()),
            pattern: Some(edge.pattern.clone()),
            classes,
            arrow_type_start: edge.arrow_type_start.clone(),
            arrow_type_end: edge.arrow_type_end.clone(),
            // Mermaid passes `[edge.style]` with `style` undefined; the
            // intent is no style (the painter writes `style=";"`).
            style: vec![],
            ..LayoutEdge::default()
        };
        let label = if edge.label.is_empty() {
            None
        } else {
            measure.edge_label_box(&layout_edge)?
        };
        out.labels.push(label);
        out.placed.push(PlacedEdge {
            points: line,
            x: Some(mid.x),
            y: Some(mid.y),
            curve,
            radius: 5.0,
            data_points: Some(points),
            terminal_centers: vec![],
        });
        out.edges.push(layout_edge);
    }
    Ok(out)
}

/// `fixCorners(lineData)`.
pub(crate) fn fix_corners(line: &[P]) -> Vec<P> {
    let mut corners = vec![];
    for i in 1..line.len().saturating_sub(1) {
        let (prev, curr, next) = (line[i - 1], line[i], line[i + 1]);
        if (prev.x == curr.x && curr.y == next.y && (curr.x - next.x).abs() > 5.0 && (curr.y - prev.y).abs() > 5.0)
            || (prev.y == curr.y && curr.x == next.x && (curr.x - prev.x).abs() > 5.0 && (curr.y - next.y).abs() > 5.0)
        {
            corners.push(i);
        }
    }
    // `findAdjacentPoint(pointA, pointB, distance)`.
    let adjacent = |a: P, b: P, distance: f64| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let ratio = distance / (dx * dx + dy * dy).sqrt();
        P {
            x: b.x - ratio * dx,
            y: b.y - ratio * dy,
        }
    };
    let mut out = vec![];
    for i in 0..line.len() {
        if !corners.contains(&i) {
            out.push(line[i]);
            continue;
        }
        let (prev, next, corner) = (line[i - 1], line[i + 1], line[i]);
        let new_prev = adjacent(prev, corner, 5.0);
        let new_next = adjacent(next, corner, 5.0);
        let x_diff = new_next.x - new_prev.x;
        let y_diff = new_next.y - new_prev.y;
        out.push(new_prev);
        let a = 2f64.sqrt() * 2.0;
        let mut new_corner = corner;
        if (next.x - prev.x).abs() > 10.0 && (next.y - prev.y).abs() >= 10.0 {
            let r = 5.0;
            new_corner = if corner.x == new_prev.x {
                P {
                    x: if x_diff < 0.0 { new_prev.x - r + a } else { new_prev.x + r - a },
                    y: if y_diff < 0.0 { new_prev.y - a } else { new_prev.y + a },
                }
            } else {
                P {
                    x: if x_diff < 0.0 { new_prev.x - a } else { new_prev.x + a },
                    y: if y_diff < 0.0 { new_prev.y - r + a } else { new_prev.y + r - a },
                }
            };
        }
        out.push(new_corner);
        out.push(new_next);
    }
    out
}
