//! zonks' own defaults: the one place for values that differ from the
//! pinned Mermaid's.
//!
//! Mermaid's defaults and renderer constants were tuned for Arial or
//! Trebuchet MS at 16 px; zonks measures its bundled Noto faces, which are
//! wider and taller, so some fixed sizes only cause wrapping or overflow
//! (jdi #317). The rules:
//!
//! - Configuration keys stay Mermaid's, and `defaults.json` keeps Mermaid's
//!   default values (`getConfig()` reports them). The one exception is the
//!   graph spacing of zonks-flow ([`GRAPH_SPACING`],
//!   [`GRAPH_SUBGRAPH_TITLE_MARGIN`]), which `defaults.json` holds itself.
//! - A value the user set ([`super::Explicit`]: site configuration, front
//!   matter, directives) always keeps exactly Mermaid's meaning, fallbacks
//!   for invalid values included. Only when the key is not explicit may a
//!   renderer use the zonks default from this module. The one exception is
//!   a graph spacing of 0 ([`GRAPH_SPACING`]): Mermaid's `|| 50` treats it
//!   as unset, and so does zonks, but it falls back to the family's zonks
//!   default instead of Mermaid's literal 50.
//! - Fixed widths that only cause wrapping become content-driven where the
//!   user set nothing: the box grows with its content up to a cap.
//!
//! Each zonks default is an item here (a `pub(crate) const`, or a function
//! where the value depends on the content) whose doc comment says: what
//! Mermaid uses (key and value, or the renderer constant), what zonks uses
//! instead and why, and that an explicit value keeps Mermaid's meaning.
//! A default of a configuration key is also listed in [`DEVIATIONS`], so the
//! list of deviations from Mermaid stays complete. A renderer reads it as:
//!
//! ```ignore
//! let width = match config.explicit().get("kanban.sectionWidth") {
//!     Some(_) => /* Mermaid's reading of the resolved value, unchanged */,
//!     None => /* the zonks default from this module */,
//! };
//! ```

use crate::svg::Bounds;

/// How far a box that grows with its content may grow: 1.5 × Mermaid's
/// fixed size. Mermaid's sizes leave Arial's text a margin of about 5 %
/// at most, Noto's wider faces need more; 1.5 × lets a label of about one
/// and a half Mermaid lines stay on one line while a long text still wraps,
/// so a single long label does not stretch a board or row of fixed-pitch
/// boxes without bound.
pub(crate) const GROW_CAP: f64 = 1.5;

/// A fixed size `mermaid` grown to fit `content`, at most [`GROW_CAP`] ×
/// `mermaid` and never below it (a `NaN` content keeps `mermaid`), rounded
/// up to whole pixels: a grown size moves the shapes after it, and a
/// fractional offset puts their 1 px edges and lines between pixels, where
/// viewers draw them blurred (Mermaid's fixed sizes are whole numbers).
pub(crate) fn grown(mermaid: f64, content: f64) -> f64 {
    content.max(mermaid).min(mermaid * GROW_CAP).ceil()
}

/// `kanban.sectionWidth` when the user did not set it: Mermaid's columns
/// are 200 px wide (`conf?.kanban?.sectionWidth || 200`) and an item's
/// title, ticket and assignee wrap at `sectionWidth − 1.5 × 10 − 10` =
/// 175 px, which a two- or three-word title in Noto already passes. zonks
/// widens every column alike to the widest content (`content`: the widest
/// item text or section title with its insets, as a column width), between
/// 200 and [`GROW_CAP`] × 200. All columns keep one width, as in Mermaid,
/// so the board stays aligned and its columns read as equals; a column of
/// its own width per section would turn the board ragged. An explicit
/// `kanban.sectionWidth` keeps Mermaid's fixed width and wrapping.
pub(crate) fn kanban_section_width(content: f64) -> f64 {
    grown(200.0, content)
}

/// The C4 elements' wrap width when neither `c4.width` nor
/// `c4.c4ShapePadding` is set: Mermaid wraps an element's name, type and
/// description at `c4.width − 2 × c4ShapePadding` = 216 − 40 = 176 px
/// (`c4.wrap` is on by default) and the element is at least 216 px wide,
/// so in Noto nearly every description wraps. zonks wraps at
/// [`GROW_CAP`] × 216 − 40 = 284 px: the element still starts at 216 px
/// and grows with its widest line up to 324 px. Each element keeps its own
/// width, as in Mermaid (its row already mixes widths). An explicit
/// `c4.width` or `c4.c4ShapePadding` keeps Mermaid's wrap width.
pub(crate) fn c4_wrap_width() -> f64 {
    grown(216.0, f64::INFINITY) - 2.0 * 20.0
}

/// The horizontal timeline's node width (`content`: the widest unwrapped
/// task, event or section title per column): Mermaid's renderer draws
/// every task and event node with a literal width of 150 px (a 200 px
/// column pitch) and wraps its text there; it never reads `timeline.width`,
/// so no setting names this size and none turns the growth off. zonks
/// widens all columns alike to the widest content, between 150 and
/// [`GROW_CAP`] × 150 px, keeping the pitch at width + 50 so the sections
/// still span whole columns. The vertical timeline keeps Mermaid's sizes.
pub(crate) fn timeline_node_width(content: f64) -> f64 {
    grown(150.0, content)
}

/// `journey.width` when the user did not set it: Mermaid draws every task
/// box 150 px wide (the section headers span whole tasks) and wraps the
/// task name in it, so in Noto a name of two or three words wraps and a
/// third line runs out of the 50 px box. zonks widens all tasks alike to
/// the widest task name or section title (`content`, per task with a
/// 10 px inset on both sides), between 150 and [`GROW_CAP`] × 150 px: one
/// width keeps the tasks evenly spaced along the axis, as in Mermaid. An
/// explicit `journey.width` keeps Mermaid's fixed width.
pub(crate) fn journey_task_width(content: f64) -> f64 {
    grown(150.0, content)
}

/// The room on each side of a sequence block's label (`loop`, `alt`,
/// `critical`, …) inside its tab.
pub(crate) const SEQUENCE_LABEL_TAB_PAD: f64 = 8.0;

