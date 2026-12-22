//! Node sizes as Mermaid measures them before layout: `insertMeasuredNode`
//! (`createGraph.ts`) inserts each node's shape with `insertNode` and reads
//! `getBBox()`. Ported per shape for the supported subset; everything else
//! fails explicitly.

mod geometry;
mod html;
mod label;
mod markdown;
mod rough;
mod shape;
mod style;
#[cfg(test)]
pub(crate) mod tests;
mod text;

pub(crate) use markdown::replace_icons;

use crate::output::dom::Fragment;
use crate::text::fonts::FontBook;
use crate::theme::stylesheet::Mentions;
use serde_json::Value;

pub(crate) use geometry::{label_origin, resolve_node_dir};
pub(crate) use html::{label_markup, label_text, markup_text, sanitized_lines};
pub(crate) use label::{LabelWork, MeasuredTerminals, TerminalLabel, Title, icon_paragraphs, icon_shape, icon_size, image_size};
pub(crate) use markdown::SvgWord;
pub(crate) use markdown::decode_entities;
pub(crate) use rough::{GroupAttrs, RoughKind, RoughPath, SketchPath, line_path, polyline, rough_paint, rough_path_data};
pub(crate) use shape::{append_icon_svg, relaid, shape_handler};
pub(crate) use style::{border_and_background_styles, edge_styles_to_strings, is_label_style, style_map, styles_to_strings};

/// What node measurement reads besides the node: `getConfig()` and fonts.
pub(crate) struct Measure<'a> {
    pub(crate) config: &'a Value,
    pub(crate) fonts: &'a FontBook<'a>,
    /// The registered icon packs: labels draw Font Awesome references
    /// (`replaceIconSubstring`) from them.
    pub(crate) icons: &'a crate::engine::IconPacks,
    /// SVG label words (sibling tspans of one style) shaped as one text, as
    /// verified for C4 labels (`text::measure::svg_text_box_merged`).
    pub(crate) merged_svg: bool,
    /// What the diagram's rules name, when label `class` and `id`
    /// attributes may be checked against it (`None` rejects them).
    pub(crate) mentions: Option<&'a Mentions<'a>>,
    /// Values read in place of the configuration's: a node's own label font.
    pub(crate) overrides: Overrides<'a>,
}

/// What a measurer reads in place of its configuration, without a copy
/// of it: a label's own font, and `createText` called without its
/// configuration argument.
#[derive(Clone, Copy, Default)]
pub(crate) struct Overrides<'a> {
    /// In place of `themeVariables.fontFamily`.
    pub(crate) font_family: Option<&'a str>,
    /// In place of `themeVariables.fontSize`.
    pub(crate) font_size: Option<&'a str>,
    /// `markdownAutoWrap` at its default (the configuration's is not read).
    pub(crate) default_markdown_auto_wrap: bool,
    /// In place of `flowchart.wrappingWidth`: zonks' wrap width when the
    /// user did not set the key ([`crate::diagrams::graph::wrap`]).
    pub(crate) wrapping_width: Option<f64>,
    /// In place of the edge labels' wrap width, `createText`'s 200.
    pub(crate) edge_wrapping_width: Option<f64>,
}

impl Measure<'_> {
    /// `themeVariables.fontFamily`, or its override.
    pub(crate) fn theme_font_family(&self) -> Option<&str> {
        self.overrides
            .font_family
            .or_else(|| self.config["themeVariables"]["fontFamily"].as_str())
    }

    /// [`Self::theme_font_family`], required.
    pub(crate) fn font_family(&self) -> anyhow::Result<&str> {
        anyhow::Context::context(self.theme_font_family(), "themeVariables.fontFamily")
    }

    /// `themeVariables.fontSize`, or its override.
    pub(crate) fn theme_font_size(&self) -> Option<&str> {
        self.overrides.font_size.or_else(|| self.config["themeVariables"]["fontSize"].as_str())
    }

    /// Whether markdown wraps automatically (`markdownAutoWrap`, unless
    /// overridden to its default).
    pub(crate) fn markdown_auto_wrap(&self) -> bool {
        self.overrides.default_markdown_auto_wrap || self.config.get("markdownAutoWrap") != Some(&Value::Bool(false))
    }
}

