//! The c4-beta legend (`beta/legend.ts`): a `Legend` heading and one row
//! per kind of element and per coloured tag style, below the drawing.

use super::Renderer;
use crate::diagrams::c4::beta::LegendRow;
use crate::output::dom::Dom;
use anyhow::Result;

/// A swatch's side, the gap after it and the gap between rows.
const SWATCH: f64 = 14.0;
const SWATCH_GAP: f64 = 8.0;
const ROW_GAP: f64 = 6.0;

impl<'a> Renderer<'a> {
    /// The legend at `x`, below everything drawn so far; the extent grows
    /// to hold it.
    pub(super) fn draw_legend(&mut self, rows: &[LegendRow], x: f64) -> Result<()> {
        let title_font = self.conf.boundary[0].clone();
        let font = self.conf.message.clone();
        let text_color = self.zonks.and_then(|v| v["textColor"].as_str()).unwrap_or("#444444").to_owned();
        let g = self.dom.append(Dom::ROOT, "g");
        self.dom.attr(g, "class", "c4-legend");
        let mut y = self.global_max_y + self.conf.diagram_margin_y;
        let mut width = self.text_width("Legend", &title_font)?;
        let heading = self.dom.append(g, "text");
        self.dom.attr_num(heading, "x", x);
        self.dom.attr_num(heading, "y", y + title_font.size / 2.0);
        self.dom.attr(heading, "dominant-baseline", "middle");
        self.dom.attr(heading, "fill", &text_color);
        self.dom.style(heading, "font-size", Some(&title_font.px))?;
        self.dom.style(heading, "font-weight", Some(&title_font.weight))?;
        self.dom.style(heading, "font-family", Some(&title_font.family))?;
        self.dom.text(heading, "Legend");
        self.paints.drawn(&mut self.dom, heading);
        y += title_font.size;
        for row in rows {
            y += ROW_GAP;
            let h = SWATCH.max(font.size);
            let palette = |suffix: &str| {
                row.kind
                    .as_deref()
                    .and_then(|k| self.conf.c4(&format!("{k}_{suffix}")).as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            };
            let fill = row.fill.clone().or_else(|| palette("bg_color")).unwrap_or_else(|| "none".into());
            let stroke = row
                .stroke
                .clone()
                .or_else(|| palette("border_color"))
                .unwrap_or_else(|| text_color.clone());
            let swatch = self.dom.append(g, "rect");
            self.dom.attr(swatch, "class", "c4-legend-swatch");
            self.dom.attr_num(swatch, "x", x);
            self.dom.attr_num(swatch, "y", y + (h - SWATCH) / 2.0);
            self.dom.attr_num(swatch, "width", SWATCH);
            self.dom.attr_num(swatch, "height", SWATCH);
            self.dom.attr(swatch, "rx", "2");
            self.dom.attr(swatch, "fill", fill);
            self.dom.attr(swatch, "stroke", stroke);
            let label = self.dom.append(g, "text");
            self.dom.attr_num(label, "x", x + SWATCH + SWATCH_GAP);
            self.dom.attr_num(label, "y", y + h / 2.0);
            self.dom.attr(label, "dominant-baseline", "middle");
            self.dom.attr(label, "fill", &text_color);
            self.dom.style(label, "font-size", Some(&font.px))?;
            self.dom.style(label, "font-weight", Some(&font.weight))?;
            self.dom.style(label, "font-family", Some(&font.family))?;
            self.dom.text(label, &row.label);
            self.paints.drawn(&mut self.dom, label);
            width = width.max(SWATCH + SWATCH_GAP + self.text_width(&row.label, &font)?);
            y += h;
        }
        self.global_max_y = y;
        self.global_max_x = self.global_max_x.max(x + width);
        Ok(())
    }
}
