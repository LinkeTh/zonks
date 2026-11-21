//! Mermaid's Ishikawa (fishbone) diagram: its grammar (`parser.rs`),
//! `ishikawaDb.ts` and `ishikawaRenderer.ts`.
mod parser;

use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds as Rect;
use crate::svg::path::union;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;
use zonks_num::math as jsmath;

const SPINE_BASE_LENGTH: f64 = 250.0;
const BONE_STUB: f64 = 30.0;
const BONE_BASE: f64 = 60.0;
const BONE_PER_CHILD: f64 = 5.0;

/// An `IshikawaNode`.
#[derive(Clone, Debug, Default)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Node {
    text: String,
    children: Vec<Node>,
}

/// `IshikawaDB`.
#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
    #[cfg_attr(test, serde(skip))]
    config: Value,
    /// The effect's label is the diagram title (not drawn).
    #[cfg_attr(test, serde(flatten))]
    common: crate::parse::common::CommonDb,
    root: Option<Node>,
    /// The path of open nodes (indices from the root) and their levels.
    #[cfg_attr(test, serde(skip))]
    stack: Vec<(f64, Vec<usize>)>,
    #[cfg_attr(test, serde(skip))]
    base_level: Option<f64>,
}

impl Db {
    pub(crate) fn new(config: Value) -> Self {
        Self {
            config,
            common: Default::default(),
            root: None,
            stack: vec![],
            base_level: None,
        }
    }

    fn node_mut(&mut self, path: &[usize]) -> &mut Node {
        let mut n = self.root.as_mut().expect("root");
        for &i in path {
            n = &mut n.children[i];
        }
        n
    }

    /// `addNode(rawLevel, text)`.
    pub(super) fn add_node(&mut self, raw_level: f64, text: &str) -> Result<(), String> {
        let label = crate::text::sanitize::sanitize_text(text, &self.config)?;
        if self.root.is_none() {
            self.root = Some(Node {
                text: label.clone(),
                children: vec![],
            });
            // `setDiagramTitle(label)`: not drawn.
            self.common.title = crate::text::sanitize::sanitize_text(&label, &self.config)?;
            self.stack = vec![(0.0, vec![])];
            return Ok(());
        }
        let base = *self.base_level.get_or_insert(raw_level);
        let mut level = raw_level - base + 1.0;
        if level <= 0.0 {
            level = 1.0;
        }
        while self.stack.len() > 1 && self.stack.last().is_some_and(|(l, _)| *l >= level) {
            self.stack.pop();
        }
        let parent = self.stack.last().expect("root entry").1.clone();
        let p = self.node_mut(&parent);
        p.children.push(Node {
            text: label,
            children: vec![],
        });
        let mut path = parent;
        path.push(p.children.len() - 1);
        self.stack.push((level, path));
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// Text measurement: `getBBox()` of a `<text>` whose lines are `<tspan>`s.
struct Texts<'a> {
    book: &'a FontBook<'a>,
    family: String,
}

/// How a label is set: its class, the `text-anchor` attribute it carries,
/// the class's CSS `text-anchor` and `dominant-baseline` (which win in the
/// stylesheet and place the box), and its font.
struct TextStyle<'a> {
    class: &'a str,
    anchor: &'a str,
    css_anchor: &'a str,
    baseline: &'a str,
    size: f64,
    weight: u16,
}

impl Texts<'_> {
    /// The box of `lines` at `(x, y)` (`drawMultilineText`'s positions),
    /// as `style`'s CSS anchor, baseline and font place them.
    fn bbox(&self, lines: &[String], (x, y): (f64, f64), lh: f64, style: &TextStyle) -> Result<Option<Rect>> {
        let font = self.book.font_or_standard(&self.family, style.weight, false, style.size)?;
        let shift = crate::text::measure::dominant_baseline_shift(self.book, font, style.baseline)?;
        let mut out: Option<Rect> = None;
        for (i, line) in lines.iter().enumerate() {
            ensure!(
                !line.contains(['\t', '\r']) && !line.contains("  "),
                "Ishikawa labels with collapsible white space are not implemented"
            );
            let Some(e) = crate::text::measure::svg_line_edges(self.book, font, line, shift)? else {
                continue;
            };
            // Each line's `y` accumulates the `dy`s.
            let line_y = (0..i).fold(y, |acc, _| acc + lh);
            let (t, b) = (line_y + e.top, line_y + e.bottom);
            let r = Rect {
                x: x + e.left(style.css_anchor),
                y: t,
                w: e.width,
                h: b - t,
            };
            out = Some(match out {
                None => r,
                Some(a) => union(a, r),
            });
        }
        Ok(out)
    }
}

