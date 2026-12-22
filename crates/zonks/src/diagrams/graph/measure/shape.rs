//! `insertNode` per shape handler: [`Measure::shape`] measures the label,
//! dispatches to the handler (the submodules group them by family) and
//! assembles the [`MeasuredNode`].
use super::geometry::Bounds;
use super::style::styles_to_strings;
use super::{LabelBox, Measure, MeasuredNode, Outline, Painted};
use crate::config::js::number_truthy;
use crate::diagrams::graph::data::{LayoutNode, Preset};
use crate::output::svg_text::Background;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

mod basic;
mod block;
mod bpmn;
mod device;
mod embed;
mod icon;
pub(crate) use icon::append_icon_svg;
mod mindmap;
mod polygon;
mod state;
mod symbols;
mod wave;

/// What every shape handler reads: the node, its handler and measured label,
/// the preset size of block nodes and the look.
#[derive(Clone, Copy)]
struct ShapeInput<'s> {
    node: &'s LayoutNode,
    handler: &'s str,
    preset: Option<&'s Preset>,
    label: &'s LabelBox,
    /// The label's size.
    bw: f64,
    bh: f64,
    /// The preset size (`node.width`, `node.height`), 0 when unset.
    pw: f64,
    ph: f64,
    padding: f64,
    dir: Option<&'s str>,
}

/// What shape handlers record besides their outline and painted shape.
struct ShapeState {
    bounds: Bounds,
    label_translate: Option<(f64, f64)>,
    /// `translate(x,y)` instead of `translate(x, y)`.
    label_tight: bool,
    label_class: &'static str,
    group_class: Option<String>,
    /// `updateNodeBounds(node, rect)` without known bounds: the roughjs
    /// group's `getBBox()` is the node's size.
    rough_size: Option<(f64, f64)>,
}

/// Shapes with text of their own that the layout may grow: they are laid
/// out again at the grown size ([`Measure::text_box`]), never scaled.
pub(crate) fn relaid(shape: &str) -> bool {
    matches!(shape, "classBox" | "erBox" | "requirementBox") || crate::diagrams::usecase::shapes::is_usecase_shape(shape)
}

pub(super) const NOTCH_SIZE: f64 = 12.0;

pub(super) const TAG_RATIO: f64 = 0.2;

