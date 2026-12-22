//! `drawActor` and the parts its participant shapes share: the bands,
//! lifeline, popup toggle, classes and palette.
use super::paint::{El, Tag, class};
use super::{Bands, Draw, GLYPH_BAND_HEIGHT, GLYPH_LABEL_GAP, LABEL_LIFELINE_GAP, RActor, palette_color};
use crate::output::dom::NodeId;
use anyhow::Result;
use serde_json::Value;

impl Draw<'_> {
    pub(super) fn bands(&self, a: &RActor, footer: bool, actor_y: f64) -> Result<Option<Bands>> {
        let text_height = match a.actor_text_height {
            Some(h) => h,
            None => self.label_dims(&a.description, &self.conf.actor_font)?.1,
        };
        Ok(Some(if footer {
            let glyph_top = actor_y + LABEL_LIFELINE_GAP;
            let glyph_bottom = glyph_top + GLYPH_BAND_HEIGHT;
            Bands {
                lifeline_start_y: f64::NAN,
                glyph_bottom_y: glyph_bottom,
                label_center_y: glyph_bottom + GLYPH_LABEL_GAP + text_height / 2.0,
            }
        } else {
            let lifeline = actor_y + a.height;
            Bands {
                lifeline_start_y: lifeline,
                glyph_bottom_y: lifeline - LABEL_LIFELINE_GAP - text_height - GLYPH_LABEL_GAP,
                label_center_y: lifeline - LABEL_LIFELINE_GAP - text_height / 2.0,
            }
        }))
    }

    /// The lifeline `<line>` of a header actor.
    pub(super) fn lifeline(&mut self, parent: NodeId, a: &RActor, center: f64, y1: f64) {
        let d = &mut self.dom;
        let line = d.append(parent, "line");
        // Its id only finds it again: nothing refers to it.
        self.lifelines.insert(self.actor_cnt, line);
        let d = &mut self.dom;
        d.attr_num(line, "x1", center);
        d.attr_num(line, "y1", y1);
        d.attr_num(line, "x2", center);
        d.attr(line, "y2", "2000");
        d.attr(line, "class", "actor-line 200");
        d.attr(line, "stroke-width", "0.5px");
        d.attr(line, "stroke", "#999");
        d.attr(line, "name", a.name.as_str());
        d.attr(line, "data-et", "life-line");
        d.attr(line, "data-id", a.name.as_str());
        self.paint(line, El::new(Tag::Line, class::ACTOR_LINE));
    }

    /// `properties.icon`: Mermaid 12.4.1 drew it as an image it loaded
    /// from the URL; Mermaid 13 draws nothing, and nor does zonks (no
    /// network), with a warning.
    pub(super) fn check_icon(a: &RActor) -> Result<()> {
        if a.properties.get("icon").is_some_and(crate::config::js::truthy) {
            crate::engine::warn(
                crate::engine::WarningKind::UnsupportedSetting,
                format!("the icon property of the sequence participant {} is not drawn", a.name),
            );
        }
        Ok(())
    }

    /// The `class` property of an actor (`actor.properties?.class`).
    pub(super) fn property_class(a: &RActor) -> Result<Option<String>> {
        match a.properties.get("class") {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.is_empty() => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            // Not text: ignored (Mermaid 13 reads no class property).
            Some(other) => {
                crate::engine::warn(
                    crate::engine::WarningKind::NonTextValue,
                    format!(
                        "the class property {other} of the sequence participant {} is not text; it is ignored",
                        a.name
                    ),
                );
                Ok(None)
            }
        }
    }

    pub(super) fn palette(&mut self, node: NodeId, index: usize, with_fill: bool) -> Result<()> {
        let tv = &self.conf.theme_variables;
        let stroke = palette_color(&tv["borderColorArray"], index);
        self.dom.style(node, "stroke", stroke.as_deref())?;
        if with_fill {
            let fill = palette_color(&tv["bkgColorArray"], index);
            self.dom.style(node, "fill", fill.as_deref())?;
        }
        Ok(())
    }

    /// The box shapes' header group: a lowered group with the lifeline and
    /// the shape group (header) or the group itself (footer).
    pub(super) fn box_group(&mut self, a: &mut RActor, footer: bool, center: f64, center_y: f64) -> NodeId {
        let root = self.root();
        let boxplus = self.dom.append(root, "g");
        self.dom.lower(boxplus);
        let mut g = boxplus;
        if !footer {
            // DOMPurify drops Mermaid's `onclick` popup toggle and `cursor`.
            self.actor_cnt += 1;
            self.lifeline(boxplus, a, center, center_y);
            g = self.dom.append(boxplus, "g");
            a.actor_cnt = Some(self.actor_cnt);
            // `actor.links != null`: always (an object). Its id
            // (`<id>-root-<n>`) gives way to the participant's `data-id`.
            self.dom.attr(g, "data-look", "default");
        }
        g
    }

    /// The figure shapes' groups: the lowered lifeline group and the
    /// shape group.
    pub(super) fn figure_groups(
        &mut self,
        a: &mut RActor,
        footer: bool,
        center: f64,
        center_y: f64,
        class: &str,
        lifeline_first: bool,
    ) -> (NodeId, NodeId) {
        let root = self.root();
        let line = self.dom.append(root, "g");
        self.dom.lower(line);
        if !footer && lifeline_first {
            self.actor_cnt += 1;
            self.lifeline(line, a, center, center_y);
            a.actor_cnt = Some(self.actor_cnt);
        }
        let act = self.dom.append(root, "g");
        let class = format!("{class} {}", if footer { "actor-bottom" } else { "actor-top" });
        self.dom.attr(act, "class", class);
        self.dom.attr(act, "name", a.name.as_str());
        (line, act)
    }

    /// `drawActor(elem, actor, conf, isFooter)`.
    pub(crate) fn draw_actor(&mut self, a: &mut RActor, footer: bool, index: usize) -> Result<Option<f64>> {
        Ok(Some(match a.kind.as_str() {
            "actor" => self.stick_actor(a, footer, index)?,
            "participant" => self.participant(a, footer, index)?,
            "boundary" => self.boundary(a, footer, index)?,
            "control" => self.control(a, footer, index)?,
            "entity" => self.entity(a, footer, index)?,
            "database" => self.database(a, footer, index)?,
            "collections" => self.collections(a, footer, index)?,
            "queue" => self.queue(a, footer, index)?,
            _ => return Ok(None),
        }))
    }
}
