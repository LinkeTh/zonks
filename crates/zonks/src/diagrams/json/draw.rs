//! Measuring, laying out and painting the boxes (Mermaid 13
//! `diagram-json/src/layout/layout.ts`, `render/render.ts`). Each box is a
//! zonks-flow node and each row with boxes of its own an edge from its
//! box; the route leaves the box at the row's middle. Colours are written
//! as attributes, from the `json*` theme variables or their fallbacks.
//! Layout and look are zonks's own; the content (headers, keys, values,
//! summaries, swatches, folded markers, alias edges) is Mermaid 13's.
use super::boxes::{JsonBox, Row, RowKind};
use super::model::{Direction, Model};
use crate::engine::WarningKind;
use crate::output::dom::{Dom, NodeId, num};
use crate::text::fonts::{Font, FontBook};
use anyhow::Result;
use serde_json::Value;
use zonks_flow as flow;

const PAD_X: f64 = 14.0;
const ROW_PAD_Y: f64 = 8.0;
const HEADER_PAD_Y: f64 = 10.0;
const COLUMN_GAP: f64 = 16.0;
const SWATCH: f64 = 12.0;
const SWATCH_GAP: f64 = 8.0;
const EDGE_WIDTH: f64 = 1.5;
const PORT_RADIUS: f64 = 4.0;
const DOT: f64 = 4.0;
const DOT_GAP: f64 = 3.0;
/// The room a folded row's marker takes after its summary.
const FOLD_AFTER: f64 = 8.0 + 3.0 * DOT + 2.0 * DOT_GAP;
const RADIUS: f64 = 4.0;
const PADDING: f64 = 8.0;

/// The diagram's colours.
pub(super) struct Colors {
    box_bkg: String,
    border: String,
    header_bkg: String,
    header_text: String,
    separator: String,
    key: String,
    string: String,
    number: String,
    boolean: String,
    null: String,
    summary: String,
    swatch_border: String,
    edge: String,
    collapsed: String,
}

/// The relative luminance of a colour (WCAG), if it parses.
fn luminance(color: &str) -> Option<f64> {
    let lin = |name: &str| -> Option<f64> {
        let c = crate::theme::khroma::channel(color, name).ok()? / 255.0;
        Some(if c <= 0.03928 {
            c / 12.92
        } else {
            zonks_num::math::pow((c + 0.055) / 1.055, 2.4)
        })
    };
    Some(0.2126 * lin("r")? + 0.7152 * lin("g")? + 0.0722 * lin("b")?)
}

