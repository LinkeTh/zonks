//! Mermaid's `erBox` shape (`shapes/erBox.ts` with its `addText`): an ER
//! entity's name and attribute table, measured and drawn before layout
//! (built as a fragment, [`Painted::Split`]).
use crate::diagrams::graph::data::LayoutNode;
use crate::diagrams::graph::measure::{LabelBox, Measure, MeasuredNode, Outline, Painted};
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::Bounds;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// One `addText` label: class, text box and its translation.
struct Text {
    class: &'static str,
    label: LabelBox,
    /// The "undo work around" for `&lt;`/`&gt;`: the div's `textContent`
    /// replaced its span by this text.
    plain: Option<String>,
    x: f64,
    y: f64,
}

impl Text {
    /// The label group's box. An empty cell (a zero-size foreignObject)
    /// counts for no box.
    fn bounds(&self) -> Option<Bounds> {
        if self.label.width == 0.0 || self.label.height == 0.0 {
            return None;
        }
        Some(self.label.group_box().translated(self.x, self.y))
    }

    /// The `g.label` group appended to `parent`.
    fn append(&self, dom: &mut Dom, parent: NodeId) -> Result<()> {
        let markup = self.label.html.as_ref().context("HTML ER label")?;
        let g = dom.append_with(
            parent,
            "g",
            &[
                ("class", &format!("label {}", self.class)),
                ("transform", &format!("translate({}, {})", n(self.x), n(self.y))),
                ("style", ""),
            ],
        );
        // A plain label is the `div`'s own text; others are in
        // `span.nodeLabel`.
        let class = if self.plain.is_some() { "" } else { "nodeLabel" };
        crate::output::svg_text::append_label(dom, g, &markup.text, &crate::output::svg_text::Look { class, ..Default::default() })
    }
}