impl Measure<'_> {
    /// A [`relaid`] shape laid out `grow` (width, height) larger than its
    /// text needs: the size the layout grew it to.
    pub(crate) fn text_box(&self, node: &LayoutNode, grow: (f64, f64)) -> Result<MeasuredNode> {
        if let Some((family, size)) = self.usecase_font(node) {
            return self.with_font(family, &size).text_box(node, grow);
        }
        match node.shape.as_str() {
            "classBox" => self.class_box(node, grow),
            "requirementBox" => self.requirement_box(node, grow),
            "erBox" => self.er_box(node, grow),
            _ => self.usecase_shape(node, grow),
        }
    }

    /// A use-case label's font (family, `<size>px`) from the stylesheet's
    /// custom properties (`applyUsecaseFonts`), where it differs from the
    /// theme's.
    fn usecase_font<'n>(&self, node: &'n LayoutNode) -> Option<(&'n str, String)> {
        let (family, size, _) = node.usecase.as_ref()?.font.as_ref()?;
        let size = format!("{}px", crate::svg::common::number(*size));
        (self.theme_font_family() != Some(family) || self.theme_font_size() != Some(&size)).then_some((family.as_str(), size))
    }

    /// This measurer with `family` at `size` in place of the theme's font.
    fn with_font<'b>(&'b self, family: &'b str, size: &'b str) -> Measure<'b> {
        Measure {
            overrides: super::Overrides {
                font_family: Some(family),
                font_size: Some(size),
                ..self.overrides
            },
            ..*self
        }
    }

    /// `insertMeasuredNode`: the node's `getBBox()` size, and the outline
    /// `node.intersect` clips edges against.
    /// `dir` is the direction `insertNode` passes (`forkJoin` turns with
    /// it).
    pub(crate) fn shape(&self, node: &LayoutNode, dir: Option<&str>) -> Result<MeasuredNode> {
        ensure!(!node.is_group, "groups are measured separately");
        if let Some((family, size)) = self.usecase_font(node) {
            return self.with_font(family, &size).shape(node, dir);
        }
        if let Some(embed) = &node.embed {
            return self.embed_node(node, embed);
        }
        if node.shape == "labelRect" {
            return self.label_rect(node);
        }
        if relaid(&node.shape) {
            return self.text_box(node, (0.0, 0.0));
        }
        if node.shape == "rectWithTitle" {
            return self.rect_with_title(node);
        }
        let padding = node.padding(0.0);
        let handler = resolve_handler(node)?;
        // Block nodes (`getNodeFromBlock`) carry the sizes of the layout.
        let preset = node.preset.as_deref();
        let (pw, ph) = (preset.and_then(|p| p.width).unwrap_or(0.0), preset.and_then(|p| p.height).unwrap_or(0.0));
        check_preset(handler, preset, (pw, ph))?;
        // The look's symbol replaces the handler's geometry; it fits the label
        // into its clear window and applies `minNodeWidth` and a set size to
        // the body itself (no handler's preset arithmetic).
        let look = crate::looks::of(self.config);
        // An image node keeps its image under every look.
        let symbol = look.symbol(handler).filter(|_| handler != "imageSquare");
        let adjusted = match symbol {
            Some(_) => None,
            None => preset_label_node(node, handler, (pw, ph))?,
        };
        let node = adjusted.as_ref().unwrap_or(node);
        let (pw, ph) = (
            node.preset.as_ref().and_then(|p| p.width).unwrap_or(0.0),
            node.preset.as_ref().and_then(|p| p.height).unwrap_or(0.0),
        );
        let circular = matches!(handler, "circle" | "doublecircle" | "mindmapCircle");
        // Handlers that never call `labelHelper`.
        let labelled = !matches!(
            handler,
            "lightningBolt" | "stateStart" | "stateEnd" | "filledCircle" | "crossedCircle" | "choice" | "forkJoin" | "anchor"
        );
        let label = self.shape_label(node, handler, circular || symbol.is_some())?;
        // A mindmap node's `::icon(…)` (Mermaid 13, D297): the shape grows
        // around the label and the icon's slot, beside it (a circle's
        // above it).
        let mindmap_icon = node.node_type.and(node.icon.as_deref());
        let icon_above = handler == "mindmapCircle";
        let (bw, bh) = match mindmap_icon {
            Some(_) if icon_above => (label.width, label.height + mindmap::ICON_SLOT),
            Some(_) => (label.width + mindmap::ICON_SLOT, label.height.max(mindmap::ICON_GLYPH)),
            None => (label.width, label.height),
        };
        let mut bounds = Bounds::label(&label, node.center_label);
        // `c4LabelHelper` translates its label group itself.
        if let Some(c4) = &label.c4 {
            bounds.label_at(&label, c4.translate.0, c4.translate.1);
        }
        let mut state = ShapeState {
            bounds,
            label_translate: None,
            label_tight: false,
            label_class: "label",
            group_class: None,
            rough_size: None,
        };
        let input = ShapeInput {
            node,
            handler,
            preset,
            label: &label,
            bw,
            bh,
            pw,
            ph,
            padding,
            dir,
        };
        let (outline, painted) = match symbol {
            Some(symbol) => self.symbol_shape(&input, &mut state, symbol)?,
            None => self.draw_shape(handler, &input, &mut state)?,
        };
        let ShapeState {
            bounds,
            mut label_translate,
            label_tight,
            label_class,
            group_class,
            rough_size,
        } = state;
        let mut bbox = if labelled {
            bounds.union()
        } else {
            bounds.shape.context("unlabelled shapes paint a shape")?
        };
        // `labelHelper`: SVG labels start at x 0 unless `centerLabel`.
        // `c4LabelHelper` translates its label itself.
        if label_translate.is_none()
            && let Some(c4) = &label.c4
        {
            label_translate = Some(c4.translate);
        }
        let mut label_translate = label_translate.unwrap_or_else(|| {
            if label.svg && !node.center_label {
                (0.0, -label.height / 2.0)
            } else {
                (-label.width / 2.0, -label.height / 2.0)
            }
        });
        // The label moves over by half the icon's slot, which takes the
        // place before it.
        let ornament = match mindmap_icon {
            Some(reference) => {
                let half = mindmap::ICON_SLOT / 2.0;
                if icon_above {
                    label_translate.1 += half;
                } else {
                    label_translate.0 += half;
                }
                let mut moved = Bounds::label(&label, node.center_label);
                moved.label_at(&label, label_translate.0, label_translate.1);
                let at = moved.label;
                let centre = if icon_above {
                    (at.x + at.w / 2.0, at.y - half)
                } else {
                    (at.x - half, at.y + at.h / 2.0)
                };
                let (icon, glyph) = self.mindmap_icon(node, reference, centre)?;
                bbox = crate::svg::path::union(crate::svg::path::union(bbox, at), glyph);
                Some(icon)
            }
            None => None,
        };
        let (label_styles, node_styles) = match (handler, preset) {
            // These handlers do not call `styles2String`: the label takes
            // `node.labelStyle` and the rect `node.style`.
            ("composite", Some(p)) => (p.label_style.clone(), p.style.clone()),
            // Flowchart vertices carry neither (their styles are `cssStyles`;
            // the rect has no `style` attribute).
            ("composite", None) => (String::new(), String::new()),
            ("block_arrow", Some(p)) => (p.label_style.clone(), String::new()),
            _ => styles_to_strings(node),
        };
        // C4 elements take `updateNodeBounds(node, shape)`: the shape's box.
        let (mut width, mut height) = match (&node.c4, bounds.shape, rough_size) {
            (Some(_), Some(shape), _) => (shape.w, shape.h),
            _ => rough_size.unwrap_or((bbox.w, bbox.h)),
        };
        // A slanted look docks on the slanted outline and makes room for it
        // (the painted shape is slanted the same way, the label stays upright).
        let (outline, bbox) = match look.skew() {
            Some((x, rotate)) if node.c4.is_none() => {
                let points: Vec<(f64, f64)> = centred_polygon(&outline, width, height)
                    .into_iter()
                    .map(|p| crate::looks::geometry::slant(p, x, rotate))
                    .collect();
                let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                for &(px, py) in &points {
                    (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
                }
                let (w, h) = (2.0 * x0.abs().max(x1.abs()), 2.0 * y0.abs().max(y1.abs()));
                (width, height) = (width.max(w), height.max(h));
                let slanted = crate::svg::Bounds {
                    x: x0,
                    y: y0,
                    w: x1 - x0,
                    h: y1 - y0,
                };
                (Outline::BodyPolygon { w, h, points }, crate::svg::path::union(bbox, slanted))
            }
            _ => (outline, bbox),
        };
        // `addBackground`: icon shapes draw Mermaid's HTML boxes, the
        // padded `<p>` over the `div.labelBkg`.
        let label_background = match &label.html {
            Some(html) if super::icon_shape(node) => Background::Html {
                paragraph: super::icon_paragraphs(&html.inner) > 0,
            },
            _ if node.icon.is_some() || node.img.is_some() => Background::Rect,
            _ => Background::None,
        };
        Ok(MeasuredNode {
            width,
            height,
            outline,
            label,
            bbox,
            painted,
            label_translate,
            label_tight,
            label_class,
            color_slot: matches!(handler, "squareRect" | "collapsedGroup"),
            color_slot_after_look: preset.is_some() && handler == "composite" && node.color_index.is_some(),
            label_background,
            group_class,
            labelled,
            label_styles,
            node_styles,
            ornament,
        })
    }

    /// `labelHelper` for a shape handler: handlers that clear the label (or
    /// never call it) measure an empty one.
    fn shape_label(&self, node: &LayoutNode, handler: &str, ignore_min_width: bool) -> Result<LabelBox> {
        if matches!(
            handler,
            "hourglass" | "anchor" | "choice" | "forkJoin" | "lightningBolt" | "stateStart" | "stateEnd" | "filledCircle" | "crossedCircle"
        ) {
            // `node.label = ""` before `labelHelper`.
            let mut empty = node.clone();
            empty.label.clear();
            self.label(&empty, ignore_min_width)
        } else if matches!(handler, "composite" | "block_arrow") && node.preset.is_some() {
            // Block composites and arrows style only their outline with
            // `style`: the label takes `node.labelStyle` and class rules.
            let mut unstyled = node.clone();
            unstyled.css_styles = None;
            self.label(&unstyled, ignore_min_width)
        } else if handler == "bpmnAnnotation" {
            // `node.wrappingWidth = 160` before `labelHelper`.
            let mut wrapped = node.clone();
            wrapped.wrapping_width = Some(Value::from(160));
            self.label(&wrapped, ignore_min_width)
        } else {
            self.label(node, ignore_min_width)
        }
    }

    /// Dispatches to the shape's handler.
    fn draw_shape(&self, handler: &str, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        Ok(match handler {
            "squareRect" | "roundedRect" => self.rect(input, state)?,
            "question" => self.question(input, state)?,
            "hexagon" => self.hexagon(input, state)?,
            "lean_right" | "lean_left" | "trapezoid" | "inv_trapezoid" => self.lean_or_trapezoid(input, state)?,
            "subroutine" => self.subroutine(input, state)?,
            "cylinder" => self.cylinder(input, state)?,
            "mindmapCircle" => self.mindmap_circle(input, state)?,
            "cloud" | "bang" => self.cloud_or_bang(input, state)?,
            "defaultMindmapNode" => self.default_mindmap_node(input, state)?,
            "circle" | "doublecircle" => self.circle(input, state)?,
            "ellipse" => self.ellipse(input, state)?,
            "stadium" => self.stadium(input, state)?,
            "rect_left_inv_arrow" => self.rect_left_inv_arrow(input, state)?,
            "shadedProcess" => self.shaded_process(input, state)?,
            "triangle" | "flippedTriangle" => self.triangle(input, state)?,
            "slopedRect" => self.sloped_rect(input, state)?,
            "trapezoidalPentagon" => self.trapezoidal_pentagon(input, state)?,
            "card" => self.card(input, state)?,
            "curlyBraceLeft" | "curlyBraceRight" | "curlyBraces" => self.curly_brace(input, state)?,
            "filledCircle" => self.filled_circle(input, state)?,
            "tiltedCylinder" => self.tilted_cylinder(input, state)?,
            "linedCylinder" => self.lined_cylinder(input, state)?,
            "windowPane" => self.window_pane(input, state)?,
            "crossedCircle" => self.crossed_circle(input, state)?,
            "stateEnd" => self.state_end(input, state)?,
            "stateStart" => self.state_start(input, state)?,
            "lightningBolt" => self.lightning_bolt(input, state)?,
            "curvedTrapezoid" => self.curved_trapezoid(input, state)?,
            "halfRoundedRectangle" => self.half_rounded_rectangle(input, state)?,
            "dividedRectangle" => self.divided_rectangle(input, state)?,
            "linedWaveEdgedRect" => self.lined_wave_edged_rect(input, state)?,
            "taggedRect" => self.tagged_rect(input, state)?,
            "taggedWaveEdgedRectangle" => self.tagged_wave_edged_rectangle(input, state)?,
            "hourglass" => self.hourglass(input, state)?,
            "waveEdgedRectangle" | "multiWaveEdgedRectangle" => self.wave_edged_rectangle(input, state)?,
            "bowTieRect" => self.bow_tie_rect(input, state)?,
            "waveRectangle" => self.wave_rectangle(input, state)?,
            "multiRect" => self.multi_rect(input, state)?,
            "datastore" => self.datastore(input, state)?,
            "text" => self.text(input, state)?,
            "folder" => self.folder(input, state)?,
            "forkJoin" => self.fork_join(input, state)?,
            "collapsedGroup" => self.collapsed_group(input, state)?,
            "icon" | "iconSquare" | "iconRounded" | "iconCircle" => self.icon(input, state)?,
            "imageSquare" => self.image_square(input, state)?,
            "anchor" => self.anchor(input, state)?,
            "choice" => self.choice(input, state)?,
            "note" => self.note(input, state)?,
            "person" => self.person(input, state)?,
            "composite" => self.composite(input, state)?,
            "block_arrow" => self.block_arrow(input, state)?,
            "bpmnStart" | "bpmnIntermediate" | "bpmnBoundary" | "bpmnEnd" => self.bpmn_event(input, state)?,
            "bpmnGateway" => self.bpmn_gateway(input, state)?,
            "bpmnActivity" => self.bpmn_activity(input, state)?,
            "bpmnDataObject" | "bpmnDataStore" => self.bpmn_data(input, state)?,
            "bpmnAnnotation" => self.bpmn_annotation(input, state)?,
            "consoleWindow" | "browser" => self.device_window(input, state)?,
            "bucket" => self.bucket(input, state)?,
            shape => bail!("shape {shape} is not implemented"),
        })
    }
}

