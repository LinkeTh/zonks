//! Mermaid's railroad diagrams (`diagrams/railroad`): the IR, ABNF, EBNF and
//! PEG grammars into `railroadDb`'s rules (`parser.rs`), drawn as
//! `railroadRenderer.ts` does.
mod paint;
mod parser;
pub(crate) mod sanitize;

use crate::diagrams::label::{self, LabelText};
use crate::output::dom::{Dom, NodeId, num};
use crate::output::svg_text::TextLabel;
use crate::text::fonts::{Font, FontBook};
use crate::text::inline::{Anchor, Baseline, LabelFont, Placed, append};
use anyhow::Result;
use paint::{BoxKind, Paints, Part};
use parser::Ast;
use serde_json::Value;

/// The grammar dialect (`railroad`, `railroadAbnf`, …).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Dialect {
    Ir,
    Abnf,
    Ebnf,
    Peg,
}

impl Dialect {
    /// The dialect of a diagram head: the `-beta` keyword or Mermaid 13's
    /// bare one (D946).
    pub(crate) fn of(head: &str) -> Option<Self> {
        Some(match head {
            "railroad-beta" | "railroad" => Dialect::Ir,
            "railroad-abnf-beta" | "railroad-abnf" => Dialect::Abnf,
            "railroad-ebnf-beta" | "railroad-ebnf" => Dialect::Ebnf,
            "railroad-peg-beta" | "railroad-peg" => Dialect::Peg,
            _ => return None,
        })
    }
    fn language(self) -> &'static str {
        match self {
            Dialect::Ir => "railroad",
            Dialect::Abnf => "railroadAbnf",
            Dialect::Ebnf => "railroadEbnf",
            Dialect::Peg => "railroadPeg",
        }
    }
}

/// An element of the drawing, moved into its group as the renderer's
/// `appendChild` calls do.
struct El {
    tag: &'static str,
    attrs: Vec<(&'static str, String)>,
    /// What the stylesheet painted it as.
    part: Option<Part>,
    text: Option<String>,
    /// A label laid out with its markup, drawn centred on a place.
    label: Option<(TextLabel, (f64, f64))>,
    children: Vec<El>,
}

impl El {
    fn new(tag: &'static str, attrs: Vec<(&'static str, String)>) -> Self {
        El {
            tag,
            attrs,
            part: None,
            text: None,
            label: None,
            children: vec![],
        }
    }
    fn painted(mut self, part: Part) -> Self {
        self.part = Some(part);
        self
    }
    fn write(self, dom: &mut Dom, parent: NodeId, paints: &Paints) -> Result<()> {
        let n = dom.append(parent, self.tag);
        for (k, v) in self.attrs {
            dom.attr(n, k, v);
        }
        if let Some(part) = self.part {
            paints.of(part).write(dom, n, None);
        }
        if let Some(t) = self.text {
            dom.text(n, &t);
        }
        if let Some((label, (x, y))) = &self.label {
            let at = Placed {
                x: *x,
                y: *y,
                anchor: Anchor::Middle,
                baseline: Baseline::Middle,
                color: Some(&paints.special_text),
                ..Default::default()
            };
            let g = append(dom, n, label, &at)?;
            crate::output::paint::label(dom, g, &Default::default());
        }
        for c in self.children {
            c.write(dom, n, paints)?;
        }
        Ok(())
    }
}

/// `buildRailroadStyleOptions()`'s layout values.
struct Opts {
    padding: f64,
    vsep: f64,
    hsep: f64,
    arc: f64,
    marker: f64,
}

/// `{width, height, up, down}`.
struct Dim {
    width: f64,
    height: f64,
    up: f64,
    down: f64,
}

struct Renderer<'a> {
    book: &'a FontBook<'a>,
    font: Font,
    family: String,
    size: f64,
    o: Opts,
}

/// `PathBuilder`.
#[derive(Default)]
struct Path(String);

impl Path {
    fn m(mut self, x: f64, y: f64) -> Self {
        self.0 += &format!("M {} {} ", num(x), num(y));
        self
    }
    fn l(mut self, x: f64, y: f64) -> Self {
        self.0 += &format!("L {} {} ", num(x), num(y));
        self
    }
    fn a(mut self, r: f64, sweep: bool, x: f64, y: f64) -> Self {
        self.0 += &format!("A {} {} 0 0 {} {} {} ", num(r), num(r), u8::from(sweep), num(x), num(y));
        self
    }
    fn el(self) -> El {
        El::new("path", vec![("class", "railroad-line".into()), ("d", self.0.trim().to_owned())]).painted(Part::Line)
    }
}

