//! `vennRenderer.ts`: the areas, the text nodes and the restyling of the
//! circles and intersections.

use super::vennjs::{self, Circle};
use super::{Db, StyleEntry, Subset, TextNode, as_area, theme};
use crate::output::dom::{Dom, NodeId, num};
use crate::parse::js_sort;
use crate::svg::values::css_number;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

/// A user `fill-opacity` or `stroke-width` through CSSOM's `setProperty`,
/// as Chromium serializes it: numbers in six significant digits (clamped
/// to the `float` range), `stroke-width` lengths and percentages,
/// `fill-opacity` percentages as numbers, the CSS-wide keywords. A value
/// CSSOM rejects (`5 px`, the parser's reading of `5px`; a negative width;
/// several tokens; injected declarations) is `None` with a warning: Mermaid
/// draws without it. Escapes, comments, functions (`calc()`, `var()`) and
/// newer units fail explicitly.
fn cssom_value(property: &str, value: &str) -> Result<Option<String>> {
    let unsupported = || format!("the venn style {property}:{value:?} is not implemented");
    let v = value.trim_matches([' ', '\t', '\n', '\r', '\x0c']);
    ensure!(!v.contains(['\\', '/', '(']), unsupported());
    let keyword = v.to_ascii_lowercase();
    if ["inherit", "initial", "unset", "revert", "revert-layer"].contains(&keyword.as_str()) {
        return Ok(Some(keyword));
    }
    let width = property == "stroke-width";
    let accepted = match css_dimension(v) {
        None => None,
        Some((x, unit)) => {
            let x = x.clamp(-f64::from(f32::MAX), f64::from(f32::MAX));
            let unit = unit.to_ascii_lowercase();
            match unit.as_str() {
                _ if width && x < 0.0 => None,
                "" => Some(css_number(x)),
                "%" if !width => Some(css_number(x / 100.0)),
                "%" | "px" | "cm" | "mm" | "q" | "in" | "pt" | "pc" | "em" | "rem" | "ex" | "ch" | "vw" | "vh" | "vmin" | "vmax" if width => {
                    Some(format!("{}{unit}", css_number(x)))
                }
                u if width && u.bytes().all(|b| b.is_ascii_alphabetic()) => bail!(unsupported()),
                _ => None,
            }
        }
    };
    if accepted.is_none() {
        crate::engine::warn(
            crate::engine::WarningKind::UnsupportedStyle,
            format!("the venn style {property}:{value:?} is no valid CSS value; it is dropped as in Mermaid"),
        );
    }
    Ok(accepted)
}

/// A CSS number token at the start of `v` and the rest (its unit).
fn css_dimension(v: &str) -> Option<(f64, &str)> {
    let b = v.as_bytes();
    let digits = |i: &mut usize| {
        let start = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > start
    };
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let int = digits(&mut i);
    let mut j = i + 1;
    let frac = b.get(i) == Some(&b'.') && digits(&mut j);
    if frac {
        i = j;
    }
    if !int && !frac {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        if digits(&mut j) {
            i = j;
        }
    }
    Some((v[..i].parse().ok()?, &v[i..]))
}

/// d3's `schemeCategory10` (venn.js's default colour scheme).
const CATEGORY10: [&str; 10] = [
    "#1f77b4", "#ff7f0e", "#2ca02c", "#d62728", "#9467bd", "#8c564b", "#e377c2", "#7f7f7f", "#bcbd22", "#17becf",
];

/// `buildStyleByKey`: the style statements merged per set key.
pub(super) struct StyleMap(Vec<(String, Vec<(String, String)>)>);

impl StyleMap {
    pub(super) fn new(statements: &[StyleEntry]) -> Self {
        let mut style_by_key: Vec<(String, Vec<(String, String)>)> = vec![];
        for (targets, styles) in statements {
            let key = targets.join("|");
            match style_by_key.iter_mut().find(|s| s.0 == key) {
                Some(s) => {
                    for (k, v) in styles {
                        match s.1.iter_mut().find(|e| e.0 == *k) {
                            Some(e) => e.1 = v.clone(),
                            None => s.1.push((k.clone(), v.clone())),
                        }
                    }
                }
                None => style_by_key.push((key, styles.clone())),
            }
        }
        Self(style_by_key)
    }

    /// The `prop` style of the sets `key`.
    pub(super) fn get(&self, key: &str, prop: &str) -> Option<String> {
        self.0
            .iter()
            .find(|s| s.0 == key)
            .and_then(|s| s.1.iter().find(|e| e.0 == prop))
            .map(|e| e.1.clone())
    }
}

