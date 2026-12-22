//! The relationships: lines and quadratic curves between the outlines, with
//! their labels.

use super::Renderer;
use crate::diagrams::c4::beta::RelLook;
use crate::diagrams::c4::db::{OBJECT, Val};
use crate::diagrams::graph::measure::Outline;
use crate::diagrams::graph::placed::{P, intersect_outline};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::{Context, Result, bail, ensure};

impl<'a> Renderer<'a> {
    /// The element or boundary `alias` names: its centre, size and outline.
    fn endpoint(&self, alias: &str) -> Result<(f64, f64, f64, f64, Outline)> {
        if let Some(i) = self.db.shapes.iter().position(|s| s.str("alias") == Some(alias)) {
            let g = self.shape_geom[i].context("C4 element without a position")?;
            let (outline, w, h) = self.shape_outline[i]
                .clone()
                .with_context(|| format!("C4 element \"{alias}\" has no intersect function"))?;
            return Ok((g.x + g.width / 2.0, g.y + g.height / 2.0, w, h, outline));
        }
        if let Some(i) = self.db.boundaries.iter().position(|s| s.str("alias") == Some(alias)) {
            let g = self.boundary_geom[i].with_context(|| format!("C4 element \"{alias}\" has no intersect function"))?;
            return Ok((g.x + g.width / 2.0, g.y + g.height / 2.0, g.width, g.height, Outline::Rect));
        }
        bail!("C4 rel references an unknown shape or boundary {alias}")
    }

    /// `drawRels` (the renderer's, then `svgDraw.drawRels`).
    pub(super) fn draw_rels(&mut self) -> Result<()> {
        let dynamic = self.db.c4_type == "C4Dynamic";
        let g = self.dom.append(Dom::ROOT, "g");
        let font = self.conf.message.clone();
        let mut first = true;
        for (n, rel) in self.db.rels.iter().enumerate() {
            let wrap = rel.truthy("wrap") && self.conf.wrap;
            let mut label_text = rel.text("label").unwrap_or("").to_owned();
            // An object label: C4Dynamic's numbering stringifies it, else
            // Mermaid's `calcC4ShapeTextWH` throws (`split`).
            let object = matches!(rel.get("label"), Some(Val::Obj(_)));
            if dynamic {
                label_text = format!("{}: {}", n + 1, if object { OBJECT } else { &label_text });
            } else {
                ensure!(!object, "C4 relationship labels given as $key=value fail in Mermaid");
            }
            let limit = self.text_width(&label_text, &font)?;
            let label = self.text(&label_text, &font, wrap, limit)?;
            let label_text = label.text.clone();
            let techn = match rel.get("techn") {
                Some(Val::Text(t)) if !t.is_empty() => {
                    let limit = self.text_width(t, &font)?;
                    Some(self.text(t, &font, wrap, limit)?)
                }
                Some(Val::Text(_)) | None => None,
                Some(_) => {
                    bail!("C4 relationship technologies as plain values are not implemented")
                }
            };
            if let Some(Val::Text(t)) = rel.get("descr")
                && !t.is_empty()
            {
                let limit = self.text_width(t, &font)?;
                self.text(t, &font, wrap, limit)?;
            }
            let from = rel.str("from").context("rel from")?;
            let to = rel.str("to").context("rel to")?;
            let (fx, fy, fw, fh, fo) = self.endpoint(from)?;
            let (tx, ty, tw, th, to_outline) = self.endpoint(to)?;
            let start = intersect_outline(&fo, fx, fy, fw, fh, P { x: tx, y: ty });
            let end = intersect_outline(&to_outline, tx, ty, tw, th, P { x: fx, y: fy });
            let text_color = rel
                .str("textColor")
                .filter(|s| !s.is_empty())
                .or_else(|| self.zonks?["textColor"].as_str())
                .unwrap_or("#444444")
                .to_owned();
            let stroke = rel
                .str("lineColor")
                .filter(|s| !s.is_empty())
                .or_else(|| self.zonks?["lineColor"].as_str())
                .unwrap_or("#444444")
                .to_owned();
            let offset = |k: &str| match rel.get(k) {
                Some(Val::Num(v)) if *v != 0.0 && !v.is_nan() => *v,
                Some(Val::Str(s)) if !s.is_empty() => crate::parse::parse_int(s, None),
                _ => 0.0,
            };
            // Mermaid 13 (D457): an offset that is no number counts as 0.
            let offset = |k: &str| {
                let v = offset(k);
                if v.is_nan() {
                    crate::engine::warn(
                        crate::engine::WarningKind::InvalidSetting,
                        format!("C4 relationship `{k}` takes a whole number of pixels; it counts as 0"),
                    );
                    return 0.0;
                }
                v
            };
            let (ox, oy) = (offset("offsetX"), offset("offsetY"));
            let kind = rel.str("type").unwrap_or("");
            let look = match self.db.beta.as_deref().and_then(|b| b.rels.get(n)) {
                Some(look) => *look,
                None => RelLook {
                    start: kind == "birel" || kind == "rel_b",
                    end: kind != "rel_b",
                    dash: None,
                },
            };
            self.draw_rel_line(g, start, end, &stroke, look, first)?;
            first = false;
            let mx = start.x.min(end.x) + (end.x - start.x).abs() / 2.0 + ox;
            let my = start.y.min(end.y) + (end.y - start.y).abs() / 2.0 + oy;
            self.draw_text(g, &label_text, (mx, my), (label.width, label.height), &[("fill", &text_color)], &font)?;
            if let Some(t) = techn {
                self.draw_text(
                    g,
                    &format!("[{}]", t.text),
                    (mx, my + font.size + 5.0),
                    (label.width.max(t.width), t.height),
                    &[("fill", &text_color), ("font-style", "italic")],
                    &font,
                )?;
            }
        }
        Ok(())
    }