/// `splitLines(text)`, each line's entities decoded.
fn split_lines(text: &str) -> Vec<String> {
    static LINES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"<br\s*/?>|\n").expect("line regex"));
    LINES.split(text).map(crate::text::sanitize::text_value).collect()
}

/// `wrapText(text, maxChars)`.
fn wrap_text(text: &str, max_chars: usize) -> String {
    if text.encode_utf16().count() <= max_chars {
        return text.to_owned();
    }
    let mut lines: Vec<String> = vec![];
    // `text.split(/\s+/)`: runs of white space.
    let words: Vec<&str> = {
        let mut out = vec![];
        let mut start = 0;
        let mut in_space = false;
        for (i, c) in text.char_indices() {
            let space = crate::parse::js_space(c);
            if space && !in_space {
                out.push(&text[start..i]);
            }
            if !space && in_space {
                start = i;
            }
            in_space = space;
        }
        if in_space {
            out.push("");
        } else {
            out.push(&text[start..]);
        }
        out
    };
    for word in words {
        if let Some(last) = lines.last_mut()
            && last.encode_utf16().count() + 1 + word.encode_utf16().count() <= max_chars
        {
            last.push(' ');
            last.push_str(word);
            continue;
        }
        lines.push(word.to_owned());
    }
    lines.join("\n")
}

/// The drawing state: the DOM, the measurer and the bounds of what is drawn.
struct Drawer<'a> {
    dom: Dom,
    texts: Texts<'a>,
    font_size: f64,
    text_size: f64,
    /// Every drawn element's box in the root's coordinates, in order.
    boxes: Vec<Rect>,
    /// The branch and sub-branch lines (they get the arrow marker).
    branch_lines: Vec<NodeId>,
    /// Every label's box (a cause's label box, a sub-cause's text), in order.
    labels: Vec<Rect>,
    cos_a: f64,
    sin_a: f64,
    /// The handDrawn look's `roughContext`.
    rough: Option<Rough>,
}

/// `roughContext`: the drawing seed, `lineColor` and `mainBkg`.
struct Rough {
    seed: u32,
    line: String,
    fill: String,
}

impl Rough {
    /// rough.js's options with this context's seed and `options` applied
    /// (`roughness`, `stroke`, `strokeWidth`; a fill in `fill`).
    fn paint(&self, roughness: f64, width: f64, fill: Option<(&str, crate::svg::sketch::FillStyle, f64)>) -> crate::svg::sketch::Paint {
        let (fill, fill_style, hachure_gap) = fill.unwrap_or(("", crate::svg::sketch::FillStyle::Hachure, -1.0));
        crate::svg::sketch::Paint {
            seed: self.seed,
            roughness,
            fill: fill.to_owned(),
            fill_style,
            stroke: self.line.clone(),
            width,
            stroke_line_dash: None,
            fill_line_dash: None,
            hachure_angle: -41.0,
            hachure_gap,
        }
    }
}

/// A drawn text: its node and box.
struct Drawn {
    node: NodeId,
    bbox: Rect,
}

