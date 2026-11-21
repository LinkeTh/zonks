//! The renderer's drawing: swimlanes, frame boxes, relations, the
//! arrowhead and the title.

use super::{BOX_PADDING, SWIMLANE_PADDING, State, TITLE_GAP, rect, theme_attr};
use crate::output::dom::bbox::{self, Boxes};
use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds as Rect;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result};
use serde_json::Value;

/// The swimlanes: their background and bold label.
pub(super) fn draw_swimlanes(dom: &mut Dom, boxes: &mut Boxes, state: &State, tv: &Value, book: &FontBook) -> Result<()> {
    let root = Dom::ROOT;
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let lane_font = book.font_or_standard(family, 700, false, css_size)?;
    let odd = theme_attr(tv, "emSwimlaneBackgroundOdd", "rgb(250,250,250)")?;
    let lane_stroke = theme_attr(tv, "emSwimlaneBackgroundStroke", "rgb(240,240,240)")?;
    for i in state.sorted() {
        let lane = &state.lanes[i];
        let g = dom.append(root, "g");
        dom.attr(g, "class", "em-swimlane");
        let r = dom.append(g, "rect");
        let w = state.max_r + SWIMLANE_PADDING;
        for (k, v) in [
            ("x", "0".to_owned()),
            ("y", num(lane.y)),
            ("rx", "3".into()),
            ("width", num(w)),
            ("height", num(lane.height)),
            ("fill", odd.clone()),
            ("stroke", lane_stroke.clone()),
        ] {
            dom.attr(r, k, v);
        }
        boxes.leaf(r, rect(0.0, lane.y, w, lane.height));
        let t = dom.append(g, "text");
        dom.attr(t, "font-weight", "bold");
        dom.attr(t, "x", "30");
        dom.attr(t, "y", num(lane.y + 30.0));
        dom.text(t, &lane.label);
        if let Some(e) = crate::text::measure::svg_line_edges(book, lane_font, &lane.label, 0.0)? {
            let y = lane.y + 30.0;
            let (top, bottom) = (y + e.top, y + e.bottom);
            boxes.leaf(
                t,
                Rect {
                    x: 30.0 + e.start_x,
                    y: top,
                    w: e.width,
                    h: bottom - top,
                },
            );
        }
    }
    Ok(())
}

/// The frame boxes with their purified HTML texts, drawn as SVG text in
/// the text box (centred both ways, as the `table-cell` places it).
pub(super) fn draw_boxes(dom: &mut Dom, boxes: &mut Boxes, state: &State, tv: &Value, book: &FontBook) -> Result<()> {
    let root = Dom::ROOT;
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let fonts = |style: crate::text::measure::TextStyle| book.font_or_standard(family, style.weight(), style.italic, css_size);
    for b in &state.boxes {
        let y = state.lanes[b.lane].y + SWIMLANE_PADDING;
        let g = dom.append(root, "g");
        dom.attr(g, "class", "em-box");
        let r = dom.append(g, "rect");
        for (k, v) in [
            ("x", num(b.x)),
            ("y", num(y)),
            ("rx", "3".into()),
            ("width", num(b.width)),
            ("height", num(b.height)),
            ("stroke", b.stroke.clone()),
            ("fill", b.fill.clone()),
        ] {
            dom.attr(r, k, v);
        }
        boxes.leaf(r, rect(b.x, y, b.width, b.height));
        let (fx, fy) = (b.x + BOX_PADDING, y + 10.0);
        let (fw, fh) = (b.width - 2.0 * BOX_PADDING, b.height - 2.0 * BOX_PADDING);
        let text_box = dom.append(g, "g");
        dom.attr(text_box, "transform", format!("translate({}, {})", num(fx), num(fy)));
        boxes.leaf(text_box, rect(fx, fy, fw, fh));
        // `.html(box.text)`: the markup's lines. Its user parts went
        // through `sanitizeText` (`Measure::props`); `inline_html_lines`
        // accepts only text, `b`/`strong`, `i`/`em`, `br` and plain `span`s.
        append_box_text(dom, text_box, book, &fonts, family, &b.text, fw, fh)?;
    }
    Ok(())
}

