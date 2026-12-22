//! Mermaid's event modeling diagram (`diagrams/eventmodeling`): the parsed
//! model (`parser.rs`) into `eventmodelingDb`'s positioned swimlanes, boxes
//! and relations, drawn as `eventmodeling/renderer.ts` does.
mod draw;
mod paint;
mod parser;

use crate::config::zonks_defaults::eventmodeling_content_start;
use crate::output::dom::bbox::Boxes;
use crate::output::dom::{Dom, num};
use crate::svg::Bounds as Rect;
use crate::text::fonts::FontBook;
use anyhow::{Context, Result};
use draw::{draw_boxes, draw_relations, draw_swimlanes, draw_title};
use parser::{DataEntity, Frame};
use serde_json::Value;

// `diagramProps`.
const SWIMLANE_MIN_HEIGHT: f64 = 70.0;
const SWIMLANE_PADDING: f64 = 15.0;
const SWIMLANE_GAP: f64 = 10.0;
const BOX_PADDING: f64 = 10.0;
const BOX_OVERLAP: f64 = 90.0;
const BOX_MIN_WIDTH: f64 = 80.0;
const BOX_MAX_WIDTH: f64 = 450.0;
/// Mermaid also caps a box at 750 and leaves out the text past it; zonks
/// draws every line.
const BOX_MIN_HEIGHT: f64 = 80.0;
/// Mermaid's x of the first box; zonks may move it right
/// ([`eventmodeling_content_start`]).
const CONTENT_START_X: f64 = 250.0;
const TEXT_MAX_WIDTH: f64 = 450.0 - 2.0 * 10.0;
const BOX_TEXT_PADDING: f64 = 10.0;
/// The space between the title's baseline and the drawing below it.
const TITLE_GAP: f64 = 20.0;
/// `wrapLabelConfig`.
const LABEL_FAMILY: &str = "\"trebuchet ms\", verdana, arial, sans-serif";
const LABEL_SIZE: f64 = 16.0;
const LABEL_WEIGHT: u16 = 700;

struct Swimlane {
    index: i64,
    label: String,
    r: f64,
    y: f64,
    height: f64,
    max_height: f64,
}

struct BoxNode {
    x: f64,
    r: f64,
    width: f64,
    height: f64,
    /// Into the swimlane arena.
    lane: usize,
    fill: String,
    stroke: String,
    text: BoxText,
    frame: usize,
}

/// A box's text and its size.
struct BoxText {
    /// The bold name, as inline HTML.
    name: String,
    /// The lines of the frame's data, as written.
    data: Vec<String>,
    width: f64,
    height: f64,
}

struct Relation {
    source: usize,
    target: usize,
}

/// `Context`: the swimlanes by index (`Object.values` order is ascending
/// for these integer keys).
#[derive(Default)]
struct State {
    lanes: Vec<Swimlane>,
    boxes: Vec<BoxNode>,
    relations: Vec<Relation>,
    max_r: f64,
    previous_lane: Option<i64>,
}

impl State {
    fn lane(&self, index: i64) -> Option<usize> {
        self.lanes.iter().position(|l| l.index == index)
    }

    /// `Object.values(swimlanes)` (ascending index).
    fn sorted(&self) -> Vec<usize> {
        let mut ids: Vec<usize> = (0..self.lanes.len()).collect();
        ids.sort_by_key(|&i| self.lanes[i].index);
        ids
    }
}

/// A theme variable `themeVariables[key] ?? fallback`, as an attribute (a
/// value that is neither text nor a number is the fallback).
fn theme_attr(tv: &Value, key: &str, fallback: &str) -> String {
    match tv.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.as_f64().map_or_else(|| fallback.to_owned(), num),
        _ => fallback.to_owned(),
    }
}

