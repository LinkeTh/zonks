//! The elements: their shapes through the shared C4 node (`buildC4Node`)
//! and their wrapped texts.

use super::boundaries::insert;
use super::{Bounds, Font, Geom, Renderer, Text, TextKey, css_weight, js_string};
use crate::diagrams::c4::db::{Bag, Direction, OBJECT, Val};
use crate::diagrams::graph::data::{C4Node, LayoutNode, Preset};
use crate::diagrams::graph::measure::MeasuredNode;
use crate::diagrams::graph::placed::PlacedNode;
use crate::output::dom::{Dom, NodeId, num};
use crate::text::fonts::FontBook;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// `calculateTextWidth`/`calculateTextHeight` of the unwrapped text: the
/// widest line and the summed line heights.
fn text_wh(book: &FontBook, text: &str, font: &Font) -> Result<(f64, f64)> {
    let weight = font.weight_number();
    let mut width: f64 = 0.0;
    let mut height = 0.0;
    for line in crate::text::measure::split_line_breaks(text) {
        let (w, h, _) = crate::text::measure::calculate_text_dimensions(book, line, &font.family, font.size, weight)?;
        width = width.max(w);
        height += h;
    }
    Ok((width, height))
}

/// The Structurizr stereotype (`stereotypeText`).
fn stereotype(bag: &Bag) -> String {
    let kind = bag.text("typeC4Shape").unwrap_or("");
    let base = kind.strip_prefix("external_").unwrap_or(kind);
    let base = base.strip_suffix("_db").or_else(|| base.strip_suffix("_queue")).unwrap_or(base);
    let name = match base {
        "person" => "Person".to_owned(),
        "system" => "Software System".to_owned(),
        "container" => "Container".to_owned(),
        "component" => "Component".to_owned(),
        other => other.replace('_', " "),
    };
    match bag.get("techn") {
        Some(Val::Text(t)) if !t.is_empty() => format!("[{name}: {t}]"),
        _ => format!("[{name}]"),
    }
}

/// `resolveNodeShape`.
fn node_shape(bag: &Bag) -> Result<&'static str> {
    let keyword = |v: Option<&str>| -> Option<&'static str> {
        Some(match v?.to_ascii_lowercase().as_str() {
            "person" => "person",
            "box" | "rounded" => "rounded",
            "cylinder" | "database" | "db" => "cylinder",
            "queue" | "pipe" => "h-cyl",
            "component" => "fr-rect",
            _ => return None,
        })
    };
    if let Some(s) = keyword(bag.str("shape")).or_else(|| keyword(bag.str("sprite"))) {
        return Ok(s);
    }
    if let Some(tags) = bag.str("tags") {
        for tag in tags.split(',') {
            if let Some(s) = keyword(Some(tag.trim_matches(crate::parse::js_space))) {
                return Ok(s);
            }
        }
    }
    let kind = bag.text("typeC4Shape").unwrap_or("");
    Ok(match kind {
        "person" | "external_person" => "person",
        k if k.ends_with("_db") && is_element_type(k) => "cylinder",
        k if k.ends_with("_queue") && is_element_type(k) => "h-cyl",
        _ => "rounded",
    })
}

fn is_element_type(kind: &str) -> bool {
    let base = kind.strip_prefix("external_").unwrap_or(kind);
    matches!(
        base,
        "person"
            | "system"
            | "system_db"
            | "system_queue"
            | "container"
            | "container_db"
            | "container_queue"
            | "component"
            | "component_db"
            | "component_queue"
    )
}