/// The `shapes` handler `insertNode` calls for the node's shape.
fn resolve_handler(node: &LayoutNode) -> Result<&'static str> {
    // `insertNode` turns `rect` into `roundedRect` with truthy `rx` and
    // `ry` (state diagram states), else `squareRect` (flowchart
    // vertices never set them).
    let rounded = node.rx.is_some_and(|r| r != 0.0) && node.ry.is_some_and(|r| r != 0.0);
    let handler = match node.shape.as_str() {
        "rect" if rounded => "roundedRect",
        "rect" => "squareRect",
        // `(-…-)`'s type, no `@{ shape }` name (Mermaid 13 draws it).
        "ellipse" => "ellipse",
        name => shape_handler(name).with_context(|| format!("No such shape: {name}. Please check your syntax."))?,
    };
    Ok(handler)
}

/// Block nodes (`getNodeFromBlock`) with a set size.
fn check_preset(handler: &str, preset: Option<&Preset>, (pw, ph): (f64, f64)) -> Result<()> {
    if preset.is_some() {
        ensure!(
            matches!(
                handler,
                "squareRect"
                    | "roundedRect"
                    | "question"
                    | "hexagon"
                    | "lean_right"
                    | "lean_left"
                    | "trapezoid"
                    | "inv_trapezoid"
                    | "rect_left_inv_arrow"
                    | "circle"
                    | "doublecircle"
                    | "stadium"
                    | "subroutine"
                    | "composite"
                    | "block_arrow"
                    | "person"
                    | "cylinder"
                    | "tiltedCylinder"
            ) || !(number_truthy(pw) || number_truthy(ph)),
            "the {handler} shape with a set size is not implemented"
        );
    }
    Ok(())
}