/// The width of a sequence block's label tab when the user did not set
/// `sequence.labelBoxWidth` (`mermaid`: the resolved value, Mermaid's 50).
///
/// Mermaid draws the tab of every `loop`, `alt`, `opt`, `par`, `critical`
/// and `break` block `labelBoxWidth` = 50 px wide and centres the label in
/// it unmeasured: in Noto at the 16 px message font, "critical" is wider
/// than the tab and runs over its edge. zonks grows each block's tab to its
/// `label` width plus [`SEQUENCE_LABEL_TAB_PAD`] on both sides, between 50
/// and [`GROW_CAP`] × 50 px (see [`grown`]); the block title, centred in the
/// room right of the tab, and its wrap width follow the tab as Mermaid's
/// follow `labelBoxWidth`. A set `labelBoxWidth` keeps Mermaid's fixed tab.
pub(crate) fn sequence_label_box_width(mermaid: f64, label: f64) -> f64 {
    grown(mermaid, label + 2.0 * SEQUENCE_LABEL_TAB_PAD)
}

/// The gap zonks keeps between git graph labels and tags it spaces apart.
pub(crate) const GIT_LABEL_GAP: f64 = 4.0;

/// A git graph pitch grown to `needed` when that resolves the collision:
/// `mermaid` when `needed` is at most it or beyond [`GROW_CAP`] ×
/// `mermaid` (growing would only spread the graph while the labels still
/// overlap), else `needed` rounded up to whole pixels.
fn git_resolved_pitch(mermaid: f64, needed: f64) -> f64 {
    if needed > mermaid && needed <= mermaid * GROW_CAP {
        needed.ceil()
    } else {
        mermaid
    }
}

/// The pitch between two commits of a left to right git graph (`needs`:
/// for each two consecutive commits on one branch with tags or unrotated
/// commit labels, the room those take side by side, plus
/// [`GIT_LABEL_GAP`], per pitch between the commits).
///
/// Mermaid's renderer places commits a fixed `COMMIT_STEP` 40 plus
/// `LAYOUT_OFFSET` 10 = 50 px apart (`mermaid`) and centres each commit's
/// tags above it and, with `rotateCommitLabel: false`, its label below it:
/// a tag or label wider than about 45 px (10 px text: "release-1.2",
/// a commit id of a few words) overlaps its neighbour's. zonks spaces all
/// commits alike, as Mermaid does, widened to the widest pair that fits
/// within [`GROW_CAP`] × 50 px; a pair that would still overlap at that
/// cap (Mermaid's automatic `cherry-pick:…|parent:…` tags) does not widen
/// the graph and overlaps as in Mermaid. Rotated labels lie parallel and
/// need no more room. No setting names this pitch, so none turns the
/// growth off. Top to bottom graphs keep Mermaid's pitch: their labels and
/// tags sit beside the commits.
pub(crate) fn git_commit_pitch(mermaid: f64, needs: impl IntoIterator<Item = f64>) -> f64 {
    let fits = needs.into_iter().filter(|need| *need <= mermaid * GROW_CAP).fold(mermaid, f64::max);
    git_resolved_pitch(mermaid, fits)
}

/// The pitch from one git graph lane to the next (`mermaid`: Mermaid's
/// pitch for it, `needed`: the room its labels take).
///
/// Mermaid places the lanes a fixed `50` px apart, `90` with
/// `rotateCommitLabel` (the default), plus half the branch label's width
/// in a top to bottom graph. Left to right, a rotated commit label hangs
/// about 0.7 × its width below its lane, so an id of about 75 px (10 px
/// text, "Release baseline") reaches the next lane's line and bullets;
/// top to bottom, the next branch's label box only gets the room this
/// one's half width leaves it and overlaps it. zonks widens each lane on
/// its own to what its labels need (left to right: the lowest label plus a
/// bullet's radius and [`GIT_LABEL_GAP`]; top to bottom: the two
/// neighbouring branch label boxes and the gap) when that fits within
/// [`GROW_CAP`] × Mermaid's pitch, rounded up to whole pixels. A lane that
/// needs no more, or more than the cap (its labels would overlap anyway),
/// keeps Mermaid's pitch exactly. No setting names this pitch, so none
/// turns the growth off.
pub(crate) fn git_lane_pitch(mermaid: f64, needed: f64) -> f64 {
    git_resolved_pitch(mermaid, needed)
}

/// The room above and below the wrapped text of a journey box.
pub(crate) const JOURNEY_TEXT_PAD: f64 = 3.0;

/// `journey.height` when the user did not set it (`mermaid`: the resolved
/// value, Mermaid's 50; `needed`: the most wrapped lines of a task name or
/// section title, a line box each, plus [`JOURNEY_TEXT_PAD`] above and
/// below).
///
/// Mermaid draws the section and task boxes `height` = 50 px high and
/// centres the wrapped text in them: Noto's line box is about 22 px at
/// 16 px, so two lines fit and a third, which a long name takes even at
/// [`journey_task_width`]'s cap, runs out of its box. zonks grows all
/// boxes alike to the tallest text, between 50 and [`GROW_CAP`] × 50 px
/// (see [`grown`]: three lines fit, a fourth overflows as in Mermaid).
/// Mermaid also places the rows by `height` (tasks at `2 × height +
/// diagramMarginY`, the axis at `4 × height`, the faces at fixed heights
/// below); zonks keeps those positions for 50 and moves each row down by
/// what the boxes above it grew, so Mermaid's gaps between the rows stay.
/// An explicit `journey.height` keeps Mermaid's boxes and positions.
pub(crate) fn journey_task_height(mermaid: f64, needed: f64) -> f64 {
    grown(mermaid, needed)
}

/// The room between a journey title that passes Mermaid's view box and
/// the edge of the grown one.
pub(crate) const JOURNEY_TITLE_GAP: f64 = 5.0;

