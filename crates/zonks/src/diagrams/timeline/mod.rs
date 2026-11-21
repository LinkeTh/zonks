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
use anyhow::{Context, Result, bail, ensure};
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
    look: String,
    max_sections: i64,
    node_count: usize,
    /// The marker and path id prefix: the render id.
    id: String,
    /// The title `<text>`, once drawn.
    title: Option<NodeId>,
    /// The first `<defs>` and whether the drop shadow exists.
    defs: NodeId,
    drop_shadow: bool,
}

/// A `Block` node: what `drawNode` reads and writes.
struct Node {
    descr: String,
    width: f64,
    padding: f64,
    max_height: f64,
}

/// The SVG for `source` rendered as `id`.
/// The database of a timeline source.
pub(crate) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &Value) -> Result<Db> {
    let mut db = Db::new(cfg.clone());
    // `db.setDiagramTitle?.(title)`: the timeline db has none, so a
    // frontmatter title is ignored.
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let theme = cfg.get("theme").and_then(Value::as_str).unwrap_or("").to_owned();
    let look = cfg.get("look").and_then(Value::as_str).unwrap_or("classic").to_owned();
    let tv = &cfg["themeVariables"];
    // Redux themes give the section texts their `fontWeight`.
    let weight = section_weight(&theme, tv)?;
    let font_size = conf_font_size(cfg)?;
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?.to_owned();
    let book = fonts.book()?;
    let font = book.font_or_standard(&family, weight, false, css_size)?;
    let max_sections = theme_color_limit(tv)?;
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
        look: look.clone(),
        max_sections,
        node_count: 0,
        // Mermaid's vertical renderer passes no id (`undefined-node-0`,
        // `undefined-arrowhead`, colliding between diagrams); the intent is
        // the render id, as the horizontal renderer uses.
        id: id.to_owned(),
        title: None,
        defs: 0,
        drop_shadow: false,
    };
    let root = Dom::ROOT;
    d.dom.append(root, "g");
    // `initGraphics(svg, id)`.
    let defs = init_graphics(&mut d);
    let left_margin = match cfg.pointer("/timeline/leftMargin") {
        None | Some(Value::Null) => 50.0,
        Some(v) => v.as_f64().context("numeric timeline.leftMargin")?,
    };
    let multicolor = !cfg.pointer("/timeline/disableMulticolor").is_some_and(crate::config::js::truthy);
    let tasks = db.tasks.clone();
    let sections = db.sections.clone();
    if vertical {
        vertical_layout(&mut d, &tasks, &sections, left_margin, multicolor, &db.title)?;
    } else {
        horizontal(&mut d, &tasks, &sections, left_margin, multicolor, &db.title, id)?;
    }
    // Only the horizontal renderer adds the gradient.
    if !vertical && look == "neo" && tv.get("useGradient").is_some_and(crate::config::js::truthy) && theme != "neutral" {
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

/// The section texts' weight: the redux themes' `fontWeight`.
fn section_weight(theme: &str, tv: &Value) -> Result<u16> {
    Ok(if theme.contains("redux") {
        match &tv["fontWeight"] {
            Value::Number(n) => n.as_u64().and_then(|w| u16::try_from(w).ok()),
            Value::String(s) if s == "bold" => Some(700),
            Value::String(s) if s == "normal" => Some(400),
            Value::String(s) => s.parse().ok(),
            _ => None,
        }
        .context("unsupported themeVariables.fontWeight")?
    } else {
        400
    })
}

/// `conf.fontSize?.replace('px', '')` used as a number.
fn conf_font_size(cfg: &Value) -> Result<f64> {
    Ok(match cfg.get("fontSize") {
        Some(Value::Number(n)) => n.as_f64().context("fontSize")?,
        Some(Value::String(s)) => s.replacen("px", "", 1).parse().with_context(|| format!("unsupported fontSize {s:?}"))?,
        _ => bail!("timelines without a fontSize are not implemented"),
    })
}

/// `THEME_COLOR_LIMIT ?? 12`, used with `%` (strings coerce).
fn theme_color_limit(tv: &Value) -> Result<i64> {
    let max_sections = match tv.get("THEME_COLOR_LIMIT") {
        None | Some(Value::Null) => 12,
        Some(Value::Number(n)) => n.as_i64().context("integer THEME_COLOR_LIMIT")?,
        Some(Value::String(s)) => s.trim().parse::<i64>().with_context(|| format!("unsupported THEME_COLOR_LIMIT {s:?}"))?,
        Some(other) => bail!("unsupported THEME_COLOR_LIMIT {other}"),
    };
    ensure!(max_sections != 0, "THEME_COLOR_LIMIT 0 (section-NaN classes) is not implemented");
    Ok(max_sections)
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

/// The neo look's gradient.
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
        d.dom
            .attr(s, "stop-color", tv[key].as_str().with_context(|| format!("themeVariables.{key}"))?);
        d.dom.attr(s, "stop-opacity", "1");
    }
    Ok(())
}

/// `setupGraphViewbox(undefined, svg, padding, useMaxWidth)`.
fn setup_viewbox(d: &mut Draw, cfg: &Value) -> Result<()> {
    let root = Dom::ROOT;
    let padding = match cfg.pointer("/timeline/padding") {
        None | Some(Value::Null) => 50.0,
        Some(v) => v.as_f64().context("numeric timeline.padding")?,
    };
    let use_max_width = cfg.pointer("/timeline/useMaxWidth").is_some_and(crate::config::js::truthy);
    let b = d.boxes.of(&d.dom, root).context("empty timeline")?;
    // The title's advance in `4ex` disagrees with the vertical goldens
    // (Chromium's size is slightly smaller than four x-heights); its left
    // edge agrees. A title that ends the drawing on the right fails.
    if let Some(t) = d.title {
        let without = d.boxes.without(&d.dom, root, t);
        ensure!(
            without.is_some_and(|w| w.x + w.w == b.x + b.w),
            "timeline titles that end beyond the drawing are not implemented"
        );
    }
    let (w, h) = (b.w + padding * 2.0, b.h + padding * 2.0);
    if use_max_width {
        d.dom.attr(root, "style", format!("max-width: {}px;", num(w)));
    } else {
        d.dom.attr(root, "height", num(h));
        d.dom.attr(root, "width", num(w));
    }
    d.dom.attr(
        root,
        "viewBox",
        format!("{} {} {} {}", num(b.x - padding), num(b.y - padding), num(w), num(h)),
    );
    Ok(())
}
