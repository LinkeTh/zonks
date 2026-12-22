//! Mindmap node shapes: circles, clouds, bangs and the default node.
use super::super::style::styles_to_strings;
use super::super::{Measure, Outline, Painted};
use super::{ShapeInput, ShapeState};
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::{Context, Result};

/// A mindmap `::icon(…)`'s slot beside (or above) the label (Mermaid 13's
/// `MINDMAP_METRICS.icon.slot`).
pub(super) const ICON_SLOT: f64 = 50.0;
/// The icon's square inside its slot (`MINDMAP_METRICS.icon.glyph`).
pub(super) const ICON_GLYPH: f64 = 40.0;

/// The Font Awesome prefixes (`fa`, Mermaid 13's `fa[bdklrs]?`).
fn font_awesome(pack: &str) -> bool {
    matches!(pack, "fa" | "fab" | "fad" | "fak" | "fal" | "far" | "fas")
}

/// An `::icon(…)` reference as Mermaid 13 reads it (`normalizeIconName`):
/// `pack:name`, or `pack pack-name` (`mdi mdi-fire`) and a Font Awesome
/// class (`fa fa-book`, `fab fa-github`), as `(pack, name)`. `None`: the
/// reference is shown as written.
pub(crate) fn icon_reference(raw: &str) -> Option<(&str, &str)> {
    let text = raw.trim_matches(crate::parse::js_space);
    let word = |s: &str| !s.is_empty() && !s.contains(crate::parse::js_space);
    if let Some((pack, name)) = text.split_once(':') {
        return (word(pack) && word(name) && !name.contains(':')).then_some((pack, name));
    }
    let (pack, rest) = text.split_once([' ', '\t'])?;
    let class = rest.trim_start_matches([' ', '\t']);
    let (prefix, name) = class.split_once('-')?;
    (word(pack) && word(class) && !prefix.is_empty() && !name.is_empty() && (prefix == pack || prefix == "fa" && font_awesome(pack)))
        .then_some((pack, name))
}