/// `contrast(bg, color, fallback)`: `color` where it reads on `bg` at
/// 4.5:1, else `fallback`.
fn contrast(bg: &str, color: &str, fallback: &str) -> String {
    match (luminance(bg), luminance(color)) {
        (Some(a), Some(b)) if (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5 => color.to_owned(),
        _ => fallback.to_owned(),
    }
}

impl Colors {
    /// Mermaid 13's `theme/table.ts` rules over the theme's variables; a
    /// `json*` theme variable an author sets wins.
    pub(super) fn of(tv: &Value) -> Self {
        let var = |k: &str| tv.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        let or = |k: &str, fallback: &str| var(k).unwrap_or_else(|| fallback.to_owned());
        let text = or("textColor", "#333");
        let primary_text = or("primaryTextColor", &text);
        let border = or("primaryBorderColor", "#9370DB");
        let box_bkg = var("jsonBoxBkg").unwrap_or_else(|| or("mainBkg", "#ECECFF"));
        let dark = crate::theme::khroma::is_dark(&box_bkg).unwrap_or(false);
        let ink = |k: &str, light: &str, dark_ink: &str| var(k).unwrap_or_else(|| contrast(&box_bkg, if dark { dark_ink } else { light }, &text));
        let summary = ink("jsonSummaryColor", "#5c5a72", "#b4b2c6");
        let separator = var("jsonRowSeparator").unwrap_or_else(|| {
            crate::theme::vars::mix(&crate::theme::vars::s(&box_bkg), &crate::theme::vars::s(&border), 0.12)
                .ok()
                .flatten()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| border.clone())
        });
        Self {
            border: var("jsonBorder0").unwrap_or_else(|| border.clone()),
            header_bkg: var("jsonHeaderBkg0").unwrap_or_else(|| or("clusterBkg", "#ffffde")),
            header_text: var("jsonHeaderTextColor").unwrap_or_else(|| primary_text.clone()),
            separator,
            key: ink("jsonKeyColor", "#4b48c9", "#a5b4fc"),
            string: var("jsonStringColor").unwrap_or_else(|| primary_text.clone()),
            number: ink("jsonNumberColor", "#b4530a", "#fdba74"),
            boolean: ink("jsonBooleanColor", "#0b7a5c", "#5eead4"),
            null: ink("jsonNullColor", "#6b6880", "#a8a5be"),
            swatch_border: var("jsonSwatchBorder").unwrap_or_else(|| border.clone()),
            edge: var("jsonEdgeColor").unwrap_or_else(|| or("lineColor", "#333")),
            collapsed: var("jsonCollapsedColor").unwrap_or_else(|| contrast(&box_bkg, &or("clusterBorder", "#aaaa33"), &summary)),
            summary,
            box_bkg,
        }
    }

    fn value(&self, kind: RowKind) -> &str {
        match kind {
            RowKind::String => &self.string,
            RowKind::Number => &self.number,
            RowKind::Boolean => &self.boolean,
            RowKind::Null => &self.null,
            RowKind::Summary | RowKind::Empty | RowKind::Alias => &self.summary,
        }
    }
}

/// A checked style: shape attributes and text settings.
#[derive(Clone, Default)]
struct Style {
    shape: Vec<(String, String)>,
    color: Option<String>,
    weight: Option<u16>,
    italic: Option<bool>,
    size: Option<f64>,
    family: Option<String>,
}

impl Style {
    /// `styles` through the class-style checks; a dropped declaration warns.
    fn checked(styles: &[String]) -> Self {
        let (kept, dropped) = crate::theme::classes::checked_declarations(styles);
        for (declaration, reason) in dropped {
            crate::engine::warn(
                WarningKind::UnsupportedStyle,
                format!("json: the declaration `{declaration}` is not drawn ({reason})"),
            );
        }
        let mut s = Style::default();
        for (p, v) in kept {
            match p.as_str() {
                "fill" | "stroke" | "stroke-width" | "stroke-dasharray" | "rx" | "ry" => s.shape.push((p, v)),
                "color" => s.color = Some(v),
                "font-weight" => s.weight = crate::text::fonts::css_font_weight(&v, 400),
                "font-style" => s.italic = Some(!v.eq_ignore_ascii_case("normal")),
                "font-size" => s.size = v.strip_suffix("px").and_then(|n| n.parse().ok()),
                "font-family" => s.family = Some(v),
                _ => {}
            }
        }
        s
    }

    /// This row style's text settings over `box_style`'s.
    fn over(&self, box_style: &Style) -> Style {
        Style {
            shape: self.shape.clone(),
            color: self.color.clone().or_else(|| box_style.color.clone()),
            weight: self.weight.or(box_style.weight),
            italic: self.italic.or(box_style.italic),
            size: self.size.or(box_style.size),
            family: self.family.clone().or_else(|| box_style.family.clone()),
        }
    }
}

/// The text settings of a label.
#[derive(Clone)]
struct TextFont {
    family: String,
    size: f64,
    weight: u16,
    italic: bool,
}

struct Measure<'a> {
    book: &'a FontBook<'a>,
    base: TextFont,
}

