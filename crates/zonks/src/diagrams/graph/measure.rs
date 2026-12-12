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

use crate::output::dom::Fragment;
use crate::text::fonts::FontBook;
use serde_json::Value;

pub(crate) use geometry::{label_origin, resolve_node_dir};
pub(crate) use label::{LabelWork, MeasuredTerminals, TerminalLabel, icon_paragraphs, icon_shape, icon_size};
pub(crate) use markdown::{SvgWord, svg_markdown_lines};
pub(crate) use markdown::{decode_entities, decode_html_entities, replace_icons};
pub(crate) use rough::{GroupAttrs, RoughKind, RoughPath, SketchPath, line_path, polyline, rough_paint, rough_path_data};
pub(crate) use shape::{append_icon_svg, relaid, shape_handler};
pub(crate) use style::{border_and_background_styles, edge_styles_to_strings, is_label_style, styles_to_strings};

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
    /// The diagram's stylesheet, when label `class` and `id` attributes may
    /// be checked against it (`None` rejects them).
    pub(crate) stylesheet: Option<&'a str>,
    /// The render's configurations derived from `config` for a node's own
    /// font (`derived_config`), kept so that each is built once per render
    /// and not once per node; `None` builds one per use. A measurer built
    /// over a temporary `config` must set this to `None`: the cache keys a
    /// base by its address, which a temporary's successor may reuse.
    pub(crate) derived: Option<&'a DerivedConfigs>,
}

/// A render's derived configurations, by what they were derived from and for.
pub(crate) type DerivedConfigs = std::cell::RefCell<Vec<((usize, String), std::rc::Rc<Value>)>>;

impl Measure<'_> {
    /// `config` with `change` applied, built once per `key` where the
    /// render keeps them (`derived`).
    pub(crate) fn derived_config(&self, key: String, change: impl FnOnce(&mut Value)) -> std::rc::Rc<Value> {
        derived_config(self.config, self.derived, key, change)
    }
}

/// `base` with `change` applied, found in `cache` under `key` or built and
/// kept there. The base is part of the key by its address, so every keyed
/// base must live as long as the cache (the render's configuration, or a
/// derived one, which the cache holds).
fn derived_config(base: &Value, cache: Option<&DerivedConfigs>, key: String, change: impl FnOnce(&mut Value)) -> std::rc::Rc<Value> {
    let key = (std::ptr::from_ref(base) as usize, key);
    if let Some(found) = cache.and_then(|d| d.borrow().iter().find(|(k, _)| *k == key).map(|(_, c)| c.clone())) {
        return found;
    }
    let mut config = base.clone();
    change(&mut config);
    let config = std::rc::Rc::new(config);
    if let Some(cache) = cache {
        cache.borrow_mut().push((key, config.clone()));
    }
    config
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
}

/// In a [`Painted::Split`]'s attribute values: the node group's id
/// (`<render id>-<dom id>`), filled in when the node is painted.
pub(crate) const DOM_ID: &str = "\u{e000}DOMID\u{e000}";

/// The shape element a handler inserts before the label (in its own
/// coordinates), with the values its attributes are written from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Painted {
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