impl Drawer<'_> {
    fn line(&mut self, g: NodeId, x1: f64, y1: f64, x2: f64, y2: f64, class: &str) -> NodeId {
        let l = self.dom.append(g, "line");
        self.dom.attr(l, "class", class);
        self.dom.attr(l, "x1", num(x1));
        self.dom.attr(l, "y1", num(y1));
        self.dom.attr(l, "x2", num(x2));
        self.dom.attr(l, "y2", num(y2));
        l
    }

    /// A rough.js drawing in a new group appended to `g` (or inserted
    /// first), with `class`; returns the drawing's box.
    fn sketch(
        &mut self,
        g: NodeId,
        first: bool,
        class: Option<&str>,
        shape: crate::svg::sketch::Shape<'_>,
        (paint, fill_weight): (&crate::svg::sketch::Paint, f64),
    ) -> Result<Rect> {
        let (paths, b) = crate::diagrams::graph::measure::sketch_paths_weighted(shape, paint, fill_weight)?;
        let group = if first { self.dom.insert_first(g, "g") } else { self.dom.append(g, "g") };
        crate::diagrams::graph::measure::append_paths(&mut self.dom, group, &paths, None);
        if let Some(class) = class {
            self.dom.attr(group, "class", class);
        }
        Ok(b)
    }

    /// `drawLine(g, x1, y1, x2, y2, cls, roughContext)`: `rc.line` with
    /// roughness 1.5 and a 2 px stroke in the line colour.
    fn rough_line(&mut self, g: NodeId, (x1, y1, x2, y2): (f64, f64, f64, f64), class: &str) -> Result<Rect> {
        let paint = self.rough.as_ref().context("handDrawn")?.paint(1.5, 2.0, None);
        self.sketch(g, false, Some(class), crate::svg::sketch::Shape::Line([x1, y1, x2, y2]), (&paint, -1.0))
    }

    /// `drawArrowMarker(g, x, y, dx, dy, roughContext)`: a solid triangle
    /// (`rc.path`, roughness 1, the line colour, 1 px) pointing at `(x, y)`
    /// along `(dx, dy)`; nothing for a zero direction.
    fn arrow(&mut self, g: NodeId, x: f64, y: f64, dx: f64, dy: f64) -> Result<Option<Rect>> {
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            return Ok(None);
        }
        let (ux, uy) = (dx / len, dy / len);
        let s = 6.0;
        let (px, py) = (-uy * s, ux * s);
        let d = format!(
            "M {} {} L {} {} L {} {} Z",
            num(x),
            num(y),
            num(x - ux * s * 2.0 + px),
            num(y - uy * s * 2.0 + py),
            num(x - ux * s * 2.0 - px),
            num(y - uy * s * 2.0 - py)
        );
        let rough = self.rough.as_ref().context("handDrawn")?;
        let line = rough.line.clone();
        let paint = rough.paint(1.0, 1.0, Some((&line, crate::svg::sketch::FillStyle::Solid, -1.0)));
        self.sketch(g, false, None, crate::svg::sketch::Shape::Path(&d), (&paint, -1.0)).map(Some)
    }

    /// The handDrawn label box and head: a hachure in `mainBkg` (fill
    /// weight 2.5, gap 5), roughness 1.5, a 2 px stroke.
    fn rough_box(&self) -> Result<crate::svg::sketch::Paint> {
        let rough = self.rough.as_ref().context("handDrawn")?;
        let fill = rough.fill.clone();
        Ok(rough.paint(1.5, 2.0, Some((&fill, crate::svg::sketch::FillStyle::Hachure, 5.0))))
    }

    /// `drawMultilineText(g, text, x, y, cls, anchor, fontSize)`.
    fn text(&mut self, g: NodeId, text: &str, (x, y): (f64, f64), style: &TextStyle) -> Result<Drawn> {
        let lines = split_lines(text);
        let lh = self.font_size * 1.05;
        let top = y - ((lines.len() - 1) as f64 * lh) / 2.0;
        let el = self.dom.append(g, "text");
        self.dom.attr(el, "class", style.class);
        self.dom.attr(el, "text-anchor", style.anchor);
        self.dom.attr(el, "x", num(x));
        self.dom.attr(el, "y", num(top));
        for (i, line) in lines.iter().enumerate() {
            let t = self.dom.append(el, "tspan");
            self.dom.attr(t, "x", num(x));
            self.dom.attr(t, "dy", num(if i == 0 { 0.0 } else { lh }));
            self.dom.text(t, line);
        }
        let bbox = self
            .texts
            .bbox(&lines, (x, top), lh, style)?
            // An empty text's box is empty, at the origin.
            .unwrap_or_default();
        Ok(Drawn { node: el, bbox })
    }
}