impl Measure<'_> {
    fn text_font(&self, style: &Style, weight: Option<u16>, italic: bool) -> TextFont {
        TextFont {
            family: style.family.clone().unwrap_or_else(|| self.base.family.clone()),
            size: style.size.unwrap_or(self.base.size),
            weight: weight.or(style.weight).unwrap_or(400),
            italic: style.italic.unwrap_or(false) || italic,
        }
    }
    fn font(&self, f: &TextFont) -> Result<Font> {
        self.book.font_or_standard(&f.family, f.weight, f.italic, f.size)
    }
    fn width(&self, f: &TextFont, text: &str) -> Result<f64> {
        crate::text::measure::advance(self.book, self.font(f)?, text)
    }
    fn line_height(&self, f: &TextFont) -> Result<f64> {
        crate::text::measure::normal_line_spacing(self.book, self.font(f)?)
    }
    /// `wrap.ts`: lines at most `max` wide, broken at single spaces, a
    /// wider word between characters.
    fn wrap(&self, f: &TextFont, parts: &[String], max: f64) -> Result<Vec<String>> {
        let mut out = vec![];
        for part in parts {
            if self.width(f, part)? <= max {
                out.push(part.clone());
                continue;
            }
            let mut line: Option<String> = None;
            for word in part.split(' ') {
                if let Some(l) = &line {
                    let joined = format!("{l} {word}");
                    if self.width(f, &joined)? <= max {
                        line = Some(joined);
                        continue;
                    }
                    out.push(l.clone());
                }
                if self.width(f, word)? <= max {
                    line = Some(word.to_owned());
                    continue;
                }
                let mut piece = String::new();
                let mut pieces = vec![];
                for ch in word.chars() {
                    let candidate = format!("{piece}{ch}");
                    if !piece.is_empty() && self.width(f, &candidate)? > max {
                        pieces.push(std::mem::take(&mut piece));
                    }
                    piece.push(ch);
                }
                line = Some(piece);
                out.extend(pieces);
            }
            out.push(line.unwrap_or_default());
        }
        Ok(out)
    }
}

/// A measured row.
struct RowView<'b> {
    row: &'b Row,
    key_font: TextFont,
    value_font: TextFont,
    value: Vec<String>,
    swatch: Option<String>,
    y: f64,
    height: f64,
    line_height: f64,
    style: Option<Style>,
}

/// A measured box.
struct BoxView<'b> {
    b: &'b JsonBox,
    header_font: TextFont,
    header_height: f64,
    value_x: f64,
    rows: Vec<RowView<'b>>,
    width: f64,
    height: f64,
    style: Style,
}

/// `#rgb` or `#rrggbb`.
fn hex_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|h| matches!(h.len(), 3 | 6) && h.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// The checked style of each value a `class` or `style` names: its
/// classes' declarations in order (`classDef default` first for boxes),
/// then its own.
fn style_of(model: &Model, ast: &str, with_default: bool) -> Option<Style> {
    let styled = model.styled.iter().find(|s| s.ast == ast);
    let has_default = with_default && model.class_defs.iter().any(|(n, _)| n == "default");
    if styled.is_none() && !has_default {
        return None;
    }
    let mut declarations = vec![];
    let classes = has_default
        .then_some("default")
        .into_iter()
        .chain(styled.iter().flat_map(|s| s.classes.iter().map(String::as_str)));
    for class in classes {
        if let Some((_, styles)) = model.class_defs.iter().find(|(n, _)| n == class) {
            declarations.extend(styles.iter().cloned());
        }
    }
    declarations.extend(styled.iter().flat_map(|s| s.styles.iter().cloned()));
    Some(Style::checked(&declarations))
}