impl<'a> Renderer<'a> {
    /// `buildC4Node(c4Shape, conf, c4ShapePadding, look, conf.width)`.
    fn node(&self, i: usize) -> Result<LayoutNode> {
        let bag = &self.db.shapes[i];
        let kind = bag.text("typeC4Shape").unwrap_or("").to_owned();
        // An object alias reads as `[object Object]` in the ids.
        let alias = match bag.get("alias") {
            Some(Val::Obj(_)) => OBJECT,
            _ => bag.str("alias").unwrap_or(""),
        }
        .to_owned();
        let mut classes = vec!["c4-shape".to_owned(), format!("c4-{kind}")];
        if kind.starts_with("external_") {
            classes.push("c4-external".into());
        }
        let shape = node_shape(bag)?;
        // `elementCssStyles`.
        let c4 = self.conf.c4;
        let config_color = |suffix: &str| {
            if is_element_type(&kind) {
                self.conf
                    .c4(&format!("{kind}_{suffix}"))
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            } else {
                None
            }
        };
        // `shape.bgColor ?? config`: an empty override stays empty (and
        // adds no declaration).
        let mut styles = vec![];
        let fill = match bag.str("bgColor") {
            Some(s) => Some(s.to_owned()),
            None => config_color("bg_color"),
        };
        if let Some(fill) = fill.filter(|s| !s.is_empty()) {
            styles.push(format!("fill:{fill}"));
        }
        let stroke = match bag.str("borderColor") {
            Some(s) => Some(s.to_owned()),
            None => config_color("border_color"),
        };
        if let Some(stroke) = stroke.filter(|s| !s.is_empty()) {
            styles.push(format!("stroke:{stroke}"));
        }
        styles.push(format!(
            "color:{}",
            bag.str("fontColor")
                .or_else(|| self.zonks?["primaryTextColor"].as_str())
                .unwrap_or("#FFFFFF")
        ));
        if matches!(shape, "rounded" | "fr-rect") {
            styles.push("rx:12px".into());
            styles.push("ry:12px".into());
        }
        ensure!(
            bag.str("fontColor").is_none_or(|s| !s.is_empty()),
            "empty C4 font colours are not implemented"
        );
        // The stylesheet's `.c4-shape.c4-<type> .label` font.
        let family = c4[format!("{kind}FontFamily")].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        let size = match &c4[format!("{kind}FontSize")] {
            // The stylesheet sets only truthy numbers; others inherit, as
            // does a negative size (an invalid CSS `font-size`).
            Value::Number(n) => n
                .as_f64()
                .filter(|v| *v != 0.0 && !v.is_nan())
                .filter(|&v| crate::config::warn_negative(v, &format!("c4.{kind}FontSize"), "the theme's font size is used") > 0.0),
            _ => None,
        };
        let weight = js_string(&c4[format!("{kind}FontWeight")]).filter(|w| !w.is_empty() && w != "0");
        let theme = &self.cfg["themeVariables"];
        let family = family
            .or_else(|| theme["fontFamily"].as_str().map(str::to_owned))
            .context("C4 label font")?;
        let size = match size {
            Some(s) => s,
            None => theme["fontSize"]
                .as_str()
                .and_then(|s| s.strip_suffix("px"))
                .and_then(|s| s.trim().parse::<f64>().ok())
                .context("themeVariables.fontSize")?,
        };
        let weight = match weight {
            Some(w) => css_weight(&w),
            None => 400,
        };
        let descr = match bag.get("descr") {
            Some(Val::Text(t)) if !t.is_empty() => vec![t.clone()],
            _ => vec![],
        };
        Ok(LayoutNode {
            id: alias.clone(),
            label: bag.text("label").unwrap_or("").to_owned(),
            label_type: "string".into(),
            shape: shape.into(),
            css_classes: classes.join(" "),
            css_styles: Some(styles),
            padding: Value::from(self.conf.shape_padding),
            look: Some(Value::from("default")),
            dom_id: Some(alias),
            preset: Some(Box::new(Preset {
                width: Some(self.conf.width).filter(|w| *w != 0.0),
                height: None,
                positioned: false,
                wrapping: f64::INFINITY,
                directions: vec![],
                width_in_columns: 1,
                style: String::new(),
                label_style: String::new(),
            })),
            c4: Some(Box::new(C4Node {
                stereotype: match self.db.beta.as_deref().and_then(|b| b.stereotypes.get(i)) {
                    Some(line) => line.clone(),
                    None => stereotype(bag),
                },
                description: descr,
                font_family: family,
                font_size: size,
                font_weight: weight,
                wrap: self.cfg.pointer("/c4/wrap").and_then(Value::as_bool).unwrap_or(true),
                wrap_width: self.conf.wrap_width,
            })),
            ..LayoutNode::default()
        })
    }

