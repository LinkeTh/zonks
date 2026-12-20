//! Mermaid's timeline: its grammar (`parser.rs`), `timelineDb.js`, the horizontal
//! (`timelineRenderer.ts`) and vertical (`timelineRendererVertical.ts`)
//! renderers on `svgDraw.js`.
pub(crate) mod db;
mod draw;
mod horizontal;
mod parser;
mod vertical;

use crate::output::dom::bbox::Boxes;
use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds as Rect;
use crate::text::fonts::{Font, FontBook};
use anyhow::{Context, Result};
use db::Db;
use horizontal::horizontal;
use serde_json::Value;
use vertical::vertical_layout;

/// The drawing context.
struct Draw<'a> {
    dom: Dom,
    boxes: Boxes,
    book: &'a FontBook<'a>,
    font: Font,
    /// The root's font (normal weight) for the virtual measurements.
    root_font: Font,
    family: String,
    /// `conf.fontSize` as a number (`'16px'` without the unit), and as given.
    font_size: f64,
    font_size_raw: Value,
    theme: String,
    max_sections: i64,
    node_count: usize,
    /// The marker and path id prefix: the render id.
    id: String,
    /// The first `<defs>` and whether the drop shadow exists.
    defs: NodeId,
    drop_shadow: bool,
    /// [`Draw::measured`]'s memo: per text and width (bits), the fonts'
    /// lines and boxes.
    measured: Measured,
}

type Measured = rustc_hash::FxHashMap<(String, u64), Vec<(Font, std::rc::Rc<[String]>, Option<Rect>)>>;

/// A `Block` node: what `drawNode` reads and writes.
struct Node {
    descr: String,
    width: f64,
    padding: f64,
    max_height: f64,
}

/// The SVG for `source` rendered as `id`.
/// The database of a timeline source.
pub(crate) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<Db<'c>> {
    let mut db = Db::new(cfg);
    // `db.setDiagramTitle?.(title)`: the timeline db has none, so a
    // frontmatter title is ignored.
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let theme = cfg.get("theme").and_then(Value::as_str).unwrap_or("").to_owned();
    let tv = &cfg["themeVariables"];
    // Redux themes give the section texts their `fontWeight`.
    let weight = section_weight(&theme, tv);
    let font_size = conf_font_size(cfg);
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned();
    let book = fonts.book()?;
    let font = book.font_or_standard(&family, weight, false, css_size)?;
    let max_sections = theme_color_limit(tv);
    let vertical = db.direction == "TD";
    let mut d = Draw {
        dom: crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?,
        boxes: Boxes::default(),
        book,
        font,
        root_font: book.font_or_standard(&family, 400, false, css_size)?,
        family: family.clone(),
        font_size,
        font_size_raw: cfg.get("fontSize").cloned().unwrap_or(Value::Null),
        theme: theme.clone(),
        max_sections,
        node_count: 0,
        // Mermaid's vertical renderer passes no id (`undefined-node-0`,
        // `undefined-arrowhead`, colliding between diagrams); the intent is
        // the render id, as the horizontal renderer uses.
        id: id.to_owned(),
        defs: 0,
        drop_shadow: false,
        measured: Measured::default(),
    };
    let root = Dom::ROOT;
    d.dom.append(root, "g");
    // `initGraphics(svg, id)`.
    let defs = init_graphics(&mut d);
    let left_margin = crate::config::number_or(cfg.pointer("/timeline/leftMargin"), 50.0);
    let multicolor = !cfg.pointer("/timeline/disableMulticolor").is_some_and(crate::config::js::truthy);
    let tasks = db.tasks.clone();
    let sections = db.sections.clone();
    if vertical {
        vertical_layout(&mut d, &tasks, &sections, left_margin, multicolor, &db.title)?;
    } else {
        horizontal(&mut d, &tasks, &sections, left_margin, multicolor, &db.title, id)?;
    }
    // Only the horizontal renderer adds the gradient.
    if !vertical && tv.get("useGradient").is_some_and(crate::config::js::truthy) && theme != "neutral" {
        draw_gradient(&mut d, defs, id, tv)?;
    }
    // `setupGraphViewbox(undefined, svg, padding, useMaxWidth)`.
    setup_viewbox(&mut d, cfg)?;
    d.dom.attr(root, "role", "graphics-document document");
    d.dom.attr(root, "aria-roledescription", "timeline");
    // `timelineDb` has no `getAccTitle`/`getAccDescription` (they live on
    // `getCommonDb()`): no accessibility markup.
    Ok(crate::diagrams::document::finish(&d.dom, root))
}

