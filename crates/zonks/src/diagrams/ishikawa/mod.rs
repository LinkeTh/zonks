//! Mermaid's Ishikawa (fishbone) diagram: its grammar (`parser.rs`),
//! `ishikawaDb.ts` and `ishikawaRenderer.ts`.
mod paint;
mod parser;

use crate::output::dom::{Dom, NodeId, num};
use crate::output::paint::Paint;
use crate::svg::Bounds as Rect;
use crate::svg::path::union;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result};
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
#[derive(Debug, Default)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Db {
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
    fn node_mut(&mut self, path: &[usize]) -> &mut Node {
        let mut n = self.root.as_mut().expect("root");
        for &i in path {
            n = &mut n.children[i];
        }
        n
    }

    /// `addNode(rawLevel, text)`.
    pub(super) fn add_node(&mut self, raw_level: f64, text: &str) {
        // As written: the label reader ([`Texts::labels`]) decides what is
        // markup in it.
        let label = text.to_owned();
        if self.root.is_none() {
            self.root = Some(Node {
                text: label.clone(),
                children: vec![],
            });
            // `setDiagramTitle(label)`: not drawn.
            self.common.title = label.into();
            self.stack = vec![(0.0, vec![])];
            return;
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
    }
}

#[cfg(test)]
mod tests;

/// Text measurement: `getBBox()` of a `<text>` whose lines are `<tspan>`s.
struct Texts<'a> {
    /// How the labels are read.
    labels: crate::diagrams::label::Reader<'a>,
    book: &'a FontBook<'a>,
    family: String,
    /// The render's icon packs, for labels' Font Awesome icons.
    icons: &'a crate::engine::IconPacks,
    /// The labels' colour (`.ishikawa text`'s fill).
    color: Option<String>,
}

/// How a label is set: its class, the `text-anchor` attribute it carries,
/// the class's CSS `text-anchor` and `dominant-baseline` (which win in the
/// stylesheet and place the box), and its font.
struct TextStyle<'a> {
    class: paint::Label,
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
            let Some(e) = crate::text::measure::svg_line_edges(self.book, font, line, shift)? else {
                continue;
            };
            // Each line's `y` accumulates the `dy`s.
            let line_y = (0..i).fold(y, |acc, _| acc + lh);
            crate::output::dom::bbox::grow(&mut out, e.bounds(x, line_y, style.css_anchor));
        }
        Ok(out)
    }
}

/// `splitLines(text)`, each line's entities decoded.
fn split_lines(text: &str) -> Vec<String> {
    static LINES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"<br\s*/?>|\n").expect("line regex"));
    LINES.split(text).map(crate::diagrams::label::characters).collect()
}

