//! Mermaid's Sankey diagram (`diagrams/sankey`): the CSV grammar into
//! `sankeyDB` (`parser.rs`), laid out by d3-sankey 0.12.3 and drawn as
//! `sankeyRenderer.ts` does.
mod draw;
mod layout;
pub(crate) mod parser;

use crate::output::dom::bbox::Boxes;
use crate::output::dom::{Dom, num};
use crate::svg::Bounds as Rect;
use anyhow::{Context, Result, bail, ensure};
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

fn number(conf: &Value, key: &str, default: f64) -> Result<f64> {
    match conf.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n.as_f64().context("number"),
        Some(other) => bail!("non-numeric sankey.{key} {other} is not implemented"),
    }
}

fn string(conf: &Value, key: &str, default: &str) -> Result<String> {
    match conf.get(key) {
        None | Some(Value::Null) => Ok(default.to_owned()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(other) => bail!("non-string sankey.{key} {other} is not implemented"),
    }
}

/// The layout graph of the parsed database.
fn graph(db: parser::Db) -> Result<(Vec<Node>, Vec<Link>)> {
    let nodes: Vec<Node> = db
        .nodes
        .into_iter()
        .map(|n| Node {
            id: n.id,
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
        let width = number(sc, "width", 600.0)?;
        // `conf?.height ?? defaultSankeyConfig.width`.
        let height = number(sc, "height", 600.0)?;
        let use_max_width = sc.get("useMaxWidth").is_some_and(crate::config::js::truthy);
        let align = match string(sc, "nodeAlignment", "justify")?.as_str() {
            "left" => Align::Left,
            "right" => Align::Right,
            "center" => Align::Center,
            "justify" => Align::Justify,
            other => bail!("unsupported sankey.nodeAlignment {other:?}"),
        };
        let prefix = string(sc, "prefix", "")?;
        let suffix = string(sc, "suffix", "")?;
        let show_values = sc.get("showValues").is_none_or(crate::config::js::truthy);
        let node_width = number(sc, "nodeWidth", 10.0)?;
        let node_padding = number(sc, "nodePadding", 12.0)?;
        let outlined = match sc.get("labelStyle") {
            None | Some(Value::Null) => false,
            Some(Value::String(s)) => s == "outlined",
            Some(other) => bail!("unsupported sankey.labelStyle {other}"),
        };
        let node_colors = match sc.get("nodeColors") {
            None | Some(Value::Null) => serde_json::Map::new(),
            Some(Value::Object(o)) => o.clone(),
            Some(other) => bail!("unsupported sankey.nodeColors {other}"),
        };
        let link_color = string(sc, "linkColor", "gradient")?;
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

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let (nodes, links) = graph(db)?;
    let conf = Conf::new(&cfg["sankey"])?;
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
    sankey.run()?;
    let Sankey { nodes, links, .. } = sankey;
    // `findCentralNodeLayer`.
    let (mut max_value, mut central) = (0.0, 0usize);
    for n in &nodes {
        if n.value > max_value {
            max_value = n.value;
            central = n.layer;
        }
    }
    let mut d = Draw {
        dom: crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?,
        boxes: Boxes::default(),
        conf: &conf,
        colors: Colors {
            node_colors: &conf.node_colors,
            domain: vec![],
            theme: crate::theme::native_variables(cfg),
        },
        id,
        uid: 0,
    };
    let root = Dom::ROOT;
    draw_nodes(&mut d, &nodes)?;
    draw_labels(&mut d, &nodes, central, cfg, fonts)?;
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

    // The grammar has no accessibility statements.
    d.dom.attr(root, "role", "graphics-document document");
    d.dom.attr(root, "aria-roledescription", "sankey");
    Ok(crate::diagrams::document::finish(&d.dom, root))
}