/// `calculateSwimlaneProps`: the lane's index and label. A namespace has one
/// lane per band (Mermaid 13), at the next free index of the band when its
/// first frame opens it.
fn swimlane_props(frame: &Frame, state: &State) -> Result<(i64, String)> {
    let id = frame.entity_identifier.as_str();
    let parts: Vec<&str> = id.split('.').collect();
    let namespace = (parts.len() == 2).then(|| parts[0]).filter(|n| !n.is_empty());
    let lane = |min: i64, max: i64, label: String| {
        // The label names the band and the namespace.
        let open = state.lanes.iter().find(|l| l.label == label).map(|l| l.index);
        let next = || state.lanes.iter().map(|l| l.index).filter(|&i| i > min && i < max).fold(min, i64::max) + 1;
        (open.unwrap_or_else(next), label)
    };
    Ok(match frame.model_entity_type.as_str() {
        "ui" | "pcr" | "processor" => match namespace {
            Some(ns) => lane(0, 100, format!("UI/A: {ns}")),
            None => (0, "UI/Automation".into()),
        },
        "rmo" | "readmodel" | "cmd" | "command" => match namespace {
            Some(ns) => lane(100, 200, format!("C/RM: {ns}")),
            None => (100, "Command/Read Model".into()),
        },
        _ => match namespace {
            Some(ns) => lane(200, 300, format!("Stream: {ns}")),
            None => (200, "Events".into()),
        },
    })
}

/// `calculateEntityVisualProps`: `(fill, stroke)`.
fn visual(frame: &Frame, tv: &Value) -> Result<(String, String)> {
    let pair = |f: &str, fd: &str, s: &str, sd: &str| -> Result<(String, String)> { Ok((theme_attr(tv, f, fd), theme_attr(tv, s, sd))) };
    match frame.model_entity_type.as_str() {
        "ui" => pair("emUiFill", "white", "emUiStroke", "#dbdada"),
        "pcr" | "processor" => pair("emProcessorFill", "#edb3f6", "emProcessorStroke", "#b88cbf"),
        "rmo" | "readmodel" => pair("emReadModelFill", "#d3f1a2", "emReadModelStroke", "#a3b732"),
        "cmd" | "command" => pair("emCommandFill", "#bcd6fe", "emCommandStroke", "#679ac3"),
        "evt" | "event" => pair("emEventFill", "#ffb778", "emEventStroke", "#c19a0f"),
        _ => Ok(("red".into(), "black".into())),
    }
}

struct Text<'a> {
    book: &'a FontBook<'a>,
    config: &'a Value,
}

