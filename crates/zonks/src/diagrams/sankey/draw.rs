//! `sankeyRenderer.ts`: the nodes, their labels and the links.

use super::{Conf, Link, Node, Rect};
use crate::output::dom::bbox::Boxes;
use crate::output::dom::{Dom, num};
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// d3's `schemeTableau10`.
const TABLEAU10: [&str; 10] = [
    "#4e79a7", "#f28e2c", "#e15759", "#76b7b2", "#59a14f", "#edc949", "#af7aa1", "#ff9da7", "#9c755f", "#bab0ab",
];

/// `nodeColors[id] ?? scaleOrdinal(schemeTableau10)(id)`.
pub(super) struct Colors<'a> {
    pub(super) node_colors: &'a serde_json::Map<String, Value>,
    pub(super) domain: Vec<String>,
    pub(super) theme: Option<&'a Value>,
}

impl Colors<'_> {
    fn get(&mut self, id: &str) -> Result<String> {
        // A colour that is not text takes the palette's.
        if let Some(c) = self.node_colors.get(id).and_then(Value::as_str) {
            return Ok(c.to_owned());
        }
        let i = match self.domain.iter().position(|d| d == id) {
            Some(i) => i,
            None => {
                self.domain.push(id.to_owned());
                self.domain.len() - 1
            }
        };
        if let Some(theme) = self.theme {
            let key = format!("cScale{}", i % 12);
            return Ok(theme[&key].as_str().with_context(|| format!("themeVariables.{key}"))?.to_owned());
        }
        Ok(TABLEAU10[i % TABLEAU10.len()].to_owned())
    }
}

impl Draw<'_> {
    /// The next element id: the diagram's id, `kind` and a per-render
    /// counter (Mermaid's `Uid` counts across the page's renders).
    fn next_id(&mut self, kind: &str) -> String {
        self.uid += 1;
        format!("{}-{kind}-{}", self.id, self.uid)
    }
}

/// The drawing state.
pub(super) struct Draw<'a> {
    pub(super) dom: Dom,
    pub(super) boxes: Boxes,
    pub(super) conf: &'a Conf,
    pub(super) colors: Colors<'a>,
    /// The diagram's id, which prefixes the element ids.
    pub(super) id: &'a str,
    /// The element ids generated so far.
    pub(super) uid: usize,
    /// The paint of each element kind.
    pub(super) theme: &'a super::paint::Theme,
}

/// The node rectangles.
pub(super) fn draw_nodes(d: &mut Draw, nodes: &[Node]) -> Result<()> {
    let group = d.dom.append(Dom::ROOT, "g");
    d.dom.attr(group, "class", "nodes");
    for n in nodes {
        let g = d.dom.append(group, "g");
        d.dom.attr(g, "class", "node");
        // Nothing refers to a node: its id is a `data-id`, without the
        // diagram's id.
        let node_id = d.next_id("node");
        let short = node_id.strip_prefix(d.id).and_then(|s| s.strip_prefix('-')).unwrap_or(&node_id);
        crate::output::paint::data_id(&mut d.dom, g, short);
        d.dom.attr(g, "transform", format!("translate({},{})", num(n.x0), num(n.y0)));
        d.dom.attr_num(g, "x", n.x0);
        d.dom.attr_num(g, "y", n.y0);
        d.boxes.translate(g, n.x0, n.y0);
        let r = d.dom.append(g, "rect");
        let (h, w) = (n.y1 - n.y0, n.x1 - n.x0);
        // Blink draws (and bounds) no rectangle with a negative side.
        ensure!(h >= 0.0 && w >= 0.0, "Sankey nodes with a negative width or height are not implemented");
        d.dom.attr_num(r, "height", h);
        d.dom.attr_num(r, "width", w);
        d.dom.attr(r, "fill", d.colors.get(&n.id)?);
        d.theme.node_rect(&mut d.dom, r);
        d.boxes.leaf(r, Rect { x: 0.0, y: 0.0, w, h });
    }
    Ok(())
}

/// A node's label text: its name, and its value when values are shown (the
/// newline collapses to a space in SVG text).
fn label_text(conf: &Conf, n: &Node) -> String {
    if conf.show_values {
        format!(
            "{}\n{}{}{}",
            n.label,
            conf.prefix,
            num(zonks_num::math::round(n.value * 100.0) / 100.0),
            conf.suffix
        )
    } else {
        n.label.to_string()
    }
}