    /// A relationship's arrowheads drawn in place after `edge`: at its start
    /// (`marker-start`, along the path from `start.0` toward `start.1`) and
    /// at its end (`marker-end`, along the path into `end.0` from `end.1`),
    /// in the order the markers' copies take.
    fn arrows(&mut self, edge: NodeId, at_start: bool, at_end: bool, start: (P, P), end: (P, P)) {
        // The points as written (their angles from the written numbers).
        let read = |p: P| (num(p.x).parse::<f64>().unwrap_or(p.x), num(p.y).parse::<f64>().unwrap_or(p.y));
        let angle = |(x0, y0): (f64, f64), (x1, y1): (f64, f64)| {
            if x0 == x1 && y0 == y1 {
                0.0
            } else {
                zonks_num::math::atan2(y1 - y0, x1 - x0).to_degrees()
            }
        };
        let marker = self.marker_path.clone();
        if at_start {
            let (p, toward) = (read(start.0), read(start.1));
            super::paint::arrow(&mut self.dom, edge, marker.as_ref(), false, p, angle(p, toward));
        }
        if at_end {
            let (p, from) = (read(end.0), read(end.1));
            super::paint::arrow(&mut self.dom, edge, marker.as_ref(), true, p, angle(from, p));
        }
    }

    /// A relationship's line: straight for the first, a quadratic curve for
    /// the others, with the markers its type asks for.
    fn draw_rel_line(&mut self, g: NodeId, start: P, end: P, stroke: &str, look: RelLook, straight: bool) -> Result<()> {
        let (marker_start, marker_end) = (look.start, look.end);
        if straight {
            let line = self.dom.append(g, "line");
            self.dom.attr_num(line, "x1", start.x);
            self.dom.attr_num(line, "y1", start.y);
            self.dom.attr_num(line, "x2", end.x);
            self.dom.attr_num(line, "y2", end.y);
            self.dom.attr(line, "stroke-width", "1");
            self.dom.attr(line, "stroke", stroke);
            self.dom.style(line, "fill", Some("none"))?;
            if let Some(dash) = look.dash {
                self.dom.attr(line, "stroke-dasharray", dash);
            }
            self.paints.drawn(&mut self.dom, line);
            self.arrows(line, marker_start, marker_end, (start, end), (end, start));
        } else {
            let path = self.dom.append(g, "path");
            self.dom.attr(path, "fill", "none");
            self.dom.attr(path, "stroke-width", "1");
            self.dom.attr(path, "stroke", stroke);
            if let Some(dash) = look.dash {
                self.dom.attr(path, "stroke-dasharray", dash);
            }
            let cx = start.x + (end.x - start.x) / 2.0 - (end.x - start.x) / 4.0;
            let cy = start.y + (end.y - start.y) / 2.0;
            self.dom.attr(
                path,
                "d",
                format!(
                    "M{},{} Q{},{} {},{} ",
                    num(start.x),
                    num(start.y),
                    num(cx),
                    num(cy),
                    num(end.x),
                    num(end.y)
                ),
            );
            let control = P { x: cx, y: cy };
            self.arrows(path, marker_start, marker_end, (start, control), (end, control));
        }
        Ok(())
    }
}