impl Text<'_> {
    fn dims(&self, text: &str) -> Result<(f64, f64, f64)> {
        crate::text::measure::calculate_text_dimensions(self.book, text, LABEL_FAMILY, LABEL_SIZE, LABEL_WEIGHT)
    }

    fn wrap(&self, text: &str) -> Result<String> {
        crate::text::measure::wrap_label(text, TEXT_MAX_WIDTH, &|t| Ok(self.dims(t)?.0))
    }

    fn sanitize(&self, text: &str) -> Result<String> {
        crate::text::sanitize::sanitize_text(text, self.config).map_err(anyhow::Error::new)
    }

    /// The text of `frame`'s box: its name, and under it the data block it
    /// references, else its inline data (none when empty).
    fn props(&self, frame: &Frame, data: &[DataEntity]) -> Result<BoxText> {
        let id = frame.entity_identifier.as_str();
        let parts: Vec<&str> = id.split('.').collect();
        let name = if parts.len() == 2 { parts[1] } else { id };
        let name = format!("<b>{}</b>", self.wrap(&self.sanitize(name)?)?);
        let (mut width, mut height, _) = self.dims(&name)?;
        let block = frame
            .data_reference
            .as_deref()
            .and_then(|reference| data.iter().find(|d| d.name == reference))
            .map(|entity| entity.data_block_value.as_str());
        let mut lines = vec![];
        if let Some(raw) = block.or(frame.data_inline_value.as_deref()) {
            let font = draw::data_font(self.book)?;
            for line in data_text(raw) {
                self.wrap_data(&crate::text::sanitize::text_value(&line), font, &mut lines)?;
            }
            for line in &lines {
                width = width.max(crate::text::measure::advance(self.book, font, line)?);
            }
            if !lines.is_empty() {
                let line_box = crate::text::measure::normal_line_spacing(self.book, font)?;
                height += (lines.len() + DATA_GAP_LINES) as f64 * line_box;
            }
        }
        Ok(BoxText {
            name,
            data: lines,
            width,
            height,
        })
    }

    /// A line of data as written, in lines at most [`TEXT_MAX_WIDTH`] wide:
    /// broken after a blank, or inside a word wider than a line, and
    /// indented as it is (up to half the width). Blanks become no-break
    /// spaces, so a run of them stays.
    fn wrap_data(&self, line: &str, font: crate::text::fonts::Font, out: &mut Vec<String>) -> Result<()> {
        let blank = crate::text::measure::advance(self.book, font, "\u{a0}")?;
        let body = line.trim_start_matches(' ');
        let indent = (line.len() - body.len()).min((TEXT_MAX_WIDTH / 2.0 / blank) as usize);
        let indent = "\u{a0}".repeat(indent);
        let room = TEXT_MAX_WIDTH - indent.chars().count() as f64 * blank;
        let mut current = String::new();
        let mut width = 0.0;
        // After the last blank of `current`: its length, and the width.
        let mut after_blank = None;
        for c in body.chars() {
            let c = if c == ' ' { '\u{a0}' } else { c };
            let advance = crate::text::measure::advance(self.book, font, c.encode_utf8(&mut [0; 4]))?;
            if width + advance > room && !current.is_empty() && c != '\u{a0}' {
                let (at, used) = after_blank.take().unwrap_or((current.len(), width));
                let rest = current.split_off(at);
                out.push(format!("{indent}{}", current.trim_end_matches('\u{a0}')));
                current = rest;
                width -= used;
            }
            current.push(c);
            width += advance;
            if c == '\u{a0}' {
                after_blank = Some((current.len(), width));
            }
        }
        out.push(format!("{indent}{current}"));
        Ok(())
    }
}

/// The blank lines between a box's name and its data.
pub(super) const DATA_GAP_LINES: usize = 1;

/// A data token's text (`{ … }`, `"…"`, `'…'`): what is between the
/// delimiters, without its blank first and last lines, the blanks its lines
/// end in and the indentation they share, tabs moved to the next fourth
/// column (Mermaid 13's `dataText`).
fn data_text(token: &str) -> Vec<String> {
    let inner = match token.strip_prefix('{') {
        Some(rest) => rest.rfind('}').map_or(rest, |end| &rest[..end]),
        None => token.get(1..token.len().saturating_sub(1)).unwrap_or_default(),
    };
    let lines: Vec<String> = inner
        .split('\n')
        .map(|line| {
            let mut out = String::new();
            let mut column = 0;
            for c in line.trim_end().chars() {
                let blanks = if c == '\t' { 4 - column % 4 } else { 0 };
                if blanks > 0 {
                    out.extend(std::iter::repeat_n(' ', blanks));
                } else {
                    out.push(c);
                }
                column += blanks.max(1);
            }
            out
        })
        .collect();
    let Some(first) = lines.iter().position(|l| !l.trim().is_empty()) else {
        return vec![];
    };
    let last = lines.iter().rposition(|l| !l.trim().is_empty()).unwrap_or(first);
    let lines = &lines[first..=last];
    let blanks = |l: &str| l.len() - l.trim_start_matches(' ').len();
    let indent = lines.iter().filter(|l| !l.is_empty()).map(|l| blanks(l)).min().unwrap_or(0);
    lines.iter().map(|l| l.get(indent..).unwrap_or_default().to_owned()).collect()
}