/// The outline as a polygon about the node's centre (curved outlines
/// sampled), for a `w` × `h` node.
fn centred_polygon(outline: &Outline, w: f64, h: f64) -> Vec<(f64, f64)> {
    let rect = |w: f64, h: f64| vec![(-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0), (w / 2.0, h / 2.0), (-w / 2.0, h / 2.0)];
    let diamond = |w: f64, h: f64| vec![(0.0, -h / 2.0), (w / 2.0, 0.0), (0.0, h / 2.0), (-w / 2.0, 0.0)];
    let oval = |rx: f64, ry: f64| crate::looks::geometry::ellipse(0.0, 0.0, rx, ry).points;
    match outline {
        Outline::Rect | Outline::Cylinder { .. } | Outline::TiltedCylinder { .. } => rect(w, h),
        Outline::Question => diamond(w, h),
        Outline::Body { w, h, diamond: true } => diamond(*w, *h),
        Outline::Body { w, h, diamond: false } => rect(*w, *h),
        Outline::Circle(r) => oval(*r, *r),
        Outline::Ellipse { rx, ry } => oval(*rx, *ry),
        Outline::BodyPolygon { points, .. } => points.clone(),
        Outline::Polygon(points) => {
            // `intersect_polygon` puts the points' minimum at the box's corner.
            let x0 = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            let y0 = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
            points.iter().map(|&(x, y)| (x - x0 - w / 2.0, y - y0 - h / 2.0)).collect()
        }
    }
}