/// How far the journey view box grows on one side for its title
/// (`overflow`: how far the measured title box passes Mermaid's view box
/// on that side; 0 or less when it stays inside).
///
/// Mermaid draws the title at `x = leftMargin + legend width`, baseline
/// `y = 25`, at `journey.titleFontSize` (default `4ex`), but counts it in
/// neither its bounds nor its view box, which starts at `y = -25`: a title
/// taller than about 50 px (`titleFontSize: '5rem'`) is cut off at the top,
/// and one wider than the diagram at the right. zonks measures the title
/// in its bold `titleFontFamily` face at the resolved size (relative units
/// as a browser resolves the attribute: `rem` against 16 px, `em`, `ex`
/// and `%` against the SVG's font) and grows the view box (and the SVG's
/// size with it) on each side the title passes by the overflow plus
/// [`JOURNEY_TITLE_GAP`], rounded up to whole pixels; nothing inside
/// moves. A title that fits, as one at the default size does, changes
/// nothing; one larger than 10 000 px keeps Mermaid's view box rather
/// than an absurd one. No configuration key names Mermaid's view box, so none turns
/// this off.
pub(crate) fn journey_title_overflow(overflow: f64) -> f64 {
    if overflow > 0.0 { (overflow + JOURNEY_TITLE_GAP).ceil() } else { 0.0 }
}

/// zonks' `flowchart.nodeSpacing` and `flowchart.rankSpacing` default
/// (Mermaid: 50 each), also the spacing a value that is not a number falls
/// back to; unlike the other defaults here it is the value of
/// `defaults.json` itself, so `getConfig()` reports 10.
///
/// Mermaid's 50 is dagre's whole gap between two nodes of a rank
/// (`nodesep`) and between two ranks (`ranksep`). zonks-flow, the layout of
/// every graph family, reads both as minimums and widens a gap where its
/// edge clearances, routing tracks, arrowheads and labels need room
/// (`zonks_flow::LayoutOptions`, whose own default is 10 as well), so 50
/// would spread its layouts well past Mermaid's. A deliberate zonks-flow
/// choice, kept when the maintainer accepted zonks-flow's spacing
/// (2026-12-05); `engine/tests/families.rs` pins it
/// (`graph_spacing_reads_numeric_strings_and_warns_on_others`). An explicit
/// value is zonks-flow's minimum gap as well (no behaviour of its own),
/// with one deviation (jdi #329): Mermaid reads the keys with `||`
/// (`conf?.nodeSpacing || 50`, dagre's `config.nodeSpacing || … ||
/// flowchart.nodeSpacing`), so a configured 0 (as `null`, `false`, `""`)
/// counts as unset and falls through to the next level, at the end to
/// Mermaid's literal 50. zonks keeps that reading but ends on the family's
/// own default, the value an unset key renders with (`graph/data.rs`
/// `default_spacing`): 10 for flowcharts and swimlanes, where Mermaid's 50
/// would spread a `nodeSpacing: 0` layout far past the unset one. A
/// negative spacing warns and takes that default as well (it was clamped
/// to 0 before). A literal 0 is no option: any spacing below the edge
/// clearance of 8 sends some graphs through zonks-flow's repair rounds,
/// up to 9× slower, and those slow layouts come out larger, not smaller
/// (jdi #333).
/// Only flowcharts and swimlanes read these keys as their own (and block
/// diagrams through dagre's precedence, `graph/layout.rs`
/// `layout_spacing`): state, class, requirement and mindmap read
/// `state`/`mindmap` spacing, which `defaults.json` does not hold, so an
/// unset key keeps Mermaid's literal 50 there; `agentflow`, `er` and
/// `usecase` keep Mermaid's defaults of their own.
pub(crate) const GRAPH_SPACING: f64 = 10.0;

/// zonks' `flowchart.subGraphTitleMargin.top` default: 10 (Mermaid: 0),
/// also held by `defaults.json` itself ([`GRAPH_SPACING`]).
///
/// Mermaid's dagre and ELK renderers put a group's title at the frame's top
/// edge plus this margin. zonks-flow reserves a title band of at least the
/// margin (and the group's padding, `graph/layout.rs`) and the painter
/// places the title that far below the frame (`graph/paint/clusters.rs`):
/// 10 keeps the title off the frame line, as the group padding does on the
/// other sides. No behaviour of its own: an explicit value is read the same
/// way, and a value that is not a number falls back to 0 as in Mermaid.
#[cfg_attr(not(test), expect(dead_code, reason = "defaults.json holds the value; its test checks it"))]
pub(crate) const GRAPH_SUBGRAPH_TITLE_MARGIN: f64 = 10.0;

/// A configuration key whose default differs from Mermaid's.
#[cfg_attr(not(test), expect(dead_code, reason = "the documented list; its test checks the keys"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Deviation {
    /// The dotted configuration path (`kanban.sectionWidth`).
    pub(crate) key: &'static str,
    /// What zonks does when the key is not set, in a few words.
    pub(crate) zonks: &'static str,
}

