//! Mermaid's `classBox` shape (`shapes/classBox.ts` with `textHelper` and
//! `addText`): the class name, annotation, members and methods of a class
//! diagram node, measured and drawn before layout. The node's content is
//! final at measurement (only the node group moves), so it is built as a
//! fragment ([`Painted::Split`]).
use crate::diagrams::graph::data::{ClassMember, LayoutNode};
use crate::diagrams::graph::measure::{LabelBox, Measure, MeasuredNode, Outline, Painted, sketch_into};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::Bounds;
use crate::svg::common::number as n;
use crate::text::measure::TextStyle;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// `getBBox()` of an SVG container: its children's boxes in its own
/// coordinates, united even when empty; empty containers count as nothing.
#[derive(Default, Clone, Copy)]
struct Container(Option<Bounds>);

impl Container {
    fn add(&mut self, child: Option<Bounds>) {
        if let Some(b) = child {
            self.0 = Some(match self.0 {
                None => b,
                Some(a) => crate::svg::path::union(a, b),
            });
        }
    }
    fn width(self) -> f64 {
        self.0.map_or(0.0, |b| b.w)
    }
    fn height(self) -> f64 {
        self.0.map_or(0.0, |b| b.h)
    }
    fn translated(self, x: f64, y: f64) -> Option<Bounds> {
        self.0.map(|b| b.translated(x, y))
    }
}

/// One `addText` label: its `g.label` style, label box
/// and height.
struct Text {
    style: String,
    label: LabelBox,
    /// The `g.label`'s y translation.
    y: f64,
}

impl Text {
    /// The `g.label`'s box.
    fn bounds(&self) -> Bounds {
        self.label.group_box().translated(0.0, self.y)
    }
}

/// A text group (`annotation-group`, `label-group`, `members-group`,
/// `methods-group`).
struct Group {
    class: &'static str,
    texts: Vec<Text>,
}

impl Group {
    fn bbox(&self) -> Container {
        let mut c = Container::default();
        for t in &self.texts {
            c.add(Some(t.bounds()));
        }
        c
    }
}

/// The `index`-th `<path>` below `g` (document order) styled with `style`.
fn style_nth_path(dom: &mut Dom, g: NodeId, index: usize, style: &str) {
    let path = dom.descendants(g).into_iter().filter(|&p| dom.tag(p) == Some("path")).nth(index);
    if let Some(path) = path {
        dom.attr(path, "style", style);
    }
}

