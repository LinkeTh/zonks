//! Mermaid's `sequenceRenderer.ts`: the bounds model, the actor, message,
//! note and loop layout, and `draw`.
use super::db::{LineType as L, MessageText, SequenceDb};
use super::svg_draw::{Draw, LoopModel, RActor};
use crate::output::dom::NodeId;
use anyhow::{Context, Result};

mod bounds;
mod draw;
mod models;
mod render;

/// `common.getMax(...values)`: the maximum of the values that are numbers
/// (`f64::max`/`f64::min` skip NaN).
fn get_max(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}
fn get_min(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::INFINITY, f64::min)
}

fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// `updateVal(obj, key, val, fun)`.
fn update_val(slot: &mut Option<f64>, val: f64, fun: fn(f64, f64) -> f64) {
    *slot = Some(match *slot {
        None => val,
        Some(old) => fun(val, old),
    });
}

#[derive(Clone, Debug)]
struct Activation {
    startx: f64,
    starty: Option<f64>,
    stopx: f64,
    stopy: Option<f64>,
    actor: Option<String>,
    anchored: Option<NodeId>,
}

#[derive(Default)]
struct Data {
    startx: Option<f64>,
    stopx: Option<f64>,
    starty: Option<f64>,
    stopy: Option<f64>,
}

/// A message's model (`buildMessageModel`).
#[derive(Debug)]
struct MsgModel {
    width: f64,
    height: f64,
    startx: f64,
    stopx: f64,
    starty: f64,
    stopy: f64,
    message: String,
    kind: L,
    central: i64,
    from_bounds: f64,
    to_bounds: f64,
    sequence_index: f64,
    sequence_visible: bool,
    id: String,
    from: String,
    to: String,
}

#[derive(Debug, Default)]
struct NoteModel {
    width: f64,
    height: f64,
    startx: f64,
    stopx: f64,
    starty: f64,
    stopy: f64,
    message: String,
}

/// A message record with the renderer's fields.
#[derive(Debug)]
struct Msg {
    id: String,
    from: Option<String>,
    to: Option<String>,
    message: String,
    autonumber: Option<(Option<f64>, Option<f64>, bool)>,
    wrap: bool,
    kind: L,
    activate: bool,
    central: i64,
    placement: Option<i64>,
    width: Option<f64>,
    msg_model: Option<MsgModel>,
    note_model: Option<NoteModel>,
}

#[derive(Clone, Debug)]
struct RBox {
    name: Option<String>,
    wrap: bool,
    fill: String,
    actor_keys: Vec<String>,
    x: f64,
    y: f64,
    width: f64,
    margin: f64,
    text_max_height: f64,
}

#[derive(Clone, Debug)]
struct LoopWidth {
    from: f64,
    to: f64,
    width: f64,
    /// The width of the block's label tab, which Mermaid subtracts from
    /// the title's room (`conf.labelBoxWidth`; see `Draw::label_box_width`).
    tab: f64,
}

const LINE_TYPES: [L; 26] = [
    L::SolidOpen,
    L::DottedOpen,
    L::Solid,
    L::SolidTop,
    L::SolidBottom,
    L::StickTop,
    L::StickBottom,
    L::SolidTopDotted,
    L::SolidBottomDotted,
    L::StickTopDotted,
    L::StickBottomDotted,
    L::SolidArrowTopReverse,
    L::SolidArrowBottomReverse,
    L::StickArrowTopReverse,
    L::StickArrowBottomReverse,
    L::SolidArrowTopReverseDotted,
    L::SolidArrowBottomReverseDotted,
    L::StickArrowTopReverseDotted,
    L::StickArrowBottomReverseDotted,
    L::Dotted,
    L::SolidCross,
    L::DottedCross,
    L::SolidPoint,
    L::DottedPoint,
    L::BidirectionalSolid,
    L::BidirectionalDotted,
];

const REVERSE: [L; 8] = [
    L::SolidArrowTopReverse,
    L::SolidArrowTopReverseDotted,
    L::SolidArrowBottomReverse,
    L::SolidArrowBottomReverseDotted,
    L::StickArrowTopReverse,
    L::StickArrowTopReverseDotted,
    L::StickArrowBottomReverse,
    L::StickArrowBottomReverseDotted,
];
const CENTRAL: [i64; 3] = [
    L::CentralConnection as i64,
    L::CentralConnectionReverse as i64,
    L::CentralConnectionDual as i64,
];

/// The JS property order of an object keyed by actor names: integer-like
/// keys ascending, then the others in insertion order.
pub(super) fn js_key_order(keys: &[String]) -> Vec<String> {
    let index = |k: &str| -> Option<u32> {
        (k == "0" || (!k.starts_with('0') && !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())))
            .then(|| k.parse::<u32>().ok())
            .flatten()
            .filter(|v| *v < u32::MAX)
    };
    let mut ints: Vec<(u32, String)> = keys.iter().filter_map(|k| index(k).map(|i| (i, k.clone()))).collect();
    ints.sort();
    let mut out: Vec<String> = ints.into_iter().map(|(_, k)| k).collect();
    out.extend(keys.iter().filter(|k| index(k).is_none()).cloned());
    out
}