    fn measure_shape(&self, i: usize) -> Result<(LayoutNode, MeasuredNode)> {
        let node = self.node(i)?;
        let measured = self.measure.shape(&node, None).with_context(|| format!("C4 element {}", node.id))?;
        Ok((node, measured))
    }

    /// `drawC4ShapeArray(currentBounds, diagram, c4ShapeArray, keys)`.
    pub(super) fn draw_shapes(&mut self, bounds: &mut Bounds, shapes: &[usize], shape_in_row: i64, direction: Option<Direction>) -> Result<()> {
        // Pass 1: the shapes' own sizes.
        let mut measured = Vec::with_capacity(shapes.len());
        for &i in shapes {
            let (node, m) = self.measure_shape(i)?;
            self.shape_geom[i] = Some(Geom {
                x: 0.0,
                y: 0.0,
                width: m.width,
                height: m.height,
            });
            measured.push((node, m));
        }
        let direction = direction.unwrap_or(Direction::TB);
        let columns = matches!(direction, Direction::LR | Direction::RL);
        if columns {
            // A line of `c4ShapeInRow` members is a column, the lines go
            // right (Mermaid 13, #730): rows of the transposed grid, each
            // started on a fresh line.
            let per = shape_in_row.max(1) as usize;
            let lines = shapes.len().div_ceil(per);
            for row in 0..per {
                for (column, k) in (0..lines).map(|c| (c, c * per + row)).filter(|&(_, k)| k < shapes.len()) {
                    if row > 0 && column == 0 {
                        bounds.cnt = lines as i64;
                    }
                    let i = shapes[k];
                    let mut g = self.shape_geom[i].expect("measured");
                    insert(bounds, &mut g, self.conf.shape_margin, self.conf.next_line_padding_x, lines as i64);
                    self.shape_geom[i] = Some(g);
                }
            }
        } else {
            for &i in shapes {
                let mut g = self.shape_geom[i].expect("measured");
                insert(bounds, &mut g, self.conf.shape_margin, self.conf.next_line_padding_x, shape_in_row);
                self.shape_geom[i] = Some(g);
            }
        }
        // BT and RL: the lines in the opposite order, mirrored within the
        // extent the shapes take.
        if matches!(direction, Direction::BT | Direction::RL) {
            let geoms: Vec<Geom> = shapes.iter().map(|&i| self.shape_geom[i].expect("placed")).collect();
            let (lo, hi) = if columns {
                (
                    geoms.iter().map(|g| g.x).fold(f64::INFINITY, f64::min),
                    geoms.iter().map(|g| g.x + g.width).fold(f64::NEG_INFINITY, f64::max),
                )
            } else {
                (
                    geoms.iter().map(|g| g.y).fold(f64::INFINITY, f64::min),
                    geoms.iter().map(|g| g.y + g.height).fold(f64::NEG_INFINITY, f64::max),
                )
            };
            for (&i, mut g) in shapes.iter().zip(geoms) {
                if columns {
                    g.x = lo + hi - g.x - g.width;
                } else {
                    g.y = lo + hi - g.y - g.height;
                }
                self.shape_geom[i] = Some(g);
            }
        }
        // Pass 2: each shape drawn into a group at its centre.
        // A shape's measure depends on its bag and the configuration only,
        // not on its position: pass 1's is the one Mermaid takes again.
        for (&i, (node, m)) in shapes.iter().zip(measured) {
            let g = self.shape_geom[i].expect("placed");
            let (cx, cy) = (g.x + g.width / 2.0, g.y + g.height / 2.0);
            let group = self.dom.append(Dom::ROOT, "g");
            self.dom.attr(group, "transform", format!("translate({}, {})", num(cx), num(cy)));
            // Inserted as markup in Mermaid: the shape's attribute values
            // are not trimmed by C4's serialization (`trim` under DOMPurify).
            let element = crate::diagrams::graph::paint::paint_node(
                &mut self.dom,
                self.cfg,
                &self.id,
                &node,
                &m,
                &PlacedNode {
                    x: cx,
                    y: cy,
                    width: m.width,
                    height: m.height,
                    title_x: None,
                    grown: (0.0, 0.0),
                },
                true,
            )?;
            self.paints.shape(&mut self.dom, element);
            self.dom.adopt(group, element);
            self.dom.keep_values(element);
            self.shape_outline[i] = Some((m.outline.clone(), m.width, m.height));
        }
        // `bumpLastMargin`.
        if let Some(v) = &mut bounds.data.stopx {
            *v += self.conf.shape_margin;
        }
        if let Some(v) = &mut bounds.data.stopy {
            *v += self.conf.shape_margin;
        }
        Ok(())
    }

