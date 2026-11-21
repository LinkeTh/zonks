//! State diagram shapes of the shared renderer: `rectWithTitle` (a state
//! with descriptions below its name).
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{Measure, MeasuredNode, Outline, Painted};
use crate::output::dom::Fragment;
use crate::svg::Bounds;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

impl Measure<'_> {
    /// `rectWithTitle(parent, node)`.
    pub(crate) fn rect_with_title(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
        let hand_drawn = look == "handDrawn";
        // Only paint properties: geometry-changing styles are not measured.
        crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles))?;
        let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
        ensure!(label_styles.is_empty(), "styled rectWithTitle labels are not implemented");
        // `createLabel(label, text, labelStyle, true, true)`: plain text,
        // unbounded.
        let create = |text: &str| -> Result<crate::diagrams::graph::measure::LabelBox> {
            let text = self.resolve_label(text)?;
            self.create_styled_text(&text, false, true, f64::INFINITY, 0.0, crate::text::measure::TextStyle::default(), None)
        };
        let title = create(&node.label)?;
        let rows = node.description.clone().unwrap_or_default();
        let descr = create(&rows.join("<br/>"))?;
        let (tw, th) = (title.width, title.height);
        let dw = descr.width;
        let padding = node.padding.as_f64().unwrap_or(0.0);
        let half = padding / 2.0;
        let descr_t = (if dw > tw { 0.0 } else { (tw - dw) / 2.0 }, th + half + 5.0);
        let title_t = (if dw < tw { 0.0 } else { -(tw - dw) / 2.0 }, 0.0);
        let boxed = |w: f64, h: f64, t: (f64, f64)| Bounds { x: 0.0, y: 0.0, w, h }.translated(t.0, t.1);
        let label_box = crate::svg::path::union(boxed(title.width, title.height, title_t), boxed(descr.width, descr.height, descr_t));
        let (bw, bh) = (label_box.w, label_box.h);
        let (lx, ly) = (-bw / 2.0, -bh / 2.0 - half + 3.0);
        let (x, y) = (-bw / 2.0 - half, -bh / 2.0 - half);
        let (w, h) = (bw + padding, bh + padding);
        let line_y = -bh / 2.0 - half + th + half;
        let mut out = Fragment::new();
        // The handDrawn frame's box, the node's size (`updateNodeBounds(node,
        // rect)`), and the line's.
        let mut sketched = None;
        if hand_drawn {
            // `rc.path(createRoundedRectPathD(x, y, w, h, node.rx || 0))` and
            // `rc.line` with `userNodeOverrides(node, {})`, each inserted
            // first (the frame before the line), before the (empty) group
            // the classic look draws into; no classes or styles.
            use crate::diagrams::graph::measure::{rough_paint, sketch_into, sketch_paths_weighted};
            use crate::svg::sketch::Shape;
            let paint = rough_paint(self.config, node)?;
            let r = node.rx.filter(|r| crate::config::js::number_truthy(*r)).unwrap_or(0.0);
            let d = crate::diagrams::graph::measure::rounded_rect_path(x, y, w, h, r);
            let (frame, frame_box) = sketch_paths_weighted(Shape::Path(&d), &paint, 1.5)?;
            let (line, line_box) = sketch_paths_weighted(Shape::Line([x, line_y, bw / 2.0 + half, line_y]), &paint, 1.5)?;
            sketch_into(&mut out, Fragment::ROOT, &frame, &[], None);
            sketch_into(&mut out, Fragment::ROOT, &line, &[], None);
            out.append(Fragment::ROOT, "g");
            sketched = Some((frame_box, line_box));
        } else {
            let frame = out.append(Fragment::ROOT, "g");
            out.append_with(
                frame,
                "rect",
                &[
                    ("class", "outer title-state"),
                    ("style", &node_styles),
                    ("x", &n(x)),
                    ("y", &n(y)),
                    ("width", &n(w)),
                    ("height", &n(h)),
                ],
            );
            out.append_with(
                frame,
                "line",
                &[
                    ("class", "divider"),
                    ("x1", &n(x)),
                    ("x2", &n(bw / 2.0 + half)),
                    ("y1", &n(line_y)),
                    ("y2", &n(line_y)),
                ],
            );
        }
        let group = out.append_with(
            Fragment::ROOT,
            "g",
            &[
                ("class", "label"),
                ("style", &node_styles),
                ("transform", &format!("translate({}, {})", n(lx), n(ly))),
            ],
        );
        for (label, t) in [(&title, title_t), (&descr, descr_t)] {
            let markup = label.html.as_ref().context("HTML state label")?;
            let g = out.append_with(group, "g", &[("transform", &format!("translate({}, {})", n(t.0), n(t.1)))]);
            crate::output::svg_text::append_label(
                &mut out,
                g,
                &markup.text,
                &crate::output::svg_text::Look {
                    class: "nodeLabel",
                    ..Default::default()
                },
            )?;
        }
        // `insertMeasuredNode`: the group's box (the rect encloses the label).
        // `insertMeasuredNode`: the group's box.
        let mut bbox = match sketched {
            Some((frame, line)) => {
                let mut bbox = frame;
                bbox.union(line);
                bbox
            }
            None => Bounds { x, y, w, h },
        };
        bbox.union(label_box.translated(lx, ly));
        let (width, height) = (bbox.w, bbox.h);
        Ok(MeasuredNode {
            width,
            height,
            outline: Outline::Rect,
            label: title,
            bbox,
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
            group_class: None,
            labelled: false,
            label_styles,
            node_styles,
            insertion: Default::default(),
        })
    }
}