/// A node's label position: its `x` (6 px beside the node) and anchor.
pub(super) fn label_position(conf: &Conf, n: &Node, central: usize) -> (f64, &'static str) {
    if conf.outlined {
        if n.layer < central { (n.x0 - 6.0, "end") } else { (n.x1 + 6.0, "start") }
    } else if n.x0 < conf.width / 2.0 {
        (n.x1 + 6.0, "start")
    } else {
        (n.x0 - 6.0, "end")
    }
}

/// The labels' font: 14 px in the theme's family.
pub(super) fn label_font(cfg: &Value, book: &crate::text::fonts::FontBook) -> Result<crate::text::fonts::Font> {
    let family = cfg["themeVariables"]["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    book.font_or_standard(family, 400, false, 14.0)
}

/// The measured line of a label (`None` when it is empty).
fn label_edges(book: &crate::text::fonts::FontBook, font: crate::text::fonts::Font, text: &str) -> Result<Option<crate::text::measure::LineEdges>> {
    let collapsed = crate::text::measure::svg_collapse(&[text.to_owned()])?;
    let line = collapsed.first().map(|(_, s)| s.as_str()).unwrap_or("");
    crate::text::measure::svg_line_edges(book, font, line, 0.0)
}

/// A node's label with markup, formulas or icons in its name (the value
/// stays text), or `None` when it has none.
fn inline_label(
    conf: &Conf,
    n: &Node,
    cfg: &Value,
    book: &crate::text::fonts::FontBook,
    icons: &crate::engine::IconPacks,
) -> Result<Option<crate::output::svg_text::TextLabel>> {
    use crate::text::inline;
    let family = || cfg["themeVariables"]["fontFamily"].as_str().context("themeVariables.fontFamily");
    if n.label.is_rich() {
        let font = inline::LabelFont::new(family()?, 14.0);
        // The value follows the name.
        let value = label_text(conf, n)[n.label.len()..].replace('\n', " ");
        return crate::diagrams::label::label(book, icons, font, &n.label.suffixed(&value), Default::default());
    }
    if !inline::has_boxes(&n.label) {
        return Ok(None);
    }
    let text = label_text(conf, n).replace('\n', " ");
    // A value (its prefix and suffix) that would read as a box itself
    // keeps the label text.
    if inline::has_boxes(&text[n.label.len()..])
        || crate::math::row::split(&text).map(|(_, f)| f.len()) != crate::math::row::split(&n.label).map(|(_, f)| f.len())
    {
        return Ok(None);
    }
    inline::label(book, icons, inline::LabelFont::new(family()?, 14.0), &[&text], inline::Lines::default())
}

/// The measured width of each node's label.
pub(super) fn label_widths(
    conf: &Conf,
    nodes: &[Node],
    cfg: &Value,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<Vec<f64>> {
    let book = fonts.book()?;
    let font = label_font(cfg, book)?;
    nodes
        .iter()
        .map(|n| match inline_label(conf, n, cfg, book, icons)? {
            Some(label) => Ok(label.width),
            None => Ok(label_edges(book, font, &label_text(conf, n))?.map_or(0.0, |e| e.width)),
        })
        .collect()
}

/// The node labels (with their values), twice for the outlined style.
pub(super) fn draw_labels(
    d: &mut Draw,
    nodes: &[Node],
    central: usize,
    cfg: &Value,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<()> {
    let conf = d.conf;
    let labels = d.dom.append(Dom::ROOT, "g");
    d.dom.attr(labels, "class", "node-labels");
    d.dom.attr(labels, "font-size", "14");
    d.theme.node_labels(&mut d.dom, labels);
    let book = fonts.book()?;
    let font = label_font(cfg, book)?;
    let classes: &[Option<&str>] = if conf.outlined {
        &[Some("sankey-label-bg"), Some("sankey-label-fg")]
    } else {
        &[None]
    };
    let inline_labels = nodes
        .iter()
        .map(|n| inline_label(conf, n, cfg, book, icons))
        .collect::<Result<Vec<_>>>()?;
    for class in classes {
        for (n, inline_label) in nodes.iter().zip(&inline_labels) {
            if let Some(label) = inline_label {
                // The outline (`sankey-label-bg`) is the text's stroke,
                // which the label's runs do not take: the label is drawn
                // once, in the foreground's colour.
                if *class == Some("sankey-label-bg") {
                    continue;
                }
                use crate::text::inline;
                let (x, anchor) = label_position(conf, n, central);
                let y = (n.y1 + n.y0) / 2.0;
                let at = inline::Placed {
                    x,
                    y,
                    anchor: inline::Anchor::of(anchor),
                    // `dy: 0.35em` centres a line on the node's middle;
                    // with values the line's baseline is the middle.
                    baseline: if conf.show_values {
                        inline::Baseline::Alphabetic
                    } else {
                        inline::Baseline::Middle
                    },
                    class: class.unwrap_or_default(),
                    text_class: "",
                    color: if conf.outlined {
                        cfg["themeVariables"]["textColor"].as_str()
                    } else {
                        None
                    },
                    transform: None,
                };
                let g = inline::append(&mut d.dom, labels, label, &at)?;
                d.theme.label(&mut d.dom, g, *class);
                d.boxes.leaf(g, at.bounds(label));
                continue;
            }
            let t = d.dom.append(labels, "text");
            if let Some(c) = class {
                d.dom.attr(t, "class", *c);
            }
            let (x, anchor) = label_position(conf, n, central);
            let y = (n.y1 + n.y0) / 2.0;
            d.dom.attr_num(t, "x", x);
            d.dom.attr_num(t, "y", y);
            d.dom.attr(t, "dy", if conf.show_values { "0em" } else { "0.35em" });
            d.dom.attr(t, "text-anchor", anchor);
            let text = label_text(conf, n);
            d.dom.text(t, &text);
            d.theme.label(&mut d.dom, t, *class);
            if let Some(e) = label_edges(book, font, &text)? {
                let dy = if conf.show_values { 0.0 } else { 0.35_f64 * 14.0 };
                d.boxes.leaf(t, e.bounds(x, y + dy, anchor));
            }
        }
    }
    Ok(())
}

/// The links: gradients or colours, `sankeyLinkHorizontal` paths.
pub(super) fn draw_links(d: &mut Draw, nodes: &[Node], links: &[Link]) -> Result<()> {
    let conf = d.conf;
    let links_g = d.dom.append(Dom::ROOT, "g");
    d.dom.attr(links_g, "class", "links");
    d.dom.attr(links_g, "fill", "none");
    d.dom.attr(links_g, "stroke-opacity", "0.5");
    for l in links {
        let (s, t) = (&nodes[l.source], &nodes[l.target]);
        let g = d.dom.append(links_g, "g");
        d.dom.attr(g, "class", "link");
        let blend = if d.colors.theme.is_some() { "normal" } else { "multiply" };
        d.dom.style(g, "mix-blend-mode", Some(blend))?;
        d.theme.link(&mut d.dom, g);
        let stroke = match conf.link_color.as_str() {
            "gradient" => {
                let gid = d.next_id("linearGradient");
                let lg = d.dom.append(g, "linearGradient");
                d.dom.attr(lg, "id", gid.as_str());
                d.dom.attr(lg, "gradientUnits", "userSpaceOnUse");
                d.dom.attr_num(lg, "x1", s.x1);
                d.dom.attr_num(lg, "x2", t.x0);
                for (offset, node) in [("0%", s), ("100%", t)] {
                    let stop = d.dom.append(lg, "stop");
                    d.dom.attr(stop, "offset", offset);
                    d.dom.attr(stop, "stop-color", d.colors.get(&node.id)?);
                }
                format!("url(#{gid})")
            }
            "source" => d.colors.get(&s.id)?,
            "target" => d.colors.get(&t.id)?,
            other => other.to_owned(),
        };
        // `sankeyLinkHorizontal()`: d3-shape 1's `linkHorizontal` on d3-path 1.
        let (x0, y0, x1, y1) = (s.x1, l.y0, t.x0, l.y1);
        let xm = (x0 + x1) / 2.0;
        let path = format!(
            "M{},{}C{},{},{},{},{},{}",
            num(x0),
            num(y0),
            num(xm),
            num(y0),
            num(xm),
            num(y1),
            num(x1),
            num(y1)
        );
        let p = d.dom.append(g, "path");
        d.dom.attr(p, "d", path.as_str());
        d.dom.attr(p, "stroke", stroke);
        d.dom.attr_num(p, "stroke-width", l.width.max(1.0));
        d.boxes.leaf(p, crate::svg::path::path(&path)?);
    }
    Ok(())
}
