//! Mermaid's `requirementBox` shape (`shapes/requirementBox.ts` with its
//! `addText`): a requirement's or element's type, name and fields, measured
//! and drawn before layout (built as a fragment, [`Painted::Split`]).
use crate::diagrams::graph::data::{LayoutNode, RequirementBox};
use crate::diagrams::graph::measure::{LabelBox, Measure, MeasuredNode, Outline, Painted};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::Bounds;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// The padding around the labels and the gap below the name.
const PADDING: f64 = 20.0;
const GAP: f64 = 20.0;

/// One `addText` label: its style and box at the `addText` translation.
struct Text {
    /// `addText`'s `style` (the label styles, the name's bold).
    style: String,
    label: LabelBox,
    x: f64,
    y: f64,
}

impl Text {
    /// The label group's box.
    fn bounds(&self) -> Bounds {
        self.label.group_box().translated(self.x, self.y)
    }
}

/// Whether the declarations of `style` set `font-weight: bold` (the
/// cascade within one attribute: `!important` wins, else the last).
fn font_weight_bold(style: &str) -> Result<bool> {
    let mut weight: Option<(bool, bool)> = None;
    for declaration in style.split(';') {
        let Some((key, value)) = declaration.split_once(':') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("font-weight") {
            continue;
        }
        let value = value.trim();
        let (value, important) = match value.strip_suffix("!important") {
            Some(v) => (v.trim(), true),
            None => (value, false),
        };
        let bold = match value {
            "bold" | "700" => true,
            "normal" | "400" => false,
            other => anyhow::bail!("font-weight {other} on requirement labels is not implemented"),
        };
        if weight.is_none_or(|(_, was_important)| important || !was_important) {
            weight = Some((bold, important));
        }
    }
    Ok(weight.is_some_and(|(bold, _)| bold))
}