/// The node `labelHelper` measures: `cylinder`, `tiltedCylinder` and
/// `hexagon` turn a set size into the label's first (`None`: the node
/// itself).
fn preset_label_node(node: &LayoutNode, handler: &str, (pw, ph): (f64, f64)) -> Result<Option<LayoutNode>> {
    // `hexagon` turns the set size into the label's before
    // `labelHelper`.
    let cylinder_preset = |copy: &mut LayoutNode| -> Result<()> {
        let p = copy.preset.as_mut().context("preset")?;
        if handler == "cylinder" {
            // `cylinder`: the width less the padding, the height less
            // the padding and three caps.
            let pad = 24.0;
            if number_truthy(pw) {
                p.width = Some((pw - pad).max(8.0));
            }
            if number_truthy(ph) {
                let rx = pw / 2.0;
                let ry = rx / (2.5 + pw / 50.0);
                p.height = Some((ph - pad - ry * 3.0).max(8.0));
            }
        } else {
            // `tiltedCylinder`.
            let pad = 12.0;
            if number_truthy(ph) {
                p.height = Some((ph - pad).max(5.0));
            }
            if number_truthy(pw) {
                let ry = ph / 2.0;
                let rx = ry / (2.5 + ph / 50.0);
                p.width = Some((pw - pad - rx * 3.0).max(10.0));
            }
        }
        Ok(())
    };
    Ok(
        if matches!(handler, "cylinder" | "tiltedCylinder") && (number_truthy(pw) || number_truthy(ph)) {
            let mut copy = node.clone();
            cylinder_preset(&mut copy)?;
            Some(copy)
        } else if handler == "hexagon" && (number_truthy(pw) || number_truthy(ph)) {
            let f = 3.5;
            let (lpx, lpy) = (70.0, 32.0);
            let m = ph / f;
            let mut copy = node.clone();
            let p = copy.preset.as_mut().context("preset")?;
            p.width = Some(pw - 2.0 * m - lpy);
            p.height = Some(ph - lpx);
            ensure!(
                p.width.is_some_and(|w| w > 0.0),
                "hexagons narrower than their padding are not implemented"
            );
            Some(copy)
        } else {
            None
        },
    )
}

