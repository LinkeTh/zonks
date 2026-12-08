//! Icon shapes drawn in a look's symbol frame: the pack's artwork (or the
//! unknown icon) inside the frame, the caption below it (`pos: t`: above).
use super::super::super::style::style_map;
use super::super::super::{Measure, Outline, Painted};
use super::super::{ShapeInput, ShapeState, append_icon_svg};
use super::{hit_area, position_label};
use crate::looks::Symbol;
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};

impl Measure<'_> {
    pub(super) fn symbol_media(&self, input: &ShapeInput<'_>, state: &mut ShapeState, symbol: Symbol) -> Result<(Outline, Painted)> {
        let node = input.node;
        let width = node.asset_width.or(node.asset_height).unwrap_or(48.0);
        let height = node.asset_height.or(node.asset_width).unwrap_or(48.0);
        ensure!(
            width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0,
            "media dimensions must be finite and positive"
        );
        let mut content = Fragment::new();
        let icon = node.icon.as_deref().context("icon shapes require an icon")?;
        let size = width.min(height);
        let mut viewport = crate::svg::Bounds {
            x: 0.0,
            y: 0.0,
            w: size,
            h: size,
        };
        let mut svg = None;
        if let Some((prefix, name)) = icon.split_once(':').filter(|(prefix, name)| self.icons.resolves(prefix, name)) {
            let pack = &self.icons[prefix];
            let data = &pack.icons[name];
            let (w, h) = (data.width.unwrap_or(pack.width), data.height.unwrap_or(pack.height));
            viewport = crate::icons::path::viewport(&data.body, w, h, size)?;
            svg = Some((w, h, data.body.as_str()));
        }
        let color = style_map(node.css_compiled_styles.iter().chain(node.css_styles.iter().flatten()))
            .into_iter()
            .find(|(k, _)| k == "stroke")
            .and_then(|(_, v)| v)
            .or_else(|| self.config["themeVariables"]["nodeBorder"].as_str().map(str::to_owned))
            .context("themeVariables.nodeBorder")?;
        let translate = format!("translate({},{})", n(-viewport.x - viewport.w / 2.0), n(-viewport.y - viewport.h / 2.0));
        let g = content.append_with(Fragment::ROOT, "g", &[("transform", &translate), ("style", &format!("color: {color};"))]);
        append_icon_svg(&mut content, g, &n(size), svg);
        let framed = input.handler != "icon";
        let (w, h) = if framed {
            // Keep the entire artwork in the central two thirds of the frame.
            let side = (width.max(viewport.w * 1.5) + input.padding.max(0.0)).max(height.max(viewport.h * 1.5) + input.padding.max(0.0));
            (side, side)
        } else {
            (viewport.w.max(1.0), viewport.h.max(1.0))
        };
        let labelled = !node.label.is_empty() && input.bh > 0.0;
        let band = if labelled { input.bh + 8.0 } else { 0.0 };
        let outer_w = if labelled { w.max(input.bw) } else { w };
        let outer_h = h + 2.0 * band;
        state.bounds.rect(-outer_w / 2.0, -outer_h / 2.0, outer_w, outer_h);
        let mut before = Fragment::new();
        if labelled {
            // The whole measured node, including the gap beside its caption, belongs to its link.
            hit_area(&mut before, outer_w, outer_h);
        }
        let outline = if framed {
            let (frame, points) = self.symbol_layers(input, symbol, w, h)?;
            // Scope the node paint rules to the frame; a registered SVG keeps its own colours.
            let g = before.append_with(Fragment::ROOT, "g", &[("class", "node")]);
            before.append_fragment(g, &frame);
            Outline::BodyPolygon { w, h, points }
        } else {
            // A glyph can be hollow: its docking box is its pointer target too.
            hit_area(&mut before, w, h);
            Outline::Body { w, h, diamond: false }
        };
        before.append_fragment(Fragment::ROOT, &content);
        if labelled {
            let center = h / 2.0 + 8.0 + input.bh / 2.0;
            position_label(input, state, 0.0, if node.pos.as_deref() == Some("t") { -center } else { center });
        }
        state.group_class = Some(format!("icon-shape {}", node.css_classes).trim_end().to_owned());
        Ok((
            outline,
            Painted::Split {
                before,
                after: Fragment::new(),
            },
        ))
    }
}
