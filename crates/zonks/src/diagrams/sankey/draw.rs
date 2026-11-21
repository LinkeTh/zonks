//! `sankeyRenderer.ts`: the nodes, their labels and the links.

use super::{Conf, Link, Node, Rect};
use crate::output::dom::bbox::Boxes;
use crate::output::dom::{Dom, num};
use anyhow::{Context, Result, bail, ensure};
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
        if let Some(c) = self.node_colors.get(id).filter(|c| !c.is_null()) {
            return match c {
                Value::String(s) => Ok(s.clone()),
                other => bail!("unsupported sankey.nodeColors value {other}"),
            };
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
}

/// The node rectangles.
pub(super) fn draw_nodes(d: &mut Draw, nodes: &[Node]) -> Result<()> {
    let group = d.dom.append(Dom::ROOT, "g");
    d.dom.attr(group, "class", "nodes");
    for n in nodes {
        let g = d.dom.append(group, "g");
        d.dom.attr(g, "class", "node");
        let node_id = d.next_id("node");
        d.dom.attr(g, "id", node_id);
        d.dom.attr(g, "transform", format!("translate({},{})", num(n.x0), num(n.y0)));
        d.dom.attr(g, "x", num(n.x0));
        d.dom.attr(g, "y", num(n.y0));
        d.boxes.translate(g, n.x0, n.y0);
        let r = d.dom.append(g, "rect");
        let (h, w) = (n.y1 - n.y0, n.x1 - n.x0);
        // Blink draws (and bounds) no rectangle with a negative side.
        ensure!(h >= 0.0 && w >= 0.0, "Sankey nodes with a negative width or height are not implemented");
        d.dom.attr(r, "height", num(h));
        d.dom.attr(r, "width", num(w));
        d.dom.attr(r, "fill", d.colors.get(&n.id)?);
        d.boxes.leaf(r, Rect { x: 0.0, y: 0.0, w, h });
    }
    Ok(())
}

/// The node labels (with their values), twice for the outlined style.
pub(super) fn draw_labels(d: &mut Draw, nodes: &[Node], central: usize, cfg: &Value, fonts: &crate::fonts::RenderFonts) -> Result<()> {
    let conf = d.conf;
    let label_text = |n: &Node| {
        if conf.show_values {
            format!(
                "{}\n{}{}{}",
                n.id,
                conf.prefix,
                num(zonks_num::math::round(n.value * 100.0) / 100.0),
                conf.suffix
            )
        } else {
            n.id.clone()
        }
    };
    let position = |n: &Node| -> (f64, &'static str) {
        if conf.outlined {
            if n.layer < central { (n.x0 - 6.0, "end") } else { (n.x1 + 6.0, "start") }
        } else if n.x0 < conf.width / 2.0 {
            (n.x1 + 6.0, "start")
        } else {
            (n.x0 - 6.0, "end")
        }
    };
    let labels = d.dom.append(Dom::ROOT, "g");
    d.dom.attr(labels, "class", "node-labels");
    d.dom.attr(labels, "font-size", "14");
    let tv = &cfg["themeVariables"];
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let book = fonts.book()?;
    let font = book.font_or_standard(family, 400, false, 14.0)?;
    let classes: &[Option<&str>] = if conf.outlined {
        &[Some("sankey-label-bg"), Some("sankey-label-fg")]
    } else {
        &[None]
    };
    for class in classes {
        for n in nodes {
            let t = d.dom.append(labels, "text");
            if let Some(c) = class {
                d.dom.attr(t, "class", *c);
            }
            let (x, anchor) = position(n);
            let y = (n.y1 + n.y0) / 2.0;
            d.dom.attr(t, "x", num(x));
            d.dom.attr(t, "y", num(y));
            d.dom.attr(t, "dy", if conf.show_values { "0em" } else { "0.35em" });
            d.dom.attr(t, "text-anchor", anchor);
            let text = label_text(n);
            d.dom.text(t, &text);
            let collapsed = crate::text::measure::svg_collapse(std::slice::from_ref(&text))?;
            let line = collapsed.first().map(|(_, s)| s.as_str()).unwrap_or("");
            if let Some(e) = crate::text::measure::svg_line_edges(book, font, line, 0.0)? {
                let dy = if conf.show_values { 0.0 } else { 0.35_f64 * 14.0 };
                let base = y + dy;
                let (top, bottom) = (base + e.top, base + e.bottom);
                d.boxes.leaf(
                    t,
                    Rect {
                        x: x + e.left(anchor),
                        y: top,
                        w: e.width,
                        h: bottom - top,
                    },
                );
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
        let stroke = match conf.link_color.as_str() {
            "gradient" => {
                let gid = d.next_id("linearGradient");
                let lg = d.dom.append(g, "linearGradient");
                d.dom.attr(lg, "id", gid.as_str());
                d.dom.attr(lg, "gradientUnits", "userSpaceOnUse");
                d.dom.attr(lg, "x1", num(s.x1));
                d.dom.attr(lg, "x2", num(t.x0));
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
        d.dom.attr(p, "stroke-width", num(l.width.max(1.0)));
        d.boxes.leaf(p, crate::svg::path::path(&path)?);
    }
    Ok(())
}
