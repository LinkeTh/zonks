//! Mermaid's pie chart: the pie grammar (`parser.rs`), `pieDb.ts` and
//! `pieRenderer.ts` on ports of d3-shape's `pie()` and `arc()` and
//! d3-path's three-digit output.
mod paint;
pub(crate) mod parser;

use crate::diagrams::label::{self, LabelText};
use crate::output::dom::{Dom, num};
use crate::text::fonts::FontBook;
use anyhow::{Context, Result};
use serde_json::Value;
use std::f64::consts::{PI, TAU};
use zonks_num::math as jsmath;

const MARGIN: f64 = 40.0;
const LEGEND_RECT_SIZE: f64 = 18.0;
const LEGEND_SPACING: f64 = 4.0;
const HEIGHT: f64 = 450.0;

/// `getBoundingClientRect().width` of an SVG text.
fn client_width(book: &FontBook, family: &str, size: f64, text: &str) -> Result<f64> {
    // Only XML white space collapses; other spaces have width.
    if text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
        return Ok(0.0);
    }
    let font = book.font_or_standard(family, 400, false, size)?;
    let b = crate::text::measure::svg_text_box_at(book, &[(font, text.to_owned())], 0.0)?;
    Ok(b.width)
}

/// The SVG for `source` rendered as `id`.
pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let parser::Db {
        common: crate::parse::common::CommonDb {
            title,
            acc_title,
            acc_description,
        },
        show_data,
        sections,
    } = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let sections: Vec<(LabelText, f64)> = sections.into_iter().map(|s| (s.label, s.value)).collect();
    let pc = &cfg["pie"];
    let theme = &cfg["themeVariables"];
    let number = |key: &str, default: f64| crate::config::number_or(pc.get(key), default);
    let text_position = number("textPosition", 0.75);
    let donut = number("donutHole", 0.0);
    let inner_hole = if donut > 0.0 && donut <= 0.9 { donut } else { 0.0 };
    let legend_position = pc.get("legendPosition").and_then(Value::as_str).unwrap_or("right");
    let highlight = pc.get("highlightSlice").and_then(Value::as_str);
    let use_max_width = pc.get("useMaxWidth").is_some_and(crate::config::js::truthy);
    // `parseFontSize(themeVariables.pieOuterStrokeWidth)[0] ?? 2`.
    let outer_stroke = crate::config::js::parse_font_size(&theme["pieOuterStrokeWidth"]).unwrap_or(2.0);
    let radius = HEIGHT.min(HEIGHT) / 2.0 - MARGIN;
    // Themes may leave colours undefined (dark has no `pie12`): d3 then
    // removes the attribute or style.
    // A colour that is not text is left undefined too.
    let colors: Vec<Option<String>> = (1..=12).map(|i| theme[format!("pie{i}")].as_str().map(str::to_owned)).collect();
    // `scaleOrdinal(colors).domain(labels)`.
    let color = |label: &str| -> Option<&str> {
        let i = sections.iter().position(|(l, _)| **l == *label).unwrap_or(0);
        colors[i % colors.len()].as_deref()
    };
    theme["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let paint = paint::Theme::new(cfg)?;
    let family = paint.family.clone();
    let book = fonts.book()?;
    // Mermaid 13's `pieSum` (D226): values whose sum overflows are first
    // divided by the largest, so the slices still share the pie. The
    // legend keeps the values as written.
    let unit = {
        let sum: f64 = sections.iter().map(|s| s.1).sum();
        if sum.is_finite() {
            1.0
        } else {
            zonks_num::math::max_of(sections.iter().map(|s| s.1))
        }
    };
    let shares: Vec<(&str, f64)> = sections.iter().map(|(l, v)| (&**l, v / unit)).collect();
    // `createPieArcs`: values of at least 1%, unsorted.
    let total: f64 = shares.iter().map(|s| s.1).sum();
    let data: Vec<&(&str, f64)> = shares.iter().filter(|(_, v)| (v / total) * 100.0 >= 1.0).collect();
    let mut arc_sum = 0.0;
    for (_, v) in &data {
        if *v > 0.0 {
            arc_sum += v;
        }
    }
    let k = if arc_sum != 0.0 && !arc_sum.is_nan() { TAU / arc_sum } else { 0.0 };
    let mut arcs = vec![];
    let mut a0 = 0.0;
    for (label, v) in &data {
        let a1 = a0 + if *v > 0.0 { v * k } else { 0.0 };
        arcs.push((*label, *v, a0, a1));
        a0 = a1;
    }
    let sum = total;
    // `toFixed(0)` of a percentage: half up.
    let percent = |v: f64| zonks_num::number::to_fixed(zonks_num::math::round((v / sum) * 100.0), 0);
    let mut shown = vec![];
    for a in arcs {
        if percent(a.1)? != "0" {
            shown.push(a);
        }
    }
    // The DOM.
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let root = Dom::ROOT;
    let group = dom.append(root, "g");
    dom.attr(group, "transform", format!("translate({},{})", num(HEIGHT / 2.0), num(HEIGHT / 2.0)));
    let pie = dom.append(group, "g");
    let circle = dom.append(pie, "circle");
    dom.attr(circle, "cx", "0");
    dom.attr(circle, "cy", "0");
    dom.attr_num(circle, "r", radius + outer_stroke / 2.0);
    dom.attr(circle, "class", "pieOuterCircle");
    paint.outer().write(&mut dom, circle, None);
    for &(label, _, s, e) in &shown {
        let p = dom.append(pie, "path");
        dom.attr(p, "d", crate::svg::d3_arc::arc_path(inner_hole * radius, radius, s, e));
        if let Some(c) = color(label) {
            dom.attr(p, "fill", c);
        }
        let mut class = "pieCircle".to_owned();
        if highlight == Some("hover") {
            class.push_str(" highlightedOnHover");
        } else if highlight == Some(label) {
            class.push_str(" highlighted");
        }
        dom.attr(p, "class", class);
        paint
            .slice(highlight == Some(label) && highlight != Some("hover"))
            .write(&mut dom, p, None);
    }
    for &(_, v, s, e) in &shown {
        let t = dom.append(pie, "text");
        dom.text(t, &format!("{}%", percent(v)?));
        // `labelArcGenerator.centroid(datum)`.
        let r = (radius * text_position + radius * text_position) / 2.0;
        let a = (s + e) / 2.0 - PI / 2.0;
        dom.attr(
            t,
            "transform",
            format!("translate({},{})", num(jsmath::cos(a) * r), num(jsmath::sin(a) * r)),
        );
        dom.attr(t, "class", "slice");
        paint.section().write(&mut dom, t, None);
    }
    // Mermaid 13 lays the title and the legend entries out with its
    // inline boxes: `$$…$$` formulas and Font Awesome icons.
    use crate::text::inline;
    let title_size = paint.title_size;
    let title_label = label::label(book, icons, inline::LabelFont::new(&family, title_size), &title, Default::default())?;
    let title_rise = label::extra_height(title_label.as_ref());
    match &title_label {
        Some(label) => {
            let g = inline::append(
                &mut dom,
                group,
                label,
                &inline::Placed {
                    // Its last line keeps the title's place.
                    y: -(HEIGHT - 50.0) / 2.0 - title_rise,
                    anchor: inline::Anchor::Middle,
                    class: "pieTitleText",
                    color: paint.title_color.as_deref(),
                    ..Default::default()
                },
            )?;
            paint.title().write(&mut dom, g, None);
            crate::output::paint::inline_styles(&mut dom, g, &|d, n| (n != g).then(|| paint.label_rules(d, n, false)).flatten());
        }
        None => {
            let title_text = dom.append(group, "text");
            dom.text(title_text, &title);
            dom.attr(title_text, "x", "0");
            dom.attr_num(title_text, "y", -(HEIGHT - 50.0) / 2.0);
            dom.attr(title_text, "class", "pieTitleText");
            paint.title().write(&mut dom, title_text, None);
        }
    }
    let legend_size = paint.legend_size;
    let mut legends = vec![];
    let mut longest = 0.0_f64;
    let labels: Vec<LabelText> = sections
        .iter()
        .map(|(l, v)| if show_data { l.suffixed(&format!(" [{}]", num(*v))) } else { l.clone() })
        .collect();
    let legend_labels = labels
        .iter()
        .map(|l| label::label(book, icons, inline::LabelFont::new(&family, legend_size), l, Default::default()))
        .collect::<Result<Vec<_>>>()?;
    for (i, (label, _)) in sections.iter().enumerate() {
        let g = dom.append(group, "g");
        dom.attr(g, "class", "legend");
        let rect = dom.append(g, "rect");
        dom.attr_num(rect, "width", LEGEND_RECT_SIZE);
        dom.attr_num(rect, "height", LEGEND_RECT_SIZE);
        // An invalid colour leaves the swatch unstyled.
        if let Some(c) = color(label).and_then(crate::theme::classes::css_color) {
            crate::output::paint::Paint::inline(&[("fill", &c), ("stroke", &c)]).write(&mut dom, rect, None);
        }
        if let Some(laid) = &legend_labels[i] {
            let label = inline::append(
                &mut dom,
                g,
                laid,
                &inline::Placed {
                    x: LEGEND_RECT_SIZE + LEGEND_SPACING,
                    y: LEGEND_RECT_SIZE - LEGEND_SPACING,
                    color: paint.legend_color.as_deref(),
                    ..Default::default()
                },
            )?;
            crate::output::paint::inline_styles(&mut dom, label, &|d, n| paint.label_rules(d, n, true));
        } else {
            let t = dom.append(g, "text");
            dom.attr_num(t, "x", LEGEND_RECT_SIZE + LEGEND_SPACING);
            dom.attr_num(t, "y", LEGEND_RECT_SIZE - LEGEND_SPACING);
            dom.text(t, &labels[i]);
            paint.legend_text().write(&mut dom, t, None);
        }
        legends.push(g);
    }
    let n = sections.len() as f64;
    let legend_height = LEGEND_RECT_SIZE + LEGEND_SPACING;
    // A label broken into lines moves the entries below it down.
    let mut below = 0.0;
    let rows: Vec<f64> = legend_labels
        .iter()
        .enumerate()
        .map(|(i, laid)| {
            let row = i as f64 * legend_height + below;
            below += label::extra_height(laid.as_ref());
            row
        })
        .collect();
    let total_legend_height = n * legend_height + below;
    let mut chart_height = HEIGHT;
    let mut chart_width = HEIGHT + MARGIN;
    // The legend texts' widths.
    let place = |longest: f64, i: usize| -> (f64, f64) {
        let row = rows[i];
        match legend_position {
            "center" => (-longest / 2.0 - (LEGEND_RECT_SIZE + LEGEND_SPACING), row - total_legend_height / 2.0),
            "top" => (-longest / 2.0 - (LEGEND_RECT_SIZE + LEGEND_SPACING), row - radius),
            "bottom" => (-longest / 2.0 - (LEGEND_RECT_SIZE + LEGEND_SPACING), row - (-radius - legend_height)),
            "left" => (-radius - (LEGEND_RECT_SIZE + LEGEND_SPACING), row - total_legend_height / 2.0),
            _ => (12.0 * LEGEND_RECT_SIZE, row - total_legend_height / 2.0),
        }
    };
    // Measured before the legend moves: at the group's origin.
    for (label, laid) in labels.iter().zip(&legend_labels) {
        let w = match laid {
            Some(laid) => laid.width,
            None => client_width(book, &family, legend_size, label)?,
        };
        longest = longest.max(w);
    }
    for (i, &g) in legends.iter().enumerate() {
        let (h, v) = place(longest, i);
        let transform = if legend_position == "top" {
            format!("translate({}, {})", num(h), num(v))
        } else {
            format!("translate({},{})", num(h), num(v))
        };
        dom.attr(g, "transform", transform);
    }
    match legend_position {
        "top" => {
            chart_height += total_legend_height;
            dom.attr(pie, "transform", format!("translate(0, {})", num(total_legend_height + legend_height)));
        }
        "bottom" => chart_height += total_legend_height,
        "left" => {
            chart_width += LEGEND_RECT_SIZE + LEGEND_SPACING + longest;
            dom.attr(
                pie,
                "transform",
                format!("translate({}, 0)", num(longest + LEGEND_RECT_SIZE + LEGEND_SPACING)),
            );
        }
        "center" => {}
        _ => chart_width += LEGEND_RECT_SIZE + LEGEND_SPACING + longest,
    }
    // The title, centred by its `text-anchor: middle` class.
    let title_width = match &title_label {
        Some(label) => label.width,
        None => client_width(book, &family, title_size, &title)?,
    };
    let left = HEIGHT / 2.0 - title_width / 2.0;
    let right = HEIGHT / 2.0 + title_width / 2.0;
    let view_x = 0.0_f64.min(left);
    let view_right = chart_width.max(right);
    let total_width = view_right - view_x;
    let view_height = chart_height + title_rise;
    dom.attr(
        root,
        "viewBox",
        format!("{} {} {} {}", num(view_x), num(0.0 - title_rise), num(total_width), num(view_height)),
    );
    crate::diagrams::document::configure_size(&mut dom, root, use_max_width, total_width, view_height);
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        &config.resolved.config,
        (id, "mermaid mermaid-pie", "pie"),
        &acc_title,
        &acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

/// [`super::theme_px`], warning when the theme sets an unreadable size
/// (Mermaid writes it into the stylesheet, where the browser drops it).
fn font_size(theme: &Value, key: &str, default: f64) -> f64 {
    if let Some(v) = theme.get(key).filter(|v| !v.is_null() && super::px_size(Some(v)).is_none()) {
        crate::engine::warn(
            crate::engine::WarningKind::InvalidSetting,
            format!("`themeVariables.{key}` is {v}, not a pixel size; {default}px is used"),
        );
    }
    super::theme_px(theme, key, default)
}

#[cfg(test)]
mod tests;