/// Every configuration key with a zonks default, by family.
#[cfg_attr(not(test), expect(dead_code, reason = "the documented list; its test checks the keys"))]
pub(crate) const DEVIATIONS: &[Deviation] = &[
    Deviation {
        key: "kanban.sectionWidth",
        zonks: "all columns as wide as the widest item or title needs, 200 to 300 px",
    },
    Deviation {
        key: "c4.width",
        zonks: "elements wrap at 284 px and grow with their text from 216 to 324 px",
    },
    Deviation {
        key: "journey.width",
        zonks: "all tasks as wide as the widest task name or section title needs, 150 to 225 px",
    },
    Deviation {
        key: "journey.height",
        zonks: "all boxes as high as the most wrapped lines need, 50 to 75 px; the rows below move down",
    },
    Deviation {
        key: "c4.c4ShapePadding",
        zonks: "with c4.width: elements wrap at 284 px instead of 176 px",
    },
    Deviation {
        key: "sequence.labelBoxWidth",
        zonks: "each block's label tab grows with its label, 50 to 75 px (sequence_label_box_width)",
    },
    Deviation {
        key: "radar.marginTop",
        zonks: "grows to the measured title, labels and legend (radar_margin)",
    },
    Deviation {
        key: "radar.marginRight",
        zonks: "grows to the measured labels and legend (radar_margin)",
    },
    Deviation {
        key: "radar.marginBottom",
        zonks: "grows to the measured labels (radar_margin)",
    },
    Deviation {
        key: "radar.marginLeft",
        zonks: "grows to the measured labels (radar_margin)",
    },
    Deviation {
        key: "packet.bitWidth",
        zonks: "grows until every field label fits (packet_bit_width)",
    },
    Deviation {
        key: "gantt.leftPadding",
        zonks: "grows to the widest section title (gantt_left_padding)",
    },
    Deviation {
        key: "sankey.width",
        zonks: "grows until the inner column gaps hold their labels (sankey_width)",
    },
    Deviation {
        key: "sankey.nodePadding",
        zonks: "with showValues off: at least the label line, up to 24 px (sankey_node_padding)",
    },
    Deviation {
        key: "sankey.height",
        zonks: "grows by the added node padding of the longest column, up to 1.5x (sankey_height)",
    },
    Deviation {
        key: "architecture.iconSize",
        zonks: "service captions wrap at ARCHITECTURE_CAPTION_WIDTH, not iconSize x 1.5",
    },
    Deviation {
        key: "flowchart.wrappingWidth",
        zonks: "node labels grow with their text up to graph_wrap_cap(120), then wrap",
    },
    Deviation {
        key: "agentflow.wrappingWidth",
        zonks: "node labels grow with their text up to graph_wrap_cap(120), then wrap",
    },
    Deviation {
        key: "state.wrappingWidth",
        zonks: "state labels grow with their text up to graph_wrap_cap(120), then wrap",
    },
    Deviation {
        key: "usecase.wrappingWidth",
        zonks: "use case and actor labels grow with their text up to graph_wrap_cap(120), then wrap",
    },
    Deviation {
        key: "mindmap.maxNodeWidth",
        zonks: "node labels grow with their text up to graph_wrap_cap(200), then wrap",
    },
    Deviation {
        key: "flowchart.nodeSpacing",
        zonks: "10, a minimum zonks-flow widens for clearances, tracks and labels (GRAPH_SPACING)",
    },
    Deviation {
        key: "flowchart.rankSpacing",
        zonks: "10, a minimum zonks-flow widens for clearances, tracks and labels (GRAPH_SPACING)",
    },
    Deviation {
        key: "flowchart.subGraphTitleMargin.top",
        zonks: "10: group titles sit 10 px below the frame (GRAPH_SUBGRAPH_TITLE_MARGIN)",
    },
    Deviation {
        key: "quadrantChart.chartWidth",
        zonks: "the view box grows sideways to text past the chart, up to 1.5x (quadrant_margin); long y axis labels wrap (quadrant_axis_label_lines)",
    },
    Deviation {
        key: "quadrantChart.chartHeight",
        zonks: "the view box grows up and down to text past the chart, up to 1.5x (quadrant_margin); long x axis labels wrap (quadrant_axis_label_lines)",
    },
];

/// The gap between a radar's outermost text and the frame edge.
const RADAR_TEXT_GAP: f64 = 8.0;

/// The most an unset radar margin grows to: half the default 600 px canvas,
/// room for an axis label or legend name of about 45 characters at the
/// 12 px default; longer text is clipped as in Mermaid rather than shrink
/// the chart to a fraction of the picture.
pub(crate) const RADAR_MARGIN_MAX: f64 = 300.0;

/// A radar margin (`radar.marginTop`, `marginRight`, `marginBottom`,
/// `marginLeft`; Mermaid: 50 each) the user did not set.
///
/// Mermaid's radar measures no text: its frame is the canvas plus fixed
/// 50 px margins, and the legend sits 87.5 px from the right edge, so with
/// Noto a legend name over about 11 characters or a side axis label over
/// about 5 is clipped. zonks keeps Mermaid's geometry (canvas, radius,
/// label and legend positions) and grows the margin to `needed`, the extent
/// of the measured text beyond the canvas, plus [`RADAR_TEXT_GAP`], up to
/// [`RADAR_MARGIN_MAX`], rounded up to whole pixels (see [`grown`]); it
/// never shrinks below `mermaid`. A margin the
/// user set keeps Mermaid's meaning, the frame then clips as Mermaid's does.
pub(crate) fn radar_margin(mermaid: f64, needed: f64) -> f64 {
    mermaid.max((needed + RADAR_TEXT_GAP).min(RADAR_MARGIN_MAX).ceil())
}

/// The room on each side of a packet field's label inside its box.
pub(crate) const PACKET_LABEL_PAD: f64 = 4.0;

/// The widest an unset packet bit grows to: twice Mermaid's 32 px, so a
/// 32-bit row is at most about 2050 px wide; a 1-bit field then holds a
/// label of about 50 px ("Reserved", "Checksum" at the 12 px default).
pub(crate) const PACKET_BIT_WIDTH_MAX: f64 = 64.0;

/// The packet bit width (`packet.bitWidth`; Mermaid: 32) when the user did
/// not set it.
///
/// Mermaid's field box is `bits × bitWidth − paddingX` wide and its label
/// is neither measured nor wrapped, so the label of a 1- to 3-bit field
/// (flags such as "URG", "Reserved") overflows into its neighbours. zonks
/// keeps one width for every bit, so the bit columns stay aligned across
/// rows, and grows it to `needed`, the widest per-bit share of a measured
/// label plus [`PACKET_LABEL_PAD`] on each side and `paddingX`, rounded up
/// to whole pixels, from 32 up to [`PACKET_BIT_WIDTH_MAX`]. A bit width the
/// user set keeps Mermaid's meaning.
pub(crate) fn packet_bit_width(needed: f64) -> f64 {
    needed.ceil().clamp(32.0, PACKET_BIT_WIDTH_MAX)
}

/// Where Mermaid's gantt draws its section titles (`x = 10`), and the gap
/// zonks keeps between the widest one and the bars.
const GANTT_SECTION_X: f64 = 10.0;

