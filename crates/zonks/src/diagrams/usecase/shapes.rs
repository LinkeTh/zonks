//! Mermaid's use-case shapes (`shapes/usecaseActor*.ts`,
//! `usecaseEllipse.ts`, `usecaseBusiness.ts`, `usecaseJsonTable.ts`) for
//! every look, built as fragments ([`Painted::Split`]); the handDrawn look
//! draws their bodies with rough.js (`userNodeOverrides(node, {})`).
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{Measure, MeasuredNode, Outline, Painted, styles_to_strings};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::Bounds;
use crate::svg::common::number as n;
use crate::svg::sketch::{Shape, SketchPath};
use anyhow::{Context, Result, ensure};
use serde_json::Value;

const ACTOR_FIGURE_WIDTH: f64 = 56.0;
const ACTOR_FIGURE_HEIGHT: f64 = 72.0;
const ACTOR_LABEL_GAP: f64 = 8.0;
const STEREOTYPE_LABEL_GAP: f64 = 2.0;

const STICK_FIGURE_PATH: &str = "M 0 -12 C 6.627 -12 12 -17.373 12 -24 C 12 -30.627 6.627 -36 0 -36 C -6.627 -36 -12 -30.627 -12 -24 C -12 -17.373 -6.627 -12 0 -12 Z M 0 -12 V 8 M -17 -5 H 17 M 0 8 L -15 28 M 0 8 L 15 28";
const AWESOME_SILHOUETTE_PATH: &str = "M 0 -34 C 7.18 -34 13 -28.18 13 -21 C 13 -13.82 7.18 -8 0 -8 C -7.18 -8 -13 -13.82 -13 -21 C -13 -28.18 -7.18 -34 0 -34 Z M -24 25 C -24 7 -14 -3 0 -3 C 14 -3 24 7 24 25 C 24 28 21 30 18 30 H -18 C -21 30 -24 28 -24 25 Z";
const HOLLOW_BODY_PATH: &str = "M -22 -10 H 22 V 0 H 6 L 22 17 L 13 28 L 0 13 L -13 28 L -22 17 L -6 0 H -22 Z";

/// An ellipse of radii `rx`, `ry` at the origin with `class` and `style`.
fn ellipse_fragment(class: &str, style: &str, rx: f64, ry: f64) -> Fragment {
    let mut fragment = Fragment::new();
    fragment.append_with(
        Fragment::ROOT,
        "ellipse",
        &[
            ("class", class),
            ("style", style),
            ("rx", &n(rx)),
            ("ry", &n(ry)),
            ("cx", "0"),
            ("cy", "0"),
        ],
    );
    fragment
}

/// `getNodeClasses`' first class.
fn node_class(node: &LayoutNode) -> &'static str {
    match node.look.as_ref().and_then(Value::as_str) {
        Some("handDrawn") => "rough-node",
        _ => "node",
    }
}

/// A rough.js drawing of `shape` with `userNodeOverrides(node, {})`, or
/// with `{ fill: "none" }` (`hollow`), and its box.
fn sketch(measure: &Measure<'_>, node: &LayoutNode, shape: Shape<'_>, hollow: bool) -> Result<(Vec<SketchPath>, Bounds)> {
    let mut paint = crate::diagrams::graph::measure::rough_paint(measure.config, node)?;
    if hollow {
        paint.fill = "none".into();
    }
    // `userNodeOverrides`' `fillWeight: 1.5`.
    crate::diagrams::graph::measure::sketch_paths_weighted(shape, &paint, 1.5)
}