impl Measure<'_> {
    /// A roughjs shape drawn with `userNodeOverrides(node, {})`: roughness
    /// 0 and a solid fill ([`super::rough::rough`]).
    fn rough_look(
        &self,
        input: &ShapeInput<'_>,
        drawing: super::rough::RoughDrawing,
        bounds: &mut Bounds,
        rough_size: &mut Option<(f64, f64)>,
    ) -> Result<Painted> {
        // Unsupported node styles fail here, at measurement.
        self.rough_paint(input.node)?;
        let super::rough::RoughDrawing { paths, group, kind, offset } = drawing;
        Ok(super::rough::rough(paths, group, kind, offset, bounds, rough_size))
    }

    /// `labelRect` with an empty label (`createText` with width 10) and a
    /// 0.1 rect whose `getBBox()` is the node's size.
    fn label_rect(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        if !node.label.is_empty() {
            return self.labelled_label_rect(node);
        }
        let label = self.create_text("", false, true, 10.0, 0.0)?;
        let size = 0.1;
        let bbox = crate::svg::Bounds {
            x: 0.0,
            y: 0.0,
            w: size,
            h: size,
        };
        Ok(MeasuredNode {
            width: size,
            height: size,
            outline: Outline::Rect,
            label,
            bbox,
            painted: Painted::LabelRect,
            label_translate: (0.0, 0.0),
            label_tight: false,
            label_class: "label",
            color_slot: false,
            color_slot_after_look: false,
            label_background: Background::None,
            group_class: None,
            labelled: true,
            label_styles: String::new(),
            node_styles: String::new(),
            ornament: None,
        })
    }

    /// `labelRect` with a label: `labelHelper` with the label, centred on
    /// the node by the label group's translation, and the hidden 0.1 rect;
    /// the group's `getBBox()` is the node's size.
    fn labelled_label_rect(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let label = self.label(node, false)?;
        let size = 0.1;
        let (w, h) = (label.width, label.height);
        let label_box = crate::svg::Bounds {
            x: -w / 2.0,
            y: -h / 2.0,
            w,
            h,
        };
        let mut bbox = crate::svg::Bounds {
            x: 0.0,
            y: 0.0,
            w: size,
            h: size,
        };
        bbox.union(label_box);
        Ok(MeasuredNode {
            width: bbox.w,
            height: bbox.h,
            outline: Outline::Rect,
            label,
            bbox,
            painted: Painted::LabelRect,
            label_translate: (-w / 2.0, -h / 2.0),
            label_tight: false,
            label_class: "label",
            color_slot: false,
            color_slot_after_look: false,
            label_background: Background::None,
            group_class: None,
            labelled: true,
            label_styles: String::new(),
            node_styles: String::new(),
            ornament: None,
        })
    }
}

pub(super) const FRAME_WIDTH: f64 = 8.0;