/// The widest unset gantt `leftPadding` may grow to, as a share of the
/// chart width: a quarter (300 px of the default 1200), so the bars keep
/// most of the width; longer titles run under the bars as in Mermaid.
pub(crate) const GANTT_LEFT_PADDING_MAX_SHARE: f64 = 0.25;

/// The gantt section-title column (`gantt.leftPadding`; Mermaid: 75) when
/// the user did not set it.
///
/// Mermaid draws section titles at `x = 10`, unwrapped, in a fixed 75 px
/// column, so a title wider than about 65 px ("Documentation" in Noto at
/// 11 px) runs under the bars. zonks grows the column to the `widest`
/// measured title line plus [`GANTT_SECTION_X`] on both sides, up to
/// [`GANTT_LEFT_PADDING_MAX_SHARE`] of the chart `width`, rounded up to
/// whole pixels (see [`grown`]: the grid lines after it stay crisp), never below
/// `mermaid`. A `leftPadding` the user set keeps Mermaid's meaning.
pub(crate) fn gantt_left_padding(mermaid: f64, widest: f64, width: f64) -> f64 {
    mermaid.max((2.0 * GANTT_SECTION_X + widest).min(width * GANTT_LEFT_PADDING_MAX_SHARE).ceil())
}

/// Mermaid's offset of a sankey label from its node; zonks keeps the same
/// room on the label's far side.
pub(crate) const SANKEY_LABEL_OFFSET: f64 = 6.0;

/// The widest an unset sankey layout grows to: twice Mermaid's 600 px.
/// Wider, the flows would turn into long flat bands for the sake of a few
/// long names; their labels then run over the next column as in Mermaid.
pub(crate) const SANKEY_WIDTH_MAX: f64 = 1200.0;

/// The sankey layout width (`sankey.width`; Mermaid: 600) when the user did
/// not set it.
///
/// Mermaid draws the node labels beside the nodes, 14 px and unmeasured,
/// in a layout that reserves no room for them: an inner column's labels
/// run into the next column's nodes and labels. zonks grows the width to
/// `needed`, the width at which every gap between two columns holds the
/// widest label reaching into it from each side (the label plus
/// [`SANKEY_LABEL_OFFSET`] on both of its sides), up to
/// [`SANKEY_WIDTH_MAX`], never below `mermaid`. The height and the
/// vertical layout stay Mermaid's. A width the user set keeps Mermaid's
/// meaning.
pub(crate) fn sankey_width(mermaid: f64, needed: f64) -> f64 {
    mermaid.max(needed.ceil().min(SANKEY_WIDTH_MAX))
}

/// The widest an unset sankey node padding grows to: twice Mermaid's
/// 12 px, as for the width; a label line taller than that (a face with a
/// tall line) overlaps its neighbours as in Mermaid.
pub(crate) const SANKEY_NODE_PADDING_MAX: f64 = 24.0;

/// The sankey node padding (`sankey.nodePadding`; Mermaid: 12, the
/// default of `defaults.json`) when the user did not set it and
/// `sankey.showValues` is off (`line`: the measured `line-height: normal`
/// of the 14 px label font).
///
/// d3-sankey stacks a column's nodes `nodePadding` apart and Mermaid
/// centres each 14 px label on its node; with values shown Mermaid adds
/// 15 px for the value line (27 px apart), without them thin neighbouring
/// nodes are only 12 px apart, less than one Noto line (16 px), so their
/// labels touch or overlap. zonks spaces the nodes at least one label line apart,
/// rounded up to whole pixels, up to [`SANKEY_NODE_PADDING_MAX`], never
/// below `mermaid`. A padding the user set keeps Mermaid's meaning; with
/// values shown Mermaid's spacing already holds a line.
pub(crate) fn sankey_node_padding(mermaid: f64, line: f64) -> f64 {
    mermaid.max(line.ceil().min(SANKEY_NODE_PADDING_MAX))
}

/// The sankey layout height (`sankey.height`; Mermaid's code reads
/// `conf.height ?? width`, 600) when the user did not set it and the node
/// padding grew ([`sankey_node_padding`]); `needed` is Mermaid's height
/// plus the added padding between the nodes of the longest column.
///
/// d3-sankey fits a column's nodes and gaps into the height, so wider gaps
/// alone would thin every flow. zonks grows the height by what the longest
/// column's gaps add, so the flows keep at least Mermaid's thickness, in
/// whole pixels ([`grown`]), up to [`GROW_CAP`] × Mermaid's; past that the
/// flows thin. A height the user set keeps Mermaid's meaning.
pub(crate) fn sankey_height(mermaid: f64, needed: f64) -> f64 {
    grown(mermaid, needed)
}

/// The width an architecture service caption wraps at when the user did
/// not set `architecture.iconSize`: 200 px.
///
/// Mermaid wraps captions at `iconSize × 1.5` (120 px at the default 80),
/// tuned for Arial: in Noto two-word captions such as "Thumbnail worker"
/// already wrap. zonks lets a caption grow with its text up to 200 px
/// (2.5 icons; the width group titles and flowchart labels wrap at) and
/// wraps longer ones there. zonks-flow reserves the caption's width
/// around the service, so the grid spaces wider captions apart. With
/// `iconSize` set, captions keep Mermaid's `iconSize × 1.5`.
pub(crate) const ARCHITECTURE_CAPTION_WIDTH: f64 = 200.0;

/// The width architecture group titles wrap at (no configuration key):
/// 300 px.
///
/// Mermaid wraps a group title at its laid-out group's width, which
/// zonks-flow knows only after sizing the title; zonks wrapped at a fixed
/// 200 px, so in Noto a title of about 25 characters took two lines in a
/// wider group. A title now grows with its text up to 300 px (a group of
/// three or four services) before it wraps; the group is at least as wide
/// as its title.
pub(crate) const ARCHITECTURE_GROUP_TITLE_WIDTH: f64 = 300.0;

/// How far a graph label may grow past the wrap width Mermaid gives it
/// (at Mermaid's 16 px), see [`graph_wrap_cap`].
pub(crate) const GRAPH_WRAP_GROWTH: f64 = 1.5;