    /// `calcC4ShapeTextWH(textType, c4Shape, wrap, textConf, textLimitWidth)`,
    /// measured once per render for the same arguments (boundaries repeat
    /// their `[type]` and often their labels).
    pub(super) fn text(&self, text: &str, font: &Font, wrap: bool, limit: f64) -> Result<Text> {
        let (size, weight, limit_bits) = (font.size.to_bits(), font.weight_number(), limit.to_bits());
        let same = |(f, s, w, r, l): &TextKey| *f == font.family && *s == size && *w == weight && *r == wrap && *l == limit_bits;
        if let Some(found) = self.text_memo.borrow().get(text).and_then(|m| m.iter().find(|(k, _)| same(k))) {
            return Ok(found.1.clone());
        }
        let measured = self.measure_text(text, font, wrap, limit)?;
        let key = (font.family.clone(), size, weight, wrap, limit_bits);
        self.text_memo
            .borrow_mut()
            .entry(text.to_owned())
            .or_default()
            .push((key, measured.clone()));
        Ok(measured)
    }

    fn measure_text(&self, text: &str, font: &Font, wrap: bool, limit: f64) -> Result<Text> {
        // A text laid out with its markup, formulas and icons: their box is
        // the text's.
        if let Some(label) = self.inline_text(text, font, wrap.then_some(limit), false)? {
            return Ok(Text {
                text: text.to_owned(),
                width: if wrap { limit.max(label.width) } else { label.width },
                height: label.height,
                y: 0.0,
            });
        }
        if wrap {
            let weight = font.weight_number();
            let measure =
                |t: &str| -> Result<f64> { Ok(crate::text::measure::calculate_text_dimensions(self.book, t, &font.family, font.size, weight)?.0) };
            let wrapped = crate::text::measure::wrap_label(text, limit, &measure)?;
            let (_, height, _) = crate::text::measure::calculate_text_dimensions(self.book, &wrapped, &font.family, font.size, weight)?;
            return Ok(Text {
                text: wrapped,
                width: limit,
                height,
                y: 0.0,
            });
        }
        let (width, height) = text_wh(self.book, text, font)?;
        Ok(Text {
            text: text.to_owned(),
            width,
            height,
            y: 0.0,
        })
    }

    /// `text` in `font` (italic: `italic`) laid out with its markup,
    /// formulas and icons, wrapped at `wrap`; `None` when it has none.
    fn inline_text(&self, text: &str, font: &Font, wrap: Option<f64>, italic: bool) -> Result<Option<crate::output::svg_text::TextLabel>> {
        use crate::text::inline::{LabelFont, Lines};
        let font = LabelFont {
            family: &font.family,
            size: font.size,
            weight: font.weight_number(),
            italic,
        };
        let how = Lines {
            height: Some(font.size),
            wrap: wrap.unwrap_or(f64::INFINITY),
        };
        let labels = crate::diagrams::label::Reader::new(self.db.config(), "c4");
        labels.quoted_lines(self.book, self.icons, font, text, how)
    }

    /// `calculateTextWidth(text, font)`.
    pub(super) fn text_width(&self, text: &str, font: &Font) -> Result<f64> {
        if let Some(label) = self.inline_text(text, font, None, false)? {
            return Ok(label.width);
        }
        Ok(crate::text::measure::calculate_text_dimensions(self.book, text, &font.family, font.size, font.weight_number())?.0)
    }