/// The chart's areas: a group with its path and label per subset, in
/// d3's category colours.
pub(super) fn draw_areas(
    dom: &mut Dom,
    group: NodeId,
    data: &[Subset],
    circles: &vennjs::Circles,
    centres: &[(String, vennjs::Pt)],
) -> Result<Vec<(NodeId, NodeId, NodeId)>> {
    let mut colour_map: Vec<(String, &'static str)> = vec![];
    let mut colour_index = 0;
    let mut colours = |key: &str| -> &'static str {
        if let Some(c) = colour_map.iter().find(|c| c.0 == key) {
            return c.1;
        }
        let c = CATEGORY10[colour_index];
        colour_map.push((key.to_owned(), c));
        colour_index = (colour_index + 1) % CATEGORY10.len();
        c
    };
    // `if (datum.label) labels[datum.sets] = datum.label`: empty labels
    // keep the identifier.
    let labels: Vec<(String, String)> = data
        .iter()
        .filter_map(|d| d.label.clone().filter(|l| !l.is_empty()).map(|l| (d.sets.join(","), l)))
        .collect();
    let label_of = |d: &Subset| -> Option<String> {
        let key = d.sets.join(",");
        if let Some(l) = labels.iter().rev().find(|l| l.0 == key) {
            return Some(l.1.clone());
        }
        (d.sets.len() == 1).then(|| d.sets[0].clone())
    };
    let mut groups: Vec<(NodeId, NodeId, NodeId)> = vec![];
    for d in data {
        let g = dom.append(group, "g");
        let kind = if d.sets.len() == 1 { "circle" } else { "intersection" };
        dom.attr(g, "class", format!("venn-area venn-{kind}"));
        dom.attr(g, "data-venn-sets", d.sets.join("_"));
        let p = dom.append(g, "path");
        let t = dom.append(g, "text");
        dom.attr(t, "class", "label");
        dom.attr(t, "text-anchor", "middle");
        dom.attr(t, "dy", ".35em");
        dom.style(p, "fill-opacity", Some("0"))?;
        let key = d.sets.join(",");
        if d.sets.len() == 1 {
            dom.style(p, "fill", Some(colours(&key)))?;
            // CSSOM serializes d3's `.25`.
            dom.style(p, "fill-opacity", Some("0.25"))?;
        }
        let text_fill = if d.sets.len() == 1 { colours(&key) } else { "#444" };
        dom.style(t, "fill", Some(text_fill))?;
        let cs = vennjs::area_circles(circles, &as_area(d))?;
        // The goldens' path data starts at the first command.
        dom.attr(p, "d", vennjs::area_path(&cs).trim_start_matches('\n'));
        let Some(centre) = centres.iter().find(|c| c.0 == key).map(|c| c.1) else {
            bail!("venn text centre missing for {key}");
        };
        let (x, y) = (num(centre.x.floor()), num(centre.y.floor()));
        dom.attr(t, "x", x.as_str());
        dom.attr(t, "y", y.as_str());
        // `wrapText`: the chart's detached text measures 0, so the words
        // stay on one line.
        let label = label_of(d).unwrap_or_default();
        // `split(/\s+/)`: runs of white space split once.
        let mut words = split_ws(&label);
        words.reverse();
        let mut line = vec![words.pop().unwrap_or_default()];
        while let Some(w) = words.pop() {
            if w.is_empty() {
                break;
            }
            line.push(w);
        }
        let ts = dom.append(t, "tspan");
        dom.text(ts, &line.join(" "));
        dom.attr(ts, "x", x.as_str());
        dom.attr(ts, "y", y.as_str());
        dom.attr(ts, "dy", "0.35em");
        groups.push((g, p, t));
    }
    Ok(groups)
}