/// Mermaid's node label wrap width in the graph families:
/// `flowchart.wrappingWidth`, `agentflow.wrappingWidth`, `state.wrappingWidth`
/// and `usecase.wrappingWidth` (120, as `minNodeWidth`).
pub(crate) const GRAPH_NODE_WRAP: f64 = 120.0;

/// Mermaid's edge label wrap width in the graph families: `insertEdgeLabel`
/// calls `createText` without a width, so its default 200 applies (no
/// configuration key).
pub(crate) const GRAPH_EDGE_WRAP: f64 = 200.0;

/// Mermaid's `mindmap.maxNodeWidth` (200): the mindmap node label wrap width.
pub(crate) const MINDMAP_NODE_WRAP: f64 = 200.0;

/// The wrap width zonks gives a graph label whose wrap width in Mermaid is
/// `mermaid` px, in a diagram whose font size (`themeVariables.fontSize`)
/// is `font_size` px.
///
/// Mermaid wraps node labels of flowchart, agentflow, state and use case
/// diagrams at 120 px (the `wrappingWidth` keys, equal to `minNodeWidth`
/// by design, so most nodes are exactly 120 px wide and anything longer
/// wraps), mindmap nodes at `mindmap.maxNodeWidth` 200 and edge labels at
/// `createText`'s 200. Those widths fit about 15 and 25 Arial characters;
/// with zonks' wider Noto Sans, and in general, they wrap short phrases
/// onto two lines. zonks' default: a label is as wide as its text up to
/// [`GRAPH_WRAP_GROWTH`] times Mermaid's width, scaled with the font size
/// (an em measure: Mermaid's widths are for 16 px), and wraps there; it
/// never wraps narrower than Mermaid. Node minimum sizes (`minNodeWidth`)
/// still apply. 1.5 × keeps one-line labels of about 22 characters (nodes)
/// and 37 (edges and mindmap nodes) while long sentences still wrap into a
/// readable column, so nodes do not stretch the layout.
///
/// A wrapping key the user set keeps exactly Mermaid's meaning; the edge
/// label width has no key and always uses this default.
pub(crate) fn graph_wrap_cap(mermaid: f64, font_size: f64) -> f64 {
    let scale = GRAPH_WRAP_GROWTH * font_size / 16.0;
    if scale.is_finite() { mermaid * scale.max(1.0) } else { mermaid }
}

/// The room between quadrant chart text that reaches past Mermaid's view
/// box and the edge of the grown one: Mermaid's `quadrantPadding` (5).
pub(crate) const QUADRANT_TEXT_GAP: f64 = 5.0;

/// The quadrant chart's view box margin on one side, beyond Mermaid's
/// `chartWidth` × `chartHeight` (500 × 500), when the user did not set that
/// side's size (`chart`: the chart width for the left and right margins,
/// the height for top and bottom).
///
/// Mermaid measures no quadrant text and its view box is the chart, so a
/// title, an axis label or a point label near an edge that is wider than
/// Mermaid's Arial left room for is clipped. zonks keeps the whole chart
/// geometry (quadrants, labels and points stay where Mermaid puts them)
/// and only widens the view box on a side the measured text passes:
/// `overflow`, how far it passes, plus [`QUADRANT_TEXT_GAP`], rounded up
/// to whole pixels (see [`grown`]), at most a quarter of `chart` per side
/// so the view box grows to [`GROW_CAP`] × the chart at most; text beyond
/// that is clipped as in Mermaid. Text inside the chart adds nothing. A
/// chart size the user set keeps Mermaid's view box on that axis.
pub(crate) fn quadrant_margin(chart: f64, overflow: f64) -> f64 {
    if overflow > 0.0 {
        (overflow + QUADRANT_TEXT_GAP).min(chart * (GROW_CAP - 1.0) / 2.0).ceil()
    } else {
        0.0
    }
}

/// The pitch of a wrapped quadrant axis label's lines, in em of its font
/// size: Mermaid's `createText` line step (`dy="1.1em"`).
pub(crate) const QUADRANT_AXIS_LINE_PITCH: f64 = 1.1;