fn measure_box<'b>(b: &'b JsonBox, model: &Model, m: &Measure, max_value_width: f64, boxed: &[&str]) -> Result<BoxView<'b>> {
    let style = style_of(model, &b.ast, true).unwrap_or_default();
    let header_font = m.text_font(&style, Some(700), false);
    let header_height = match &b.header {
        Some(_) => m.line_height(&header_font)? + 2.0 * HEADER_PAD_Y,
        None => 0.0,
    };
    let mut y = header_height;
    let (mut key_width, mut value_width) = (0.0_f64, 0.0_f64);
    let mut rows = vec![];
    for row in &b.rows {
        let own = if boxed.contains(&row.ast.as_str()) {
            None
        } else {
            style_of(model, &row.ast, false)
        };
        let text_style = own.as_ref().map_or_else(|| style.clone(), |o| o.over(&style));
        let key_font = m.text_font(&text_style, None, false);
        let value_font = m.text_font(&text_style, None, row.kind == RowKind::Null);
        let key_w = match &row.key {
            Some(k) => m.width(&key_font, k)?,
            None => 0.0,
        };
        let value = m.wrap(&value_font, &row.lines, max_value_width)?;
        let line_height = m.line_height(&value_font)?;
        let swatch_text = row
            .swatch_text
            .as_deref()
            .or(row.lines.first().map(String::as_str))
            .filter(|_| row.lines.len() == 1);
        let swatch = swatch_text.filter(|t| row.kind == RowKind::String && hex_color(t)).map(str::to_owned);
        let offset = if swatch.is_some() { SWATCH + SWATCH_GAP } else { 0.0 };
        let fold = if row.folded { FOLD_AFTER } else { 0.0 };
        let mut widest = 0.0_f64;
        for line in &value {
            widest = widest.max(m.width(&value_font, line)?);
        }
        let key_height = if row.key.is_some() { m.line_height(&key_font)? } else { 0.0 };
        let height = key_height
            .max(line_height * value.len() as f64)
            .max(if swatch.is_some() { SWATCH } else { 0.0 })
            + 2.0 * ROW_PAD_Y;
        key_width = key_width.max(key_w);
        value_width = value_width.max(offset + widest + fold);
        rows.push(RowView {
            row,
            key_font,
            value_font,
            value,
            swatch,
            y,
            height,
            line_height,
            style: own,
        });
        y += height;
    }
    let keyed = rows.iter().any(|r| r.row.key.is_some());
    let value_x = PAD_X + if keyed { key_width + COLUMN_GAP } else { 0.0 };
    let header_width = match &b.header {
        Some(h) => m.width(&header_font, h)? + if b.stub { FOLD_AFTER } else { 0.0 },
        None => 0.0,
    };
    let width = (value_x + value_width).max(PAD_X + header_width) + PAD_X;
    // An empty box keeps a row's height.
    let height = if y > 0.0 { y } else { 2.0 * ROW_PAD_Y };
    Ok(BoxView {
        b,
        header_font,
        header_height,
        value_x,
        rows,
        width,
        height,
        style,
    })
}

/// A laid-out edge: its route, the box and row it leaves from, and
/// whether it stands for a YAML alias.
struct Route {
    points: Vec<flow::Point>,
    alias: bool,
    from: usize,
    row: usize,
}