/// The box of a line from `(x1, y1)` to `(x2, y2)`.
fn line_box(x1: f64, y1: f64, x2: f64, y2: f64) -> Rect {
    let (a, b) = ((x1, y1), (x2, y2));
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    Rect {
        x,
        y,
        w: a.0.max(b.0) - x,
        h: a.1.max(b.1) - y,
    }
}

/// `sideStats(nodes)`: the descendants' total and maximum.
fn side_stats(nodes: &[&Node]) -> (f64, f64) {
    fn count(n: &Node) -> f64 {
        n.children.iter().map(|c| 1.0 + count(c)).sum()
    }
    let mut total = 0.0;
    let mut max = 0.0_f64;
    for n in nodes {
        let d = count(n);
        total += d;
        max = max.max(d);
    }
    (total, max)
}

/// A flattened bone: wrapped text, depth, parent entry, child count.
type Entry = (String, usize, isize, usize);

/// `flattenTree(children, direction)`: entries (text, depth, parent,
/// child count) and the Y order.
fn flatten(children: &[Node], direction: f64) -> (Vec<Entry>, Vec<usize>) {
    fn walk(nodes: &[Node], pid: isize, depth: usize, direction: f64, entries: &mut Vec<Entry>, order: &mut Vec<usize>) {
        let ordered: Vec<&Node> = if direction == -1.0 {
            nodes.iter().rev().collect()
        } else {
            nodes.iter().collect()
        };
        for child in ordered {
            let idx = entries.len();
            entries.push((wrap_text(&child.text, 15), depth, pid, child.children.len()));
            if depth.is_multiple_of(2) {
                order.push(idx);
                if !child.children.is_empty() {
                    walk(&child.children, idx as isize, depth + 1, direction, entries, order);
                }
            } else {
                if !child.children.is_empty() {
                    walk(&child.children, idx as isize, depth + 1, direction, entries, order);
                }
                order.push(idx);
            }
        }
    }
    let (mut entries, mut order) = (vec![], vec![]);
    walk(children, -1, 2, direction, &mut entries, &mut order);
    (entries, order)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Drawer<'_> {
    /// `drawBranch(svg, node, startX, startY, direction, length, fontSize)`.
    #[expect(clippy::too_many_arguments)]
    fn branch(&mut self, g: NodeId, node: &Node, start_x: f64, start_y: f64, direction: f64, length: f64, texts: &mut Vec<Rect>) -> Result<()> {
        let line_len = length * if node.children.is_empty() { 0.2 } else { 1.0 };
        let dx = -self.cos_a * line_len;
        let dy = self.sin_a * line_len * direction;
        let (end_x, end_y) = (start_x + dx, start_y + dy);
        // `getBBox()` unions each group's children, then the groups.
        if self.rough.is_some() {
            let b = self.rough_line(g, (start_x, start_y, end_x, end_y), "ishikawa-branch")?;
            self.boxes.push(b);
            if let Some(b) = self.arrow(g, start_x, start_y, start_x - end_x, start_y - end_y)? {
                self.boxes.push(b);
            }
        } else {
            let l = self.line(g, start_x, start_y, end_x, end_y, "ishikawa-branch");
            self.branch_lines.push(l);
            self.boxes.push(line_box(start_x, start_y, end_x, end_y));
        }
        // `drawCauseLabel`.
        let lg = self.dom.append(g, "g");
        self.dom.attr(lg, "class", "ishikawa-label-group");
        let size = self.text_size;
        let style = TextStyle {
            class: "ishikawa-label cause",
            anchor: "middle",
            css_anchor: "middle",
            baseline: "middle",
            size,
            weight: 400,
        };
        let lt = self.text(lg, &node.text, (end_x, end_y + 11.0 * direction), &style)?;
        let tb = lt.bbox;
        let (bx, by, bw, bh) = (tb.x, tb.y, tb.w, tb.h);
        let r = if self.rough.is_some() {
            // `rc.rectangle(...)` inserted first, with the class.
            let paint = self.rough_box()?;
            self.sketch(
                lg,
                true,
                Some("ishikawa-label-box"),
                crate::svg::sketch::Shape::Rectangle([bx - 20.0, by - 2.0, bw + 40.0, bh + 4.0]),
                (&paint, 2.5),
            )?
        } else {
            let rect = self.dom.insert_first(lg, "rect");
            self.dom.attr(rect, "class", "ishikawa-label-box");
            self.dom.attr(rect, "x", num(bx - 20.0));
            self.dom.attr(rect, "y", num(by - 2.0));
            self.dom.attr(rect, "width", num(bw + 40.0));
            self.dom.attr(rect, "height", num(bh + 4.0));
            Rect {
                x: bx - 20.0,
                y: by - 2.0,
                w: bw + 40.0,
                h: bh + 4.0,
            }
        };
        self.boxes.push(union(r, tb));
        // An empty text's box sits at the origin, not at its label.
        if tb.w > 0.0 || tb.h > 0.0 {
            self.labels.push(r);
        }
        texts.push(lt.bbox);
        if node.children.is_empty() {
            return Ok(());
        }
        let (entries, order) = flatten(&node.children, direction);
        let n = entries.len() as f64;
        let mut ys = vec![0.0; entries.len()];
        for (slot, &idx) in order.iter().enumerate() {
            ys[idx] = start_y + dy * ((slot as f64 + 1.0) / (n + 1.0));
        }
        // The bones: `(x0, y0, x1, y1, childCount, childrenDrawn)`.
        let mut bones: std::collections::HashMap<isize, (f64, f64, f64, f64, usize, usize)> = std::collections::HashMap::new();
        bones.insert(-1, (start_x, start_y, end_x, end_y, node.children.len(), 0));
        let diagonal_x = -self.cos_a;
        let diagonal_y = self.sin_a * direction;
        let (odd_class, odd_baseline) = if direction < 0.0 {
            ("ishikawa-label up", "baseline")
        } else {
            ("ishikawa-label down", "hanging")
        };
        for (i, (text, depth, parent, child_count)) in entries.iter().enumerate() {
            let y = ys[i];
            let par = *bones.get(parent).context("Ishikawa bone")?;
            let grp = self.dom.append(g, "g");
            self.dom.attr(grp, "class", "ishikawa-sub-group");
            let (bx0, by0, bx1);
            let sub_line;
            let drawn = if depth.is_multiple_of(2) {
                let dyp = par.3 - par.1;
                bx0 = lerp(par.0, par.2, if dyp != 0.0 { (y - par.1) / dyp } else { 0.5 });
                by0 = y;
                bx1 = bx0
                    - if *child_count > 0 {
                        BONE_BASE + *child_count as f64 * BONE_PER_CHILD
                    } else {
                        BONE_STUB
                    };
                sub_line = if self.rough.is_some() {
                    let b = self.rough_line(grp, (bx0, y, bx1, y), "ishikawa-sub-branch")?;
                    match self.arrow(grp, bx0, y, 1.0, 0.0)? {
                        Some(a) => union(b, a),
                        None => b,
                    }
                } else {
                    let l = self.line(grp, bx0, y, bx1, y, "ishikawa-sub-branch");
                    self.branch_lines.push(l);
                    line_box(bx0, y, bx1, y)
                };
                let style = TextStyle {
                    class: "ishikawa-label align",
                    anchor: "end",
                    css_anchor: "end",
                    baseline: "middle",
                    size,
                    weight: 400,
                };
                self.text(grp, text, (bx1, y), &style)?
            } else {
                let p = bones.get_mut(parent).context("Ishikawa bone")?;
                let k = p.5;
                p.5 += 1;
                bx0 = lerp(par.0, par.2, (par.4 - k) as f64 / (par.4 as f64 + 1.0));
                by0 = par.1;
                bx1 = bx0 + diagonal_x * ((y - by0) / diagonal_y);
                sub_line = if self.rough.is_some() {
                    let b = self.rough_line(grp, (bx0, by0, bx1, y), "ishikawa-sub-branch")?;
                    match self.arrow(grp, bx0, by0, bx0 - bx1, by0 - y)? {
                        Some(a) => union(b, a),
                        None => b,
                    }
                } else {
                    let l = self.line(grp, bx0, by0, bx1, y, "ishikawa-sub-branch");
                    self.branch_lines.push(l);
                    line_box(bx0, by0, bx1, y)
                };
                let style = TextStyle {
                    class: odd_class,
                    anchor: "end",
                    css_anchor: "end",
                    baseline: odd_baseline,
                    size,
                    weight: 400,
                };
                self.text(grp, text, (bx1, y), &style)?
            };
            self.boxes.push(union(sub_line, drawn.bbox));
            if drawn.bbox.w > 0.0 || drawn.bbox.h > 0.0 {
                self.labels.push(drawn.bbox);
            }
            texts.push(drawn.bbox);
            if *child_count > 0 {
                bones.insert(i as isize, (bx0, by0, bx1, y, *child_count, 0));
            }
        }
        Ok(())
    }
}