/// The use-case ellipse (`usecaseEllipse`, `usecaseBusiness`) of radii
/// `rx`, `ry`: an `<ellipse>`, or under the handDrawn look `rc.ellipse`
/// with `class` and `rough_style` (`None`: absent), and its box
/// (`getBBox()`).
fn ellipse_body(
    measure: &Measure<'_>,
    node: &LayoutNode,
    hand_drawn: bool,
    class: &str,
    style: &str,
    rough_style: Option<&str>,
    (rx, ry): (f64, f64),
) -> Result<(Fragment, Bounds)> {
    if hand_drawn {
        let (paths, b) = sketch(measure, node, Shape::Ellipse([0.0, 0.0, rx * 2.0, ry * 2.0]), false)?;
        let fragment = crate::diagrams::graph::measure::sketched(&paths, &[("class", Some(class)), ("style", rough_style)]);
        return Ok((fragment, b));
    }
    let ellipse = Bounds {
        x: -rx,
        y: -ry,
        w: rx * 2.0,
        h: ry * 2.0,
    };
    Ok((ellipse_fragment(class, style, rx, ry), ellipse))
}

/// `businessMarkerPathForCircle(centerY, radius)`.
fn business_marker_for_circle(center_y: f64, radius: f64) -> String {
    use zonks_num::math::{cos, sin};
    const RATIO: f64 = 0.6;
    let angle = std::f64::consts::PI / 3.0;
    let center_offset = radius * RATIO;
    let half_chord = radius * (1.0 - RATIO * RATIO).sqrt();
    let (dx, dy) = (cos(angle), -sin(angle));
    let cx = center_offset * -dy;
    let cy = center_y + center_offset * dx;
    let (hx, hy) = (half_chord * dx, half_chord * dy);
    format!("M {} {} L {} {}", n(cx - hx), n(cy - hy), n(cx + hx), n(cy + hy))
}

/// The node's use-case variant: `normal`, `hollow` or `awesome`.
fn actor_variant(shape: &str) -> Option<&'static str> {
    match shape {
        "usecaseActor" => Some("normal"),
        "usecaseActorHollow" => Some("hollow"),
        "usecaseActorAwesome" => Some("awesome"),
        "usecaseActorIcon" => Some("icon"),
        _ => None,
    }
}

/// Whether `shape` is drawn here.
pub(crate) fn is_usecase_shape(shape: &str) -> bool {
    actor_variant(shape).is_some() || matches!(shape, "usecaseEllipse" | "usecaseBusiness" | "usecaseJsonTable")
}