/// Restyles the circles (palette, class styles, text contrast) and the
/// intersections.
#[expect(clippy::too_many_arguments)]
pub(super) fn restyle(
    dom: &mut Dom,
    data: &[Subset],
    groups: &[(NodeId, NodeId, NodeId)],
    tv: &Value,
    palette: &[String],
    style_of: &dyn Fn(&str, &str) -> Option<String>,
    scale: f64,
    default_text: Option<&String>,
) -> Result<()> {
    let background = theme(tv, "background").unwrap_or_else(|| "#f4f4f4".into());
    let dark = crate::theme::khroma::is_dark(&background).map_err(anyhow::Error::msg)?;
    let primary = theme(tv, "primaryColor");
    let mut circle_index = 0usize;
    for (d, &(g, p, t)) in data.iter().zip(groups) {
        let key = d.sets.join("|");
        if d.sets.len() == 1 {
            let i = circle_index;
            circle_index += 1;
            let palette_colour = (!palette.is_empty()).then(|| palette[i % palette.len()].clone());
            let base = style_of(&key, "fill")
                .filter(|s| !s.is_empty())
                .or(palette_colour)
                .or_else(|| primary.clone())
                .context("venn circle colour")?;
            dom.attr(g, "class", format!("venn-area venn-circle venn-set-{}", i % 8));
            // `?? 0.1`: an empty value removes the declaration, a rejected one
            // keeps venn.js's `0.25`.
            let fill_opacity = match style_of(&key, "fill-opacity") {
                Some(v) if v.is_empty() => Some(None),
                Some(v) => cssom_value("fill-opacity", &v)?.map(Some),
                None => Some(Some("0.1".into())),
            };
            let stroke = style_of(&key, "stroke").filter(|s| !s.is_empty()).unwrap_or_else(|| base.clone());
            let width = match style_of(&key, "stroke-width").filter(|s| !s.is_empty()) {
                Some(v) => cssom_value("stroke-width", &v)?,
                None => Some(num(5.0 * scale)),
            };
            dom.style(p, "fill", Some(&base))?;
            if let Some(o) = fill_opacity {
                dom.style(p, "fill-opacity", o.as_deref())?;
            }
            dom.style(p, "stroke", Some(&stroke))?;
            if let Some(w) = width {
                dom.style(p, "stroke-width", Some(&w))?;
            }
            dom.style(p, "stroke-opacity", Some("0.95"))?;
            let text_colour = match style_of(&key, "color").filter(|s| !s.is_empty()) {
                Some(c) => c,
                None if dark => crate::theme::khroma::lighten(&base, 30.0).map_err(anyhow::Error::msg)?,
                None => crate::theme::khroma::darken(&base, 30.0).map_err(anyhow::Error::msg)?,
            };
            dom.style(t, "font-size", Some(&format!("{}px", num(48.0 * scale))))?;
            dom.style(t, "fill", Some(&text_colour))?;
        }
    }
    for (d, &(_, _, t)) in data.iter().zip(groups) {
        if d.sets.len() == 1 {
            continue;
        }
        let key = d.sets.join("|");
        dom.style(t, "font-size", Some(&format!("{}px", num(48.0 * scale))))?;
        let fill = style_of(&key, "color")
            .or_else(|| theme(tv, "vennSetTextColor"))
            .or_else(|| default_text.cloned());
        dom.style(t, "fill", fill.as_deref())?;
    }
    for (d, &(_, p, _)) in data.iter().zip(groups) {
        if d.sets.len() == 1 {
            continue;
        }
        let key = d.sets.join("|");
        let custom = style_of(&key, "fill").filter(|s| !s.is_empty());
        dom.style(p, "fill-opacity", Some(if custom.is_some() { "1" } else { "0" }))?;
        let fill = style_of(&key, "fill").unwrap_or_else(|| "transparent".into());
        dom.style(p, "fill", Some(&fill))?;
    }
    Ok(())
}

/// `text.split(/\s+/)` (JavaScript white space).
fn split_ws(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut current = String::new();
    let mut in_space = false;
    for c in text.chars() {
        if crate::parse::js_space(c) {
            if !in_space {
                out.push(std::mem::take(&mut current));
            }
            in_space = true;
        } else {
            current.push(c);
            in_space = false;
        }
    }
    out.push(current);
    out
}