/// `evolveFramePositioned`.
fn position_frame(state: &mut State, frame: usize, f: &Frame, tv: &Value, text: BoxText) -> Result<()> {
    let (fill, stroke) = visual(f, tv)?;
    let (index, label) = swimlane_props(f, state)?;
    let lane = match state.lane(index) {
        Some(l) => l,
        None => {
            state.lanes.push(Swimlane {
                index,
                label,
                r: 0.0,
                y: index as f64 * SWIMLANE_MIN_HEIGHT + SWIMLANE_GAP,
                height: SWIMLANE_MIN_HEIGHT,
                max_height: SWIMLANE_MIN_HEIGHT,
            });
            // Not yet in `state.swimlanes` for `calculateMaxRight`.
            usize::MAX
        }
    };
    let (lane, is_new) = if lane == usize::MAX {
        (state.lanes.len() - 1, true)
    } else {
        (lane, false)
    };
    let width = (text.width + 2.0 * BOX_TEXT_PADDING).clamp(BOX_MIN_WIDTH, BOX_MAX_WIDTH) + 2.0 * BOX_PADDING;
    let height = (text.height + 2.0 * BOX_TEXT_PADDING).max(BOX_MIN_HEIGHT) + 2.0 * BOX_PADDING;
    // `calculateX`.
    let previous = state.previous_lane.and_then(|i| state.lane(i));
    let x = match previous {
        None => CONTENT_START_X,
        Some(p) if state.lanes[p].index == state.lanes[lane].index && state.lanes[lane].r != 0.0 => state.lanes[lane].r + BOX_PADDING,
        Some(_) => match state.boxes.last() {
            None => CONTENT_START_X,
            Some(b) => b.r - BOX_OVERLAP + BOX_PADDING,
        },
    };
    let r = x + width + BOX_PADDING;
    // `calculateMaxRight(Object.values(state.swimlanes), r)`.
    let max_r = state
        .lanes
        .iter()
        .enumerate()
        .filter(|&(i, _)| !(is_new && i == lane))
        .map(|(_, l)| l.r)
        .fold(r, f64::max);
    let l = &mut state.lanes[lane];
    l.r = x + width;
    l.max_height = l.max_height.max(height);
    l.height = SWIMLANE_MIN_HEIGHT.max(l.max_height) + 2.0 * SWIMLANE_PADDING;
    state.boxes.push(BoxNode {
        x,
        r,
        width,
        height,
        lane,
        fill,
        stroke,
        text,
        frame,
    });
    state.previous_lane = Some(state.lanes[lane].index);
    state.max_r = max_r;
    let sorted = state.sorted();
    if let Some(&first) = sorted.first() {
        state.lanes[first].y = 0.0;
    }
    for w in sorted.windows(2) {
        let (p, s) = (w[0], w[1]);
        state.lanes[s].y = state.lanes[p].y + state.lanes[p].height + SWIMLANE_GAP;
    }
    Ok(())
}

