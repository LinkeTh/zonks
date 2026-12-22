//! The actor link popup menus (`drawPopup`) with their link sanitization.
use super::paint::{El, Tag, class};
use super::{Draw, RActor};
use crate::output::dom::NodeId;
use crate::text::measure::split_line_breaks;
use anyhow::{Context, Result, bail};
use serde_json::Value;

impl Draw<'_> {
    /// `drawPopup(elem, actor, minMenuWidth, textAttrs, forceMenus)`, with
    /// the renderer's `conf` as `textAttrs`: `(height, width)`.
    pub(crate) fn draw_popup(&mut self, a: &RActor, min_menu_width: f64) -> Result<(f64, f64)> {
        if a.links.is_empty() {
            return Ok((0.0, 0.0));
        }
        let cnt = a.actor_cnt.context("a popup before its actor was drawn")?;
        // `rectData.class` of a null `rectData` throws upstream.
        let r = a.rect_data.clone().context("sequence actor popup without its rect")?;
        let root = self.root();
        // Mermaid's id without the diagram's: nothing refers to it.
        let popup_id = format!("actor{cnt}_popup");
        let d = &mut self.dom;
        let g = d.append(root, "g");
        d.attr(g, "data-id", popup_id);
        d.attr(g, "class", "actorPopupMenu");
        d.attr(g, "display", if self.conf.force_menus { "block !important" } else { "none" });
        let class = match &r.class {
            Some(c) => format!("actorPopupMenuPanel {c}"),
            None => "actorPopupMenuPanel".into(),
        };
        let menu_width = if r.width > min_menu_width { r.width } else { min_menu_width };
        let rect = d.append(g, "rect");
        let classes = class::bits(&class);
        d.attr(rect, "class", class);
        d.attr_num(rect, "x", r.x);
        d.attr_num(rect, "y", r.height);
        if let Some(fill) = &r.fill {
            d.attr(rect, "fill", fill.as_str());
        }
        if let Some(stroke) = &r.stroke {
            d.attr(rect, "stroke", stroke.as_str());
        }
        d.attr_num(rect, "width", menu_width);
        d.attr_num(rect, "height", r.height);
        d.attr_num(rect, "rx", r.rx);
        d.attr_num(rect, "ry", r.ry);
        self.paint(rect, El::new(Tag::Rect, classes).in_g(true));
        let mut link_y = 20.0;
        let keys: Vec<String> = a.links.0.iter().map(|(k, _)| k.clone()).collect();
        for key in crate::diagrams::sequence::renderer::js_key_order(&keys) {
            let Some((_, value)) = a.links.0.iter().find(|(k, _)| *k == key) else {
                bail!("sequence actor link {key} without its value");
            };
            // `sanitizeUrl(value)`: a falsy value is `about:blank` (written
            // as no link, like an empty one); any other non-string throws
            // at `value.trim()`, so zonks draws a scalar as its `String()`.
            let url = match value {
                Value::String(url) => url.clone(),
                Value::Null | Value::Bool(false) => String::new(),
                Value::Number(n) if n.as_f64().is_none_or(|n| n == 0.0) => String::new(),
                // Left out: no URL to write (Mermaid 13 draws no menu).
                Value::Array(_) | Value::Object(_) => {
                    crate::engine::warn(
                        crate::engine::WarningKind::NonTextValue,
                        format!("actor link {key} value {value} is not text; it is left out"),
                    );
                    continue;
                }
                v => {
                    let url = crate::config::js::string(v);
                    crate::engine::warn(
                        crate::engine::WarningKind::NonTextValue,
                        format!("actor link {key} value {url} is not text, drawn as its string (Mermaid fails)"),
                    );
                    url
                }
            };
            // The URL is decoded to its characters first, so that the
            // link policy (under every security level) sees what it means.
            let href = crate::text::sanitize::checked_link(&url);
            let d = &mut self.dom;
            let link = d.append(g, "a");
            if let Some(href) = href {
                d.attr(link, "xlink:href", href);
            }
            self.menu_item_text(&key, link, r.x + 10.0, r.height + link_y, 20.0)?;
            link_y += 30.0;
        }
        self.dom.attr_num(rect, "height", link_y);
        Ok((r.height + link_y, menu_width))
    }

    /// `_drawMenuItemTextCandidateFunc(conf)` (`byTspan`) with
    /// `textAttrs = { class: 'actor' }`: the raw `conf.actorFontSize`
    /// (no `parseFontSize`), so a size with a unit makes Mermaid's `dy`
    /// NaN; zonks spaces the lines by the parsed pixel size instead, and a
    /// number is written in pixels as Chromium serializes it.
    fn menu_item_text(&mut self, content: &str, g: NodeId, x: f64, y: f64, height: f64) -> Result<()> {
        // A number or a unitless numeric string is written in pixels.
        let (size_number, size_css) = self.conf.actor_font.size()?;
        let weight = self.conf.actor_font.weight_css();
        let family = self.conf.actor_font.family.clone();
        let lines = split_line_breaks(content);
        let count = lines.len() as f64;
        for (i, line) in lines.iter().enumerate() {
            let dy = i as f64 * size_number - (size_number * (count - 1.0)) / 2.0;
            let d = &mut self.dom;
            let text = d.append(g, "text");
            d.attr_num(text, "x", x);
            d.attr_num(text, "y", y);
            d.style(text, "text-anchor", Some("start"))?;
            d.style(text, "font-size", Some(size_css))?;
            d.style(text, "font-weight", Some(weight))?;
            d.style(text, "font-family", Some(&family))?;
            let span = d.append(text, "tspan");
            d.attr_num(span, "x", x);
            d.attr_num(span, "dy", dy);
            self.theme.write(d, span, El::tspan_in_text(class::ACTOR));
            d.text(span, &crate::text::sanitize::text_value(line));
            d.attr_num(text, "y", y + height / 2.0);
            d.attr(text, "dominant-baseline", "central");
            d.attr(text, "alignment-baseline", "central");
            d.attr(text, "class", "actor");
            self.theme.write(d, text, El::new(Tag::Text, class::ACTOR));
        }
        Ok(())
    }
}