#[expect(clippy::too_many_arguments)]
pub(super) fn render_text_nodes(
    dom: &mut Dom,
    parent: NodeId,
    db: &Db,
    render_sets: &[Subset],
    circles: &vennjs::Circles,
    centres: &[(String, vennjs::Pt)],
    scale: f64,
    style_of: &dyn Fn(&str, &str) -> Option<String>,
    book: &crate::text::fonts::FontBook,
    family: &str,
    debug: bool,
) -> Result<()> {
    let text_group = dom.append(parent, "g");
    dom.attr(text_group, "class", "venn-text-nodes");
    let mut by_area: Vec<(String, Vec<&TextNode>)> = vec![];
    for node in &db.texts {
        let key = node.0.join("|");
        match by_area.iter_mut().find(|a| a.0 == key) {
            Some(a) => a.1.push(node),
            None => by_area.push((key, vec![node])),
        }
    }
    for (key, nodes) in by_area {
        // `layoutByKey.get(key)`: the last area of these (sorted) sets.
        let Some(area) = render_sets.iter().rev().find(|s| {
            let mut v = s.sets.clone();
            js_sort(&mut v);
            v.join("|") == key
        }) else {
            continue;
        };
        let Some(centre) = centres.iter().find(|c| c.0 == area.sets.join(",")).map(|c| c.1) else {
            continue;
        };
        let cs: Vec<Circle> = area
            .sets
            .iter()
            .map(|s| circles.get(s).copied().context("venn circle"))
            .collect::<Result<_>>()?;
        let min_radius = cs.iter().map(|c| c.radius).fold(f64::INFINITY, f64::min);
        let inner_raw = cs
            .iter()
            .map(|c| c.radius - zonks_num::math::hypot(centre.x - c.x, centre.y - c.y))
            .fold(f64::INFINITY, f64::min);
        let mut inner = if inner_raw.is_finite() { inner_raw.max(0.0) } else { 0.0 };
        if inner == 0.0 && min_radius.is_finite() {
            inner = min_radius * 0.6;
        }
        let g = dom.append(text_group, "g");
        dom.attr(g, "class", "venn-text-area");
        dom.attr(g, "font-size", format!("{}px", num(40.0 * scale)));
        // `useDebugLayout`: the inner circle and the grid cells.
        if debug {
            let c = dom.append(g, "circle");
            for (k, v) in [
                ("class", "venn-text-debug-circle".to_owned()),
                ("cx", num(centre.x)),
                ("cy", num(centre.y)),
                ("r", num(inner)),
                ("fill", "none".into()),
                ("stroke", "purple".into()),
                ("stroke-width", num(1.5 * scale)),
                ("stroke-dasharray", format!("{} {}", num(6.0 * scale), num(4.0 * scale))),
            ] {
                dom.attr(c, k, v);
            }
        }
        let inner_w = (80.0 * scale).max(inner * 2.0 * 0.95);
        let inner_h = (60.0 * scale).max(inner * 2.0 * 0.95);
        let has_label = area.label.as_deref().is_some_and(|l| !l.is_empty());
        let base = if has_label { (32.0 * scale).min(inner * 0.25) } else { 0.0 };
        let offset = base + if nodes.len() <= 2 { 30.0 * scale } else { 0.0 };
        let start_x = centre.x - inner_w / 2.0;
        let start_y = centre.y - inner_h / 2.0 + offset;
        let cols = ((nodes.len() as f64).sqrt().ceil()).max(1.0);
        let rows = ((nodes.len() as f64 / cols).ceil()).max(1.0);
        let (cell_w, cell_h) = (inner_w / cols, inner_h / rows);
        for (i, node) in nodes.iter().enumerate() {
            let col = (i as f64) % cols;
            let row = ((i as f64) / cols).floor();
            let x = start_x + cell_w * (col + 0.5);
            let y = start_y + cell_h * (row + 0.5);
            if debug {
                let r = dom.append(g, "rect");
                for (k, v) in [
                    ("class", "venn-text-debug-cell".to_owned()),
                    ("x", num(start_x + cell_w * col)),
                    ("y", num(start_y + cell_h * row)),
                    ("width", num(cell_w)),
                    ("height", num(cell_h)),
                    ("fill", "none".into()),
                    ("stroke", "teal".into()),
                    ("stroke-width", num(scale)),
                    ("stroke-dasharray", format!("{} {}", num(4.0 * scale), num(3.0 * scale))),
                ] {
                    dom.attr(r, k, v);
                }
            }
            let (bw, bh) = (cell_w * 0.9, cell_h * 0.9);
            // The `foreignObject`'s flex box: the text wrapped to its width
            // (`white-space: normal`), centred both ways, as SVG text.
            let size = 40.0 * scale;
            let fonts = |style: crate::text::measure::TextStyle| book.font_or_standard(family, style.weight(), style.italic, size);
            let text = node.2.as_deref().unwrap_or(&node.1);
            let lines = vec![vec![(
                crate::text::sanitize::text_value(text),
                crate::text::measure::TextStyle::default(),
            )]];
            let label = crate::text::measure::boxed_label(book, &fonts, family, &lines, (bw, bh))?;
            let color = style_of(&node.1, "color")
                .filter(|c| !c.is_empty())
                .map(|c| format!("color: {c}"))
                .unwrap_or_default();
            let fo = dom.append(g, "g");
            dom.attr(fo, "class", "venn-text-node-fo");
            dom.attr(fo, "transform", format!("translate({}, {})", num(x - bw / 2.0), num(y - bh / 2.0)));
            crate::output::svg_text::append_label(
                dom,
                fo,
                &label,
                &crate::output::svg_text::Look {
                    class: "venn-text-node",
                    style: &color,
                    background: crate::output::svg_text::Background::None,
                },
            )?;
        }
    }
    Ok(())
}
