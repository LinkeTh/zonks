//! The renderer's drawing: swimlanes, frame boxes, relations, the
//! arrowhead and the title.

use super::{BOX_PADDING, LANE_LABEL_X, SWIMLANE_PADDING, State, TITLE_GAP, theme_attr};
use crate::output::dom::bbox::{self, Boxes, rect};
use crate::output::dom::{Dom, NodeId, num};
use crate::svg::Bounds as Rect;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result};
use serde_json::Value;

/// The lane labels' font: bold, the theme's family and size.
pub(super) fn lane_font(tv: &Value, book: &FontBook) -> Result<crate::text::fonts::Font> {
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    book.font_or_standard(family, 700, false, css_size)
}

/// The swimlanes: their background and bold label.
pub(super) fn draw_swimlanes(dom: &mut Dom, boxes: &mut Boxes, state: &State, tv: &Value, book: &FontBook) -> Result<()> {
    let root = Dom::ROOT;
    let lane_font = lane_font(tv, book)?;
    let odd = theme_attr(tv, "emSwimlaneBackgroundOdd", "rgb(250,250,250)");
    let lane_stroke = theme_attr(tv, "emSwimlaneBackgroundStroke", "rgb(240,240,240)");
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
        dom.attr_num(t, "x", LANE_LABEL_X);
        dom.attr_num(t, "y", lane.y + 30.0);
        dom.text(t, &lane.label);
        if let Some(e) = crate::text::measure::svg_line_edges(book, lane_font, &lane.label, 0.0)? {
            boxes.leaf(t, e.bounds(LANE_LABEL_X, lane.y + 30.0, "start"));
        }
    }
    Ok(())
}

/// The frame boxes with their purified HTML texts, drawn as SVG text in
/// the text box (centred both ways, as the `table-cell` places it).
pub(super) fn draw_boxes(dom: &mut Dom, boxes: &mut Boxes, state: &State, tv: &Value, book: &FontBook, paints: &super::paint::Paints) -> Result<()> {
    let root = Dom::ROOT;
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let css_size: f64 = tv["fontSize"]
        .as_str()
        .and_then(|s| s.strip_suffix("px"))
        .and_then(|s| s.parse().ok())
        .context("themeVariables.fontSize in px")?;
    let fonts = |style: crate::text::measure::TextStyle| book.font_or_standard(family, style.weight, style.italic, css_size);
    for b in &state.boxes {
        let y = state.lanes[b.lane].y + SWIMLANE_PADDING;
        let g = dom.append(root, "g");
        dom.attr(g, "class", "em-box");
        paints.em_box.write(dom, g, None);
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
        append_box_text(dom, text_box, book, &fonts, family, &b.text, fw, fh)?;
        crate::output::paint::label(dom, text_box, &paints.svg);
    }
    Ok(())
}

/// The data's font: the user agent's 13px monospace, as in `<code>`.
pub(super) fn data_font(book: &FontBook) -> Result<crate::text::fonts::Font> {
    book.font_or_standard("monospace", 400, false, 13.0)
}

/// A frame box's text: the centred name, then its data's lines (left
/// aligned, in monospace), stacked and centred vertically in the box,
/// appended to `parent`.
#[expect(clippy::too_many_arguments)]
fn append_box_text(
    dom: &mut Dom,
    parent: NodeId,
    book: &FontBook,
    fonts: &dyn Fn(crate::text::measure::TextStyle) -> Result<crate::text::fonts::Font>,
    family: &str,
    text: &super::BoxText,
    width: f64,
    height: f64,
) -> Result<()> {
    use crate::output::svg_text::Align;
    use crate::text::measure::{TextStyle, boxed_label, inline_html_lines, normal_line_spacing};
    // The user's part of the name went through `sanitizeText`.
    let name: Vec<Vec<(String, TextStyle)>> = inline_html_lines(&text.name)?
        .into_iter()
        .map(|line| line.into_iter().map(|(t, s)| (crate::text::sanitize::text_value(&t), s)).collect())
        .collect();
    let data: Vec<Vec<(String, TextStyle)>> = text.data.iter().map(|line| vec![(line.clone(), TextStyle::default())]).collect();
    let mono = |_: TextStyle| data_font(book);
    let mut parts = vec![(name, fonts, family, Align::Center, 0)];
    if !data.is_empty() {
        parts.push((
            data,
            &mono as &dyn Fn(TextStyle) -> Result<crate::text::fonts::Font>,
            "monospace",
            Align::Start,
            super::DATA_GAP_LINES,
        ));
    }
    let mut laid = vec![];
    for (lines, fonts, family, align, gap) in parts {
        let line_box = normal_line_spacing(book, fonts(TextStyle::default())?)?;
        let mut label = boxed_label(book, fonts, family, &lines, (width, 0.0))?;
        label.align = align;
        let block = label.lines.len() as f64 * line_box;
        laid.push((label, gap as f64 * line_box, block));
    }
    let total: f64 = laid.iter().map(|(_, gap, block)| gap + block).sum();
    let mut top = (height - total) / 2.0;
    for (label, gap, block) in laid {
        top += gap;
        // `boxed_label` centred the lines on the top edge.
        let g = dom.append(parent, "g");
        dom.attr(g, "transform", format!("translate(0, {})", num(top + block / 2.0)));
        crate::output::svg_text::append_label(dom, g, &label, &crate::output::svg_text::Look { ..Default::default() })?;
        top += block;
    }
    Ok(())
}

/// The relations between frames, as straight arrows.
pub(super) fn draw_relations(dom: &mut Dom, boxes: &mut Boxes, state: &State, tv: &Value) -> Result<()> {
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
            ("stroke", relation_stroke("#000")),
            ("stroke-width", "1".into()),
            ("d", format!("M{} {} L{} {}", num(sx), num(sy), num(tx), num(ty))),
        ] {
            dom.attr(p, k, v);
        }
        arrowhead(dom, p, tv, (sx, sy), (tx, ty));
        boxes.leaf(p, bbox::line(sx, sy, tx, ty));
    }
    Ok(())
}

/// The arrowhead Mermaid's `<marker>` drew at a relation's end (`<polygon
/// points="0 0, 10 3.5, 0 7">`, `refX` 10, `refY` 3.5, `10`×`7` in stroke
/// widths, `orient="auto"`), drawn in place after the relation's path from
/// `start` to `end` (`stroke-width="1"`).
fn arrowhead(dom: &mut Dom, path: NodeId, tv: &Value, start: (f64, f64), end: (f64, f64)) {
    use crate::output::paint::{EdgeEnd, MarkerSpec, Orient};
    const SPEC: MarkerSpec = MarkerSpec {
        view_box: None,
        reference: (10.0, 3.5),
        size: (10.0, 7.0),
        stroke_units: true,
        orient: Orient::Auto,
        aspect: None,
        bounds: Some((0.0, 0.0, 10.0, 7.0)),
    };
    let into = (end.0 - start.0, end.1 - start.1);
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
    let content = crate::output::paint::arrowhead(dom, path, "marker", &SPEC, at, 1.0);
    let poly = dom.append(content, "polygon");
    dom.attr(poly, "points", "0 0, 10 3.5, 0 7");
    dom.attr(poly, "fill", theme_attr(tv, "emArrowhead", "#000000"));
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
    let fill = match theme_attr(tv, "titleColor", "") {
        c if c.is_empty() => theme_attr(tv, "textColor", "#333"),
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