/// `generateShapeMap()` entries (name, handler) in insertion order.
const SHAPE_MAP: &[(&str, &str)] = &[
    // Mermaid 13 draws it as `rounded`.
    ("state", "roundedRect"),
    ("choice", "choice"),
    ("note", "note"),
    ("composite", "composite"),
    ("rectWithTitle", "rectWithTitle"),
    ("labelRect", "labelRect"),
    ("block_arrow", "block_arrow"),
    ("collapsedGroup", "collapsedGroup"),
    ("iconSquare", "iconSquare"),
    ("iconCircle", "iconCircle"),
    ("icon", "icon"),
    ("iconRounded", "iconRounded"),
    ("imageSquare", "imageSquare"),
    ("anchor", "anchor"),
    ("kanbanItem", "kanbanItem"),
    ("mindmapCircle", "mindmapCircle"),
    ("defaultMindmapNode", "defaultMindmapNode"),
    ("classBox", "classBox"),
    ("erBox", "erBox"),
    ("requirementBox", "requirementBox"),
    ("usecaseActor", "usecaseActor"),
    ("usecaseActorHollow", "usecaseActorHollow"),
    ("usecaseActorAwesome", "usecaseActorAwesome"),
    ("usecaseActorIcon", "usecaseActorIcon"),
    ("usecaseBusiness", "usecaseBusiness"),
    ("usecaseEllipse", "usecaseEllipse"),
    ("usecaseJsonTable", "usecaseJsonTable"),
    ("bpmn-start", "bpmnStart"),
    ("bpmn-intermediate", "bpmnIntermediate"),
    ("bpmn-boundary", "bpmnBoundary"),
    ("bpmn-end", "bpmnEnd"),
    ("bpmn-gateway", "bpmnGateway"),
    ("bpmn-activity", "bpmnActivity"),
    ("bpmn-data", "bpmnDataObject"),
    ("bpmn-data-store", "bpmnDataStore"),
    ("bpmn-annotation", "bpmnAnnotation"),
    ("rect", "squareRect"),
    ("proc", "squareRect"),
    ("process", "squareRect"),
    ("rectangle", "squareRect"),
    ("squareRect", "squareRect"),
    ("rounded", "roundedRect"),
    ("event", "roundedRect"),
    ("roundedRect", "roundedRect"),
    ("stadium", "stadium"),
    ("terminal", "stadium"),
    ("pill", "stadium"),
    ("fr-rect", "subroutine"),
    ("subprocess", "subroutine"),
    ("subproc", "subroutine"),
    ("framed-rectangle", "subroutine"),
    ("subroutine", "subroutine"),
    ("cyl", "cylinder"),
    ("db", "cylinder"),
    ("database", "cylinder"),
    ("cylinder", "cylinder"),
    ("datastore", "datastore"),
    ("data-store", "datastore"),
    ("folder", "folder"),
    ("directory", "folder"),
    ("bucket", "bucket"),
    ("console", "consoleWindow"),
    ("browser", "browser"),
    ("person", "person"),
    ("circle", "circle"),
    ("circ", "circle"),
    ("bang", "bang"),
    ("bang", "bang"),
    ("cloud", "cloud"),
    ("cloud", "cloud"),
    ("diam", "question"),
    ("decision", "question"),
    ("diamond", "question"),
    ("question", "question"),
    ("hex", "hexagon"),
    ("hexagon", "hexagon"),
    ("prepare", "hexagon"),
    ("lean-r", "lean_right"),
    ("lean-right", "lean_right"),
    ("in-out", "lean_right"),
    ("lean_right", "lean_right"),
    ("lean-l", "lean_left"),
    ("lean-left", "lean_left"),
    ("out-in", "lean_left"),
    ("lean_left", "lean_left"),
    ("trap-b", "trapezoid"),
    ("priority", "trapezoid"),
    ("trapezoid-bottom", "trapezoid"),
    ("trapezoid", "trapezoid"),
    ("trap-t", "inv_trapezoid"),
    ("manual", "inv_trapezoid"),
    ("trapezoid-top", "inv_trapezoid"),
    ("inv-trapezoid", "inv_trapezoid"),
    ("inv_trapezoid", "inv_trapezoid"),
    ("dbl-circ", "doublecircle"),
    ("double-circle", "doublecircle"),
    ("doublecircle", "doublecircle"),
    ("text", "text"),
    ("notch-rect", "card"),
    ("card", "card"),
    ("notched-rectangle", "card"),
    ("lin-rect", "shadedProcess"),
    ("lined-rectangle", "shadedProcess"),
    ("lined-process", "shadedProcess"),
    ("lin-proc", "shadedProcess"),
    ("shaded-process", "shadedProcess"),
    ("sm-circ", "stateStart"),
    ("start", "stateStart"),
    ("small-circle", "stateStart"),
    ("stateStart", "stateStart"),
    ("fr-circ", "stateEnd"),
    ("stop", "stateEnd"),
    ("framed-circle", "stateEnd"),
    ("stateEnd", "stateEnd"),
    ("fork", "forkJoin"),
    ("join", "forkJoin"),
    ("forkJoin", "forkJoin"),
    ("hourglass", "hourglass"),
    ("hourglass", "hourglass"),
    ("collate", "hourglass"),
    ("brace", "curlyBraceLeft"),
    ("comment", "curlyBraceLeft"),
    ("brace-l", "curlyBraceLeft"),
    ("brace-r", "curlyBraceRight"),
    ("braces", "curlyBraces"),
    ("bolt", "lightningBolt"),
    ("com-link", "lightningBolt"),
    ("lightning-bolt", "lightningBolt"),
    ("doc", "waveEdgedRectangle"),
    ("doc", "waveEdgedRectangle"),
    ("document", "waveEdgedRectangle"),
    ("delay", "halfRoundedRectangle"),
    ("half-rounded-rectangle", "halfRoundedRectangle"),
    ("h-cyl", "tiltedCylinder"),
    ("das", "tiltedCylinder"),
    ("horizontal-cylinder", "tiltedCylinder"),
    ("lin-cyl", "linedCylinder"),
    ("disk", "linedCylinder"),
    ("lined-cylinder", "linedCylinder"),
    ("curv-trap", "curvedTrapezoid"),
    ("curved-trapezoid", "curvedTrapezoid"),
    ("display", "curvedTrapezoid"),
    ("div-rect", "dividedRectangle"),
    ("div-proc", "dividedRectangle"),
    ("divided-rectangle", "dividedRectangle"),
    ("divided-process", "dividedRectangle"),
    ("tri", "triangle"),
    ("extract", "triangle"),
    ("triangle", "triangle"),
    ("win-pane", "windowPane"),
    ("internal-storage", "windowPane"),
    ("window-pane", "windowPane"),
    ("f-circ", "filledCircle"),
    ("junction", "filledCircle"),
    ("filled-circle", "filledCircle"),
    ("notch-pent", "trapezoidalPentagon"),
    ("loop-limit", "trapezoidalPentagon"),
    ("notched-pentagon", "trapezoidalPentagon"),
    ("flip-tri", "flippedTriangle"),
    ("manual-file", "flippedTriangle"),
    ("flipped-triangle", "flippedTriangle"),
    ("sl-rect", "slopedRect"),
    ("manual-input", "slopedRect"),
    ("sloped-rectangle", "slopedRect"),
    ("docs", "multiWaveEdgedRectangle"),
    ("documents", "multiWaveEdgedRectangle"),
    ("st-doc", "multiWaveEdgedRectangle"),
    ("stacked-document", "multiWaveEdgedRectangle"),
    ("st-rect", "multiRect"),
    ("procs", "multiRect"),
    ("processes", "multiRect"),
    ("stacked-rectangle", "multiRect"),
    ("bow-rect", "bowTieRect"),
    ("stored-data", "bowTieRect"),
    ("bow-tie-rectangle", "bowTieRect"),
    ("cross-circ", "crossedCircle"),
    ("summary", "crossedCircle"),
    ("crossed-circle", "crossedCircle"),
    ("tag-doc", "taggedWaveEdgedRectangle"),
    ("tag-doc", "taggedWaveEdgedRectangle"),
    ("tagged-document", "taggedWaveEdgedRectangle"),
    ("tag-rect", "taggedRect"),
    ("tagged-rectangle", "taggedRect"),
    ("tag-proc", "taggedRect"),
    ("tagged-process", "taggedRect"),
    ("flag", "waveRectangle"),
    ("paper-tape", "waveRectangle"),
    ("odd", "rect_left_inv_arrow"),
    ("rect_left_inv_arrow", "rect_left_inv_arrow"),
    ("lin-doc", "linedWaveEdgedRect"),
    ("lined-document", "linedWaveEdgedRect"),
];

/// The handler `shapes[name]` names (`Object.fromEntries`: the last entry of
/// a duplicated name wins).
pub(crate) fn shape_handler(name: &str) -> Option<&'static str> {
    SHAPE_MAP.iter().rev().find(|(n, _)| *n == name).map(|(_, h)| *h)
}