pub(crate) struct Renderer<'a> {
    pub(crate) draw: Draw<'a>,
    actors: Vec<(String, RActor)>,
    created: Vec<(String, usize)>,
    destroyed: Vec<(String, usize)>,
    boxes: Vec<RBox>,
    messages: Vec<Msg>,
    // `bounds`.
    data: Data,
    vertical_pos: f64,
    sequence_items: Vec<LoopModel>,
    activations: Vec<Activation>,
    model_boxes: Vec<usize>,
    sequence_numbers: bool,
    title: String,
    /// `conf.height`: the configured actor height, then the tallest actor's
    /// (`conf.height = calculateActorMargins(...)`).
    actor_height: f64,
    /// The width of blocks in a diagram without participants
    /// ([`Self::bare_block_width`]; 0 with participants).
    bare_width: f64,
}

impl<'a> Renderer<'a> {
    pub(crate) fn new(draw: Draw<'a>, db: SequenceDb) -> Self {
        let actors = db
            .actors
            .into_iter()
            .map(|(k, a)| {
                (
                    k,
                    RActor {
                        name: a.name,
                        description: a.description,
                        wrap: a.wrap,
                        kind: a.kind,
                        seq_box: a.seq_box,
                        prev_actor: a.prev_actor,
                        next_actor: a.next_actor,
                        links: a.links,
                        properties: a.properties,
                        x: f64::NAN,
                        width: f64::NAN,
                        height: f64::NAN,
                        margin: None,
                        starty: f64::NAN,
                        stopy: None,
                        actor_cnt: None,
                        rect_data: None,
                        actor_text_height: None,
                    },
                )
            })
            .collect();
        let messages = db
            .messages
            .into_iter()
            .map(|m| {
                let (message, autonumber) = match m.message {
                    MessageText::Text(t) => (t, None),
                    MessageText::Autonumber { start, step, visible } => (String::new(), Some((start, step, visible))),
                };
                Msg {
                    id: m.id,
                    from: m.from,
                    to: m.to,
                    message,
                    autonumber,
                    wrap: m.wrap,
                    kind: m.kind,
                    activate: m.activate,
                    central: m.central_connection,
                    placement: m.placement,
                    width: None,
                    msg_model: None,
                    note_model: None,
                }
            })
            .collect();
        let boxes = db
            .boxes
            .into_iter()
            .map(|b| RBox {
                name: b.name,
                wrap: b.wrap,
                fill: b.fill,
                actor_keys: b.actor_keys,
                x: f64::NAN,
                y: f64::NAN,
                width: f64::NAN,
                margin: f64::NAN,
                text_max_height: f64::NAN,
            })
            .collect();
        Self {
            actor_height: draw.conf.height,
            draw,
            actors,
            created: db.created_actors,
            destroyed: db.destroyed_actors,
            boxes,
            messages,
            data: Data::default(),
            vertical_pos: 0.0,
            sequence_items: vec![],
            activations: vec![],
            model_boxes: vec![],
            sequence_numbers: false,
            title: db.diagram_title,
            bare_width: 0.0,
        }
    }

    fn actor(&self, key: &str) -> Option<&RActor> {
        self.actors.iter().find(|(k, _)| k == key).map(|(_, a)| a)
    }
    fn actor_idx(&self, key: &str) -> Option<usize> {
        self.actors.iter().position(|(k, _)| k == key)
    }
    fn actor_req(&self, key: Option<&str>) -> Result<&RActor> {
        key.and_then(|k| self.actor(k))
            .with_context(|| format!("no sequence actor {}", key.unwrap_or("undefined")))
    }
    fn created_at(&self, key: Option<&str>) -> Option<usize> {
        let key = key?;
        self.created.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }
    fn destroyed_at(&self, key: Option<&str>) -> Option<usize> {
        let key = key?;
        self.destroyed.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }
}

#[derive(Clone, Copy)]
enum Font {
    Actor,
    Note,
    Message,
}

/// `updateVal` for a defined field.
fn update_val_plain(slot: &mut f64, val: f64, fun: fn(f64, f64) -> f64) {
    *slot = fun(val, *slot);
}

impl L {
    fn is_bidirectional(self) -> bool {
        matches!(self, L::BidirectionalSolid | L::BidirectionalDotted)
    }

    fn starts_titled_loop(self) -> bool {
        matches!(
            self,
            L::LoopStart | L::AltStart | L::OptStart | L::ParStart | L::ParOverStart | L::CriticalStart | L::BreakStart
        )
    }

    fn starts_section(self) -> bool {
        matches!(self, L::AltElse | L::ParAnd | L::CriticalOption)
    }

    /// The `drawLoop` label of a block's start type (that of its end).
    fn start_label(self) -> Option<&'static str> {
        Some(match self {
            L::LoopStart => "loop",
            L::OptStart => "opt",
            L::AltStart => "alt",
            L::ParStart | L::ParOverStart => "par",
            L::CriticalStart => "critical",
            L::BreakStart => "break",
            _ => return None,
        })
    }

    /// The `drawLoop` label of a block's end type.
    fn end_label(self) -> Option<&'static str> {
        Some(match self {
            L::LoopEnd => "loop",
            L::OptEnd => "opt",
            L::AltEnd => "alt",
            L::ParEnd => "par",
            L::CriticalEnd => "critical",
            L::BreakEnd => "break",
            _ => return None,
        })
    }
}