/// The characters a cause's line holds.
const BONE_CHARS: usize = 15;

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
    paints: paint::Paints,
    /// The shared rule on nested `<svg>`s (label icons).
    svg_paint: Paint,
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
        self.dom.attr_num(l, "x1", x1);
        self.dom.attr_num(l, "y1", y1);
        self.dom.attr_num(l, "x2", x2);
        self.dom.attr_num(l, "y2", y2);
        let paint = if class == "ishikawa-sub-branch" {
            &self.paints.sub_branch
        } else {
            &self.paints.bone
        };
        paint.write(&mut self.dom, l, None);
        l
    }

    /// `drawMultilineText(g, wrapText(text, max), x, y, cls, anchor, fontSize)`.
    ///
    /// A label with markup, formulas or icons is laid out with them, its box
    /// where the text's would be.
    fn text(&mut self, g: NodeId, text: &str, max_chars: Option<usize>, (x, y): (f64, f64), style: &TextStyle) -> Result<Drawn> {
        let wrapped = max_chars.map(|max| wrap_text(text, max));
        let lines = split_lines(wrapped.as_deref().unwrap_or(text));
        let lh = self.font_size * 1.05;
        let top = y - ((lines.len() - 1) as f64 * lh) / 2.0;
        let font = crate::text::inline::LabelFont {
            weight: style.weight,
            ..crate::text::inline::LabelFont::new(&self.texts.family, style.size)
        };
        // `wrapText`'s characters as a width: about 0.6em each, as the
        // head's own `maxChars`.
        let how = crate::text::inline::Lines {
            height: Some(lh),
            wrap: max_chars.map_or(f64::INFINITY, |max| max as f64 * 0.6 * style.size),
        };
        if let Some(laid) = self.texts.labels.lines(self.texts.book, self.texts.icons, font, text, how)? {
            let top = y - ((laid.lines.len() - 1) as f64 * lh) / 2.0;
            let baseline = crate::text::inline::Baseline::of(style.baseline);
            let at = crate::text::inline::Placed {
                x,
                y: if baseline == crate::text::inline::Baseline::Middle { y } else { top },
                anchor: crate::text::inline::Anchor::of(style.css_anchor),
                baseline,
                class: style.class.class(),
                color: self.texts.color.as_deref(),
                ..Default::default()
            };
            // The group the caller may move.
            let outer = self.dom.append(g, "g");
            let label = crate::text::inline::append(&mut self.dom, outer, &laid, &at)?;
            self.paints.label(style.class).write(&mut self.dom, label, None);
            self.paints.label_markup(&mut self.dom, label, &self.svg_paint);
            return Ok(Drawn {
                node: outer,
                bbox: at.bounds(&laid),
            });
        }
        let el = self.dom.append(g, "text");
        self.dom.attr(el, "class", style.class.class());
        self.dom.attr(el, "text-anchor", style.anchor);
        self.dom.attr_num(el, "x", x);
        self.dom.attr_num(el, "y", top);
        self.paints.label_text(style.class).write(&mut self.dom, el, None);
        for (i, line) in lines.iter().enumerate() {
            let t = self.dom.append(el, "tspan");
            self.dom.attr_num(t, "x", x);
            self.dom.attr_num(t, "dy", if i == 0 { 0.0 } else { lh });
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

/// A flattened bone: its text, depth, parent entry, child count.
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
            entries.push((child.text.clone(), depth, pid, child.children.len()));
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
        let l = self.line(g, start_x, start_y, end_x, end_y, "ishikawa-branch");
        self.branch_lines.push(l);
        self.boxes.push(line_box(start_x, start_y, end_x, end_y));
        // `drawCauseLabel`.
        let lg = self.dom.append(g, "g");
        self.dom.attr(lg, "class", "ishikawa-label-group");
        let size = self.text_size;
        let style = TextStyle {
            class: paint::Label::Cause,
            anchor: "middle",
            css_anchor: "middle",
            baseline: "middle",
            size,
            weight: 400,
        };
        let lt = self.text(lg, &node.text, None, (end_x, end_y + 11.0 * direction), &style)?;
        let tb = lt.bbox;
        let (bx, by, bw, bh) = (tb.x, tb.y, tb.w, tb.h);
        let r = {
            let rect = self.dom.insert_first(lg, "rect");
            self.dom.attr(rect, "class", "ishikawa-label-box");
            self.paints.label_box.write(&mut self.dom, rect, None);
            self.dom.attr_num(rect, "x", bx - 20.0);
            self.dom.attr_num(rect, "y", by - 2.0);
            self.dom.attr_num(rect, "width", bw + 40.0);
            self.dom.attr_num(rect, "height", bh + 4.0);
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
            (paint::Label::Up, "baseline")
        } else {
            (paint::Label::Down, "hanging")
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
                sub_line = {
                    let l = self.line(grp, bx0, y, bx1, y, "ishikawa-sub-branch");
                    self.branch_lines.push(l);
                    line_box(bx0, y, bx1, y)
                };
                let style = TextStyle {
                    class: paint::Label::Align,
                    anchor: "end",
                    css_anchor: "end",
                    baseline: "middle",
                    size,
                    weight: 400,
                };
                self.text(grp, text, Some(BONE_CHARS), (bx1, y), &style)?
            } else {
                let p = bones.get_mut(parent).context("Ishikawa bone")?;
                let k = p.5;
                p.5 += 1;
                bx0 = lerp(par.0, par.2, (par.4 - k) as f64 / (par.4 as f64 + 1.0));
                by0 = par.1;
                bx1 = bx0 + diagonal_x * ((y - by0) / diagonal_y);
                sub_line = {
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
                self.text(grp, text, Some(BONE_CHARS), (bx1, y), &style)?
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
    let mut db = Db::default();
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    draw(source, id, config, fonts, icons).map(|(svg, _)| svg)
}

/// The SVG for `source` rendered as `id`, and its labels' boxes.
fn draw(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<(crate::output::Rendered, Vec<Rect>)> {
    let cfg = &config.resolved.config;
    let code = config.code_for(source)?;
    let db = parse_db_with(&code, cfg)?;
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
    let padding = crate::config::number_or(cfg.pointer("/ishikawa/diagramPadding"), 20.0);
    let use_max_width = cfg.pointer("/ishikawa/useMaxWidth").is_some_and(crate::config::js::truthy);
    let angle = (82.0 * std::f64::consts::PI) / 180.0;
    // Mermaid 13's structure: the painters write the rules' paint.
    let mut d = Drawer {
        dom: crate::diagrams::document::painted_root(id)?,
        texts: Texts {
            book: fonts.book()?,
            family: theme["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned(),
            icons,
            labels: crate::diagrams::label::Reader::new(cfg, "ishikawa"),
            color: theme["textColor"].as_str().map(str::to_owned),
        },
        font_size,
        text_size,
        boxes: vec![],
        branch_lines: vec![],
        labels: vec![],
        cos_a: jsmath::cos(angle),
        sin_a: jsmath::sin(angle),
        paints: paint::Paints::of(cfg)?,
        svg_paint: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
    };
    let svg = Dom::ROOT;
    let g = d.dom.append(svg, "g");
    d.dom.attr(g, "class", "ishikawa");
    let mut spine_x = 0.0;
    let mut spine_y = SPINE_BASE_LENGTH;
    let spine = d.line(g, spine_x, spine_y, spine_x, spine_y, "ishikawa-spine");
    let (head, head_local) = draw_head(&mut d, g, &root.text, font_size)?;
    let causes = &root.children;
    let mut pair_boxes: Vec<Rect> = vec![];
    if !causes.is_empty() {
        (spine_x, spine_y, pair_boxes) = draw_causes(&mut d, g, spine, causes, font_size, spine_x)?;
    }
    d.dom.attr(head, "transform", format!("translate(0,{})", num(spine_y)));
    let head_group = head_local.translated(0.0, spine_y);
    let spine_box = line_box(spine_x, spine_y, 0.0, spine_y);
    let mut bounds = union(spine_box, head_group);
    for b in &pair_boxes {
        bounds = union(bounds, *b);
    }
    // `applyPaddedViewBox(svg, padding, useMaxWidth)`.
    let (bw, bh) = (bounds.w + padding * 2.0, bounds.h + padding * 2.0);
    if use_max_width {
        d.dom.attr(svg, "style", format!("max-width: {}px;", num(bw)));
    } else {
        d.dom.attr_num(svg, "height", bh);
        d.dom.attr_num(svg, "width", bw);
    }
    d.dom.attr(
        svg,
        "viewBox",
        format!("{} {} {} {}", num(bounds.x - padding), num(bounds.y - padding), num(bw), num(bh)),
    );
    // The grammar has no accessibility statements: the front matter title,
    // which is not drawn, names the drawing, else the effect does
    // (Mermaid 13).
    let title = code.title.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(&root.text);
    let title = d.texts.labels.label(title)?.one_line();
    crate::diagrams::document::mermaid13_root(
        &mut d.dom,
        svg,
        cfg,
        (id, "mermaid mermaid-ishikawa", "ishikawa"),
        &title,
        "",
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok((d.dom.document(svg, true), d.labels))
}

/// The arrowhead Mermaid's `<marker>` drew at a branch's start (`d="M 10
/// 0 L 0 5 L 10 10 Z"`, `viewBox="0 0 10 10"`, `refX` 0, `refY` 5, `6`×`6`
/// in stroke widths, `orient="auto"`), drawn in place after the line.
fn arrowhead(d: &mut Drawer, line: NodeId) {
    use crate::output::paint::{EdgeEnd, MarkerSpec, Orient};
    const SPEC: MarkerSpec = MarkerSpec {
        view_box: Some((0.0, 0.0, 10.0, 10.0)),
        reference: (0.0, 5.0),
        size: (6.0, 6.0),
        stroke_units: true,
        orient: Orient::Auto,
        aspect: None,
        bounds: Some((0.0, 0.0, 10.0, 10.0)),
    };
    let at = |name: &str| d.dom.get_attr(line, name).map_or(0.0, crate::output::paint::length);
    let (x1, y1, x2, y2) = (at("x1"), at("y1"), at("x2"), at("y2"));
    let out = (x2 - x1, y2 - y1);
    let angle = if out == (0.0, 0.0) {
        0.0
    } else {
        jsmath::atan2(out.1, out.0).to_degrees()
    };
    let sub = d.dom.get_attr(line, "class") == Some("ishikawa-sub-branch");
    let paint = if sub { &d.paints.sub_branch } else { &d.paints.bone };
    let stroke_width = paint.get("stroke-width").map_or(1.0, crate::output::paint::length);
    let content = crate::output::paint::arrowhead(
        &mut d.dom,
        line,
        "marker",
        &SPEC,
        EdgeEnd {
            x: x1,
            y: y1,
            angle,
            start: true,
        },
        stroke_width,
    );
    let head = d.dom.append(content, "path");
    d.dom.attr(head, "d", "M 10 0 L 0 5 L 10 10 Z");
    d.dom.attr(head, "class", "ishikawa-arrow");
    d.paints.arrow.write(&mut d.dom, head, None);
}

/// `drawHead(g, spineX, spineY, root.text, fontSize)`: the head group and
/// its box in its own coordinates.
fn draw_head(d: &mut Drawer, g: NodeId, text: &str, font_size: f64) -> Result<(NodeId, Rect)> {
    let max_chars = 6usize.max((110.0 / (font_size * 0.6)).floor() as usize);
    let head = d.dom.append(g, "g");
    d.dom.attr(head, "class", "ishikawa-head-group");
    let style = TextStyle {
        class: paint::Label::Head,
        anchor: "start",
        css_anchor: "middle",
        baseline: "middle",
        size: 14.0,
        weight: 600,
    };
    let head_text = d.text(head, text, Some(max_chars), (0.0, 0.0), &style)?;
    let tb = head_text.bbox;
    let (tx, ty, tw, th) = (tb.x, tb.y, tb.w, tb.h);
    let w = 60.0_f64.max(tw + 6.0);
    let h = 40.0_f64.max(th * 2.0 + 40.0);
    let head_path = format!("M 0 {} L 0 {} Q {} 0 0 {} Z", num(-h / 2.0), num(h / 2.0), num(w * 2.4), num(-h / 2.0));
    let (htx, hty) = ((w - tw) / 2.0 - tx + 3.0, -ty - th / 2.0);
    // The head's boxes, in the head's coordinates.
    let head_box = {
        let hp = d.dom.insert_first(head, "path");
        d.dom.attr(hp, "class", "ishikawa-head");
        d.paints.head.write(&mut d.dom, hp, None);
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
fn draw_causes(d: &mut Drawer, g: NodeId, spine: NodeId, causes: &[Node], font_size: f64, mut spine_x: f64) -> Result<(f64, f64, Vec<Rect>)> {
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
    d.dom.attr_num(spine, "y1", spine_y);
    d.dom.attr_num(spine, "y2", spine_y);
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
    d.dom.attr_num(spine, "x1", spine_x);
    for l in d.branch_lines.clone() {
        arrowhead(d, l);
    }
    Ok((spine_x, spine_y, pair_boxes))
}