/// The outline a shape's `node.intersect` uses (`rendering-elements/intersect`),
/// in the shape's own coordinates where it has points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outline {
    /// `intersect.rect(node, point)`.
    Rect,
    /// `intersect.polygon(node, points, point)`.
    Polygon(Vec<(f64, f64)>),
    /// `question`'s `calcIntersect`: the diamond rebuilt from the node's
    /// (measured) width.
    Question,
    /// `intersect.circle(node, radius, point)`.
    Circle(f64),
    /// `intersect.ellipse(node, rx, ry, point)`.
    Ellipse { rx: f64, ry: f64 },
    /// `cylinder`'s rect intersection bent onto its elliptic ends.
    Cylinder { rx: f64, ry: f64 },
    /// `tiltedCylinder`'s: the ends on the left and right.
    TiltedCylinder { rx: f64, ry: f64 },
    /// A `w` × `h` body centred in a larger node box (the BPMN shapes'
    /// `drawnExtent`, with caption bands around it): a diamond or a
    /// rectangle.
    Body { w: f64, h: f64, diamond: bool },
    /// A look symbol's polygonal `w` × `h` body centred in a larger node box
    /// (a caption below or above it), its points about the body's centre.
    BodyPolygon { w: f64, h: f64, points: Vec<(f64, f64)> },
}

/// A measured node: `getBBox()` size and outline.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MeasuredNode {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) outline: Outline,
    /// The label as `labelHelper` measured it.
    pub(crate) label: LabelBox,
    /// The group's `getBBox()` in its own coordinates.
    pub(crate) bbox: crate::svg::Bounds,
    /// The shape element(s) the handler inserted, for painting.
    pub(crate) painted: Painted,
    /// The label group's translation.
    pub(crate) label_translate: (f64, f64),
    /// The handler spells it `translate(x,y)`.
    pub(crate) label_tight: bool,
    /// The label group's class (`note`: `label noteLabel`).
    pub(crate) label_class: &'static str,
    /// The handler stamps the node's colour slot (`stampColorSlot`:
    /// `squareRect`, `collapsedGroup`).
    pub(crate) color_slot: bool,
    /// The block renderer stamps the slot after `insertNode` (after
    /// `data-look`): composites with a colour index.
    pub(crate) color_slot_after_look: bool,
    /// The background boxes of an HTML label (`addSvgBackground` for icon
    /// and image nodes: the `div.labelBkg`): icon shapes draw Mermaid's
    /// HTML boxes, mindmap icon nodes the SVG labels' `rect.background`.
    pub(crate) label_background: crate::output::svg_text::Background,
    /// The node group's class when the handler passes its own to
    /// `labelHelper` (`icon-shape default`).
    pub(crate) group_class: Option<String>,
    /// The handler inserted a label group.
    pub(crate) labelled: bool,
    /// `styles2String(node)`: the label and node style strings.
    pub(crate) label_styles: String,
    pub(crate) node_styles: String,
    /// Elements appended after the label group, in the node's coordinates
    /// (a mindmap node's `::icon(…)`).
    pub(crate) ornament: Option<Fragment>,
}

/// In a [`Painted::Split`]'s attribute values: the node group's id
/// (`<render id>-<dom id>`), filled in when the node is painted.
pub(crate) const DOM_ID: &str = "\u{e000}DOMID\u{e000}";

