//! Mermaid's Cynefin framework (`diagrams/cynefin`): `cynefinDb`
//! (`parser.rs`), drawn as `cynefinRenderer.ts` does with the
//! boundaries of `cynefinBoundaries.ts`.
use crate::config::zonks_defaults::{cynefin_item_height, cynefin_stack_pitch};
use crate::diagrams::label::{self, LabelText};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::paint::Paint;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

mod paint;
mod parser;

const QUADRANTS: [&str; 4] = ["complex", "complicated", "chaotic", "clear"];
const ALL: [&str; 5] = ["complex", "complicated", "chaotic", "clear", "confusion"];
const MAX_CONFUSION_ITEMS: usize = 3;
const ITEM_PADDING_X: f64 = 10.0;

/// `DOMAIN_META`: `(model, practice)`.
fn meta(domain: &str) -> (&'static str, &'static str) {
    match domain {
        "complex" => ("Probe \u{2192} Sense \u{2192} Respond", "Emergent Practices"),
        "complicated" => ("Sense \u{2192} Analyse \u{2192} Respond", "Good Practices"),
        "clear" => ("Sense \u{2192} Categorise \u{2192} Respond", "Best Practices"),
        "chaotic" => ("Act \u{2192} Sense \u{2192} Respond", "Novel Practices"),
        _ => ("", "Disorder"),
    }
}

/// `DomainLayout`: `(cx, cy, x, y, w, h)`.
fn layout(domain: &str, width: f64, height: f64) -> (f64, f64, f64, f64, f64, f64) {
    let (hw, hh) = (width / 2.0, height / 2.0);
    match domain {
        "complex" => (hw / 2.0, hh / 2.0, 0.0, 0.0, hw, hh),
        "complicated" => (hw + hw / 2.0, hh / 2.0, hw, 0.0, hw, hh),
        "chaotic" => (hw / 2.0, hh + hh / 2.0, 0.0, hh, hw, hh),
        "clear" => (hw + hw / 2.0, hh + hh / 2.0, hw, hh, hw, hh),
        _ => (hw, hh, hw * 0.7, hh * 0.7, hw * 0.6, hh * 0.6),
    }
}

/// JavaScript's `ToInt32`.
fn to_int32(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let m = v.trunc().rem_euclid(4294967296.0);
    m as u32 as i32
}

/// `seededRandom(seed)` (mulberry32).
fn seeded_random(seed: f64) -> f64 {
    let mut t = to_int32(seed + f64::from(0x6d2b79f5_u32));
    t = (t ^ ((t as u32 >> 15) as i32)).wrapping_mul(t | 1);
    t ^= t.wrapping_add((t ^ ((t as u32 >> 7) as i32)).wrapping_mul(t | 61));
    f64::from((t ^ ((t as u32 >> 14) as i32)) as u32) / 4294967296.0
}

/// `hashString(str)` over UTF-16 code units.
fn hash_string(s: &str) -> f64 {
    let hash = s.encode_utf16().fold(0i32, |h, c| (h << 5).wrapping_sub(h).wrapping_add(i32::from(c)));
    f64::from(hash)
}

/// `generateFoldPath` (vertical) or `generateHorizontalBoundary`.
fn boundary(width: f64, height: f64, seed: f64, amplitude: Option<f64>, horizontal: bool) -> String {
    let segments = 7.0;
    let (jitter_step, offset_step, offset_add) = if horizontal { (23.0, 37.0, 11.0) } else { (17.0, 31.0, 7.0) };
    let amplitude = amplitude.unwrap_or(if horizontal { height } else { width } * 0.015);
    let seg = if horizontal { width } else { height } / segments;
    let points: Vec<(f64, f64)> = (0..=7)
        .map(|i| {
            let i = f64::from(i);
            let jitter = seeded_random(seed + i * jitter_step) * amplitude * 2.0 - amplitude;
            if horizontal {
                (i * seg, height / 2.0 + jitter)
            } else {
                (width / 2.0 + jitter, i * seg)
            }
        })
        .collect();
    let mut d = format!("M{},{}", num(points[0].0), num(points[0].1));
    for (i, pair) in points.windows(2).enumerate() {
        let (p0, p1) = (pair[0], pair[1]);
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        let offset = amplitude * 1.5 * dir * seeded_random(seed + i as f64 * offset_step + offset_add);
        let (c1, c2) = if horizontal {
            let mid = (p0.0 + p1.0) / 2.0;
            ((mid, p0.1 + offset), (mid, p1.1 - offset))
        } else {
            let mid = (p0.1 + p1.1) / 2.0;
            ((p0.0 + offset, mid), (p1.0 - offset, mid))
        };
        d += &format!(" C{},{} {},{} {},{}", num(c1.0), num(c1.1), num(c2.0), num(c2.1), num(p1.0), num(p1.1));
    }
    d
}