/// The section texts' weight: the redux themes' `fontWeight` (an
/// unreadable one is 400).
fn section_weight(theme: &str, tv: &Value) -> u16 {
    if !theme.contains("redux") {
        return 400;
    }
    match &tv["fontWeight"] {
        Value::Number(n) => n.as_u64().and_then(|w| u16::try_from(w).ok()),
        Value::String(s) if s == "bold" => Some(700),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
    .unwrap_or(400)
}

/// `conf.fontSize?.replace('px', '')` used as a number; an unreadable or
/// negative size is the default.
fn conf_font_size(cfg: &Value) -> f64 {
    match cfg.get("fontSize") {
        Some(Value::String(s)) => s.replacen("px", "", 1).parse().ok(),
        other => other.and_then(Value::as_f64),
    }
    .filter(|n: &f64| n.is_finite() && *n >= 0.0)
    .unwrap_or_else(|| crate::config::number_or_default(None, "fontSize"))
}

/// `THEME_COLOR_LIMIT ?? 12`, used with `%` (strings coerce); 0 or an
/// unreadable limit is 12.
fn theme_color_limit(tv: &Value) -> i64 {
    match tv.get("THEME_COLOR_LIMIT") {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
    .filter(|n| *n != 0)
    .unwrap_or(12)
}

/// `initGraphics(svg, id)`: the arrowhead marker in the `<defs>`.
fn init_graphics(d: &mut Draw) -> NodeId {
    let defs = d.dom.append(Dom::ROOT, "defs");
    d.defs = defs;
    let marker = d.dom.append(defs, "marker");
    let marker_id = format!("{}-arrowhead", d.id);
    for (k, v) in [
        ("id", marker_id.as_str()),
        ("refX", "5"),
        ("refY", "2"),
        ("markerWidth", "6"),
        ("markerHeight", "4"),
        ("orient", "auto"),
    ] {
        d.dom.attr(marker, k, v);
    }
    let mp = d.dom.append(marker, "path");
    d.dom.attr(mp, "d", "M 0,0 V 4 L6,2 Z");
    defs
}

/// The gradient.
fn draw_gradient(d: &mut Draw, defs: NodeId, id: &str, tv: &Value) -> Result<()> {
    let g = d.dom.append(defs, "linearGradient");
    for (k, v) in [
        ("id", format!("{id}-gradient")),
        ("gradientUnits", "objectBoundingBox".into()),
        ("x1", "0%".into()),
        ("y1", "0%".into()),
        ("x2", "100%".into()),
        ("y2", "0%".into()),
    ] {
        d.dom.attr(g, k, v);
    }
    for (offset, key) in [("0%", "gradientStart"), ("100%", "gradientStop")] {
        let s = d.dom.append(g, "stop");
        d.dom.attr(s, "offset", offset);
        if let Some(color) = crate::config::js::attr_value(tv.get(key)) {
            d.dom.attr(s, "stop-color", color);
        }
        d.dom.attr(s, "stop-opacity", "1");
    }
    Ok(())
}

/// `setupGraphViewbox(undefined, svg, padding, useMaxWidth)`.
fn setup_viewbox(d: &mut Draw, cfg: &Value) -> Result<()> {
    let root = Dom::ROOT;
    let padding = crate::config::number_or(cfg.pointer("/timeline/padding"), 50.0);
    let use_max_width = cfg.pointer("/timeline/useMaxWidth").is_some_and(crate::config::js::truthy);
    // A wide title widens the drawing by its own measured advance (four
    // x-heights, bold); Chromium's `4ex` advance differs slightly.
    let b = d.boxes.of(&d.dom, root).context("empty timeline")?;
    let (w, h) = (b.w + padding * 2.0, b.h + padding * 2.0);
    if use_max_width {
        d.dom.attr(root, "style", format!("max-width: {}px;", num(w)));
    } else {
        d.dom.attr_num(root, "height", h);
        d.dom.attr_num(root, "width", w);
    }
    d.dom.attr(
        root,
        "viewBox",
        format!("{} {} {} {}", num(b.x - padding), num(b.y - padding), num(w), num(h)),
    );
    Ok(())
}
