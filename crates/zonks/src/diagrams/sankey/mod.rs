//! Mermaid's Sankey diagram (`diagrams/sankey`): the CSV grammar into
//! `sankeyDB` (`parser.rs`), laid out by d3-sankey 0.12.3 and drawn as
//! `sankeyRenderer.ts` does.
mod draw;
mod layout;
mod paint;
pub(crate) mod parser;

use crate::config::zonks_defaults::{SANKEY_LABEL_OFFSET, sankey_height, sankey_node_padding, sankey_width};
use crate::output::dom::bbox::Boxes;
use crate::output::dom::{Dom, num};
use crate::svg::Bounds as Rect;
use anyhow::{Context, Result, ensure};
use draw::{Colors, Draw, draw_labels, draw_links, draw_nodes};
use layout::Sankey;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Right,
    Center,
    Justify,
}

struct Node {
    id: String,
    label: crate::diagrams::label::LabelText,
    source_links: Vec<usize>,
    target_links: Vec<usize>,
    value: f64,
    depth: usize,
    height: usize,
    layer: usize,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

struct Link {
    source: usize,
    target: usize,
    value: f64,
    width: f64,
    y0: f64,
    y1: f64,
}

/// d3-array's `sum`: `+value` skipping 0 and NaN.
fn sum(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().filter(|v| *v != 0.0 && !v.is_nan()).sum()
}

/// `sankey.<key>` as a number; another type is the default.
fn number(conf: &Value, key: &str, default: f64) -> f64 {
    crate::config::number_or(conf.get(key), default)
}

/// `sankey.<key>` as text; another type is the default.
fn string(conf: &Value, key: &str, default: &str) -> String {
    conf.get(key).and_then(Value::as_str).unwrap_or(default).to_owned()
}

/// The layout graph of the parsed database.
fn graph(db: parser::Db) -> Result<(Vec<Node>, Vec<Link>)> {
    let nodes: Vec<Node> = db
        .nodes
        .into_iter()
        .map(|n| Node {
            id: n.id,
            label: n.label,
            source_links: vec![],
            target_links: vec![],
            value: 0.0,
            depth: 0,
            height: 0,
            layer: 0,
            x0: 0.0,
            x1: 0.0,
            y0: 0.0,
            y1: 0.0,
        })
        .collect();
    let ids: std::collections::HashMap<_, _> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let index = |id: &str| ids.get(id).copied().with_context(|| format!("Sankey node {id:?}"));
    let mut links = Vec::with_capacity(db.links.len());
    for l in db.links {
        ensure!(
            l.value.is_finite(),
            "non-numeric Sankey value of {} -> {} is not implemented",
            l.source,
            l.target
        );
        links.push(Link {
            source: index(&l.source)?,
            target: index(&l.target)?,
            value: l.value,
            width: 0.0,
            y0: 0.0,
            y1: 0.0,
        });
    }
    Ok((nodes, links))
}

/// The `sankey` options.
struct Conf {
    width: f64,
    height: f64,
    use_max_width: bool,
    align: Align,
    prefix: String,
    suffix: String,
    show_values: bool,
    node_width: f64,
    node_padding: f64,
    outlined: bool,
    node_colors: serde_json::Map<String, Value>,
    link_color: String,
}

impl Conf {
    fn new(sc: &Value) -> Result<Self> {
        let width = number(sc, "width", 600.0);
        // `conf?.height ?? defaultSankeyConfig.width`.
        let height = number(sc, "height", 600.0);
        let use_max_width = sc.get("useMaxWidth").is_some_and(crate::config::js::truthy);
        let align = match string(sc, "nodeAlignment", "justify").as_str() {
            "left" => Align::Left,
            "right" => Align::Right,
            "center" => Align::Center,
            _ => Align::Justify,
        };
        let prefix = string(sc, "prefix", "");
        let suffix = string(sc, "suffix", "");
        let show_values = sc.get("showValues").is_none_or(crate::config::js::truthy);
        let node_width = number(sc, "nodeWidth", 10.0);
        let node_padding = number(sc, "nodePadding", 12.0);
        let outlined = sc.get("labelStyle").and_then(Value::as_str) == Some("outlined");
        let node_colors = sc.get("nodeColors").and_then(Value::as_object).cloned().unwrap_or_default();
        let link_color = string(sc, "linkColor", "gradient");
        Ok(Self {
            width,
            height,
            use_max_width,
            align,
            prefix,
            suffix,
            show_values,
            node_width,
            node_padding,
            outlined,
            node_colors,
            link_color,
        })
    }
}

/// Widens the layout so that each inner column gap holds its labels
/// ([`crate::config::zonks_defaults::sankey_width`]). d3-sankey places
/// columns `(width − nodeWidth) / (columns − 1)` apart and lays out the
/// breadths by layer alone, so a wider layout only moves the nodes along x.
fn widen(conf: &mut Conf, nodes: &mut [Node], widths: &[f64], central: usize) {
    let columns = nodes.iter().map(|n| n.layer).max().map_or(0, |l| l + 1);
    if columns < 2 {
        return;
    }
    // Per gap between column `g` and `g + 1`: the widest label reaching
    // into it from either side.
    let (mut from_left, mut from_right) = (vec![0.0_f64; columns - 1], vec![0.0_f64; columns - 1]);
    for (n, &w) in nodes.iter().zip(widths) {
        let demand = w + 2.0 * SANKEY_LABEL_OFFSET;
        match draw::label_position(conf, n, central).1 {
            "start" if n.layer + 1 < columns => from_left[n.layer] = from_left[n.layer].max(demand),
            "end" if n.layer > 0 => from_right[n.layer - 1] = from_right[n.layer - 1].max(demand),
            _ => {}
        }
    }
    let gap = from_left.iter().zip(&from_right).map(|(l, r)| l + r).fold(0.0, f64::max);
    let needed = gap * (columns - 1) as f64 + columns as f64 * conf.node_width;
    let width = sankey_width(conf.width, needed);
    if width == conf.width {
        return;
    }
    let kx = (width - conf.node_width) / (columns - 1) as f64;
    for n in nodes.iter_mut() {
        n.x0 = n.layer as f64 * kx;
        n.x1 = n.x0 + conf.node_width;
    }
    conf.width = width;
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let title = db.common.title.one_line();
    let (nodes, links) = graph(db)?;
    let mut conf = Conf::new(&cfg["sankey"])?;
    let pad = conf.node_padding + if conf.show_values { 15.0 } else { 0.0 };
    let mut sankey = Sankey {
        nodes,
        links,
        x0: 0.0,
        y0: 0.0,
        x1: conf.width,
        y1: conf.height,
        dx: conf.node_width,
        dy: pad,
        py: pad,
        align: conf.align,
    };
    let columns = sankey.columns()?;
    // Neighbouring labels keep a line apart where the user set no padding.
    if !conf.show_values && !config.explicit().contains("sankey.nodePadding") {
        let book = fonts.book()?;
        let line = crate::text::measure::normal_line_spacing(book, draw::label_font(cfg, book)?)?;
        let padding = sankey_node_padding(conf.node_padding, line);
        let longest = columns.iter().map(Vec::len).max().unwrap_or(0);
        if padding > conf.node_padding && longest > 1 && !config.explicit().contains("sankey.height") {
            sankey.y1 = sankey_height(conf.height, conf.height + (longest - 1) as f64 * (padding - conf.node_padding));
        }
        (sankey.dy, sankey.py) = (padding, padding);
    }
    sankey.finish(columns)?;
    let Sankey { mut nodes, links, .. } = sankey;
    // `findCentralNodeLayer`.
    let (mut max_value, mut central) = (0.0, 0usize);
    for n in &nodes {
        if n.value > max_value {
            max_value = n.value;
            central = n.layer;
        }
    }
    if !config.explicit().contains("sankey.width") {
        let widths = draw::label_widths(&conf, &nodes, cfg, fonts, icons)?;
        widen(&mut conf, &mut nodes, &widths, central);
    }
    let theme = paint::Theme::new(cfg)?;
    let mut d = Draw {
        dom: crate::diagrams::document::painted_root(id)?,
        boxes: Boxes::default(),
        conf: &conf,
        colors: Colors {
            node_colors: &conf.node_colors,
            domain: vec![],
            theme: crate::theme::native_variables(cfg),
        },
        id,
        uid: 0,
        theme: &theme,
    };
    let root = Dom::ROOT;
    draw_nodes(&mut d, &nodes)?;
    draw_labels(&mut d, &nodes, central, cfg, fonts, icons)?;
    draw_links(&mut d, &nodes, &links)?;

    // `setupGraphViewbox(undefined, svg, 0, useMaxWidth)`.
    let b = d.boxes.of(&d.dom, root).unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    });
    let (bx, by, bw, bh) = (b.x, b.y, b.w, b.h);
    crate::diagrams::document::configure_size(&mut d.dom, root, conf.use_max_width, bw, bh);
    d.dom.attr(root, "viewBox", format!("{} {} {} {}", num(bx), num(by), num(bw), num(bh)));

    // The grammar has no accessibility statements: the front matter title,
    // which is not drawn, names the drawing (Mermaid 13).
    crate::diagrams::document::mermaid13_root(
        &mut d.dom,
        root,
        cfg,
        (id, "mermaid mermaid-sankey", "sankey"),
        &title,
        "",
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(d.dom.document(root, true))
}