/// `generateCliffPath`.
fn cliff(width: f64, height: f64) -> String {
    let cx = width / 2.0;
    let top = height * 0.5;
    let bottom = height;
    let a = width * 0.03;
    let at = |f: f64| num(top + (bottom - top) * f);
    [
        format!("M{},{}", num(cx), num(top)),
        format!("C{},{}", num(cx + a), at(0.2)),
        format!("{},{}", num(cx - a * 1.5), at(0.55)),
        format!("{},{}", num(cx + a * 0.5), at(0.75)),
        format!("C{},{}", num(cx - a), at(0.85)),
        format!("{},{}", num(cx + a * 0.3), at(0.95)),
        format!("{},{}", num(cx), num(bottom)),
    ]
    .join(" ")
}

/// `generateConfusionPath`.
fn confusion(cx: f64, cy: f64, rx: f64, ry: f64) -> String {
    [
        format!("M{},{}", num(cx - rx), num(cy)),
        format!("A{},{} 0 1,1 {},{}", num(rx), num(ry), num(cx + rx), num(cy)),
        format!("A{},{} 0 1,1 {},{}", num(rx), num(ry), num(cx - rx), num(cy)),
        "Z".into(),
    ]
    .join(" ")
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let common = db.common;
    let domains: Vec<(String, Vec<LabelText>)> = db
        .domains
        .into_iter()
        .map(|d| (d.name, d.items.into_iter().map(|i| i.label).collect()))
        .collect();
    let transitions: Vec<(String, String, Option<LabelText>)> = db.transitions.into_iter().map(|t| (t.from, t.to, t.label)).collect();

    let cc = &cfg["cynefin"];
    // A value that is not a number is the default.
    let n = |key: &str, default: f64| crate::config::number_or(cc.get(key), default);
    let width = n("width", 800.0);
    let height = n("height", 600.0);
    let padding = n("padding", 40.0);
    let amplitude = cc.get("boundaryAmplitude").and_then(Value::as_f64);
    let descriptions = cc.get("showDomainDescriptions").is_none_or(crate::config::js::truthy);
    let use_max_width = match cc.get("useMaxWidth") {
        None | Some(Value::Null) => true,
        Some(v) => crate::config::js::truthy(v),
    };
    // `resolveSeed`: a finite non-zero number, else the id's hash.
    let seed = match cc.get("seed").and_then(Value::as_f64) {
        Some(s) if s != 0.0 => s,
        _ => hash_string(id),
    };
    let tv = &cfg["themeVariables"];
    // `themeVariables.cynefin.<key>` over the default theme's, as the
    // rules read it: Neo and Redux define no `cynefin` block.
    let shared = config.resolved.shared("cynefin", "", &[], crate::config::SHARED_THEME_BYTES, || {
        let typed = paint::Theme::of(cfg)?;
        let paints = paint::Paints::of(&typed)?;
        Ok((typed, paints))
    })?;
    let (typed, paints) = (&shared.0, &shared.1);
    let svg_paint = crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?;
    let theme = |key: &str| typed.get(key);
    let bg = |domain: &str| theme(&format!("{domain}Bg")).map(crate::config::js::string).unwrap_or_default();
    let item_size = crate::config::number_or(theme("itemFontSize"), 12.0);
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let book = fonts.book()?;
    let item_font = book.font_or_standard(family, 400, false, item_size)?;
    // The item badges, transition labels and the title are labels with
    // markup, formulas and icons (Mermaid 13); the domain names and
    // subtitles are plain text.
    use crate::text::inline;
    let color = |key: &str| theme(key).and_then(Value::as_str).map(str::to_owned);
    let (text_color, label_color) = (color("textColor"), color("labelColor"));
    let laid = |text: &LabelText, size: f64, weight: u16| {
        let font = inline::LabelFont {
            weight,
            ..inline::LabelFont::new(family, size)
        };
        label::label(book, icons, font, text, Default::default())
    };
    // Mermaid's `ITEM_HEIGHT` 26, grown to the item font's line.
    let item_height = cynefin_item_height(crate::text::measure::normal_line_spacing(book, item_font)?);
    // The stacked texts of a domain: its bold label, the italic subtitles
    // (`itemFontSize − 1`) and the first badge, at Mermaid's offsets from
    // the label, moved apart where their lines would overlap.
    let line = |weight: u16, italic: bool, size: f64| -> Result<f64> {
        crate::text::measure::normal_line_spacing(book, book.font_or_standard(family, weight, italic, size)?)
    };
    let label_line = line(700, false, crate::config::number_or(theme("domainFontSize"), 16.0))?;
    let subtitle_line = line(400, true, item_size - 1.0)?;
    let (label_y, model_y, practice_y, items_y) = if descriptions {
        let model = -30.0 + cynefin_stack_pitch(20.0, label_line, subtitle_line);
        let practice = model + cynefin_stack_pitch(15.0, subtitle_line, subtitle_line);
        (-30.0, model, practice, practice + cynefin_stack_pitch(20.0, subtitle_line, 0.0))
    } else {
        (0.0, 0.0, 0.0, cynefin_stack_pitch(15.0, label_line, 0.0))
    };
    let (confusion_label_y, confusion_subtitle_y, confusion_items_y) = if descriptions {
        let subtitle = -10.0 + cynefin_stack_pitch(18.0, label_line, subtitle_line);
        (-10.0, subtitle, subtitle + cynefin_stack_pitch(14.0, subtitle_line, 0.0))
    } else {
        (0.0, 0.0, cynefin_stack_pitch(14.0, label_line, 0.0))
    };

    let total_width = width + padding * 2.0;
    let total_height = height + padding * 2.0;
    // Mermaid 13's structure: the painters write the rules' paint.
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let root = Dom::ROOT;
    crate::diagrams::document::configure_size(&mut dom, root, use_max_width, total_width, total_height);
    dom.attr(root, "viewBox", format!("0 0 {} {}", num(total_width), num(total_height)));
    let g = dom.append(root, "g");
    dom.attr(g, "transform", format!("translate({}, {})", num(padding), num(padding)));
    let text = |dom: &mut Dom, parent, class: &str, paint: &Paint, x: f64, y: f64, value: &str| {
        let t = dom.append(parent, "text");
        dom.attr(t, "class", class);
        dom.attr_num(t, "x", x);
        dom.attr_num(t, "y", y);
        dom.attr(t, "text-anchor", "middle");
        dom.attr(t, "dominant-baseline", "middle");
        paint.write(dom, t, None);
        dom.text(t, value);
    };
    // A label laid out with inline boxes, painted as its class's rule.
    let boxed_label = |dom: &mut Dom, parent, boxed: &crate::output::svg_text::TextLabel, at: &inline::Placed, paint: &Paint| -> Result<()> {
        let g = inline::append(dom, parent, boxed, at)?;
        paint.write(dom, g, None);
        crate::output::paint::label(dom, g, &svg_paint);
        Ok(())
    };
    // 1. Backgrounds.
    let backgrounds = dom.append(g, "g");
    dom.attr(backgrounds, "class", "cynefin-backgrounds");
    for d in QUADRANTS {
        let (_, _, x, y, w, h) = layout(d, width, height);
        let r = dom.append(backgrounds, "rect");
        for (k, v) in [
            ("class", "cynefinDomain".to_owned()),
            ("x", num(x)),
            ("y", num(y)),
            ("width", num(w)),
            ("height", num(h)),
            ("fill", bg(d)),
            ("fill-opacity", "0.4".into()),
            ("stroke", "none".into()),
        ] {
            dom.attr(r, k, v);
        }
        paints.domain.write(&mut dom, r, None);
    }
    // 2–3. Boundaries and the cliff.
    let boundaries = dom.append(g, "g");
    dom.attr(boundaries, "class", "cynefin-boundaries");
    for (class, d, paint) in [
        ("cynefinBoundary", boundary(width, height, seed, amplitude, false), &paints.boundary),
        (
            "cynefinBoundary",
            boundary(width, height, seed + 100.0, amplitude, true),
            &paints.boundary,
        ),
        ("cynefinCliff", cliff(width, height), &paints.cliff),
    ] {
        let p = dom.append(boundaries, "path");
        dom.attr(p, "class", class);
        dom.attr(p, "d", d);
        dom.attr(p, "fill", "none");
        paint.write(&mut dom, p, None);
    }
    // 4. The confusion ellipse.
    let p = dom.append(g, "path");
    dom.attr(p, "class", "cynefinConfusion");
    dom.attr(p, "d", confusion(width / 2.0, height / 2.0, width * 0.15, height * 0.15));
    dom.attr(p, "fill", bg("confusion"));
    dom.attr(p, "fill-opacity", "0.5");
    paints.confusion.write(&mut dom, p, None);
    // 5. Labels.
    let labels = dom.append(g, "g");
    dom.attr(labels, "class", "cynefin-labels");
    for d in QUADRANTS {
        let (cx, cy, ..) = layout(d, width, height);
        let mut name = d.to_owned();
        name[..1].make_ascii_uppercase();
        let y = cy + label_y;
        text(&mut dom, labels, "cynefinDomainLabel", &paints.domain_label, cx, y, &name);
    }
    let y = height / 2.0 + confusion_label_y;
    text(&mut dom, labels, "cynefinDomainLabel", &paints.domain_label, width / 2.0, y, "Confusion");
    // 6. Subtitles.
    if descriptions {
        let subtitles = dom.append(g, "g");
        dom.attr(subtitles, "class", "cynefin-subtitles");
        for d in QUADRANTS {
            let (cx, cy, ..) = layout(d, width, height);
            let (model, practice) = meta(d);
            text(&mut dom, subtitles, "cynefinSubtitle", &paints.subtitle, cx, cy + model_y, model);
            text(&mut dom, subtitles, "cynefinSubtitle", &paints.subtitle, cx, cy + practice_y, practice);
        }
        text(
            &mut dom,
            subtitles,
            "cynefinSubtitle",
            &paints.subtitle,
            width / 2.0,
            height / 2.0 + confusion_subtitle_y,
            meta("confusion").1,
        );
    }
    // 7. Items.
    let items_g = dom.append(g, "g");
    dom.attr(items_g, "class", "cynefin-items");
    // Draws a badge and returns its height, more for a label broken into
    // lines.
    let badge = |dom: &mut Dom, label: &LabelText, cx: f64, y: f64, class: &str, fill: &str, opacity: &str| -> Result<f64> {
        let item = dom.append(items_g, "g");
        // An item with inline boxes (the overflow badge has none).
        let boxed = if class == "cynefinItem" { laid(label, item_size, 400)? } else { None };
        let item_height = item_height + label::extra_height(boxed.as_ref());
        // `getBBox().width`, or `label.length * 7` when it is 0.
        let measured = crate::text::measure::svg_collapse(&[label.to_string()])?;
        let line = measured.first().map(|(_, s)| s.as_str()).unwrap_or("");
        let w = match &boxed {
            Some(boxed) => boxed.width,
            None => crate::text::measure::svg_line_edges(book, item_font, line, 0.0)?.map_or(0.0, |e| e.width),
        };
        let measured_width = if w > 0.0 { w } else { label.encode_utf16().count() as f64 * 7.0 };
        let badge_width = measured_width + ITEM_PADDING_X * 2.0;
        let x = cx - badge_width / 2.0;
        dom.attr(item, "transform", format!("translate({}, {})", num(x), num(y)));
        let r = dom.append(item, "rect");
        for (k, v) in [
            ("class", class.to_owned()),
            ("x", "0".into()),
            ("y", "0".into()),
            ("width", num(badge_width)),
            ("height", num(item_height)),
            ("rx", "4".into()),
            ("ry", "4".into()),
            ("fill", fill.to_owned()),
            ("fill-opacity", opacity.to_owned()),
        ] {
            dom.attr(r, k, v);
        }
        let paint = if class == "cynefinItem" { &paints.item } else { &paints.item_overflow };
        paint.write(dom, r, None);
        if let Some(boxed) = &boxed {
            boxed_label(
                dom,
                item,
                boxed,
                &inline::Placed {
                    x: badge_width / 2.0,
                    y: item_height / 2.0,
                    anchor: inline::Anchor::Middle,
                    baseline: inline::Baseline::Middle,
                    class: "cynefinItemText",
                    color: text_color.as_deref(),
                    ..Default::default()
                },
                &paints.item_text,
            )?;
            return Ok(item_height);
        }
        let t = dom.append(item, "text");
        dom.attr(t, "class", "cynefinItemText");
        dom.attr_num(t, "x", badge_width / 2.0);
        dom.attr_num(t, "y", item_height / 2.0);
        dom.attr(t, "text-anchor", "middle");
        dom.attr(t, "dominant-baseline", "central");
        paints.item_text.write(dom, t, None);
        dom.text(t, label);
        Ok(item_height)
    };
    for d in ALL {
        let Some((_, items)) = domains.iter().find(|x| x.0 == d) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        let (cx, cy, ..) = layout(d, width, height);
        let is_confusion = d == "confusion";
        let (shown, overflow) = if is_confusion && items.len() > MAX_CONFUSION_ITEMS {
            (&items[..MAX_CONFUSION_ITEMS], items.len() - MAX_CONFUSION_ITEMS)
        } else {
            (&items[..], 0)
        };
        let start = cy + if is_confusion { confusion_items_y } else { items_y };
        let fill = bg(d);
        let mut taller = 0.0;
        for (i, label) in shown.iter().enumerate() {
            let y = start + i as f64 * (item_height + 4.0) + taller;
            taller += badge(&mut dom, label, cx, y, "cynefinItem", &fill, "0.95")? - item_height;
        }
        if overflow > 0 {
            let y = start + shown.len() as f64 * (item_height + 4.0) + taller;
            let label = format!("+{overflow} more").into();
            badge(&mut dom, &label, cx, y, "cynefinItemOverflow", &fill, "0.6")?;
        }
    }
    // 8. Transitions.
    if !transitions.is_empty() {
        let arrows = dom.append(g, "g");
        dom.attr(arrows, "class", "cynefin-arrows");
        for (from, to, label) in &transitions {
            let (x1, y1, ..) = layout(from, width, height);
            let (x2, y2, ..) = layout(to, width, height);
            let (mx, my) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
            let (dx, dy) = (x2 - x1, y2 - y1);
            let len = (dx * dx + dy * dy).sqrt();
            let offset = len * 0.15;
            let (nx, ny) = (-dy / len, dx / len);
            let (cpx, cpy) = (mx + nx * offset, my + ny * offset);
            ensure!(
                cpx.is_finite() && cpy.is_finite(),
                "a transition from {from} to {to} whose domain centres coincide or lie too close to \
                 give it a direction (where Mermaid writes NaN) is not implemented"
            );
            let p = dom.append(arrows, "path");
            dom.attr(p, "class", "cynefinArrowLine");
            dom.attr(
                p,
                "d",
                format!("M{},{} Q{},{} {},{}", num(x1), num(y1), num(cpx), num(cpy), num(x2), num(y2)),
            );
            dom.attr(p, "fill", "none");
            paints.arrow_line.write(&mut dom, p, None);
            arrowhead(&mut dom, p, (cpx, cpy), (x2, y2), paints)?;
            if let Some(boxed) = label.as_ref().map(|l| laid(l, item_size - 1.0, 400)).transpose()?.flatten() {
                boxed_label(
                    &mut dom,
                    arrows,
                    &boxed,
                    &inline::Placed {
                        x: cpx,
                        y: cpy - 6.0,
                        anchor: inline::Anchor::Middle,
                        class: "cynefinArrowLabel",
                        color: text_color.as_deref(),
                        ..Default::default()
                    },
                    &paints.arrow_label,
                )?;
            } else if let Some(label) = label {
                let t = dom.append(arrows, "text");
                dom.attr(t, "class", "cynefinArrowLabel");
                dom.attr_num(t, "x", cpx);
                dom.attr_num(t, "y", cpy - 6.0);
                dom.attr(t, "text-anchor", "middle");
                dom.attr(t, "dominant-baseline", "auto");
                paints.arrow_label.write(&mut dom, t, None);
                dom.text(t, label);
            }
        }
    }
    if !common.title.is_empty() {
        // `domainFontSize + 2`, bold.
        let title_size = crate::config::number_or(theme("domainFontSize"), 16.0) + 2.0;
        match laid(&common.title, title_size, 700)? {
            Some(boxed) => {
                boxed_label(
                    &mut dom,
                    g,
                    &boxed,
                    &inline::Placed {
                        x: width / 2.0,
                        y: -padding / 2.0,
                        anchor: inline::Anchor::Middle,
                        baseline: inline::Baseline::Middle,
                        class: "cynefinTitle",
                        color: label_color.as_deref(),
                        ..Default::default()
                    },
                    &paints.title,
                )?;
            }
            None => text(&mut dom, g, "cynefinTitle", &paints.title, width / 2.0, -padding / 2.0, &common.title),
        }
    }

    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        cfg,
        (id, "mermaid mermaid-cynefin", "cynefin"),
        &common.acc_title,
        &common.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

/// The arrowhead Mermaid's `<marker>` drew at a transition's end (`d="M 0
/// 0 L 10 5 L 0 10 z"`, `viewBox="0 0 10 10"`, `refX` 9, `refY` 5,
/// `6`×`6` in stroke widths, `orient="auto-start-reverse"`), drawn in
/// place after the transition `path` whose curve leaves its control point
/// `control` into `end`.
fn arrowhead(dom: &mut Dom, path: NodeId, control: (f64, f64), end: (f64, f64), paints: &paint::Paints) -> Result<()> {
    use crate::output::paint::{EdgeEnd, MarkerSpec, Orient};
    const SPEC: MarkerSpec = MarkerSpec {
        view_box: Some((0.0, 0.0, 10.0, 10.0)),
        reference: (9.0, 5.0),
        size: (6.0, 6.0),
        stroke_units: true,
        orient: Orient::AutoStartReverse,
        aspect: None,
        bounds: Some((0.0, 0.0, 10.0, 10.0)),
    };
    let stroke_width = paints.arrow_line.get("stroke-width").map_or(1.0, crate::output::paint::length);
    ensure!(
        stroke_width.is_finite(),
        "a transition arrowhead at a stroke width that is not a length is not implemented"
    );
    let into = (end.0 - control.0, end.1 - control.1);
    let angle = if into == (0.0, 0.0) {
        0.0
    } else {
        zonks_num::math::atan2(into.1, into.0).to_degrees()
    };
    let at = EdgeEnd {
        x: end.0,
        y: end.1,
        angle,
        start: false,
    };
    let content = crate::output::paint::arrowhead(dom, path, "marker", &SPEC, at, stroke_width);
    let head = dom.append(content, "path");
    dom.attr(head, "d", "M 0 0 L 10 5 L 0 10 z");
    dom.attr(head, "class", "cynefinArrowHead");
    paints.arrow_head.write(dom, head, None);
    Ok(())
}