impl Measure<'_> {
    /// `addText(shapeSvg, text, yOffset, style, alignment)`: `None` for an
    /// empty text (no label, height 0).
    fn requirement_text(&self, text: &str, y: f64, style: &str) -> Result<Option<Text>> {
        let bold = font_weight_bold(style)?;
        if text.is_empty() {
            return Ok(None);
        }
        // `calculateTextWidth(inputText) + 50`, of the raw text.
        let width = self.calculate_text_width(text)? + 50.0;
        let sanitized = self.resolve_label(text)?;
        let mut label = self.create_styled_text(
            &sanitized,
            true,
            true,
            width,
            0.0,
            crate::text::measure::TextStyle {
                bold,
                heavy: false,
                italic: false,
                ..Default::default()
            },
            None,
        )?;
        let markup = label.html.as_mut().context("HTML requirement label")?;
        markup.classes = "markdown-node-label";
        if !style.is_empty() {
            // Rejects declarations the label cannot draw.
            crate::theme::classes::serialize_inline_style(style).map_err(anyhow::Error::msg)?;
        }
        let (w, h) = (label.width, label.height);
        Ok(Some(Text {
            style: style.to_owned(),
            label,
            x: -w / 2.0,
            y: -h / 2.0 + y,
        }))
    }

    /// `requirementBox(parent, node)`.
    pub(crate) fn requirement_box(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let fields = node.requirement_box.as_ref().context("requirement data")?;
        let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
        let hand_drawn = look == "handDrawn";
        // Only paint properties and `font-weight` (measured bold):
        // other geometry-changing styles are not measured.
        let font_weight = |s: &&String| !s.split(':').next().unwrap_or("").trim().eq_ignore_ascii_case("font-weight");
        crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles).filter(font_weight))?;
        let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
        let theme = &self.config["themeVariables"];
        let palette = theme.get("borderColorArray").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
        let edge_background = theme.get("requirementEdgeLabelBackground").is_some_and(crate::config::js::truthy);
        // `data-color-id` whenever the palette is nonempty; the shared
        // stamp covers only the redux colour themes.
        ensure!(
            !palette || !crate::diagrams::graph::paint::color_slot(self.config, node.color_index.or(Some(0))).is_empty(),
            "requirement boxes with a custom borderColorArray are not implemented"
        );
        let height = |t: &Option<Text>| t.as_ref().map_or(0.0, |t| t.label.height);
        let (kind, body): (String, Vec<String>) = match fields {
            RequirementBox::Requirement {
                kind,
                id,
                text,
                risk,
                verify_method,
            } => {
                let field = |name: &str, v: &str| {
                    if v.is_empty() { String::new() } else { format!("{name}: {v}") }
                };
                (
                    format!("&lt;&lt;{kind}&gt;&gt;"),
                    vec![
                        field("ID", id),
                        field("Text", text),
                        field("Risk", risk),
                        field("Verification", verify_method),
                    ],
                )
            }
            RequirementBox::Element { kind, doc_ref } => {
                let field = |name: &str, v: &str| {
                    if v.is_empty() { String::new() } else { format!("{name}: {v}") }
                };
                ("&lt;&lt;Element&gt;&gt;".to_owned(), vec![field("Type", kind), field("Doc Ref", doc_ref)])
            }
        };
        let mut texts: Vec<Text> = vec![];
        let type_text = self.requirement_text(&kind, 0.0, &label_styles)?;
        let type_height = height(&type_text);
        let mut accumulated = type_height;
        let name_text = self.requirement_text(&node.label, accumulated, &format!("{label_styles}; font-weight: bold;"))?;
        let name_height = height(&name_text);
        accumulated += name_height + GAP;
        texts.extend(type_text);
        texts.extend(name_text);
        // The last field's height is not accumulated.
        let last = body.len() - 1;
        for (i, field) in body.iter().enumerate() {
            let t = self.requirement_text(field, accumulated, &label_styles)?;
            if i < last {
                accumulated += height(&t);
            }
            texts.extend(t);
        }
        // `shapeSvg.getBBox()` with the labels at their `addText`
        // translations.
        let mut shape_box: Option<Bounds> = None;
        for t in &texts {
            let b = t.bounds();
            shape_box = Some(match shape_box {
                None => b,
                Some(a) => crate::svg::path::union(a, b),
            });
        }
        let shape_box = shape_box.unwrap_or_default();
        let w = shape_box.w + PADDING;
        let h = shape_box.h + PADDING;
        let (x, y) = (-w / 2.0, -h / 2.0);
        for (i, t) in texts.iter_mut().enumerate() {
            // The transform round-trips through its string form.
            let parse = |v: f64| n(v).parse::<f64>().unwrap_or(v);
            let (tx, ty) = (parse(t.x), parse(t.y));
            t.x = if i < 2 { tx } else { x + PADDING / 2.0 };
            t.y = ty - h / 2.0 + PADDING;
        }

        let paint = crate::diagrams::graph::measure::rough_paint(self.config, node)?;
        let dash = paint.dasharray();
        let width = n(paint.width);
        let stroke_path = |dom: &mut Dom, g: NodeId, d: &str| {
            dom.append_with(
                g,
                "path",
                &[
                    ("d", d),
                    ("stroke", &paint.stroke),
                    ("stroke-width", &width),
                    ("fill", "none"),
                    ("stroke-dasharray", &dash),
                ],
            );
        };
        let mut out = Fragment::new();
        let rect_box = if hand_drawn {
            let (svg, b) = crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Rectangle([x, y, w, h]), &paint, 1.5)?;
            crate::diagrams::graph::measure::sketch_into(
                &mut out,
                Fragment::ROOT,
                &svg,
                &[("class", Some("basic label-container outer-path")), ("style", Some(&node_styles))],
                None,
            );
            b
        } else {
            let points = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
            let stroke_d = crate::diagrams::graph::measure::polyline(&points, true);
            let fill_d = stroke_d.clone();
            let g = out.append_with(
                Fragment::ROOT,
                "g",
                &[("class", "basic label-container outer-path"), ("style", &node_styles)],
            );
            out.append_with(
                g,
                "path",
                &[("d", &fill_d), ("stroke", "none"), ("stroke-width", "0"), ("fill", &paint.fill)],
            );
            // roughjs leaves out the outline of a `none` stroke.
            if paint.stroke == "none" {
                crate::svg::path::path(&fill_d)?
            } else {
                stroke_path(&mut out, g, &stroke_d);
                crate::svg::path::path(&stroke_d)?
            }
        };
        for t in &texts {
            let label = out.append_with(
                Fragment::ROOT,
                "g",
                &[
                    ("class", "label"),
                    ("style", &t.style),
                    ("transform", &format!("translate({}, {})", n(t.x), n(t.y))),
                ],
            );
            let markup = t.label.html.as_ref().context("HTML requirement label")?;
            // The styles on the `div` and the `span`: the text's.
            crate::output::svg_text::append_label(
                &mut out,
                label,
                &markup.text,
                &crate::output::svg_text::Look {
                    class: &format!("nodeLabel {}", markup.classes),
                    style: &t.style,
                    background: crate::output::svg_text::Background::None,
                },
            )?;
        }
        if accumulated > type_height + name_height + GAP {
            let line_y = y + type_height + name_height + GAP;
            if hand_drawn {
                let (svg, _) =
                    crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Line([x, line_y, x + w, line_y]), &paint, 1.5)?;
                crate::diagrams::graph::measure::sketch_into(&mut out, Fragment::ROOT, &svg, &[("class", Some("divider"))], None);
            } else if look == "neo" {
                let t = 1e-3;
                let points = [(x, line_y), (x + w, line_y), (x + w, line_y + t), (x, line_y + t)];
                let sd = crate::diagrams::graph::measure::polyline(&points, true);
                let fd = sd.clone();
                let g = out.append_with(Fragment::ROOT, "g", &[("class", "divider")]);
                out.append_with(
                    g,
                    "path",
                    &[
                        ("d", &fd),
                        ("stroke", "none"),
                        ("stroke-width", "0"),
                        ("fill", &paint.fill),
                        ("fill-rule", "evenodd"),
                    ],
                );
                if paint.stroke != "none" {
                    stroke_path(&mut out, g, &sd);
                }
            } else {
                let d = crate::diagrams::graph::measure::line_path(x, line_y, x + w, line_y);
                let g = out.append_with(Fragment::ROOT, "g", &[("class", "divider")]);
                stroke_path(&mut out, g, &d);
            }
        }
        // The final `nodeStyles` pass on every path (not handDrawn):
        // `selectAll('path').attr('style', nodeStyles)` replaces a path's own
        // `style` (a label icon's) in place.
        if !node_styles.is_empty() && !hand_drawn && (edge_background || palette) {
            let paths: Vec<NodeId> = out
                .descendants(Fragment::ROOT)
                .into_iter()
                .filter(|&p| out.tag(p) == Some("path"))
                .collect();
            for path in paths {
                out.attr(path, "style", node_styles.as_str());
            }
        }
        // `updateNodeBounds(node, rect)`: the rectangle's box.
        let label = texts.first().map(|t| t.label.clone()).context("requirement type label")?;
        Ok(MeasuredNode {
            width: rect_box.w,
            height: rect_box.h,
            outline: Outline::Rect,
            label,
            bbox: rect_box,
            painted: Painted::Split {
                before: out,
                after: crate::output::dom::Fragment::new(),
            },
            label_translate: (0.0, 0.0),
            label_tight: false,
            label_class: "label",
            color_slot: true,
            color_slot_after_look: false,
            label_background: crate::output::svg_text::Background::None,
            group_class: None,
            labelled: false,
            label_styles,
            node_styles,
            insertion: Default::default(),
        })
    }
}