fn translate(mut el: El, x: f64, y: f64) -> El {
    el.attrs.push(("transform", format!("translate({}, {})", num(x), num(y))));
    el
}

impl Renderer<'_> {
    /// `measureText`: the text's `getBBox()` width and height.
    fn measure(&self, text: &str) -> Result<(f64, f64)> {
        let collapsed = crate::text::measure::svg_collapse(&[text.to_owned()])?;
        let line = collapsed.first().map(|(_, s)| s.as_str()).unwrap_or("");
        Ok(match crate::text::measure::svg_line_edges(self.book, self.font, line, 0.0)? {
            Some(e) => (e.width, e.bottom - e.top),
            None => (0.0, 0.0),
        })
    }

    /// A special, `? text ?`: as a token, or laid out with its markup.
    fn special(&self, text: &LabelText) -> Result<(El, Dim)> {
        let text = text.prefixed("? ").suffixed(" ?");
        let font = LabelFont::new(&self.family, self.size);
        let laid = if text.is_rich() {
            // Mermaid 13 draws no icons here.
            label::label(
                self.book,
                &crate::engine::IconPacks::new(Default::default()),
                font,
                &text,
                Default::default(),
            )?
        } else {
            None
        };
        let Some(laid) = laid else {
            return self.boxed(BoxKind::Special, &text);
        };
        let (w, h) = (laid.width + self.o.padding * 2.0, laid.height + self.o.padding * 2.0);
        let mut g = El::new("g", vec![("class", "railroad-special".to_owned())]);
        let rect = vec![("x", "0".into()), ("y", "0".into()), ("width", num(w)), ("height", num(h))];
        g.children.push(El::new("rect", rect).painted(Part::Rect(BoxKind::Special)));
        let mut label = El::new("g", vec![]);
        label.label = Some((laid, (w / 2.0, h / 2.0)));
        g.children.push(label);
        Ok((
            g,
            Dim {
                width: w,
                height: h,
                up: h / 2.0,
                down: h / 2.0,
            },
        ))
    }

    fn boxed(&self, kind: BoxKind, text: &str) -> Result<(El, Dim)> {
        let (class, rounded) = match kind {
            BoxKind::Terminal => ("railroad-terminal", true),
            BoxKind::NonTerminal => ("railroad-nonterminal", false),
            BoxKind::Special => ("railroad-special", false),
        };
        let (tw, th) = self.measure(text)?;
        let (w, h) = (tw + self.o.padding * 2.0, th + self.o.padding * 2.0);
        let mut g = El::new("g", vec![("class", class.to_owned())]);
        let mut rect = vec![("x", "0".into()), ("y", "0".into()), ("width", num(w)), ("height", num(h))];
        if rounded {
            rect.push(("rx", "10".into()));
            rect.push(("ry", "10".into()));
        }
        g.children.push(El::new("rect", rect).painted(Part::Rect(kind)));
        let mut t = El::new("text", vec![("x", num(w / 2.0)), ("y", num(h / 2.0))]).painted(Part::Text(kind));
        t.text = Some(text.to_owned());
        g.children.push(t);
        Ok((
            g,
            Dim {
                width: w,
                height: h,
                up: h / 2.0,
                down: h / 2.0,
            },
        ))
    }

    fn expr(&self, node: &Ast) -> Result<(El, Dim)> {
        match node {
            Ast::Terminal(v) => self.boxed(BoxKind::Terminal, v),
            Ast::NonTerminal(n) => self.boxed(BoxKind::NonTerminal, n),
            Ast::Special(t) => self.special(t),
            Ast::Sequence(items) => self.sequence(items),
            Ast::Choice(items) => self.choice(items),
            Ast::Optional(e) => self.optional(e),
            Ast::Repetition { element, min, .. } => self.repetition(element, *min),
        }
    }

    fn sequence(&self, items: &[Ast]) -> Result<(El, Dim)> {
        let rendered = items.iter().map(|e| self.expr(e)).collect::<Result<Vec<_>>>()?;
        let (mut total, mut up, mut down) = (0.0_f64, 0.0_f64, 0.0_f64);
        for (_, d) in &rendered {
            total += d.width;
            up = up.max(d.up);
            down = down.max(d.down);
        }
        total += (rendered.len() as f64 - 1.0) * self.o.hsep;
        let mut g = El::new("g", vec![("class", "railroad-sequence".into())]);
        let mut x = 0.0;
        let n = rendered.len();
        for (i, (el, d)) in rendered.into_iter().enumerate() {
            g.children.push(translate(el, x, up - d.up));
            if i + 1 < n {
                let x1 = x + d.width;
                g.children.push(Path::default().m(x1, up).l(x1 + self.o.hsep, up).el());
            }
            x += d.width + self.o.hsep;
        }
        Ok((
            g,
            Dim {
                width: total,
                height: up + down,
                up,
                down,
            },
        ))
    }

    fn choice(&self, items: &[Ast]) -> Result<(El, Dim)> {
        let rendered = items.iter().map(|e| self.expr(e)).collect::<Result<Vec<_>>>()?;
        let (mut max_w, mut total_h) = (0.0_f64, 0.0_f64);
        for (_, d) in &rendered {
            max_w = max_w.max(d.width);
            total_h += d.height;
        }
        total_h += (rendered.len() as f64 - 1.0) * self.o.vsep;
        let r = self.o.arc;
        let total_w = max_w + r * 4.0;
        let mut g = El::new("g", vec![("class", "railroad-choice".into())]);
        let mut y = 0.0;
        let cy = total_h / 2.0;
        for (el, d) in rendered {
            let ey = y;
            let ecy = ey + d.up;
            let ex = r * 2.0 + (max_w - d.width) / 2.0;
            g.children.push(translate(el, ex, ey));
            let below = ecy > cy;
            let left = if ecy == cy {
                Path::default().m(0.0, cy).l(ex, ecy)
            } else {
                Path::default()
                    .m(0.0, cy)
                    .a(r, below, r, cy + if below { r } else { -r })
                    .l(r, ecy - if below { r } else { -r })
                    .a(r, !below, r * 2.0, ecy)
                    .l(ex, ecy)
            };
            g.children.push(left.el());
            let start = ex + d.width;
            let lane = total_w - r * 2.0;
            let right = if ecy == cy {
                Path::default().m(start, ecy).l(total_w, cy)
            } else {
                Path::default()
                    .m(start, ecy)
                    .l(lane, ecy)
                    .a(r, !below, total_w - r, ecy + if below { -r } else { r })
                    .l(total_w - r, cy + if below { r } else { -r })
                    .a(r, below, total_w, cy)
            };
            g.children.push(right.el());
            y += d.height + self.o.vsep;
        }
        Ok((
            g,
            Dim {
                width: total_w,
                height: total_h,
                up: cy,
                down: total_h - cy,
            },
        ))
    }

    /// The `*`/optional bypass above the element.
    fn bypass(&self, total_w: f64, cy: f64) -> El {
        let r = self.o.arc;
        Path::default()
            .m(0.0, cy)
            .a(r, false, r, cy - r)
            .l(r, r)
            .a(r, true, r * 2.0, 0.0)
            .l(total_w - r * 2.0, 0.0)
            .a(r, true, total_w - r, r)
            .l(total_w - r, cy - r)
            .a(r, false, total_w, cy)
            .el()
    }

    fn optional(&self, e: &Ast) -> Result<(El, Dim)> {
        let (inner, d) = self.expr(e)?;
        let r = self.o.arc;
        let total_w = d.width + r * 4.0;
        let total_h = d.height + r * 2.0;
        let mut g = El::new("g", vec![("class", "railroad-optional".into())]);
        let (ex, ey) = (r * 2.0, r * 2.0);
        g.children.push(translate(inner, ex, ey));
        let cy = ey + d.up;
        g.children.push(Path::default().m(0.0, cy).l(r * 2.0, cy).el());
        g.children.push(Path::default().m(ex + d.width, cy).l(total_w, cy).el());
        g.children.push(self.bypass(total_w, cy));
        Ok((
            g,
            Dim {
                width: total_w,
                height: total_h,
                up: cy,
                down: total_h - cy,
            },
        ))
    }

    fn repetition(&self, e: &Ast, min: f64) -> Result<(El, Dim)> {
        let (inner, d) = self.expr(e)?;
        let r = self.o.arc;
        let total_w = d.width + r * 4.0;
        let bypass = min == 0.0;
        let total_h = d.height + r * 2.0 + if bypass { r * 2.0 } else { 0.0 };
        let mut g = El::new("g", vec![("class", "railroad-repetition".into())]);
        let ex = r * 2.0;
        let ey = if bypass { r * 2.0 } else { 0.0 };
        g.children.push(translate(inner, ex, ey));
        let cy = ey + d.up;
        g.children.push(Path::default().m(0.0, cy).l(r * 2.0, cy).el());
        let end = ex + d.width;
        g.children.push(Path::default().m(end, cy).l(total_w, cy).el());
        let loop_y = ey + d.height + r;
        g.children.push(
            Path::default()
                .m(end, cy)
                .a(r, true, end + r, cy + r)
                .l(end + r, loop_y)
                .a(r, true, end, loop_y + r)
                .l(r * 2.0, loop_y + r)
                .a(r, true, r, loop_y)
                .l(r, cy + r)
                .a(r, true, r * 2.0, cy)
                .el(),
        );
        if bypass {
            g.children.push(self.bypass(total_w, cy));
        }
        Ok((
            g,
            Dim {
                width: total_w,
                height: total_h,
                up: cy,
                down: total_h - cy,
            },
        ))
    }

    /// `renderRule`: the group and `{height, width}`.
    fn rule(&self, name: &str, def: &Ast, y: f64) -> Result<(El, f64, f64)> {
        let mut g = El::new(
            "g",
            vec![("class", "railroad-rule".into()), ("transform", format!("translate(0, {})", num(y)))],
        );
        let rule_name = format!("{name} =");
        let name_w = self.measure(&rule_name)?.0 + 20.0;
        let def_x = name_w + 20.0;
        let (el, d) = self.expr(def)?;
        let base = d.up.max(20.0);
        let def_y = base - d.up;
        let mut def_g = El::new("g", vec![("transform", format!("translate({}, {})", num(def_x), num(def_y)))]);
        def_g.children.push(el);
        g.children.push(def_g);
        let mut name_g = El::new("g", vec![("class", "railroad-rule-name-group".into())]);
        let mut t = El::new("text", vec![("class", "railroad-rule-name".into()), ("x", "0".into()), ("y", num(base))]).painted(Part::RuleName);
        t.text = Some(rule_name);
        name_g.children.push(t);
        g.children.push(name_g);
        let m = self.o.marker;
        for (class, cx) in [("railroad-start", name_w), ("railroad-end", def_x + d.width + 10.0)] {
            let mut mg = El::new("g", vec![("class", class.into())]);
            mg.children
                .push(El::new("circle", vec![("cx", num(cx)), ("cy", num(base)), ("r", num(m))]).painted(Part::Marker));
            g.children.push(mg);
        }
        g.children.push(Path::default().m(name_w + m, base).l(def_x, base).el());
        g.children
            .push(Path::default().m(def_x + d.width, base).l(def_x + d.width + 10.0 - m, base).el());
        let height = 40.0_f64.max(def_y + d.height + self.o.padding * 2.0);
        Ok((g, height, def_x + d.width + 10.0 + m))
    }
}