/// The database of an Ishikawa source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &Value) -> Result<Db> {
    ensure!(code.title.is_none(), "Ishikawa frontmatter titles are not implemented");
    let mut db = Db::new(cfg.clone());
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    draw(source, id, config, fonts).map(|(svg, _)| svg)
}

/// The SVG for `source` rendered as `id`, and its labels' boxes.
fn draw(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<(String, Vec<Rect>)> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let root = db.root.clone().context("Ishikawa diagrams without an effect are not implemented")?;
    // `parseFontSize(drawConfig.fontSize)[0] ?? 14`.
    // `parseFontSize(drawConfig.fontSize)[0] ?? 14`.
    let font_size = cfg.get("fontSize").and_then(crate::config::js::parse_font_size).unwrap_or(14.0);
    let theme = &cfg["themeVariables"];
    let text_size: f64 = theme["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let padding = match cfg.pointer("/ishikawa/diagramPadding") {
        None | Some(Value::Null) => 20.0,
        Some(v) => v.as_f64().context("numeric ishikawa.diagramPadding")?,
    };
    let use_max_width = cfg.pointer("/ishikawa/useMaxWidth").is_some_and(crate::config::js::truthy);
    let angle = (82.0 * std::f64::consts::PI) / 180.0;
    // `roughContext`: `handDrawnSeed ?? 0` (zonks draws an unseeded
    // drawing with seed 1, see `drawing_seed`), `lineColor ?? "#333"`,
    // `mainBkg ?? "#fff"`.
    let rough = if cfg.get("look").and_then(Value::as_str) == Some("handDrawn") {
        let color = |key: &str, default: &str| -> Result<String> {
            match &theme[key] {
                Value::Null => Ok(default.to_owned()),
                v => Ok(v.as_str().with_context(|| format!("themeVariables.{key}"))?.to_owned()),
            }
        };
        Some(Rough {
            seed: crate::diagrams::graph::measure::drawing_seed(cfg)?,
            line: color("lineColor", "#333")?,
            fill: color("mainBkg", "#fff")?,
        })
    } else {
        None
    };
    let mut d = Drawer {
        dom: crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?,
        texts: Texts {
            book: fonts.book()?,
            family: theme["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned(),
        },
        font_size,
        text_size,
        boxes: vec![],
        branch_lines: vec![],
        labels: vec![],
        cos_a: jsmath::cos(angle),
        sin_a: jsmath::sin(angle),
        rough,
    };
    let hand_drawn = d.rough.is_some();
    let svg = Dom::ROOT;
    let g = d.dom.append(svg, "g");
    d.dom.attr(g, "class", "ishikawa");
    let marker_id = format!("ishikawa-arrow-{id}");
    // The handDrawn look draws arrow heads instead of the marker, and the
    // spine last.
    if !hand_drawn {
        draw_marker(&mut d, g, &marker_id);
    }
    let mut spine_x = 0.0;
    let mut spine_y = SPINE_BASE_LENGTH;
    let spine = (!hand_drawn).then(|| d.line(g, spine_x, spine_y, spine_x, spine_y, "ishikawa-spine"));
    let (head, head_local) = draw_head(&mut d, g, &root.text, font_size)?;
    let causes = &root.children;
    let mut pair_boxes: Vec<Rect> = vec![];
    if !causes.is_empty() {
        (spine_x, spine_y, pair_boxes) = draw_causes(&mut d, g, spine, causes, font_size, &marker_id, spine_x)?;
    }
    d.dom.attr(head, "transform", format!("translate(0,{})", num(spine_y)));
    let head_group = head_local.translated(0.0, spine_y);
    let spine_box = if hand_drawn {
        d.rough_line(g, (spine_x, spine_y, 0.0, spine_y), "ishikawa-spine")?
    } else {
        line_box(spine_x, spine_y, 0.0, spine_y)
    };
    let mut bounds = union(spine_box, head_group);
    for b in &pair_boxes {
        bounds = union(bounds, *b);
    }
    // `applyPaddedViewBox(svg, padding, useMaxWidth)`.
    let (bw, bh) = (bounds.w + padding * 2.0, bounds.h + padding * 2.0);
    if use_max_width {
        d.dom.attr(svg, "style", format!("max-width: {}px;", num(bw)));
    } else {
        d.dom.attr(svg, "height", num(bh));
        d.dom.attr(svg, "width", num(bw));
    }
    d.dom.attr(
        svg,
        "viewBox",
        format!("{} {} {} {}", num(bounds.x - padding), num(bounds.y - padding), num(bw), num(bh)),
    );
    d.dom.attr(svg, "role", "graphics-document document");
    d.dom.attr(svg, "aria-roledescription", "ishikawa");
    Ok((crate::diagrams::document::finish(&d.dom, svg), d.labels))
}

/// The arrow marker of the branches.
fn draw_marker(d: &mut Drawer, g: NodeId, marker_id: &str) {
    let defs = d.dom.append(g, "defs");
    let marker = d.dom.append(defs, "marker");
    for (k, v) in [
        ("id", marker_id),
        ("viewBox", "0 0 10 10"),
        ("refX", "0"),
        ("refY", "5"),
        ("markerWidth", "6"),
        ("markerHeight", "6"),
        ("orient", "auto"),
    ] {
        d.dom.attr(marker, k, v);
    }
    let mp = d.dom.append(marker, "path");
    d.dom.attr(mp, "d", "M 10 0 L 0 5 L 10 10 Z");
    d.dom.attr(mp, "class", "ishikawa-arrow");
}

/// `drawHead(g, spineX, spineY, root.text, fontSize)`: the head group and
/// its box in its own coordinates.
fn draw_head(d: &mut Drawer, g: NodeId, text: &str, font_size: f64) -> Result<(NodeId, Rect)> {
    let max_chars = 6usize.max((110.0 / (font_size * 0.6)).floor() as usize);
    let head = d.dom.append(g, "g");
    d.dom.attr(head, "class", "ishikawa-head-group");
    let style = TextStyle {
        class: "ishikawa-head-label",
        anchor: "start",
        css_anchor: "middle",
        baseline: "middle",
        size: 14.0,
        weight: 600,
    };
    let head_text = d.text(head, &wrap_text(text, max_chars), (0.0, 0.0), &style)?;
    let tb = head_text.bbox;
    let (tx, ty, tw, th) = (tb.x, tb.y, tb.w, tb.h);
    let w = 60.0_f64.max(tw + 6.0);
    let h = 40.0_f64.max(th * 2.0 + 40.0);
    let head_path = format!("M 0 {} L 0 {} Q {} 0 0 {} Z", num(-h / 2.0), num(h / 2.0), num(w * 2.4), num(-h / 2.0));
    let (htx, hty) = ((w - tw) / 2.0 - tx + 3.0, -ty - th / 2.0);
    // The head's boxes, in the head's coordinates.
    let head_box = if d.rough.is_some() {
        // `rc.path(headPath)` inserted first, with the class.
        let paint = d.rough_box()?;
        d.sketch(
            head,
            true,
            Some("ishikawa-head"),
            crate::svg::sketch::Shape::Path(&head_path),
            (&paint, 2.5),
        )?
    } else {
        let hp = d.dom.insert_first(head, "path");
        d.dom.attr(hp, "class", "ishikawa-head");
        d.dom.attr(hp, "d", head_path.clone());
        // `M 0 -h/2 L 0 h/2 Q 2.4w 0 0 -h/2 Z`: the quadratic's x extremum
        // (t = 0.5) is half its control point.
        let control = w * 2.4;
        Rect {
            x: 0.0,
            y: -h / 2.0,
            w: 0.5 * control,
            h: (h / 2.0) - (-h / 2.0),
        }
    };
    d.dom.attr(head_text.node, "transform", format!("translate({},{})", num(htx), num(hty)));
    Ok((head, union(head_box, head_text.bbox.translated(htx, hty))))
}

/// The space kept between the labels of neighbouring pairs.
const LABEL_GAP: f64 = 10.0;

/// How far left the `new` labels must move to clear, by [`LABEL_GAP`],
/// each `old` label that shares rows with one of them.
fn clearance(old: &[Rect], new: &[Rect]) -> f64 {
    new.iter()
        .flat_map(|a| {
            old.iter()
                .filter(move |b| a.y < b.y + b.h && b.y < a.y + a.h)
                .map(move |b| a.x + a.w + LABEL_GAP - b.x)
        })
        .fold(0.0, f64::max)
}

/// The causes in upper and lower pairs along the spine; returns the spine's
/// start and height and the pairs' boxes.
fn draw_causes(
    d: &mut Drawer,
    g: NodeId,
    spine: Option<NodeId>,
    causes: &[Node],
    font_size: f64,
    marker_id: &str,
    mut spine_x: f64,
) -> Result<(f64, f64, Vec<Rect>)> {
    let mut pair_boxes: Vec<Rect> = vec![];
    spine_x -= 20.0;
    let upper: Vec<&Node> = causes.iter().step_by(2).collect();
    let lower: Vec<&Node> = causes.iter().skip(1).step_by(2).collect();
    let (ut, um) = side_stats(&upper);
    let (lt, lm) = side_stats(&lower);
    let total = ut + lt;
    let (mut upper_len, mut lower_len) = (SPINE_BASE_LENGTH, SPINE_BASE_LENGTH);
    if total > 0.0 {
        let pool = SPINE_BASE_LENGTH * 2.0;
        let min_len = SPINE_BASE_LENGTH * 0.3;
        upper_len = min_len.max(pool * (ut / total));
        lower_len = min_len.max(pool * (lt / total));
    }
    let min_spacing = font_size * 2.0;
    upper_len = upper_len.max(um * min_spacing);
    lower_len = lower_len.max(lm * min_spacing);
    let spine_y = upper_len.max(SPINE_BASE_LENGTH);
    if let Some(spine) = spine {
        d.dom.attr(spine, "y1", num(spine_y));
        d.dom.attr(spine, "y2", num(spine_y));
    }
    let pairs = causes.len().div_ceil(2);
    pair_boxes.reserve(pairs);
    for p in 0..pairs {
        let (first_label, first_line) = (d.labels.len(), d.branch_lines.len());
        let draw_pair = |d: &mut Drawer, spine_x: f64| -> Result<(NodeId, Vec<Rect>)> {
            let pg = d.dom.append(g, "g");
            d.dom.attr(pg, "class", "ishikawa-pair");
            let mut texts = vec![];
            for (cause, dir, len) in [(causes.get(p * 2), -1.0, upper_len), (causes.get(p * 2 + 1), 1.0, lower_len)] {
                if let Some(cause) = cause {
                    d.branch(pg, cause, spine_x, spine_y, dir, len, &mut texts)?;
                }
            }
            Ok((pg, texts))
        };
        let (pg, mut texts) = draw_pair(d, spine_x)?;
        // Unlike Mermaid, a pair whose labels would overlap earlier ones is
        // drawn again further along the spine (its drawing only moves).
        let shift = clearance(&d.labels[..first_label], &d.labels[first_label..]);
        if shift > 0.0 {
            d.dom.remove(pg);
            d.boxes.clear();
            d.labels.truncate(first_label);
            d.branch_lines.truncate(first_line);
            texts = draw_pair(d, spine_x - shift)?.1;
        }
        let pair = std::mem::take(&mut d.boxes).into_iter().reduce(union).context("empty Ishikawa pair")?;
        pair_boxes.push(pair);
        // The leftmost text `getBBox().x` (empty texts count as 0).
        spine_x = texts.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
    }
    // The handDrawn look draws its spine later, and arrow heads.
    if let Some(spine) = spine {
        d.dom.attr(spine, "x1", num(spine_x));
        let url = format!("url(#{marker_id})");
        for l in d.branch_lines.clone() {
            d.dom.attr(l, "marker-start", url.clone());
        }
    }
    Ok((spine_x, spine_y, pair_boxes))
}