/// Lays the boxes out with zonks-flow: their outlines and the routes.
fn layout(views: &[BoxView], direction: Direction) -> Result<(Vec<flow::Rect>, Vec<Route>, flow::Rect)> {
    let mut graph = flow::MeasuredGraph::default();
    for (i, v) in views.iter().enumerate() {
        let mut node = flow::Node::new(i as u32);
        node.label = v.b.path.clone();
        graph.add_node(node, flow::NodeMeasurement::new(i as u32, v.width, v.height));
    }
    let index = |ast: &str| views.iter().position(|v| v.b.ast == ast);
    let mut ends = vec![];
    for (i, v) in views.iter().enumerate() {
        for (r, rv) in v.rows.iter().enumerate() {
            let targets = rv.row.children.iter().map(|t| (t, false)).chain(rv.row.aliases.iter().map(|t| (t, true)));
            for (target, alias) in targets {
                let Some(t) = index(target) else {
                    continue;
                };
                let id = ends.len() as u32;
                let edge = flow::Edge::new(
                    id,
                    flow::Endpoint::Node(flow::NodeId(i as u32)),
                    flow::Endpoint::Node(flow::NodeId(t as u32)),
                );
                graph.add_edge(edge, flow::EdgeMeasurement::new(id));
                ends.push((i, r, alias));
            }
        }
    }
    let options = flow::LayoutOptions {
        direction: match direction {
            Direction::Lr => flow::Direction::Right,
            Direction::Rl => flow::Direction::Left,
            Direction::Tb => flow::Direction::Down,
            Direction::Bt => flow::Direction::Up,
        },
        node_spacing: 24.0,
        rank_spacing: 60.0,
        refinement: crate::engine::layout_refinement(),
        ..Default::default()
    };
    let mut request = flow::LayoutRequest::new(&graph, &options);
    request.meter = flow::meter::current();
    let scene = flow::layout(request)?.scene;
    let mut outlines = vec![flow::Rect::new(0.0, 0.0, 0.0, 0.0); views.len()];
    for n in &scene.nodes {
        outlines[n.id.0 as usize] = n.outline;
    }
    let routes = scene
        .edges
        .iter()
        .map(|e| {
            let (from, row, alias) = ends[e.id.0 as usize];
            Route {
                points: e.points.clone(),
                alias,
                from,
                row,
            }
        })
        .collect();
    Ok((outlines, routes, scene.bounds))
}

/// The route starting at its row's middle on a horizontal flow's side: a
/// short jog outside the box when the engine docked it elsewhere.
fn from_row(points: &[flow::Point], outline: flow::Rect, y: f64) -> Vec<flow::Point> {
    let (Some(&p0), Some(&p1)) = (points.first(), points.get(1)) else {
        return points.to_vec();
    };
    let on_side = (p0.x - outline.right()).abs() < 0.5 || (p0.x - outline.x).abs() < 0.5;
    if !on_side || (p0.y - y).abs() < 0.5 || (p1.x - p0.x).abs() < 1.0 {
        return points.to_vec();
    }
    let dx = (p1.x - p0.x).signum() * ((p1.x - p0.x).abs() / 2.0).min(10.0);
    let mut out = vec![
        flow::Point::new(p0.x, y),
        flow::Point::new(p0.x + dx, y),
        flow::Point::new(p0.x + dx, p0.y),
    ];
    out.extend_from_slice(&points[1..]);
    out
}

/// What painting reads.
struct Paint<'a> {
    dom: Dom,
    colors: &'a Colors,
    m: &'a Measure<'a>,
}

impl Paint<'_> {
    /// One line of text starting at `x`, centred on `y`.
    fn text(&mut self, parent: NodeId, text: &str, (x, y): (f64, f64), font: &TextFont, (class, fill): (&str, &str)) {
        if text.is_empty() {
            return;
        }
        let t = self.dom.append(parent, "text");
        self.dom.attr(t, "class", class);
        self.dom.attr_num(t, "x", x);
        self.dom.attr_num(t, "y", y);
        self.dom.attr(t, "dominant-baseline", "central");
        self.dom.attr(t, "fill", fill);
        if font.family != self.m.base.family {
            self.dom.attr(t, "font-family", &font.family);
        }
        if font.size != self.m.base.size {
            self.dom.attr(t, "font-size", format!("{}px", num(font.size)));
        }
        if font.weight != 400 {
            self.dom.attr(
                t,
                "font-weight",
                if font.weight == 700 {
                    "bold".to_owned()
                } else {
                    font.weight.to_string()
                },
            );
        }
        if font.italic {
            self.dom.attr(t, "font-style", "italic");
        }
        if text.starts_with(' ') || text.ends_with(' ') || text.contains("  ") {
            self.dom.attr(t, "xml:space", "preserve");
        }
        self.dom.text(t, text);
    }

    fn rule(&mut self, parent: NodeId, class: &str, x1: f64, x2: f64, y: f64, stroke: &str) {
        let p = self.dom.append(parent, "path");
        self.dom.attr(p, "class", class);
        self.dom.attr(p, "d", format!("M{},{}L{},{}", num(x1), num(y), num(x2), num(y)));
        self.dom.attr(p, "fill", "none");
        self.dom.attr(p, "stroke", stroke);
        self.dom.attr(p, "stroke-width", "1");
    }

    /// The collapsed marker: three dots ending the padding from the right.
    fn collapsed(&mut self, parent: NodeId, width: f64, cy: f64) {
        let g = self.dom.append(parent, "g");
        self.dom.attr(g, "class", "json-collapsed");
        let last = width - PAD_X - DOT / 2.0;
        for k in (0..3).rev() {
            let c = self.dom.append(g, "circle");
            self.dom.attr(c, "class", "json-collapsed-dot");
            self.dom.attr_num(c, "cx", last - f64::from(k) * (DOT + DOT_GAP));
            self.dom.attr_num(c, "cy", cy);
            self.dom.attr_num(c, "r", DOT / 2.0);
            self.dom.attr(c, "fill", &self.colors.collapsed);
        }
    }

    fn shape(&mut self, node: NodeId, style: &Style) {
        for (p, v) in &style.shape {
            self.dom.attr(node, p, v);
        }
    }
}