/// A frame box's text: the centred inline lines, then the data block
/// (`<code style="text-align: left; display: block">`, in the user agent's
/// 13px monospace), stacked and centred vertically in the box, appended to
/// `parent`.
#[expect(clippy::too_many_arguments)]
fn append_box_text(
    dom: &mut Dom,
    parent: NodeId,
    book: &FontBook,
    fonts: &dyn Fn(crate::text::measure::TextStyle) -> Result<crate::text::fonts::Font>,
    family: &str,
    html: &str,
    width: f64,
    height: f64,
) -> Result<()> {
    use crate::text::measure::{TextStyle, boxed_label, inline_html_lines, normal_line_spacing};
    let (head, code) = match html.find("<code") {
        Some(at) => {
            let body = &html[at..];
            let open = body.find('>').context("unterminated data block")?;
            let inner = body[open + 1..].strip_suffix("</code>").context("data block followed by other content")?;
            (&html[..at], Some(inner))
        }
        None => (html, None),
    };
    let mono = |style: TextStyle| book.font_or_standard("monospace", style.weight(), style.italic, 13.0);
    let mut parts = vec![];
    for (part, fonts, family, align) in [
        (Some(head), fonts, family, crate::output::svg_text::Align::Center),
        (
            code,
            &mono as &dyn Fn(TextStyle) -> Result<crate::text::fonts::Font>,
            "monospace",
            crate::output::svg_text::Align::Start,
        ),
    ] {
        let Some(part) = part else { continue };
        let lines: Vec<Vec<(String, TextStyle)>> = inline_html_lines(part)?
            .into_iter()
            .map(|line| line.into_iter().map(|(t, s)| (crate::text::sanitize::text_value(&t), s)).collect())
            .collect();
        let line_box = normal_line_spacing(book, fonts(TextStyle::default())?)?;
        let mut label = boxed_label(book, fonts, family, &lines, (width, 0.0))?;
        label.align = align;
        let block = label.lines.len() as f64 * line_box;
        parts.push((label, block));
    }
    let total: f64 = parts.iter().map(|(_, h)| h).sum();
    let mut top = (height - total) / 2.0;
    for (label, block) in parts {
        // `boxed_label` centred the lines on the top edge.
        let g = dom.append(parent, "g");
        dom.attr(g, "transform", format!("translate(0, {})", num(top + block / 2.0)));
        crate::output::svg_text::append_label(dom, g, &label, &crate::output::svg_text::Look { ..Default::default() })?;
        top += block;
    }
    Ok(())
}

/// The relations between frames, as straight arrows.
pub(super) fn draw_relations(dom: &mut Dom, boxes: &mut Boxes, state: &State, tv: &Value, arrowhead: &str) -> Result<()> {
    let root = Dom::ROOT;
    let relation_stroke = |fallback: &str| theme_attr(tv, "emRelationStroke", fallback);
    for rel in &state.relations {
        let (s, t) = (&state.boxes[rel.source], &state.boxes[rel.target]);
        let sy = state.lanes[s.lane].y + SWIMLANE_PADDING;
        let ty = state.lanes[t.lane].y + SWIMLANE_PADDING;
        let sx = s.x + (s.width * 2.0) / 3.0;
        let tx = t.x + t.width / 3.0;
        let (sy, ty) = if sy > ty { (sy, ty + t.height) } else { (sy + s.height, ty) };
        let p = dom.append(root, "path");
        for (k, v) in [
            ("class", "em-relation".to_owned()),
            ("fill", "none".into()),
            ("stroke", relation_stroke("#000")?),
            ("stroke-width", "1".into()),
            ("marker-end", format!("url(#{arrowhead})")),
            ("d", format!("M{} {} L{} {}", num(sx), num(sy), num(tx), num(ty))),
        ] {
            dom.attr(p, k, v);
        }
        boxes.leaf(p, bbox::line(sx, sy, tx, ty));
    }
    Ok(())
}

/// The relations' arrowhead marker.
pub(super) fn draw_marker(dom: &mut Dom, tv: &Value, arrowhead: &str) -> Result<()> {
    let root = Dom::ROOT;
    let defs = dom.append(root, "defs");
    let marker = dom.append(defs, "marker");
    for (k, v) in [
        ("id", arrowhead),
        ("markerWidth", "10"),
        ("markerHeight", "7"),
        ("refX", "10"),
        ("refY", "3.5"),
        ("orient", "auto"),
    ] {
        dom.attr(marker, k, v);
    }
    let poly = dom.append(marker, "polygon");
    dom.attr(poly, "points", "0 0, 10 3.5, 0 7");
    dom.attr(poly, "fill", theme_attr(tv, "emArrowhead", "#000000")?);
    Ok(())
}

/// The diagram title (`title` or the front matter title), bold and centred
/// above everything drawn so far (Mermaid's event model draws none).
pub(super) fn draw_title(dom: &mut Dom, boxes: &mut Boxes, title: &str, tv: &Value, book: &FontBook) -> Result<()> {
    if title.trim().is_empty() {
        return Ok(());
    }
    let root = Dom::ROOT;
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let size = css_size * 1.25;
    let font = book.font_or_standard(family, 700, false, size)?;
    let fill = match theme_attr(tv, "titleColor", "")? {
        c if c.is_empty() => theme_attr(tv, "textColor", "#333")?,
        c => c,
    };
    let drawn = boxes.of(dom, root).unwrap_or(rect(0.0, 0.0, 0.0, 0.0));
    let (x, y) = (drawn.x + drawn.w / 2.0, drawn.y - TITLE_GAP);
    let t = dom.append(root, "text");
    for (k, v) in [
        ("class", "em-title".to_owned()),
        ("x", num(x)),
        ("y", num(y)),
        ("text-anchor", "middle".into()),
        ("font-weight", "bold".into()),
        ("font-size", format!("{}px", num(size))),
        ("fill", fill),
    ] {
        dom.attr(t, k, v);
    }
    dom.text(t, title);
    if let Some(e) = crate::text::measure::svg_line_edges(book, font, title, 0.0)? {
        boxes.leaf(
            t,
            Rect {
                x: x - e.logical / 2.0 + e.start_x,
                y: y + e.top,
                w: e.width,
                h: e.bottom - e.top,
            },
        );
    }
    Ok(())
}