impl Measure<'_> {
    /// A use-case shape.
    pub(crate) fn usecase_shape(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
        let hand_drawn = look == "handDrawn";
        let fields = node.usecase.as_deref().context("use-case node fields")?;
        // The shared checks of measured styles; sizes come from the
        // use-case fonts.
        let key = |s: &String| s.split(':').next().unwrap_or("").trim().to_owned();
        crate::diagrams::graph::measure::check_label_styles(
            node.css_styles
                .iter()
                .flatten()
                .chain(&node.css_compiled_styles)
                .filter(|s| key(s) != "font-weight"),
        )?;
        ensure!(
            node.css_styles
                .iter()
                .flatten()
                .chain(&node.css_compiled_styles)
                .all(|s| key(s) != "font-size"),
            "font sizes on use-case shapes are not implemented"
        );
        let (label_styles, node_styles) = styles_to_strings(node);
        let label = self.label(node, false)?;
        // `insertLabel(shapeSvg, «stereotype», { labelStyle, padding: 0,
        // width: node.wrappingWidth })`: the node's label without a minimum
        // width.
        let stereotype = match &fields.stereotype {
            Some(text) => {
                let mut inserted = node.clone();
                inserted.label = format!("\u{ab}{text}\u{bb}");
                inserted.min_width = None;
                // `createText`'s default `markdown: true`, without classes.
                inserted.label_type = "markdown".into();
                let mut s = self.label(&inserted, true)?;
                if let Some(markup) = &mut s.html {
                    markup.classes = "";
                }
                Some(s)
            }
            None => None,
        };
        let (sw, sh) = stereotype.as_ref().map_or((0.0, 0.0), |s| (s.width, s.height));
        let (bw, bh) = (label.width, label.height);
        // `positionLabel` subtracts the box origin (SVG text's `getBBox()`).
        let (ox, oy) = crate::diagrams::graph::measure::label_origin(&label);
        let label_box = |x: f64, y: f64| {
            Bounds {
                x: 0.0,
                y: 0.0,
                w: bw,
                h: bh,
            }
            .translated(x, y)
        };
        let union = crate::svg::path::union;
        let padding = node.padding.as_f64().unwrap_or(0.0);
        let measured = |width: f64,
                        height: f64,
                        outline: Outline,
                        bbox: Bounds,
                        before: Fragment,
                        after: Fragment,
                        translate: (f64, f64),
                        tight: bool,
                        class: &'static str| MeasuredNode {
            width,
            height,
            outline,
            label: label.clone(),
            bbox,
            painted: Painted::Split { before, after },
            label_translate: translate,
            label_tight: tight,
            label_class: class,
            color_slot: true,
            color_slot_after_look: false,
            label_background: crate::output::svg_text::Background::None,
            group_class: None,
            labelled: true,
            label_styles: label_styles.clone(),
            node_styles: node_styles.clone(),
            insertion: Default::default(),
        };
        if let Some(variant) = actor_variant(&node.shape) {
            // `renderUsecaseActor`: the figure above the label, in an
            // invisible outline rect.
            let stereotype_gap = if stereotype.is_some() { sh + STEREOTYPE_LABEL_GAP } else { 0.0 };
            let content = ACTOR_FIGURE_HEIGHT + ACTOR_LABEL_GAP + bh + stereotype_gap;
            let w = ACTOR_FIGURE_WIDTH.max(bw).max(sw) + padding * 2.0;
            let h = content + padding * 2.0;
            let top = -content / 2.0;
            let glyph_y = top + ACTOR_FIGURE_HEIGHT / 2.0;
            let stereotype_top = top + ACTOR_FIGURE_HEIGHT + ACTOR_LABEL_GAP;
            let label_center = stereotype_top + stereotype_gap + bh / 2.0;
            let (lx, ly) = (-bw / 2.0 - ox, label_center - bh / 2.0 - oy);
            let style = (!node_styles.is_empty()).then_some(node_styles.as_str());
            let class = match variant {
                "normal" => "usecase-actor-shape usecase-actor-normal",
                "hollow" => "usecase-actor-hollow",
                "icon" => "usecase-actor-icon",
                _ => "usecase-actor-awesome",
            };
            let mut after = Fragment::new();
            if let Some(s) = &stereotype {
                inserted_label(
                    &mut after,
                    Fragment::ROOT,
                    "usecase-stereotype",
                    &label_styles,
                    s,
                    0.0,
                    stereotype_top + sh / 2.0,
                )?;
            }
            let glyph = after.append_with(Fragment::ROOT, "g", &[("class", &format!("usecase-actor-glyph {class}"))]);
            if let Some(style) = style {
                after.attr(glyph, "style", style);
            }
            after.attr(glyph, "transform", format!("translate(0,{})", n(glyph_y)));
            // `appendActorPath`/`appendActorCircle`: under the handDrawn
            // look a rough.js drawing inserted as the glyph's first child.
            let rough_glyph = |after: &mut Fragment, shape: Shape<'_>, class: &str, hollow: bool| -> Result<()> {
                let (paths, _) = sketch(self, node, shape, hollow)?;
                let g = crate::diagrams::graph::measure::sketch_into(after, glyph, &paths, &[("class", Some(class))], None);
                after.lower(g);
                Ok(())
            };
            match variant {
                "normal" if hand_drawn => rough_glyph(&mut after, Shape::Path(STICK_FIGURE_PATH), "usecase-actor-stick", false)?,
                "normal" => {
                    after.append_with(glyph, "path", &[("class", "usecase-actor-stick"), ("d", STICK_FIGURE_PATH)]);
                }
                "icon" => {
                    // `drawIconActor`: the frame and `getIconSVG`'s unknown
                    // icon (42 × 42, centred on y = -2); the use-case
                    // renderer rejects icons a registered pack has.
                    if hand_drawn {
                        rough_glyph(
                            &mut after,
                            Shape::Rectangle([-26.0, -28.0, 52.0, 52.0]),
                            "usecase-actor-icon-frame",
                            false,
                        )?;
                    } else {
                        after.append_with(
                            glyph,
                            "rect",
                            &[
                                ("class", "usecase-actor-icon-frame"),
                                ("x", "-26"),
                                ("y", "-28"),
                                ("width", "52"),
                                ("height", "52"),
                                ("rx", "4"),
                                ("ry", "4"),
                            ],
                        );
                    }
                    let symbol = after.append_with(
                        glyph,
                        "g",
                        &[
                            ("class", "usecase-actor-icon-symbol usecase-actor-icon-fallback"),
                            ("aria-hidden", "true"),
                            ("transform", "translate(-21,-23)"),
                        ],
                    );
                    let inner = after.append(symbol, "g");
                    crate::diagrams::graph::measure::append_icon_svg(&mut after, inner, "42", None);
                }
                "hollow" if hand_drawn => {
                    // The head first, then the body before it.
                    rough_glyph(&mut after, Shape::Circle([0.0, -23.0, 18.0]), "usecase-actor-hollow-head", true)?;
                    rough_glyph(&mut after, Shape::Path(HOLLOW_BODY_PATH), "usecase-actor-hollow-body", true)?;
                }
                "hollow" => {
                    after.append_with(
                        glyph,
                        "circle",
                        &[
                            ("class", "usecase-actor-hollow-head"),
                            ("cx", "0"),
                            ("cy", "-23"),
                            ("r", "9"),
                            ("fill", "none"),
                        ],
                    );
                    after.append_with(
                        glyph,
                        "path",
                        &[("class", "usecase-actor-hollow-body"), ("d", HOLLOW_BODY_PATH), ("fill", "none")],
                    );
                }
                _ if hand_drawn => rough_glyph(
                    &mut after,
                    Shape::Path(AWESOME_SILHOUETTE_PATH),
                    "usecase-actor-awesome-silhouette",
                    false,
                )?,
                _ => {
                    after.append_with(
                        glyph,
                        "path",
                        &[("class", "usecase-actor-awesome-silhouette"), ("d", AWESOME_SILHOUETTE_PATH)],
                    );
                }
            }
            if fields.business {
                let d = match variant {
                    "normal" => business_marker_for_circle(-24.0, 12.0),
                    "hollow" => business_marker_for_circle(-23.0, 9.0),
                    "icon" => "M 12 -8 L 26 -26".to_owned(),
                    _ => business_marker_for_circle(-21.0, 13.0),
                };
                after.append_with(
                    glyph,
                    "path",
                    &[
                        ("class", "usecase-business-marker usecase-actor-business-marker"),
                        ("d", &d),
                        ("fill", "none"),
                        ("style", "stroke: inherit !important; stroke-width: inherit !important"),
                    ],
                );
            }
            let mut before = Fragment::new();
            before.append_with(
                Fragment::ROOT,
                "rect",
                &[
                    ("class", "usecase-actor-outline"),
                    ("x", &n(-w / 2.0)),
                    ("y", &n(-h / 2.0)),
                    ("width", &n(w)),
                    ("height", &n(h)),
                    ("opacity", "0"),
                    ("aria-hidden", "true"),
                ],
            );
            let outline_box = Bounds {
                x: -w / 2.0,
                y: -h / 2.0,
                w,
                h,
            };
            // The glyphs stay inside the outline.
            let bbox = union(outline_box, label_box(lx, ly));
            let mut m = measured(
                outline_box.w,
                outline_box.h,
                Outline::Rect,
                bbox,
                before,
                after,
                (lx, ly),
                true,
                "label actor-label usecase-actor-label",
            );
            m.group_class = Some(format!(
                "{} {} usecase-actor-variant usecase-actor-{variant}",
                node_class(node),
                node.css_classes
            ));
            return Ok(m);
        }
        let half_padding = padding / 2.0;
        match node.shape.as_str() {
            "usecaseEllipse" => {
                let rx = bw / 2.0 + half_padding * 2.0;
                let ry = bh / 2.0 + half_padding * 2.0;
                // `ellipseElem.attr("style", cssStyles)` when truthy.
                let css = crate::diagrams::graph::measure::css_style(node);
                let (before, ellipse) = ellipse_body(self, node, hand_drawn, "basic label-container", &node_styles, css.as_deref(), (rx, ry))?;
                let (lx, ly) = (-bw / 2.0, -bh / 2.0);
                Ok(measured(
                    ellipse.w,
                    ellipse.h,
                    Outline::Ellipse { rx, ry },
                    union(ellipse, label_box(lx, ly)),
                    before,
                    Fragment::new(),
                    (lx, ly),
                    false,
                    "label",
                ))
            }
            "usecaseBusiness" => {
                // The stereotype above the label, 2 px apart.
                let gap = if stereotype.is_some() { 2.0 } else { 0.0 };
                let (lw, lh) = (bw.max(sw), bh + sh + gap);
                let rx = lw / 2.0 + half_padding * 2.0;
                let ry = lh / 2.0 + half_padding * 2.0;
                let inset = (half_padding / 5.0).max(1.0).min(half_padding / 2.0);
                let start_x = lw / 2.0 + inset;
                let end_x = rx - inset;
                let (sx, ex) = (start_x / rx, end_x / rx);
                let start_y = ry * (1.0 - sx * sx).max(0.0).sqrt();
                let end_y = -ry * (1.0 - ex * ex).max(0.0).sqrt();
                let (before, ellipse) = ellipse_body(
                    self,
                    node,
                    hand_drawn,
                    "basic label-container usecase-business-ellipse",
                    &node_styles,
                    None,
                    (rx, ry),
                )?;
                let mut after = Fragment::new();
                if let Some(s) = &stereotype {
                    inserted_label(
                        &mut after,
                        Fragment::ROOT,
                        "usecase-stereotype",
                        &label_styles,
                        s,
                        0.0,
                        -lh / 2.0 + sh / 2.0,
                    )?;
                }
                let marker = after.append_with(
                    Fragment::ROOT,
                    "path",
                    &[
                        ("class", "usecase-business-marker"),
                        ("d", &format!("M {} {} L {} {}", n(start_x), n(start_y), n(end_x), n(end_y))),
                        ("fill", "none"),
                    ],
                );
                if !node_styles.is_empty() {
                    after.attr(marker, "style", node_styles.as_str());
                }
                let (lx, ly) = (-bw / 2.0 - ox, lh / 2.0 - bh - oy);
                let mut m = measured(
                    ellipse.w,
                    ellipse.h,
                    Outline::Ellipse { rx, ry },
                    union(ellipse, label_box(lx, ly)),
                    before,
                    after,
                    (lx, ly),
                    true,
                    "label usecase-label",
                );
                m.group_class = Some(format!("{} {} usecase-business-shape", node_class(node), node.css_classes));
                Ok(m)
            }
            "usecaseJsonTable" => self.usecase_json_table(node, label, &label_styles, &node_styles),
            other => anyhow::bail!("the use-case shape {other} is not implemented"),
        }
    }
}