/// `lineToPolygon(x1, y1, x2, y2, thickness)`.
fn line_to_polygon(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> [(f64, f64); 4] {
    if x1 == x2 {
        [(x1 - t / 2.0, y1), (x1 + t / 2.0, y1), (x2 + t / 2.0, y2), (x2 - t / 2.0, y2)]
    } else {
        [(x1, y1 - t / 2.0), (x1, y1 + t / 2.0), (x2, y2 + t / 2.0), (x2, y2 - t / 2.0)]
    }
}

impl Measure<'_> {
    /// `erBox` for an entity without attributes: `drawRect` (`labelHelper`
    /// and a plain rect) with the diagram padding, at least the minimum
    /// entity width.
    fn er_name_box(&self, node: &LayoutNode, label: &str) -> Result<MeasuredNode> {
        let er = self.config.get("er");
        let num = |key: &str| er.and_then(|c| c.get(key)).and_then(Value::as_f64);
        let padding = num("diagramPadding").unwrap_or(10.0);
        // Paint properties, and the font weight and size `labelHelper`
        // measures; other geometry-changing styles are not measured.
        crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles).filter(|s| {
            let key = s.split(':').next().unwrap_or("").trim();
            !matches!(key, "font-weight" | "font-size")
        }))?;
        let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
        // `calculateTextWidth(label) + 2 * padding < minEntityWidth`: the
        // node takes the minimum width, which `labelHelper` wraps at.
        let min_entity = num("minEntityWidth").context("er.minEntityWidth")?;
        let width = (self.calculate_text_width(label)? + padding * 2.0 < min_entity).then_some(min_entity);
        let mut named = node.clone();
        named.label = label.to_owned();
        if let Some(w) = width {
            named.wrapping_width = Some(Value::from(w));
            named.min_width = None;
        }
        let text = self.label(&named, width.is_some())?;
        let w = (text.width + padding * 2.0).max(width.unwrap_or(0.0));
        let h = text.height + padding * 1.5 * 2.0;
        // `labelHelper` centres the label.
        let label_box = Bounds {
            x: -text.width / 2.0,
            y: -text.height / 2.0,
            w: text.width,
            h: text.height,
        };
        let hand_drawn = node.look.as_ref().and_then(Value::as_str) == Some("handDrawn");
        let (painted, mut bbox, size) = if hand_drawn {
            // `drawRect` with the handDrawn look: the roughjs rectangle,
            // classed, with the `cssStyles` array's `toString()` as style.
            let paint = crate::diagrams::graph::measure::rough_paint(self.config, node)?;
            let (svg, rough) = crate::diagrams::graph::measure::sketch_paths_weighted(
                crate::svg::sketch::Shape::Rectangle([-w / 2.0, -h / 2.0, w, h]),
                &paint,
                1.5,
            )?;
            let style = node.css_styles.as_ref().map(|styles| styles.join(","));
            (
                Painted::Sketch {
                    svg: crate::diagrams::graph::measure::sketched(&svg, &[("class", Some("basic label-container")), ("style", style.as_deref())]),
                },
                rough,
                Some((rough.w, rough.h)),
            )
        } else {
            (
                Painted::Rect {
                    w,
                    h,
                    rx: None,
                    dash: None,
                    class: "basic label-container",
                },
                Bounds {
                    x: -w / 2.0,
                    y: -h / 2.0,
                    w,
                    h,
                },
                None,
            )
        };
        bbox.union(label_box);
        // `updateNodeBounds(node, rect)`: the drawn rectangle's box.
        let (width, height) = size.unwrap_or((bbox.w, bbox.h));
        Ok(MeasuredNode {
            width,
            height,
            outline: Outline::Rect,
            label_translate: (-text.width / 2.0, -text.height / 2.0),
            label: text,
            bbox,
            painted,
            label_tight: false,
            label_class: "label",
            color_slot: true,
            color_slot_after_look: false,
            label_background: crate::output::svg_text::Background::None,
            group_class: None,
            labelled: true,
            label_styles,
            node_styles,
            insertion: Default::default(),
        })
    }

    /// `addText(shapeSvg, text, config, 0, yOffset, classes, style)`:
    /// `createText` at the text's width plus 100, left-aligned.
    fn er_text(&self, text: &str, class: &'static str, y: f64) -> Result<Text> {
        let generic = crate::diagrams::class::db::parse_generic_types(text);
        let text = if generic != text {
            generic.replace('<', "&lt;").replace('>', "&gt;")
        } else {
            text.to_owned()
        };
        let angled = text.contains("&lt;") || text.contains("&gt;");
        let width = self.calculate_text_width(&text)? + 100.0;
        if angled {
            // The undo sets the div's `textContent`, which drops the label's
            // markup and keeps its text, references undone.
            let plain = self.markdown_text_content(&text)?.replace("&lt;", "<").replace("&gt;", ">");
            // Measured (`getBoundingClientRect`) like a paragraph of the
            // same text.
            let measured = plain.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            ensure!(
                !plain.contains(['\n', '\r', '\u{fb02}', '\u{b6}'])
                    && !plain.contains("\\n")
                    && crate::diagrams::graph::measure::replace_icons(&measured) == measured,
                "ER labels with angle brackets and line breaks, icons or entity placeholders are not implemented"
            );
            let mut label = self.create_styled_text(&measured, false, true, width, 0.0, crate::text::measure::TextStyle::default(), None)?;
            if let Some(html) = label.html.as_mut() {
                html.text.align = crate::output::svg_text::Align::Start;
            }
            return Ok(Text {
                class,
                label,
                plain: Some(plain),
                x: 0.0,
                y,
            });
        }
        let sanitized = self.resolve_label(&text)?;
        let mut label = self.create_styled_text(&sanitized, true, true, width, 0.0, crate::text::measure::TextStyle::default(), None)?;
        // `div.style.textAlign = "start"`.
        if let Some(html) = label.html.as_mut() {
            html.text.align = crate::output::svg_text::Align::Start;
        }
        Ok(Text {
            class,
            label,
            plain: None,
            x: 0.0,
            y,
        })
    }

    /// `erBox(parent, node)` with HTML labels. Under the handDrawn look it
    /// first draws a background copy (`look: default`, no stroke, the
    /// theme background as fill) that covers the edge markers.
    pub(crate) fn er_box(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let look = node.look.as_ref().and_then(Value::as_str).unwrap_or("");
        if look != "handDrawn" {
            return self.er_box_drawn(node);
        }

        let background = self
            .config
            .pointer("/themeVariables/background")
            .and_then(Value::as_str)
            .context("themeVariables.background")?;
        let mut copy = node.clone();
        copy.id = format!("{}-background", node.id);
        copy.dom_id = Some(format!("{}-background", node.dom_id.as_deref().unwrap_or(&node.id)));
        copy.look = Some(Value::from("default"));
        copy.css_styles = Some(vec!["stroke: none".to_owned(), format!("fill: {background}")]);
        let copy = self.er_box_drawn(&copy)?;
        let mut drawn = self.er_box_drawn(node)?;
        drawn.insertion = crate::diagrams::graph::measure::Insertion {
            background: Some(Box::new(copy)),
        };
        Ok(drawn)
    }

    /// One `erBox` drawing (the node, or its handDrawn background copy).
    fn er_box_drawn(&self, node: &LayoutNode) -> Result<MeasuredNode> {
        let entity = node.er_box.as_ref().context("ER entity data")?;
        let hand_drawn = node.look.as_ref().and_then(Value::as_str) == Some("handDrawn");
        let label = if entity.alias.is_empty() {
            node.label.clone()
        } else {
            entity.alias.clone()
        };
        if entity.attributes.is_empty() && !label.is_empty() {
            return self.er_name_box(node, &label);
        }
        let er = self.config.get("er");
        let num = |key: &str, default: f64| -> Result<f64> {
            match er.and_then(|c| c.get(key)) {
                None | Some(Value::Null) => Ok(default),
                Some(Value::Number(v)) => v.as_f64().with_context(|| format!("er.{key}")),
                Some(other) => Err(crate::diagnostics::unsupported_setting(&format!("er.{key}"), other)),
            }
        };
        // Mermaid's default scale (its `if (!config.htmlLabels)` on the
        // absent default value).
        let (padding, text_padding) = (num("diagramPadding", 10.0)? * 1.25, num("entityPadding", 6.0)? * 1.25);
        let (label_styles, node_styles) = crate::diagrams::graph::measure::styles_to_strings(node);
        ensure!(label_styles.is_empty(), "styled ER entities are not implemented");
        crate::diagrams::graph::measure::check_label_styles(node.css_styles.iter().flatten().chain(&node.css_compiled_styles))?;
        // `cssStyles!.join('')` on the outline and the row groups.
        let css_styles = node.css_styles.clone().unwrap_or_default().join("");
        let mut name = self.er_text(&label, "name", 0.0)?;
        // `nameBBox.height += TEXT_PADDING`.
        let name_height = name.label.height + text_padding;
        let mut cells: Vec<Text> = vec![];
        let mut rows: Vec<(f64, f64)> = vec![];
        let (mut max_type, mut max_name, mut max_keys, mut max_comment) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut y_offset = 0.0;
        for a in &entity.attributes {
            let t = self.er_text(&a.kind, "attribute-type", y_offset)?;
            let nm = self.er_text(&a.name, "attribute-name", y_offset)?;
            let k = self.er_text(&a.keys.join(","), "attribute-keys", y_offset)?;
            let c = self.er_text(&a.comment, "attribute-comment", y_offset)?;
            max_type = max_type.max(t.label.width + padding);
            max_name = max_name.max(nm.label.width + padding);
            max_keys = max_keys.max(k.label.width + padding);
            max_comment = max_comment.max(c.label.width + padding);
            let row = t.label.height.max(nm.label.height).max(k.label.height).max(c.label.height) + text_padding;
            rows.push((y_offset, row));
            y_offset += row;
            cells.extend([t, nm, k, c]);
        }
        let mut sections = 4.0;
        let keys_present = max_keys > padding;
        if !keys_present {
            max_keys = 0.0;
            sections -= 1.0;
        }
        let comment_present = max_comment > padding;
        if !comment_present {
            max_comment = 0.0;
            sections -= 1.0;
        }
        // `shapeSvg.getBBox()` with every label still at its `addText`
        // translation.
        let mut shape_box = name.bounds().unwrap_or_default();
        for b in cells.iter().filter_map(Text::bounds) {
            shape_box = crate::svg::path::union(shape_box, b);
        }
        let total = max_type + max_name + max_keys + max_comment;
        let difference = name.label.width + padding * 2.0 - total;
        if difference > 0.0 {
            max_type += difference / sections;
            max_name += difference / sections;
            if max_keys > 0.0 {
                max_keys += difference / sections;
            }
            if max_comment > 0.0 {
                max_comment += difference / sections;
            }
        }
        let max_width = max_type + max_name + max_keys + max_comment;
        let rows_height: f64 = rows.iter().map(|r| r.1).sum();
        let w = (shape_box.w + padding * 2.0).max(max_width);
        let h = rows_height + name_height;
        let (x, y) = (-w / 2.0, -h / 2.0);
        for c in &mut cells {
            let column = match c.class {
                "attribute-name" => max_type,
                "attribute-keys" => max_type + max_name,
                "attribute-comment" => max_type + max_name + max_keys,
                _ => 0.0,
            };
            c.x = x + padding / 2.0 + column;
            c.y = c.y + y + name_height + text_padding / 2.0;
        }
        name.x = -name.label.width / 2.0;
        name.y = y + text_padding / 2.0;

        let paint = crate::diagrams::graph::measure::rough_paint(self.config, node)?;
        let theme_name = self.config.get("theme").and_then(Value::as_str);
        let theme = &self.config["themeVariables"];
        // The final `nodeStyles` pass (not for the handDrawn look): redux
        // themes style every path with them, the others only the strokes,
        // and the even rows' paths with all of them.
        let path_style = |even_row: bool| -> Option<String> {
            if node_styles.is_empty() || hand_drawn {
                return None;
            }
            let redux = theme_name.is_some_and(|t| matches!(t, "redux" | "redux-dark" | "redux-color" | "redux-dark-color"));
            let style = if redux || even_row {
                node_styles.clone()
            } else {
                node_styles.split(';').filter(|s| s.contains("stroke")).collect::<Vec<_>>().join("; ")
            };
            Some(style)
        };
        let dash = paint.dasharray();
        let width = n(paint.width);
        let stroke_path = |dom: &mut Dom, g: NodeId, d: &str, stroke: &str, style: Option<&str>| {
            let path = dom.append_with(
                g,
                "path",
                &[
                    ("d", d),
                    ("stroke", stroke),
                    ("stroke-width", &width),
                    ("fill", "none"),
                    ("stroke-dasharray", &dash),
                ],
            );
            if let Some(style) = style {
                dom.attr(path, "style", style);
            }
        };
        let fill_path = |dom: &mut Dom, g: NodeId, d: &str, fill: &str, polygon: bool, style: Option<&str>| {
            let path = dom.append_with(g, "path", &[("d", d), ("stroke", "none"), ("stroke-width", "0"), ("fill", fill)]);
            if polygon {
                dom.attr(path, "fill-rule", "evenodd");
            }
            if let Some(style) = style {
                dom.attr(path, "style", style);
            }
        };
        let mut bbox: Option<Bounds> = None;
        let mut add = |b: Bounds| {
            bbox = Some(match bbox {
                None => b,
                Some(a) => crate::svg::path::union(a, b),
            });
        };
        // `rc.rectangle`/`rc.polygon` with `options`: roughness 0 and a
        // solid fill unless handDrawn. roughjs leaves out the outline of a
        // `none` stroke and the fill of an undefined one.
        let mut draw =
            |dom: &mut Dom, g: NodeId, points: &[(f64, f64)], fill: Option<&str>, stroke: &str, polygon: bool, style: Option<String>| -> Result<()> {
                let style = style.as_deref();
                if hand_drawn {
                    let rough = crate::svg::sketch::Paint {
                        fill: fill.unwrap_or("").to_owned(),
                        stroke: stroke.to_owned(),
                        ..paint.clone()
                    };
                    let corners: Vec<[f64; 2]> = points.iter().map(|&(x, y)| [x, y]).collect();
                    let shape = if polygon {
                        crate::svg::sketch::Shape::Polygon(&corners)
                    } else {
                        let [x0, y0] = corners[0];
                        let [x2, y2] = corners[2];
                        crate::svg::sketch::Shape::Rectangle([x0, y0, x2 - x0, y2 - y0])
                    };
                    let (svg, b) = crate::diagrams::graph::measure::sketch_paths_weighted(shape, &rough, 1.5)?;
                    add(b);
                    crate::diagrams::graph::measure::append_paths(dom, g, &svg, None);
                    return Ok(());
                }
                let sd = crate::diagrams::graph::measure::polyline(points, true);
                let fd = sd.clone();
                if let Some(fill) = fill {
                    fill_path(dom, g, &fd, fill, polygon, style);
                }
                if stroke != "none" {
                    add(crate::svg::path::path(&sd)?);
                    stroke_path(dom, g, &sd, stroke, style);
                } else if fill.is_some() {
                    add(crate::svg::path::path(&fd)?);
                }
                Ok(())
            };
        let rect = |rx: f64, ry: f64, rw: f64, rh: f64| [(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)];
        let mut out = Fragment::new();
        let g = out.append_with(Fragment::ROOT, "g", &[("class", "outer-path"), ("style", &css_styles)]);
        draw(&mut out, g, &rect(x, y, w, h), Some(&paint.fill), &paint.stroke, false, path_style(false))?;
        let border = theme["nodeBorder"].as_str().unwrap_or("").to_owned();
        for (i, &(offset, height)) in rows.iter().enumerate() {
            let even = (i + 1) % 2 == 0 && offset != 0.0;
            let fill = theme[if even { "rowEven" } else { "rowOdd" }].as_str();
            let g = out.append_with(
                Fragment::ROOT,
                "g",
                &[("style", &css_styles), ("class", if even { "row-rect-even" } else { "row-rect-odd" })],
            );
            draw(
                &mut out,
                g,
                &rect(x, name_height + y + offset, w, height),
                fill,
                &border,
                false,
                path_style(even),
            )?;
        }
        for t in std::iter::once(&name).chain(&cells) {
            t.append(&mut out, Fragment::ROOT)?;
        }
        // Dividers: below the name, between the columns, above each row.
        let t = 1e-4;
        let mut dividers = vec![line_to_polygon(x, name_height + y, w + x, name_height + y, t)];
        dividers.push(line_to_polygon(max_type + x, name_height + y, max_type + x, h + y, t));
        if keys_present {
            let cx = max_type + max_name + x;
            dividers.push(line_to_polygon(cx, name_height + y, cx, h + y, t));
        }
        if comment_present {
            let cx = max_type + max_name + max_keys + x;
            dividers.push(line_to_polygon(cx, name_height + y, cx, h + y, t));
        }
        let y0 = name_height + y;
        dividers.push(line_to_polygon(x, y0, w + x, y0, t));
        for points in dividers {
            let g = out.append_with(Fragment::ROOT, "g", &[("class", "divider")]);
            draw(&mut out, g, &points, Some(&paint.fill), &paint.stroke, true, path_style(false))?;
        }
        for t in std::iter::once(&name).chain(&cells) {
            if let Some(b) = t.bounds() {
                add(b);
            }
        }
        let bbox = bbox.context("ER box bounds")?;
        Ok(MeasuredNode {
            width: bbox.w,
            height: bbox.h,
            outline: Outline::Rect,
            label: name.label.clone(),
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
            label_styles,
            node_styles,
            insertion: Default::default(),
        })
    }
}