/// The shape element a handler inserts before the label (in its own
/// coordinates), with the values its attributes are written from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Painted {
    /// An embedded diagram block ([`super::embed`]): its frame, panel and
    /// diagram, or a folded block's divider and type.
    Embed(Box<EmbedPaint>),
    /// A `<g>` of zero-roughness roughjs paths: the circles of
    /// `filledCircle`, `crossedCircle` and the anchor (`rough::circle`),
    /// and `windowPane`'s frame.
    Sketch {
        svg: Fragment,
    },
    /// `labelRect`: a 0.1 × 0.1 rect.
    LabelRect,
    /// `stateStart`: a 14 × 14 `<circle>` in a `node default` group.
    StateStart,
    /// `stateEnd`: the roughjs circles' content of its `outer-path` group
    /// (which takes the small drop shadow when the theme has one).
    StateEnd {
        body: Fragment,
    },
    /// `drawRect`'s `<rect>`; `rx` when the handler sets rounded corners,
    /// `dash` for `datastore`'s `stroke-dasharray`; `text` uses its own
    /// class.
    Rect {
        w: f64,
        h: f64,
        rx: Option<f64>,
        dash: Option<(f64, f64)>,
        class: &'static str,
    },
    /// A plain `<path class="basic label-container">` (`folder`).
    PlainPath {
        d: String,
    },
    /// Elements inserted before the label and appended after it
    /// (`collapsedGroup`: its rect, then the separator and indicator dots;
    /// `icon`: the icon box, then the outer box and the icon); [`DOM_ID`]
    /// anywhere in `before` (attribute values, text) stands for the node group's id.
    Split {
        before: Fragment,
        after: Fragment,
    },
    /// `insertPolygonShape` (`translate(x,y)`), or the diamond's own
    /// polygon (`translate(x, y)`).
    Polygon {
        points: Vec<(f64, f64)>,
        translate: (f64, f64),
        spaced: bool,
    },
    /// `person`: a rounded body rect (`x, y, w, h, r`) and the head circle
    /// (`cy, r`) in one `basic label-container` group.
    Person {
        rect: (f64, f64, f64, f64, f64),
        head: (f64, f64),
    },
    /// `block_arrow`: `insertPolygonShape` with the node's `style`
    /// attribute (set even when empty).
    BlockArrow {
        points: Vec<(f64, f64)>,
        translate: (f64, f64),
        style: String,
    },
    /// The cylinders' path and its `transform` value.
    Path {
        d: String,
        transform: String,
    },
    Circle {
        r: f64,
    },
    /// A `<path class="basic label-container">` with its `transform`
    /// (`cloud`, `bang`).
    ShapePath {
        d: String,
        transform: String,
    },
    DoubleCircle {
        outer: f64,
        inner: f64,
    },
    /// Zero-roughness roughjs drawings with a solid fill, one per point
    /// list, in a group with the attributes `group`: the outer drawing's
    /// paths directly, nested drawings (`shape.insert(() => node)`) in
    /// their own group.
    Rough {
        paths: Vec<RoughPath>,
        group: GroupAttrs,
        kind: RoughKind,
        /// Fill and stroke the handler passes to `userNodeOverrides`
        /// (`forkJoin`, `note`), overriding the node's styles.
        colors: Option<(String, String)>,
    },
}

/// The geometry of a [`Painted::Embed`], about the node's centre.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EmbedPaint {
    /// The frame's size.
    pub(crate) w: f64,
    pub(crate) h: f64,
    /// The measured height: the title and the content keep their places
    /// about it when the layout grows the frame.
    pub(crate) base_h: f64,
    /// The title band's height (0 untitled).
    pub(crate) strip: f64,
    /// The frame's corner radius (the host node's).
    pub(crate) rx: f64,
    /// The panel behind the diagram (`themeVariables.embedBkg`, else the
    /// theme's background).
    pub(crate) panel: String,
    /// An open block's diagram.
    pub(crate) inner: Option<super::embed::Inner>,
    /// A folded block's type, as a label.
    pub(crate) kind: Option<LabelBox>,
}

/// A label's measured box (`labelHelper`'s `bbox`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LabelBox {
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// SVG text (`getBBox()` of the `<text>`, positioned) or HTML.
    pub(crate) svg: bool,
    pub(crate) svg_box: crate::svg::Bounds,
    /// For SVG labels: the box's x without `text-anchor: middle`.
    pub(crate) svg_start_x: f64,
    /// For SVG labels, per line: the words, one inner `<tspan>` each.
    pub(crate) svg_lines: Vec<Vec<SvgWord>>,
    /// For HTML labels: the `div`'s style and the `span`'s inner HTML.
    pub(crate) html: Option<HtmlMarkup>,
    /// `c4LabelHelper`'s stacked sections (the label group's content after
    /// its `<rect>`) and its own translation.
    pub(crate) c4: Option<Box<C4Sections>>,
}

impl LabelBox {
    /// An `addText` label group's box at its origin: the foreignObject's.
    pub(crate) fn group_box(&self) -> crate::svg::Bounds {
        crate::svg::Bounds {
            x: 0.0,
            y: 0.0,
            w: self.width,
            h: self.height,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct C4Sections {
    pub(crate) markup: Fragment,
    pub(crate) translate: (f64, f64),
}

/// The markup `addHtmlSpan` produced.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HtmlMarkup {
    /// How the box was laid out (wrapped, natural or at its minimum width).
    pub(crate) layout: crate::text::measure::HtmlLayout,
    pub(crate) inner: String,
    /// `createText`'s `classes` (`markdown-node-label` for markdown nodes).
    pub(crate) classes: &'static str,
    /// The measured layout, drawn as SVG text.
    pub(crate) text: crate::output::svg_text::TextLabel,
}

type Rect = crate::svg::Bounds;