impl Measure<'_> {
    /// `addText(group, item, yOffset, styles)`.
    fn class_text(&self, text: &str, y_offset: f64, styles: &[&str]) -> Result<Text> {
        let base = TextStyle {
            bold: styles.contains(&"font-weight: bolder"),
            heavy: false,
            italic: styles.contains(&"font-style:italic;"),
            ..TextStyle::default()
        };
        let width = self.calculate_text_width(text)? + 50.0;
        let sanitized = self.resolve_label(text)?;
        let mut label = self.create_styled_text(&sanitized, true, true, width, 0.0, base, None)?;
        let markup = label.html.as_mut().context("HTML class label")?;
        markup.classes = "markdown-node-label";
        // `div.innerHTML.split("<br>").length`.
        let lines = markup.inner.matches("<br").count() + 1;
        let y = -label.height / (2.0 * lines as f64) + y_offset;
        Ok(Text {
            style: styles.join("; "),
            label,
            y,
        })
    }

    /// `classBox(parent, node)`.
    pub(crate) fn class_box(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let class = node.class_box.as_ref().context("class box data")?;
        let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
        let hand_drawn = look == "handDrawn";
        let class_conf = self.config.get("class");
        let padding = match class_conf.and_then(|c| c.get("padding")) {
            None | Some(Value::Null) => 12.0,
            Some(Value::Number(v)) => v.as_f64().context("class.padding")?,
            Some(other) => {
                return Err(crate::diagnostics::unsupported_setting("class.padding", other));
            }
        };
        let gap = padding;
        let hide_empty = class_conf
            .and_then(|c| c.get("hideEmptyMembersBox"))
            .is_some_and(crate::config::js::truthy);
        ensure!(
            node.css_compiled_styles.is_empty() && node.css_styles.is_none(),
            "styled class boxes are not implemented"
        );
        // `styles`: on the paths, the dividers and the label spans; the
        // rough paint reads them as `cssStyles`. Properties that would change
        // the labels' metrics are not supported.
        for style in &class.styles {
            let key = style.split(':').next().unwrap_or("").trim();
            ensure!(
                matches!(key, "fill" | "stroke" | "stroke-width" | "stroke-dasharray" | "color" | ""),
                "class box style {key} is not implemented"
            );
        }
        let styles = class.styles.join(";");

        // `textHelper`.
        let mut annotation = Group {
            class: "annotation-group",
            texts: vec![],
        };
        if let Some(a) = class.annotations.first() {
            annotation.texts.push(self.class_text(&format!("\u{ab}{a}\u{bb}"), 0.0, &[])?);
        }
        let annotation_height = annotation.bbox().height();
        let label = Group {
            class: "label-group",
            texts: vec![self.class_text(&class.text, 0.0, &["font-weight: bolder"])?],
        };
        let label_height = label.bbox().height();
        let members_of = |items: &[ClassMember]| -> Result<Group> {
            let mut texts = vec![];
            let mut y = 0.0;
            for m in items {
                let t = self.class_text(&m.text, y, &[m.classifier_style()])?;
                y += t.label.height;
                texts.push(t);
            }
            Ok(Group { class: "", texts })
        };
        let mut members = members_of(&class.members)?;
        members.class = "members-group";
        let mut members_height = members.bbox().height();
        if members_height <= 0.0 {
            members_height = gap / 2.0;
        }
        let mut methods = members_of(&class.methods)?;
        methods.class = "methods-group";
        // The groups' `textHelper` translations, `(x, y)`; the annotation
        // group's has no y (`translate(x)`).
        let helper_y = [
            0.0,
            annotation_height,
            annotation_height + label_height + gap * 2.0,
            annotation_height + label_height + if members_height != 0.0 { members_height + gap * 4.0 } else { gap * 2.0 },
        ];
        let helper_x = [-annotation.bbox().width() / 2.0, -label.bbox().width() / 2.0, 0.0, 0.0];
        let groups = [&annotation, &label, &members, &methods];
        let mut helper = Container::default();
        for (i, g) in groups.iter().enumerate() {
            helper.add(g.bbox().translated(helper_x[i], helper_y[i]));
        }

        // `classBox`.
        let empty = class.members.is_empty() && class.methods.is_empty();
        let render_extra_box = empty && !hide_empty;
        let w = helper.width();
        let mut h = helper.height();
        if empty {
            h += gap;
        } else if !class.members.is_empty() && class.methods.is_empty() {
            h += gap * 2.0;
        }
        let (x, y) = (-w / 2.0, -h / 2.0);
        let extra_height = if render_extra_box {
            padding * 2.0
        } else if empty {
            -padding
        } else {
            0.0
        };
        let shift = if render_extra_box {
            padding
        } else if empty {
            -padding / 2.0
        } else {
            0.0
        };
        let (rx, ry, rw, rh) = (x - padding, y - padding - shift, w + 2.0 * padding, h + 2.0 * padding + extra_height);
        // `userNodeOverrides(node, {})`, at roughness 0 with a solid fill
        // unless hand-drawn; each drawing restarts the seeded stream.
        let paint = crate::diagrams::graph::measure::rough_paint(
            self.config,
            &LayoutNode {
                css_styles: Some(class.styles.clone()),
                ..node.clone()
            },
        )?;
        let mut out = Fragment::new();
        let rect_box = if hand_drawn {
            let (svg, b) =
                crate::diagrams::graph::measure::sketch_paths_weighted(crate::svg::sketch::Shape::Rectangle([rx, ry, rw, rh]), &paint, 1.5)?;
            // `rect.select(":nth-child(2)")` (the outline) takes the
            // styles; the hachure keeps none.
            let g = sketch_into(
                &mut out,
                Fragment::ROOT,
                &svg,
                &[("class", Some("basic label-container outer-path"))],
                None,
            );
            style_nth_path(&mut out, g, 1, &styles);
            b
        } else {
            let points = [(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)];
            let stroke_d = crate::diagrams::graph::measure::polyline(&points, true);
            let fill_d = stroke_d.clone();
            let b = crate::svg::path::union(crate::svg::path::path(&fill_d)?, crate::svg::path::path(&stroke_d)?);
            let g = out.append_with(Fragment::ROOT, "g", &[("class", "basic label-container outer-path")]);
            out.append_with(
                g,
                "path",
                &[
                    ("d", &fill_d),
                    ("stroke", "none"),
                    ("stroke-width", "0"),
                    ("fill", &paint.fill),
                    ("style", &styles),
                ],
            );
            out.append_with(
                g,
                "path",
                &[
                    ("d", &stroke_d),
                    ("stroke", &paint.stroke),
                    ("stroke-width", &n(paint.width)),
                    ("fill", "none"),
                    ("stroke-dasharray", &paint.dasharray()),
                    ("style", &styles),
                ],
            );
            b
        };
        let less = if render_extra_box { padding / 2.0 } else { 0.0 };
        // `getBBox().height - … || 0`.
        let or_zero = |v: f64| if v == 0.0 || v.is_nan() { 0.0 } else { v };
        let annotation_h = or_zero(annotation.bbox().height() - less);
        let label_h = or_zero(label.bbox().height() - less);
        let members_h = or_zero(members.bbox().height() - less);
        let style = styles.clone();
        let mut bbox = Container::default();
        bbox.add(Some(rect_box));
        for (i, g) in groups.iter().enumerate() {
            let translate_y = if i == 0 { 0.0 } else { helper_y[i] };
            let mut new_y = translate_y + y + padding - shift;
            if g.class == "methods-group" {
                new_y = annotation_h + label_h + members_h.max(gap / 2.0) + y + gap * 4.0 + padding;
            }
            if empty && hide_empty {
                new_y = if class.annotations.is_empty() { translate_y } else { translate_y - gap };
            }
            let new_x = if i < 2 {
                let v = -g.bbox().width() / 2.0;
                if v == 0.0 || v.is_nan() { 0.0 } else { v }
            } else {
                x
            };
            let group = out.append_with(
                Fragment::ROOT,
                "g",
                &[
                    ("class", &format!("{} text", g.class)),
                    ("transform", &format!("translate({}, {})", n(new_x), n(new_y))),
                ],
            );
            for t in &g.texts {
                let label = out.append_with(
                    group,
                    "g",
                    &[
                        ("class", "label"),
                        ("style", &t.style),
                        ("transform", &format!("translate(0,{})", n(t.y))),
                    ],
                );
                let markup = t.label.html.as_ref().context("HTML class label")?;
                // The node's styles on the `span`: its `color` is the text's.
                crate::output::svg_text::append_label(
                    &mut out,
                    label,
                    &markup.text,
                    &crate::output::svg_text::Look {
                        class: &format!("nodeLabel {}", markup.classes),
                        style: &style,
                        background: crate::output::svg_text::Background::None,
                    },
                )?;
            }
            bbox.add(g.bbox().translated(new_x, new_y));
        }
        let neo_line = if look == "neo" && !self.config.pointer("/themeVariables/useGradient").is_some_and(crate::config::js::truthy) {
            " neo-line"
        } else {
            ""
        };
        if !empty || render_extra_box {
            let line_ys = [
                annotation_h + label_h + y + padding,
                annotation_h + label_h + members_h + y + gap * 2.0 + padding,
            ];
            for ly in line_ys {
                let x1 = rect_box.x;
                let x2 = rect_box.x + rect_box.w;
                if hand_drawn {
                    let (svg, b) = crate::diagrams::graph::measure::sketch_paths_weighted(
                        crate::svg::sketch::Shape::Line([x1, ly, x2, ly + 1e-3]),
                        &paint,
                        1.5,
                    )?;
                    bbox.add(Some(b));
                    // `.divider path` takes the styles.
                    let g = sketch_into(
                        &mut out,
                        Fragment::ROOT,
                        &svg,
                        &[("class", Some(&format!("divider{neo_line}"))), ("style", Some(&style))],
                        None,
                    );
                    style_nth_path(&mut out, g, 0, &style);
                    continue;
                }
                let d = crate::diagrams::graph::measure::line_path(x1, ly, x2, ly + 1e-3);
                bbox.add(Some(crate::svg::path::path(&d)?));
                let g = out.append_with(Fragment::ROOT, "g", &[("class", &format!("divider{neo_line}")), ("style", &style)]);
                out.append_with(
                    g,
                    "path",
                    &[
                        ("d", &d),
                        ("stroke", &paint.stroke),
                        ("stroke-width", &n(paint.width)),
                        ("fill", "none"),
                        ("stroke-dasharray", &paint.dasharray()),
                        ("style", &style),
                    ],
                );
            }
        }
        // `insertMeasuredNode`: the node group's `getBBox()` (the rough
        // dividers may reach past the rectangle).
        let bbox = bbox.0.context("class box bounds")?;
        Ok(MeasuredNode {
            width: bbox.w,
            height: bbox.h,
            outline: Outline::Rect,
            label: label.texts[0].label.clone(),
            bbox,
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
            label_styles: String::new(),
            node_styles: String::new(),
            insertion: Default::default(),
        })
    }
}