impl Measure<'_> {
    /// `mindmapCircle`.
    pub(super) fn mindmap_circle(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { bw, bh, .. } = *input;
        let ShapeState { bounds, .. } = state;
        // `circle(parent, node, {padding: node.padding ?? 0})`.
        let label_radius = (bw * bw + bh * bh).sqrt() / 2.0;
        let radius = label_radius + 16.0;
        bounds.rect(-radius, -radius, 2.0 * radius, 2.0 * radius);
        let painted = Painted::Circle { r: radius };
        Ok((Outline::Circle(radius), painted))
    }

    /// `cloud | bang`.
    pub(super) fn cloud_or_bang(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            handler, bw, bh, padding, ..
        } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let half = padding / 2.0;
        let (d, w, h) = if handler == "cloud" {
            let w = bw + 2.0 * half;
            let h = bh + 2.0 * half;
            let (r1, r2, r3, r4) = (0.15 * w, 0.25 * w, 0.35 * w, 0.2 * w);
            let d = format!(
                "M0 0 \n    a{r1},{r1} 0 0,1 {},{}\n    a{r3},{r3} 1 0,1 {},{}\n    a{r2},{r2} 1 0,1 {},{}\n\n    a{r1},{r1} 1 0,1 {},{}\n    a{r4},{r4} 1 0,1 {},{}\n\n    a{r2},{r1} 1 0,1 {},{}\n    a{r3},{r3} 1 0,1 {},0\n    a{r1},{r1} 1 0,1 {},{}\n\n    a{r1},{r1} 1 0,1 {},{}\n    a{r4},{r4} 1 0,1 {},{}\n  H0 V0 Z",
                n(w * 0.25),
                n(-w * 0.1),
                n(w * 0.4),
                n(-w * 0.1),
                n(w * 0.35),
                n(w * 0.2),
                n(w * 0.15),
                n(h * 0.35),
                n(-w * 0.15),
                n(h * 0.65),
                n(-w * 0.25),
                n(w * 0.15),
                n(-w * 0.5),
                n(-w * 0.25),
                n(-w * 0.15),
                n(-w * 0.1),
                n(-h * 0.35),
                n(w * 0.1),
                n(-h * 0.65),
                r1 = n(r1),
                r2 = n(r2),
                r3 = n(r3),
                r4 = n(r4),
            );
            (d, w, h)
        } else {
            let w0 = bw + 10.0 * half;
            let h0 = bh + 8.0 * half;
            let r2 = 0.15 * w0;
            let w = w0.max(bw + 20.0);
            let h = h0.max(bh + 20.0);
            let r8 = r2 * 0.8;
            let d = format!(
                "M0 0 \n    a{r2},{r2} 1 0,0 {},{}\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},{}\n\n    a{r2},{r2} 1 0,0 {},{}\n    a{r8},{r8} 1 0,0 0,{}\n    a{r2},{r2} 1 0,0 {},{}\n\n    a{r2},{r2} 1 0,0 {},{}\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},0\n    a{r2},{r2} 1 0,0 {},{}\n\n    a{r2},{r2} 1 0,0 {},{}\n    a{r8},{r8} 1 0,0 0,{}\n    a{r2},{r2} 1 0,0 {},{}\n  H0 V0 Z",
                n(w * 0.25),
                n(-h * 0.1),
                n(w * 0.25),
                n(w * 0.25),
                n(w * 0.25),
                n(h * 0.1),
                n(w * 0.15),
                n(h * 0.33),
                n(h * 0.34),
                n(-w * 0.15),
                n(h * 0.33),
                n(-w * 0.25),
                n(h * 0.15),
                n(-w * 0.25),
                n(-w * 0.25),
                n(-w * 0.25),
                n(-h * 0.15),
                n(-w * 0.1),
                n(-h * 0.33),
                n(-h * 0.34),
                n(w * 0.1),
                n(-h * 0.33),
                r2 = n(r2),
                r8 = n(r8),
            );
            (d, w, h)
        };
        let (tx, ty) = (-w / 2.0, -h / 2.0);
        let shape = crate::svg::path::bounding_box(&d).translated(tx, ty);
        bounds.add(shape);
        *rough_size = Some((shape.w, shape.h));
        let painted = Painted::ShapePath {
            d,
            transform: format!("translate({}, {})", n(tx), n(ty)),
        };
        Ok((Outline::Rect, painted))
    }

    /// `defaultMindmapNode`.
    pub(super) fn default_mindmap_node(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, bw, bh, padding, .. } = *input;
        let ShapeState { bounds, rough_size, .. } = state;
        let half = padding / 2.0;
        let w = bw + 8.0 * half;
        let h = bh + 2.0 * half;
        let rd = 5.0;
        let d = format!(
            "\n    M{} {}\n    v{}\n    q0,-{rd} {rd},-{rd}\n    h{}\n    q{rd},0 {rd},{rd}\n    v{}\n    H{}\n    Z\n  ",
            n(-w / 2.0),
            n(h / 2.0 - rd),
            n(-h + 2.0 * rd),
            n(w - 2.0 * rd),
            n(h - rd),
            n(-w / 2.0),
            rd = n(rd),
        );
        let shape = crate::svg::path::bounding_box(&d);
        bounds.add(shape);
        bounds.rect(-w / 2.0, h / 2.0, w, 0.0);
        *rough_size = Some((shape.w, shape.h));
        let trimmed = d.trim_matches(crate::parse::js_space);
        let (_, node_styles) = styles_to_strings(node);
        let mut before = Fragment::new();
        before.append_with(
            Fragment::ROOT,
            "path",
            &[
                ("id", &format!("{}-bkg", crate::diagrams::graph::measure::DOM_ID)),
                ("class", &format!("node-bkg node-{}", node.node_type.context("mindmap node type")?)),
                ("style", &node_styles),
                ("d", trimmed),
            ],
        );
        before.append_with(
            Fragment::ROOT,
            "line",
            &[
                ("class", "node-line-"),
                ("x1", &n(-w / 2.0)),
                ("y1", &n(h / 2.0)),
                ("x2", &n(w / 2.0)),
                ("y2", &n(h / 2.0)),
            ],
        );
        let painted = Painted::Split {
            before,
            after: Fragment::new(),
        };
        Ok((Outline::Rect, painted))
    }

    /// A mindmap node's `::icon(…)` centred at `centre`: the glyph from the
    /// registered packs ([`crate::icons::label::lookup`]: a Font Awesome
    /// reference falls back to the Font Awesome Free packs, as in labels),
    /// [`ICON_GLYPH`] square in the node's label colour (`.node-icon-<n>`);
    /// else the reference as written, made smaller to fit the square, with
    /// a `missing-icon` warning (Mermaid 13's `ICON_NOT_RENDERED`). Also the
    /// drawn box.
    pub(in super::super) fn mindmap_icon(
        &self,
        node: &crate::diagrams::graph::data::LayoutNode,
        reference: &str,
        (cx, cy): (f64, f64),
    ) -> Result<(Fragment, crate::svg::Bounds)> {
        let half = ICON_GLYPH / 2.0;
        let glyph = crate::svg::Bounds {
            x: cx - half,
            y: cy - half,
            w: ICON_GLYPH,
            h: ICON_GLYPH,
        };
        let mut fragment = Fragment::new();
        let found = match icon_reference(reference) {
            Some((pack, name)) => {
                // `fa:fa-book` names the class; the packs hold `book`.
                let name = match name.strip_prefix("fa-") {
                    Some(bare) if font_awesome(pack) && !self.icons.get(pack).is_some_and(|p| p.icons.contains_key(name)) => bare,
                    _ => name,
                };
                match crate::icons::label::lookup(self.icons, pack, name) {
                    Ok(icon) => Ok(icon),
                    Err(e) if e.is::<crate::icons::label::MissingIcon>() => Err(format!("no registered icon pack holds `{pack}:{name}`")),
                    Err(e) => return Err(e),
                }
            }
            None => Err("it is neither `pack:name` nor `pack pack-name`".to_owned()),
        };
        let text = reference.trim_matches(crate::parse::js_space);
        match found {
            Ok(icon) => {
                icon.charge()?;
                // `.node-icon-<section>` gives the label's colour.
                let section = node
                    .css_classes
                    .split(' ')
                    .filter_map(|c| c.strip_prefix("section-"))
                    .rfind(|s| *s != "root");
                let class = match section {
                    Some(s) => format!("mindmap-icon node-icon-{s}"),
                    None => "mindmap-icon".to_owned(),
                };
                let g = fragment.append_with(
                    Fragment::ROOT,
                    "g",
                    &[("class", &class), ("transform", &format!("translate({}, {})", n(glyph.x), n(glyph.y)))],
                );
                let (left, top, vw, vh) = icon.view_box;
                let svg = fragment.append_with(
                    g,
                    "svg",
                    &[
                        ("width", &n(ICON_GLYPH)),
                        ("height", &n(ICON_GLYPH)),
                        ("viewBox", &format!("{left} {top} {vw} {vh}")),
                        ("overflow", "visible"),
                    ],
                );
                fragment.append_fragment(svg, &icon.paths.nodes);
                Ok((fragment, glyph))
            }
            Err(why) => {
                crate::engine::warn(
                    crate::engine::WarningKind::MissingIcon,
                    format!("the mindmap icon `{text}` is shown as written: {why}"),
                );
                // The theme's font, smaller where the text would not fit.
                let font = self.label_font()?;
                let full = crate::text::measure::svg_text_box_at(self.fonts, &[(font, text.to_owned())], 0.0)?;
                let fit = (ICON_GLYPH / full.width.max(1.0)).min(ICON_GLYPH / full.height.max(1.0)).min(1.0);
                let size = font.size * fit;
                let t = fragment.append_with(
                    Fragment::ROOT,
                    "text",
                    &[
                        ("class", "mindmap-icon"),
                        ("x", &n(cx)),
                        ("y", &n(cy)),
                        ("text-anchor", "middle"),
                        ("dominant-baseline", "central"),
                        ("style", &format!("font-size: {}px;", n(size))),
                    ],
                );
                fragment.append_text(t, text);
                Ok((fragment, glyph))
            }
        }
    }
}