pub(crate) fn render(
    source: &str,
    id: &str,
    dialect: Dialect,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let lang = dialect.language();
    // The renderer draws no title.
    let db = parser::parse_db_with(&*config.code_for(source)?, dialect, cfg)?;
    let common = db.common;
    let rules: Vec<(String, Ast)> = db.rules.into_iter().map(|r| (r.name, r.definition)).collect();

    // `buildRailroadStyleOptions`.
    let tv = &cfg["themeVariables"];
    let rc = &cfg["railroad"];
    use sanitize::{font_family, number, theme_font_size};
    let theme_family = font_family(tv.get("fontFamily"), "monospace");
    let theme_size = theme_font_size(tv.get("fontSize")).unwrap_or(14.0);
    let family = font_family(rc.get("fontFamily"), &theme_family);
    let size = number(rc.get("fontSize"), theme_size);
    let o = Opts {
        padding: number(rc.get("padding"), 10.0),
        vsep: number(rc.get("verticalSeparation"), 8.0),
        hsep: number(rc.get("horizontalSeparation"), 10.0),
        arc: number(rc.get("arcRadius"), 10.0),
        marker: number(rc.get("markerRadius"), 5.0),
    };
    let use_max_width = match rc.get("useMaxWidth") {
        None | Some(Value::Null) => true,
        Some(v) => crate::config::js::truthy(v),
    };
    let book = fonts.book()?;
    let font = book.font_or_standard(&family, 400, false, size)?;

    let theme = paint::Theme::of(cfg)?;
    let paints = theme.paints();
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let svg = Dom::ROOT;
    let (width, height) = if rules.is_empty() {
        (200.0, 100.0)
    } else {
        let r = Renderer { book, font, family, size, o };
        let mut y = r.o.padding;
        let mut max_w = 0.0_f64;
        for (name, def) in &rules {
            let (el, h, w) = r.rule(name, def, y)?;
            el.write(&mut dom, svg, &paints)?;
            y += h + r.o.vsep;
            max_w = max_w.max(w);
        }
        (max_w + r.o.padding * 2.0, y + r.o.padding)
    };
    crate::diagrams::document::configure_size(&mut dom, svg, use_max_width, width, height);
    dom.attr(svg, "viewBox", format!("0 0 {} {}", num(width), num(height)));

    crate::diagrams::document::mermaid13_root(
        &mut dom,
        svg,
        cfg,
        (id, "mermaid mermaid-railroad railroad-diagram", lang),
        &common.acc_title,
        &common.acc_description,
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(svg, true))
}
