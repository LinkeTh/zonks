//! State diagram shapes of the shared renderer: `rectWithTitle` (a state
//! with descriptions below its name).
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{Measure, MeasuredNode, Outline, Painted};
use crate::output::dom::Fragment;
use crate::svg::Bounds;
use crate::svg::common::number as n;
use anyhow::{Context, Result};

impl Measure<'_> {
    /// `rectWithTitle(parent, node)`.
    pub(crate) fn rect_with_title(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        // Label styles are written but not measured.
        let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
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
        let mut bbox = Bounds { x, y, w, h };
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
            ornament: None,
        })
    }
}