/// The SVG of `model` rendered as `id`.
pub(super) fn render(
    model: &Model,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let section = &cfg["json"];
    let max_value_width = crate::config::number_at(section.get("maxValueWidth"), 300.0, Some("json.maxValueWidth"));
    let collapse_depth = match section.get("collapseDepth") {
        None | Some(Value::Null) => None,
        Some(v) => Some(crate::config::number_at(Some(v), f64::NAN, Some("json.collapseDepth"))).filter(|n| !n.is_nan()),
    };
    let use_max_width = section.get("useMaxWidth").is_none_or(crate::config::js::truthy);
    let tv = &cfg["themeVariables"];
    let colors = Colors::of(tv);
    let book = fonts.book()?;
    let m = Measure {
        book,
        base: TextFont {
            family: tv["fontFamily"].as_str().unwrap_or("sans-serif").to_owned(),
            size: crate::diagrams::theme_px(tv, "fontSize", 16.0),
            weight: 400,
            italic: false,
        },
    };
    let boxes = super::boxes::boxes(model, collapse_depth);
    let boxed: Vec<&str> = boxes.iter().map(|b| b.ast.as_str()).collect();
    let views = boxes
        .iter()
        .map(|b| measure_box(b, model, &m, max_value_width, &boxed))
        .collect::<Result<Vec<_>>>()?;
    let (outlines, routes, bounds) = layout(&views, model.direction)?;
    let (dx, dy) = (PADDING - bounds.x, PADDING - bounds.y);
    let (width, height) = (bounds.width + 2.0 * PADDING, bounds.height + 2.0 * PADDING);
    let horizontal = matches!(model.direction, Direction::Lr | Direction::Rl);

    let mut p = Paint {
        dom: crate::diagrams::document::painted_root(id)?,
        colors: &colors,
        m: &m,
    };
    let svg = Dom::ROOT;
    let top = p.dom.children(svg)[0];
    p.dom.attr(top, "font-family", &m.base.family);
    p.dom.attr(top, "font-size", format!("{}px", num(m.base.size)));
    // Edges first, under the boxes.
    let mut ports: Vec<(usize, usize, f64, f64)> = vec![];
    if !routes.is_empty() {
        let g = p.dom.append(top, "g");
        p.dom.attr(g, "class", "json-edges");
        for alias in [false, true] {
            for r in routes.iter().filter(|r| r.alias == alias) {
                let outline = outlines[r.from];
                let rv = &views[r.from].rows[r.row];
                let row_y = outline.y + rv.y + rv.height / 2.0;
                let points = if horizontal {
                    from_row(&r.points, outline, row_y)
                } else {
                    r.points.clone()
                };
                if let Some(start) = points.first()
                    && !ports.iter().any(|(b, row, ..)| *b == r.from && *row == r.row)
                {
                    ports.push((r.from, r.row, start.x - outline.x, start.y - outline.y));
                }
                let d: String = points
                    .iter()
                    .enumerate()
                    .map(|(k, pt)| format!("{}{},{}", if k == 0 { 'M' } else { 'L' }, num(pt.x + dx), num(pt.y + dy)))
                    .collect();
                let path = p.dom.append(g, "path");
                p.dom.attr(path, "class", if alias { "json-edge json-alias" } else { "json-edge" });
                p.dom.attr(path, "d", d);
                p.dom.attr(path, "fill", "none");
                p.dom.attr(path, "stroke", &colors.edge);
                p.dom.attr(path, "stroke-width", num(EDGE_WIDTH));
                if alias {
                    p.dom.attr(path, "stroke-dasharray", "6,4");
                }
                p.dom.attr(path, "stroke-linejoin", "round");
            }
        }
    }
    let g = p.dom.append(top, "g");
    p.dom.attr(g, "class", "json-boxes");
    for (i, v) in views.iter().enumerate() {
        let o = outlines[i];
        let (w, h) = (o.width, o.height);
        let border = v
            .style
            .shape
            .iter()
            .find(|(k, _)| k == "stroke")
            .map_or(colors.border.clone(), |(_, s)| s.clone());
        let bg = p.dom.append(g, "g");
        p.dom.attr(bg, "class", "json-box");
        p.dom.attr(bg, "data-id", &v.b.path);
        p.dom.attr(bg, "transform", format!("translate({}, {})", num(o.x + dx), num(o.y + dy)));
        let rect = p.dom.append(bg, "rect");
        p.dom.attr(rect, "class", "json-box-outline");
        for (k, val) in [("x", 0.0), ("y", 0.0), ("width", w), ("height", h), ("rx", RADIUS), ("ry", RADIUS)] {
            p.dom.attr_num(rect, k, val);
        }
        p.dom.attr(rect, "fill", &colors.box_bkg);
        p.dom.attr(rect, "stroke", &border);
        p.dom.attr(rect, "stroke-width", "1");
        p.shape(rect, &v.style);
        let text_fill = |s: &Style, fallback: &str| s.color.clone().unwrap_or_else(|| fallback.to_owned());
        if let Some(header) = &v.b.header {
            let hb = v.header_height;
            let band = p.dom.append(bg, "path");
            p.dom.attr(band, "class", "json-header-bkg");
            let r = RADIUS.min(hb / 2.0);
            let bottom = if v.b.stub { h - r } else { hb };
            let d = if v.b.stub {
                format!(
                    "M0.5,{r0}A{r},{r},0,0,1,{r0x},0.5L{rx},0.5A{r},{r},0,0,1,{w5},{r0}L{w5},{b}A{r},{r},0,0,1,{rx},{h5}L{r0x},{h5}A{r},{r},0,0,1,0.5,{b}Z",
                    r0 = num(r + 0.5),
                    r0x = num(r + 0.5),
                    rx = num(w - r - 0.5),
                    w5 = num(w - 0.5),
                    b = num(bottom),
                    h5 = num(h - 0.5),
                    r = num(r),
                )
            } else {
                format!(
                    "M0.5,{hb}L0.5,{r0}A{r},{r},0,0,1,{r0},0.5L{rx},0.5A{r},{r},0,0,1,{w5},{r0}L{w5},{hb}Z",
                    hb = num(hb),
                    r0 = num(r + 0.5),
                    rx = num(w - r - 0.5),
                    w5 = num(w - 0.5),
                    r = num(r),
                )
            };
            p.dom.attr(band, "d", d);
            p.dom.attr(band, "fill", &colors.header_bkg);
            if !v.b.stub {
                p.rule(bg, "json-header-rule", 0.5, w - 0.5, hb, &border);
            }
            let fill = text_fill(&v.style, &colors.header_text);
            p.text(bg, header, (PAD_X, hb / 2.0), &v.header_font, ("json-header", &fill));
            if v.b.stub {
                p.collapsed(bg, w, hb / 2.0);
            }
        }
        for (k, rv) in v.rows.iter().enumerate() {
            let rg = p.dom.append(bg, "g");
            p.dom.attr(rg, "class", "json-row");
            p.dom.attr(rg, "data-id", &rv.row.path);
            if k > 0 {
                p.rule(rg, "json-row-separator", 0.5, w - 0.5, rv.y, &colors.separator);
            }
            if let Some(style) = rv.style.as_ref().filter(|s| !s.shape.is_empty()) {
                let band = p.dom.append(rg, "rect");
                p.dom.attr(band, "class", "json-row-bkg");
                p.dom.attr_num(band, "x", 1.0);
                p.dom.attr_num(band, "y", rv.y + 1.0);
                p.dom.attr_num(band, "width", (w - 2.0).max(0.0));
                p.dom.attr_num(band, "height", (rv.height - 2.0).max(0.0));
                p.dom.attr(band, "fill", "none");
                p.dom.attr(band, "stroke", "none");
                p.shape(band, style);
            }
            let cy = rv.y + rv.height / 2.0;
            let text_style = rv.style.clone().map_or_else(|| v.style.clone(), |o| o.over(&v.style));
            if let Some(key) = &rv.row.key {
                let (class, fill) = if rv.row.index {
                    ("json-key json-index", &colors.summary)
                } else {
                    ("json-key", &colors.key)
                };
                let fill = text_fill(&text_style, fill);
                p.text(rg, key, (PAD_X, cy), &rv.key_font, (class, &fill));
            }
            let mut x = v.value_x;
            if let Some(color) = &rv.swatch {
                let s = p.dom.append(rg, "rect");
                p.dom.attr(s, "class", "json-swatch");
                for (k, val) in [
                    ("x", x),
                    ("y", cy - SWATCH / 2.0),
                    ("width", SWATCH),
                    ("height", SWATCH),
                    ("rx", 3.0),
                    ("ry", 3.0),
                ] {
                    p.dom.attr_num(s, k, val);
                }
                p.dom.attr(s, "fill", color);
                p.dom.attr(s, "stroke", &colors.swatch_border);
                p.dom.attr(s, "stroke-width", "1");
                x += SWATCH + SWATCH_GAP;
            }
            let class = if rv.row.alias && rv.row.kind != RowKind::Alias {
                format!("json-value json-{} json-alias", rv.row.kind.class())
            } else {
                format!("json-value json-{}", rv.row.kind.class())
            };
            let fill = text_fill(&text_style, colors.value(rv.row.kind));
            let first = cy - rv.line_height * (rv.value.len() as f64 - 1.0) / 2.0;
            for (n, line) in rv.value.iter().enumerate() {
                p.text(rg, line, (x, first + n as f64 * rv.line_height), &rv.value_font, (&class, &fill));
            }
            if rv.row.folded {
                p.collapsed(rg, w, cy);
            } else if let Some(&(_, _, px, py)) = ports.iter().find(|(b, r, ..)| *b == i && *r == k) {
                let c = p.dom.append(rg, "circle");
                p.dom.attr(c, "class", "json-port");
                p.dom.attr_num(c, "cx", px);
                p.dom.attr_num(c, "cy", py);
                p.dom.attr_num(c, "r", PORT_RADIUS);
                p.dom.attr(c, "fill", &colors.box_bkg);
                p.dom.attr(c, "stroke", &border);
                p.dom.attr(c, "stroke-width", "2");
            }
        }
    }
    p.dom.attr(svg, "viewBox", format!("0 0 {} {}", num(width), num(height)));
    crate::diagrams::document::configure_size(&mut p.dom, svg, use_max_width, width, height);
    crate::diagrams::document::mermaid13_root(
        &mut p.dom,
        svg,
        cfg,
        (id, "mermaid mermaid-json", "json"),
        &model.acc_title,
        &model.acc_descr,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(p.dom.document(svg, true))
}