/// `decidePositionRelation` then `evolveRelationPositioned`.
fn position_relation(state: &mut State, frames: &[Frame], index: usize, source: Option<usize>) -> Result<()> {
    let frame = &frames[index];
    let sources = frame.source_frames.len();
    if index == 0 && sources == 0 {
        return Ok(());
    }
    let by_frame = |state: &State, f: usize| {
        let name = &frames[f].name;
        state.boxes.iter().position(|b| frames[b.frame].name == *name)
    };
    let name = &frame.name;
    let target = by_frame(state, index).with_context(|| format!("Target box not found for frame {name}"))?;
    let source = match source {
        Some(s) => by_frame(state, s),
        None => {
            if frame.is_reset() {
                return Ok(());
            }
            // `findBoxByLineIndex(boxes, target lane, index - 1)`.
            let lane = state.lanes[state.boxes[target].lane].index;
            (0..index)
                .rev()
                .map(|i| (i, state.boxes.get(i)))
                .find_map(|(i, b)| match b {
                    Some(b) if state.lanes[b.lane].index != lane => Some(Ok(i)),
                    Some(_) => None,
                    None => Some(Err(())),
                })
                .transpose()
                .map_err(|()| anyhow::anyhow!("Cannot read properties of undefined (reading 'swimlane')"))?
        }
    };
    if let Some(source) = source {
        state.relations.push(Relation { source, target });
    }
    Ok(())
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parser::parse_db_with(&*config.code_for(source)?, cfg)?;
    let (common, frames, data) = (db.common, db.frames, db.data_entities);
    let tv = &cfg["themeVariables"];
    let book = fonts.book()?;
    let measure = Text { book, config: cfg };

    // `getState`.
    let mut state = get_state(&frames, &data, tv, &measure)?;
    shift_content(&mut state, tv, book)?;

    // The DOM.
    // Mermaid 13's structure: the painters write the paint.
    let paints = paint::Paints::of(cfg)?;
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let mut boxes = Boxes::default();
    let root = Dom::ROOT;
    draw_swimlanes(&mut dom, &mut boxes, &state, tv, book)?;
    draw_boxes(&mut dom, &mut boxes, &state, tv, book, &paints)?;
    draw_relations(&mut dom, &mut boxes, &state, tv)?;
    draw_title(&mut dom, &mut boxes, &common.title, tv, book)?;

    // `setupGraphViewbox(undefined, svg, padding ?? 30, useMaxWidth)`.
    let em = &cfg["eventmodeling"];
    let padding = crate::config::number_or(em.get("padding"), 30.0);
    let use_max_width = em.get("useMaxWidth").is_some_and(crate::config::js::truthy);
    // Nothing drawn: Chromium's `getBBox()` is the zero rectangle.
    let b = boxes.of(&dom, root).unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    });
    let (bx, by, bw, bh) = (b.x, b.y, b.w, b.h);
    let (width, height) = (bw + padding * 2.0, bh + padding * 2.0);
    crate::diagrams::document::configure_size(&mut dom, root, use_max_width, width, height);
    dom.attr(
        root,
        "viewBox",
        format!(
            "{} {} {} {}",
            num(bx - padding),
            num(by - padding),
            num(bw + 2.0 * padding),
            num(bh + 2.0 * padding)
        ),
    );

    crate::diagrams::document::mermaid13_root(
        &mut dom,
        root,
        cfg,
        (id, "mermaid mermaid-eventmodeling", "eventmodeling"),
        &common.acc_title,
        &common.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(root, true))
}

/// The lane labels' x (`<text x="30">`, also their room on the right).
pub(super) const LANE_LABEL_X: f64 = 30.0;

/// Moves the boxes right until each lane label keeps its room before the
/// first box of its lane ([`eventmodeling_content_start`]): every box
/// position is `CONTENT_START_X` plus offsets, so the layout only
/// translates.
fn shift_content(state: &mut State, tv: &Value, book: &FontBook) -> Result<()> {
    let font = draw::lane_font(tv, book)?;
    // The content start each lane asks for: where its first box would sit
    // with the label's right edge plus `LANE_LABEL_X` before it.
    let mut needed = CONTENT_START_X;
    for (i, lane) in state.lanes.iter().enumerate() {
        let first = state.boxes.iter().filter(|b| b.lane == i).map(|b| b.x).fold(f64::INFINITY, f64::min);
        if let (Some(e), true) = (crate::text::measure::svg_line_edges(book, font, &lane.label, 0.0)?, first.is_finite()) {
            let right = e.bounds(LANE_LABEL_X, 0.0, "start");
            needed = needed.max(right.x + right.w + LANE_LABEL_X - (first - CONTENT_START_X));
        }
    }
    let dx = eventmodeling_content_start(needed) - CONTENT_START_X;
    if dx > 0.0 {
        for b in &mut state.boxes {
            b.x += dx;
            b.r += dx;
        }
        for l in &mut state.lanes {
            l.r += dx;
        }
        state.max_r += dx;
    }
    Ok(())
}

/// `getState`: the frames placed in their swimlanes, and their relations.
fn get_state(frames: &[Frame], data: &[DataEntity], tv: &Value, measure: &Text) -> Result<State> {
    let mut state = State::default();
    for (index, frame) in frames.iter().enumerate() {
        let props = measure.props(frame, data)?;
        position_frame(&mut state, index, frame, tv, props)?;
        let refs = &frame.source_frames;
        if refs.is_empty() {
            position_relation(&mut state, frames, index, None)?;
        } else {
            for (s, _) in frames.iter().enumerate().filter(|(_, f)| refs.contains(&f.name)) {
                position_relation(&mut state, frames, index, Some(s))?;
            }
        }
    }
    Ok(state)
}

#[cfg(test)]
mod tests;