const CELL_PADDING_X: f64 = 8.0;
const CELL_PADDING_Y: f64 = 4.0;

impl Measure<'_> {
    /// `insertLabel(parent, text, { padding: 0, centerLabel: true })`: an
    /// HTML label at `config.flowchart.wrappingWidth`.
    fn usecase_inserted_label(&self, text: &str) -> Result<crate::diagrams::graph::measure::LabelBox> {
        let width = self.config["flowchart"]["wrappingWidth"]
            .as_f64()
            .filter(|w| *w > 0.0)
            .context("numeric flowchart.wrappingWidth")?;
        let sanitized = self.resolve_label(text)?;
        if sanitized.is_empty() {
            // An empty span: a zero box.
            return Ok(crate::diagrams::graph::measure::LabelBox {
                width: 0.0,
                height: 0.0,
                svg: false,
                svg_box: Bounds::default(),
                svg_start_x: 0.0,
                svg_lines: vec![],
                c4: None,
                html: Some(crate::diagrams::graph::measure::HtmlMarkup {
                    layout: crate::text::measure::HtmlLayout::Natural,
                    inner: String::new(),
                    classes: "",
                    text: crate::output::svg_text::TextLabel::empty(),
                }),
            });
        }
        self.create_text(&sanitized, true, true, width, 0.0)
    }

    /// `usecaseJsonTable`: the title row and a key/value row per entry.
    fn usecase_json_table(
        &self,
        node: &LayoutNode,
        title: crate::diagrams::graph::measure::LabelBox,
        label_styles: &str,
        node_styles: &str,
    ) -> Result<MeasuredNode> {
        ensure!(label_styles.is_empty(), "styled use-case JSON table labels are not implemented");
        let fields = node.usecase.as_deref().context("use-case node fields")?;
        let mut rows = vec![];
        for (key, _, value) in fields.json_rows.iter().flatten() {
            rows.push((self.usecase_inserted_label(key)?, self.usecase_inserted_label(value)?));
        }
        let max = |f: &dyn Fn(&(crate::diagrams::graph::measure::LabelBox, crate::diagrams::graph::measure::LabelBox)) -> f64| {
            rows.iter().map(f).fold(0.0, f64::max)
        };
        let key_width = max(&|r| r.0.width) + CELL_PADDING_X * 2.0;
        let measured_value_width = max(&|r| r.1.width) + CELL_PADDING_X * 2.0;
        let title_width = title.width + CELL_PADDING_X * 2.0;
        let inner_width = title_width.max(key_width + measured_value_width);
        let value_width = measured_value_width + (inner_width - key_width - measured_value_width).max(0.0);
        let title_height = title.height + CELL_PADDING_Y * 2.0;
        let row_heights: Vec<f64> = rows.iter().map(|(k, v)| k.height.max(v.height) + CELL_PADDING_Y * 2.0).collect();
        let inner_height = title_height + row_heights.iter().sum::<f64>();
        // `numericStrokeWidth(stylesMap.get('stroke-width'))`.
        let stroke = node
            .css_compiled_styles
            .iter()
            .chain(node.css_styles.iter().flatten())
            .filter_map(|s| s.split_once(':'))
            .filter(|(k, _)| k.trim() == "stroke-width")
            .map(|(_, v)| v.trim().to_owned())
            .next_back();
        let border = match stroke {
            None => 1.0,
            Some(v) => {
                let digits = v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').to_owned();
                match digits.parse::<f64>() {
                    Ok(w) if w.is_finite() && w >= 0.0 && digits == v.trim_end_matches("px") => w,
                    _ => anyhow::bail!("use-case JSON table stroke-width {v} is not implemented"),
                }
            }
        };
        let total_width = inner_width + border * 2.0;
        let total_height = inner_height + border * 2.0;
        let (left, top) = (-inner_width / 2.0, -inner_height / 2.0);
        let hand_drawn = node.look.as_ref().and_then(Value::as_str) == Some("handDrawn");
        // `insertCell`: a `<rect>`, or under the handDrawn look
        // `rc.rectangle` with only the class; its box (`getBBox()`).
        let cell = |dom: &mut Dom, parent: NodeId, class: &str, x: f64, y: f64, w: f64, h: f64| -> Result<Bounds> {
            if hand_drawn {
                let (paths, b) = sketch(self, node, Shape::Rectangle([x, y, w, h]), false)?;
                crate::diagrams::graph::measure::sketch_into(dom, parent, &paths, &[("class", Some(class))], None);
                return Ok(b);
            }
            dom.append_with(
                parent,
                "rect",
                &[
                    ("class", class),
                    ("x", &n(x)),
                    ("y", &n(y)),
                    ("width", &n(w)),
                    ("height", &n(h)),
                    ("style", node_styles),
                ],
            );
            Ok(Bounds { x, y, w, h })
        };
        let label = |dom: &mut Dom, parent: NodeId, class: &str, l: &crate::diagrams::graph::measure::LabelBox, cx: f64, cy: f64| {
            inserted_label(dom, parent, class, label_styles, l, cx, cy)
        };
        let mut out = Fragment::new();
        // `updateNodeBounds(node, outerBorder)`.
        let outer = cell(
            &mut out,
            Fragment::ROOT,
            "label-container usecase-json-border",
            -total_width / 2.0,
            -total_height / 2.0,
            total_width,
            total_height,
        )?;
        let grid = out.append_with(Fragment::ROOT, "g", &[("class", "usecase-json-table-grid")]);
        cell(
            &mut out,
            grid,
            "usecase-json-cell usecase-json-title-cell",
            left,
            top,
            inner_width,
            title_height,
        )?;
        label(&mut out, grid, "usecase-json-title", &title, 0.0, top + title_height / 2.0)?;
        let mut row_top = top + title_height;
        for (i, ((key, value), h)) in rows.iter().zip(&row_heights).enumerate() {
            let row = out.append_with(
                grid,
                "g",
                &[
                    ("class", "usecase-json-row"),
                    ("data-row-index", &i.to_string()),
                    ("transform", &format!("translate(0,{})", n(row_top))),
                ],
            );
            cell(
                &mut out,
                row,
                "usecase-json-cell usecase-json-value-cell",
                left + key_width,
                0.0,
                value_width,
                *h,
            )?;
            cell(&mut out, row, "usecase-json-cell usecase-json-key-cell", left, 0.0, key_width, *h)?;
            label(&mut out, row, "usecase-json-key", key, left + key_width / 2.0, h / 2.0)?;
            label(&mut out, row, "usecase-json-value", value, left + key_width + value_width / 2.0, h / 2.0)?;
            row_top += h;
        }
        Ok(MeasuredNode {
            width: outer.w,
            height: outer.h,
            outline: Outline::Rect,
            label: title,
            bbox: outer,
            painted: Painted::Split {
                before: out,
                after: crate::output::dom::Fragment::new(),
            },
            label_translate: (0.0, 0.0),
            label_tight: false,
            label_class: "label",
            color_slot: false,
            color_slot_after_look: false,
            label_background: crate::output::svg_text::Background::None,
            group_class: Some(format!("{} {} usecase-json-table", node_class(node), node.css_classes)),
            labelled: false,
            label_styles: label_styles.to_owned(),
            node_styles: node_styles.to_owned(),
            insertion: Default::default(),
        })
    }
}

/// An `insertLabel` label `g` of `class` centred on (`cx`, `cy`).
fn inserted_label(
    dom: &mut Dom,
    parent: NodeId,
    class: &str,
    label_styles: &str,
    l: &crate::diagrams::graph::measure::LabelBox,
    cx: f64,
    cy: f64,
) -> Result<()> {
    let (ox, oy) = crate::diagrams::graph::measure::label_origin(l);
    let g = dom.append_with(
        parent,
        "g",
        &[
            ("class", &format!("label {class}")),
            ("style", label_styles),
            (
                "transform",
                &format!("translate({},{})", n(cx - l.width / 2.0 - ox), n(cy - l.height / 2.0 - oy)),
            ),
        ],
    );
    dom.append(g, "rect");
    let markup = l.html.as_ref().context("HTML use-case label")?;
    crate::output::svg_text::append_label(
        dom,
        g,
        &markup.text,
        &crate::output::svg_text::Look {
            class: &format!("nodeLabel {}", markup.classes),
            ..Default::default()
        },
    )
}