/// The lines a quadrant chart axis label is drawn in (`width`: a line's
/// measured width), or none when its text fits `extent` on one line.
///
/// Mermaid writes each axis label on one line, unmeasured: with labels at
/// both ends of an axis, each is centred on its half of the axis (the left
/// and right halves of the x axis, the lower and upper halves of the
/// rotated y axis), so two labels longer than their halves run into each
/// other at the axis midpoint, and a long upper y label runs past the
/// quadrants into the chart title; a single label starts at the axis' start
/// and runs past its end. zonks keeps every label at Mermaid's place and
/// size and wraps only a label wider than its room, `extent` (the half, or
/// the whole axis for a single label) less [`QUADRANT_TEXT_GAP`], at
/// spaces, greedily; a word wider than the room keeps its line. The
/// renderer stacks the lines [`QUADRANT_AXIS_LINE_PITCH`] apart away from
/// the quadrants: Mermaid's line, the one nearest the quadrants, keeps its
/// place, and a chart title above a top x axis moves up by the added
/// lines; the view box grows as for other text ([`quadrant_margin`]). So
/// the labels of one axis stay apart, and the y labels within the
/// quadrants' height, clear of the chart title. A label that fits draws as
/// in Mermaid.
///
/// The added lines need the view box to grow: a `quadrantChart.chartWidth`
/// the user set keeps the y labels on Mermaid's one line, a set
/// `chartHeight` the x labels, rather than clip the added lines. Paddings
/// and font sizes keep Mermaid's meaning; no key turns the wrapping off
/// (jdi #332).
pub(crate) fn quadrant_axis_label_lines(text: &str, extent: f64, width: &dyn Fn(&str) -> anyhow::Result<f64>) -> anyhow::Result<Vec<String>> {
    let room = extent - QUADRANT_TEXT_GAP;
    if width(text)? <= room {
        return Ok(vec![]);
    }
    let mut lines: Vec<String> = vec![];
    for word in text.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()) {
        match lines.last_mut() {
            Some(line) if width(&format!("{line} {word}"))? <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    Ok(if lines.len() > 1 { lines } else { vec![] })
}

/// Which of a quadrant chart point label's `candidates` zonks draws: the
/// index of the first box that overlaps none of `obstacles`, else 0.
///
/// Mermaid places every point label centred below its point
/// (`pointTextPadding` below the centre, hanging) and every quadrant title
/// at its quadrant's top (`quadrantTextTopPadding`, hanging) when the chart
/// has points; it measures no text and avoids no collision, so a point near
/// the top of a quadrant writes its label over that quadrant's title, and a
/// point near the left or bottom edge over an axis label. zonks keeps every
/// point, title and axis label where Mermaid puts them and only moves a
/// point label that collides: `candidates[0]` is Mermaid's place, which is
/// kept when it is clear; the others are tried in order and taken only
/// when clear and inside `area` (the quadrants), so a moved label never
/// leaves the chart. The renderer passes above, right and left of the
/// point, and last below it again but moved down past the text Mermaid's
/// place overlaps: a point just under a quadrant's top edge has the
/// quadrant border above it and that quadrant's title on both sides. When
/// none is clear, Mermaid's place stays. The renderer passes the chart
/// title, the quadrant titles, the axis labels and the point labels placed
/// before as `obstacles`. Boxes that only touch do not collide.
///
/// No configuration key controls this, so it applies by default and also
/// with an explicit `pointTextPadding` or `quadrantTextTopPadding`: those
/// keep Mermaid's meaning as the gap between point and label or quadrant
/// edge and title; only the side of the point changes (jdi #328).
pub(crate) fn quadrant_point_label_place(candidates: &[Bounds], area: Bounds, obstacles: &[Bounds]) -> usize {
    let overlaps = |a: &Bounds, b: &Bounds| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
    let clear = |b: &Bounds| !obstacles.iter().any(|o| overlaps(b, o));
    let inside = |b: &Bounds| b.x >= area.x && b.y >= area.y && b.x + b.w <= area.x + area.w && b.y + b.h <= area.y + area.h;
    match candidates.split_first() {
        Some((mermaid, _)) if clear(mermaid) => 0,
        Some((_, others)) => others.iter().position(|b| clear(b) && inside(b)).map_or(0, |i| i + 1),
        None => 0,
    }
}

/// The room a treemap section header keeps for its value (`value`: the
/// measured width of the formatted value at its 10 px italic), which the
/// section label is truncated to stay clear of.
///
/// Mermaid's renderer reserves a literal 30 px (`width − 10 − 30 − 10 − 6`
/// for the label) without measuring the value, so a value wider than that
/// ("$5,000,000" is about 50 px in Noto) runs into the label; no setting
/// names this size. zonks reserves the measured value, never less than
/// Mermaid's 30 px, rounded up to whole pixels. It needs no cap of its own:
/// the reservation only truncates the label, which keeps Mermaid's 15 px
/// minimum, and the value is drawn whole as in Mermaid.
pub(crate) fn treemap_value_space(value: f64) -> f64 {
    value.max(30.0).ceil()
}

/// The x of an event model's first box (`needed`: the content start at
/// which each lane's first box keeps the lane's measured label plus the
/// label's own 30 px inset clear on its left).
///
/// Mermaid's renderer starts the boxes at a literal `CONTENT_START_X` of
/// 250 px and draws the bold lane labels at x 30, unwrapped; no setting
/// names this size. A namespaced lane ("Stream: Inventory and pricing")
/// wider than about 190 px in Noto Sans Bold runs under its first box when
/// that box sits near the start. zonks moves all boxes right alike until
/// every label clears its lane's first box, between 250 and
/// [`GROW_CAP`] × 250 = 375 px, in whole pixels ([`grown`]); a longer
/// label runs under the boxes as in Mermaid. The layout keeps Mermaid's
/// shape, and a label whose lane starts further right moves nothing.
pub(crate) fn eventmodeling_content_start(needed: f64) -> f64 {
    grown(250.0, needed)
}

/// The room above and below a Cynefin item's text line inside its badge.
pub(crate) const CYNEFIN_ITEM_PAD_Y: f64 = 4.0;

/// The height of a Cynefin item badge (`line`: the item font's measured
/// `line-height: normal`); the rows keep Mermaid's 4 px between badges.
///
/// Mermaid's renderer draws every badge a literal `ITEM_HEIGHT` of 26 px
/// tall, whatever `themeVariables.cynefin.itemFontSize` is; no setting
/// names this size. Tuned for Arial at 12 px, it leaves the text about
/// 6 px above and below; with Noto's taller line a larger item font fills
/// the badge to its edges and then overflows it. zonks grows the badge to
/// the line plus [`CYNEFIN_ITEM_PAD_Y`] above and below, between 26 and
/// [`GROW_CAP`] × 26 = 39 px, in whole pixels ([`grown`]): items up to
/// about 16 px (the default is 12) keep Mermaid's 26 px. The badge width
/// is measured, as in Mermaid.
pub(crate) fn cynefin_item_height(line: f64) -> f64 {
    grown(26.0, line + 2.0 * CYNEFIN_ITEM_PAD_Y)
}

/// The distance between two stacked texts of a Cynefin domain (`upper`,
/// `lower`: the measured `line-height: normal` of each; 0 for a badge,
/// whose top edge is the position).
///
/// Mermaid's renderer stacks a domain's bold label, its two italic
/// subtitles and its item badges at literal offsets from the domain's
/// centre (`cy − 30`, `cy − 10`, `cy + 5`, items from `cy + 25`; `+ 15`
/// without descriptions; the confusion domain `− 10`, `+ 8`, `+ 22`), tuned
/// for the 16 px label and the 11 px subtitles (`itemFontSize − 1`); no
/// setting names them. A larger `themeVariables.cynefin.itemFontSize` or
/// `domainFontSize` makes the lines overlap (19 px subtitles 15 px apart).
/// zonks keeps the label at Mermaid's place and every `mermaid` pitch, and
/// widens a pitch only to half of each line, so the two line boxes meet,
/// rounded up to whole pixels; it needs no cap, as the pitch only follows
/// the text sizes the user chose. At the default sizes every pitch stays
/// Mermaid's.
pub(crate) fn cynefin_stack_pitch(mermaid: f64, upper: f64, lower: f64) -> f64 {
    mermaid.max(((upper + lower) / 2.0).ceil())
}

#[cfg(test)]
mod tests {
    use super::{DEVIATIONS, GROW_CAP, grown};

    /// A point label keeps Mermaid's place when it is clear or when no
    /// other place is clear and inside the quadrants; otherwise it takes the
    /// first clear one inside (jdi #328).
    #[test]
    fn quadrant_point_labels_move_only_off_collisions() {
        use super::quadrant_point_label_place as place;
        let b = |x: f64, y: f64| crate::svg::Bounds { x, y, w: 10.0, h: 10.0 };
        let area = crate::svg::Bounds {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        };
        let candidates = [b(40.0, 40.0), b(40.0, 20.0), b(60.0, 30.0), b(20.0, 30.0)];
        // Clear: Mermaid's place, also when another text only touches it.
        assert_eq!(place(&candidates, area, &[]), 0);
        assert_eq!(place(&candidates, area, &[b(40.0, 50.0), b(50.0, 40.0)]), 0);
        // Colliding: the first clear candidate.
        assert_eq!(place(&candidates, area, &[b(45.0, 45.0)]), 1);
        assert_eq!(place(&candidates, area, &[b(45.0, 45.0), b(40.0, 25.0)]), 2);
        // A clear candidate outside the quadrants is skipped.
        let outside = [b(40.0, 40.0), b(40.0, -5.0), b(20.0, 30.0)];
        assert_eq!(place(&outside, area, &[b(45.0, 45.0)]), 2);
        // Every candidate collides: Mermaid's place stays.
        let everywhere = [b(45.0, 45.0), b(40.0, 25.0), b(65.0, 30.0), b(15.0, 30.0)];
        assert_eq!(place(&candidates, area, &everywhere), 0);
        assert_eq!(place(&[], area, &everywhere), 0);
    }

    /// An axis label wraps only when it is wider than its room (its extent
    /// less the gap), at spaces, greedily; a long word keeps its line
    /// (jdi #332).
    #[test]
    fn quadrant_axis_labels_wrap_only_past_their_room() {
        use super::quadrant_axis_label_lines as lines;
        // 10 px per character.
        let width = |t: &str| Ok(10.0 * t.chars().count() as f64);
        // Fits (room = 105 - 5 = 100): one line, as Mermaid.
        assert!(lines("ten chars!", 105.0, &width).unwrap().is_empty());
        assert!(lines("exactly ten chars!", 185.0, &width).unwrap().is_empty());
        assert_eq!(
            lines("Stable and well documented media", 105.0, &width).unwrap(),
            ["Stable and", "well", "documented", "media"]
        );
        assert_eq!(lines("aa  bb\tcc", 55.0, &width).unwrap(), ["aa bb", "cc"]);
        // A word wider than the room keeps its line.
        assert_eq!(lines("a unbreakableword b", 55.0, &width).unwrap(), ["a", "unbreakableword", "b"]);
        // One word wider than the room: nothing to wrap.
        assert!(lines("unbreakableword", 55.0, &width).unwrap().is_empty());
    }

    #[test]
    fn grown_sizes_are_whole_pixels() {
        assert_eq!(grown(200.0, 250.3), 251.0);
        assert_eq!(super::radar_margin(50.0, 60.2), 69.0);
        assert_eq!(super::gantt_left_padding(75.0, 80.454, 1200.0), 101.0);
        assert_eq!(super::treemap_value_space(12.0), 30.0);
        assert_eq!(super::treemap_value_space(51.2), 52.0);
        assert_eq!(super::eventmodeling_content_start(300.2), 301.0);
        assert_eq!(super::cynefin_item_height(17.0), 26.0);
        assert_eq!(super::cynefin_item_height(20.4), 29.0);
        assert_eq!(super::cynefin_stack_pitch(15.0, 12.65, 12.65), 15.0);
        assert_eq!(super::cynefin_stack_pitch(15.0, 21.85, 21.85), 22.0);
        assert_eq!(super::sankey_node_padding(12.0, 18.6), 19.0);
        assert_eq!(super::sankey_node_padding(12.0, 40.0), 24.0);
    }

    #[test]
    fn grown_stays_between_mermaid_and_the_cap() {
        assert_eq!(grown(200.0, 120.0), 200.0);
        assert_eq!(grown(200.0, 250.0), 250.0);
        assert_eq!(grown(200.0, 1000.0), 200.0 * GROW_CAP);
        assert_eq!(grown(200.0, f64::NAN), 200.0);
    }

    /// The graph spacing defaults documented here are the ones
    /// `defaults.json` holds.
    #[test]
    fn graph_spacing_defaults_match_defaults_json() {
        let at = |key: &str| crate::config::default_value(key).and_then(serde_json::Value::as_f64);
        assert_eq!(at("flowchart.nodeSpacing"), Some(super::GRAPH_SPACING));
        assert_eq!(at("flowchart.rankSpacing"), Some(super::GRAPH_SPACING));
        assert_eq!(at("flowchart.subGraphTitleMargin.top"), Some(super::GRAPH_SUBGRAPH_TITLE_MARGIN));
    }

    /// Every listed key is one of Mermaid's (it has a default value) and is
    /// listed once.
    #[test]
    fn deviations_are_known_keys_listed_once() {
        for (i, deviation) in DEVIATIONS.iter().enumerate() {
            assert!(
                crate::config::default_value(deviation.key).is_some(),
                "{} is not a configuration key",
                deviation.key
            );
            assert!(
                DEVIATIONS[..i].iter().all(|d| d.key != deviation.key),
                "{} is listed twice",
                deviation.key
            );
            assert!(!deviation.zonks.is_empty(), "{} says nothing", deviation.key);
        }
    }
}