    /// `_drawTextCandidateFunc(conf)(content, g, x, y, width, height,
    /// textAttrs, conf)`: `textPlacement` `"old"` is `byText`, others
    /// `byTspan` (`"fo"`'s `foreignObject` is not drawn).
    pub(super) fn draw_text(
        &mut self,
        g: NodeId,
        content: &str,
        (x, y): (f64, f64),
        (width, height): (f64, f64),
        attrs: &[(&str, &str)],
        font: &Font,
    ) -> Result<()> {
        let italic = attrs.iter().any(|&(k, v)| k == "font-style" && v == "italic");
        // Italic text is a technology in brackets, whose box was measured
        // upright and without them: it breaks where it was measured to.
        let mut wrap = width.max(1.0);
        if italic
            && let Some(slanted) = self.inline_text(content, font, None, true)?
            && let Some(upright) = self.inline_text(content, font, None, false)?
            && upright.width > 0.0
        {
            wrap = wrap * (slanted.width / upright.width).max(1.0) + self.text_width("[]", font)?;
        }
        if let Some(label) = self.inline_text(content, font, Some(wrap), italic)? {
            use crate::text::inline::{Anchor, Baseline, Placed, append};
            let color = attrs.iter().find(|(k, _)| *k == "fill").map(|(_, v)| *v);
            let at = if self.conf.text_by_text {
                Placed {
                    x: x + width / 2.0,
                    y: y + height / 2.0 + 5.0,
                    anchor: Anchor::Middle,
                    color,
                    ..Default::default()
                }
            } else {
                Placed {
                    x: x + width / 2.0,
                    y,
                    anchor: Anchor::Middle,
                    baseline: Baseline::Middle,
                    color,
                    ..Default::default()
                }
            };
            let before = self.dom.children(g).len();
            append(&mut self.dom, g, &label, &at)?;
            for at in before..self.dom.children(g).len() {
                let node = self.dom.children(g)[at];
                self.paints.drawn(&mut self.dom, node);
            }
            return Ok(());
        }
        if !self.conf.text_by_text {
            return self.by_tspan(g, content, x, y, width, attrs, font);
        }
        // `byText`: one line, no font of its own (the stylesheet's).
        let text = self.dom.append(g, "text");
        self.dom.attr_num(text, "x", x + width / 2.0);
        self.dom.attr_num(text, "y", y + height / 2.0 + 5.0);
        self.dom.style(text, "text-anchor", Some("middle"))?;
        self.dom.text(text, &crate::text::sanitize::text_value(content));
        for (k, v) in attrs {
            self.dom.attr(text, k, *v);
        }
        self.paints.drawn(&mut self.dom, text);
        Ok(())
    }

    /// `byTspan(content, g, x, y, width, height, textAttrs, conf)`.
    #[expect(clippy::too_many_arguments)]
    fn by_tspan(&mut self, g: NodeId, content: &str, x: f64, y: f64, width: f64, attrs: &[(&str, &str)], font: &Font) -> Result<()> {
        let lines = crate::text::measure::split_line_breaks(content);
        let count = lines.len() as f64;
        for (i, line) in lines.iter().enumerate() {
            let dy = i as f64 * font.size - (font.size * (count - 1.0)) / 2.0;
            let text = self.dom.append(g, "text");
            self.dom.attr_num(text, "x", x + width / 2.0);
            self.dom.attr_num(text, "y", y);
            self.dom.style(text, "text-anchor", Some("middle"))?;
            self.dom.attr(text, "dominant-baseline", "middle");
            self.dom.style(text, "font-size", Some(&font.px))?;
            self.dom.style(text, "font-weight", Some(&font.weight))?;
            self.dom.style(text, "font-family", Some(&font.family))?;
            // Set before the tspan's, so the text's attributes stay last in
            // the tree's run and grow in place (the order is the same).
            for (k, v) in attrs {
                self.dom.attr(text, k, *v);
            }
            let tspan = self.dom.append(text, "tspan");
            self.dom.attr_num(tspan, "dy", dy);
            self.dom.text(tspan, &crate::text::sanitize::text_value(line));
            self.dom.attr(tspan, "alignment-baseline", "mathematical");
            self.paints.drawn(&mut self.dom, text);
        }
        Ok(())
    }
}
