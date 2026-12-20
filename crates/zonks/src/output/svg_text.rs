//! Labels as SVG text: the label layout the measurement produced (lines of
//! styled runs at their baselines inside the label's box) built on the SVG
//! tree as `<text>`/`<tspan>`. Every family draws its HTML-layout labels
//! through [`append_label`]; nothing re-reads the finished SVG.
//!
//! Colours follow the stylesheet as the HTML label's did: the text is
//! filled with `currentColor` (a presentation attribute, so stylesheet
//! rules on `text` still win), carries the classes Mermaid gives the
//! label's `span`, and inherits `color` from the label groups. The font is
//! written inline: the text is drawn with the font it was measured with.
use crate::output::dom::{Dom, NodeId};
use crate::svg::common::number as n;
use anyhow::{Result, ensure};
use std::fmt::Write;

/// Paint-only properties of a run (or a paragraph): they never change the
/// measured layout.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Paint {
    /// An inline `color` (CSS text).
    pub(crate) color: Option<String>,
    /// An inline `background`/`background-color` (CSS text).
    pub(crate) background: Option<String>,
    pub(crate) underline: bool,
    pub(crate) strike: bool,
    /// A `title` (its tooltip), as the run's SVG `<title>`.
    pub(crate) title: Option<String>,
    /// The link (`<a href>`) the run is in.
    pub(crate) link: Option<Link>,
    /// The image or icon the run draws (such a run holds one object
    /// character).
    pub(crate) image: Option<Image>,
}

/// A link around label runs: its sanitized target
/// (`text::sanitize::checked_plain_link`, plain text) and the window it
/// opens in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Link {
    pub(crate) href: String,
    pub(crate) target: Option<String>,
}

/// An image or icon in a label: what it draws and its box, whose bottom
/// lies `drop` below the line's baseline.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Image {
    pub(crate) source: ImageSource,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) drop: f64,
}

/// What an [`Image`] draws.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ImageSource {
    /// An `<img>`: its sanitized source (plain text) and alternative text.
    Link { href: String, alt: Option<String> },
    /// An `<img>` without a source (none, or one zonks' sanitizer removes:
    /// refused links and `data:` URIs other than raster images): its box
    /// stays empty.
    Missing,
    /// A registered icon (`fa:fa-user`), drawn as Mermaid's inlined
    /// `svg.label-icon` with its paths in `currentColor`.
    Icon(crate::icons::label::LabelIcon),
    /// A formula beside text in a math label: its marks, from its box's
    /// top left.
    Formula(Vec<Mark>),
}

impl Paint {
    /// `self` with `inner`'s properties applied over it (an element inside
    /// an element: colours and backgrounds override, decorations add up).
    /// A background reaches the runs of descendant elements, so a
    /// highlighted span stays highlighted across its bold or italic parts.
    pub(crate) fn nested(&self, inner: &Paint) -> Paint {
        Paint {
            color: inner.color.clone().or_else(|| self.color.clone()),
            background: inner.background.clone().or_else(|| self.background.clone()),
            underline: self.underline || inner.underline,
            strike: self.strike || inner.strike,
            title: inner.title.clone().or_else(|| self.title.clone()),
            link: inner.link.clone().or_else(|| self.link.clone()),
            image: inner.image.clone().or_else(|| self.image.clone()),
        }
    }
}

/// A line's alignment in the label box (`text-align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Align {
    Start,
    #[default]
    Center,
    End,
    /// Centred, but a line wider than the box starts at its start edge, as
    /// CSS aligns an overflowing line box in a block (not in a flex item's
    /// centring, which [`Align::Center`] keeps).
    CenterOrStart,
}

/// A text run: one font and one paint.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextRun {
    pub(crate) text: String,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    /// `code`'s generic family, else the label's.
    pub(crate) mono: bool,
    pub(crate) paint: Paint,
    /// Its start and advance within the line (for backgrounds).
    pub(crate) x: f64,
    pub(crate) width: f64,
    /// Its own font size (superscripts and subscripts), else the label's.
    pub(crate) size: Option<f64>,
    /// How far its baseline lies above the line's.
    pub(crate) rise: f64,
}

/// A laid-out line: its baseline from the box top and its width.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextLine {
    pub(crate) baseline: f64,
    pub(crate) width: f64,
    pub(crate) runs: Vec<TextRun>,
}

/// A positioned drawing in a label (a laid-out formula's glyphs and rules).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mark {
    /// Glyphs of one face with their baseline start at (`x`, `y`),
    /// stretched horizontally and vertically by `scale` around that point
    /// ((1, 1): not stretched).
    Glyphs {
        x: f64,
        y: f64,
        scale: (f64, f64),
        family: String,
        weight: u16,
        italic: bool,
        size: f64,
        text: String,
        /// Its own colour (`mathcolor`), else the text's.
        color: Option<String>,
    },
    /// A filled rectangle (fraction bars, radical overbars, backgrounds).
    Rule {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        color: Option<String>,
    },
}

impl Mark {
    /// The mark moved by (`dx`, `dy`).
    pub(crate) fn translated(&self, dx: f64, dy: f64) -> Mark {
        let mut out = self.clone();
        match &mut out {
            Mark::Glyphs { x, y, .. } | Mark::Rule { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
        }
        out
    }

    /// Its colour, set where it has none.
    pub(crate) fn colour_unset(&mut self, value: &str) {
        match self {
            Mark::Glyphs { color, .. } | Mark::Rule { color, .. } => {
                color.get_or_insert_with(|| value.to_owned());
            }
        }
    }
}

/// A block background (a paragraph's): the box's full width.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BlockFill {
    pub(crate) y: f64,
    pub(crate) height: f64,
    pub(crate) color: String,
}

/// A label laid out as text lines in its measured box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextLabel {
    /// The CSS font family list the label was measured with.
    pub(crate) family: String,
    pub(crate) size: f64,
    /// The label's own weight and style (runs differ where they say so).
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    /// The measured box.
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// The regular face's ascent and descent (inline backgrounds).
    pub(crate) ascent: f64,
    pub(crate) descent: f64,
    pub(crate) align: Align,
    /// The lines' box inset on both sides (an icon label's paragraph
    /// padding), which start and end aligned lines keep off the box edge.
    pub(crate) inset: f64,
    pub(crate) lines: Vec<TextLine>,
    pub(crate) fills: Vec<BlockFill>,
    /// Positioned glyphs and rules (a math label's), from the box's top
    /// left.
    pub(crate) marks: Vec<Mark>,
}

impl TextLabel {
    /// An empty label (no lines, a zero box).
    pub(crate) fn empty() -> Self {
        TextLabel {
            family: String::new(),
            size: 0.0,
            weight: 400,
            italic: false,
            width: 0.0,
            height: 0.0,
            ascent: 0.0,
            descent: 0.0,
            align: Align::Center,
            inset: 0.0,
            lines: vec![],
            fills: vec![],
            marks: vec![],
        }
    }
}

/// How a label is drawn besides its layout.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Look<'a> {
    /// The classes Mermaid gives the label's `span` (`nodeLabel`,
    /// `edgeLabel`, ...).
    pub(crate) class: &'a str,
    /// The label's inline styles (the `span`'s: `color` colours the text,
    /// `background` the box, `opacity` both; other properties paint SVG
    /// shapes, not HTML text).
    pub(crate) style: &'a str,
    /// The label's background boxes (`createText`'s `addBackground`).
    pub(crate) background: Background,
}

/// The background boxes under a label, at its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Background {
    #[default]
    None,
    /// Mermaid's SVG-label `rect.background`, filled by the stylesheet's
    /// `.label rect` rules.
    Rect,
    /// Mermaid's HTML boxes: the `div.labelBkg` and, when the text is
    /// wrapped in one (`paragraph`), the `<p>` over it (the same box), as
    /// `rect.labelBkg` and `rect.labelP`, filled by the rules our stylesheet
    /// adds for them (`families::native`).
    Html { paragraph: bool },
}

/// The paint declarations of a label's inline styles.
#[derive(Default)]
struct LabelStyle {
    color: Option<String>,
    background: Option<String>,
    opacity: Option<String>,
}

fn label_style(style: &str) -> Result<LabelStyle> {
    let mut out = LabelStyle::default();
    let mut important = [false; 3];
    let declarations = crate::text::style_attribute::declarations(style).map_err(anyhow::Error::msg)?;
    for d in declarations {
        let slot = match d.name.as_str() {
            "color" => 0,
            "background" | "background-color" => 1,
            "opacity" => 2,
            // Strokes and the rest paint SVG shapes, not HTML text.
            _ => continue,
        };
        if d.source.is_empty() || (important[slot] && !d.important) {
            continue;
        }
        let value = if slot == 2 {
            Some(css_number(&d.source)?)
        } else {
            css_paint(&d.name, &d.source)?
        };
        if value.is_none() {
            continue;
        }
        important[slot] |= d.important;
        match slot {
            0 => out.color = value,
            1 => out.background = value,
            _ => out.opacity = value,
        }
    }
    Ok(out)
}

/// The value of a label's `color`, `background-color` or `background`
/// declaration: a [`css_color`], or `None` for `none` where it is not a
/// colour (`color`, `background-color`): browsers drop that invalid
/// declaration, so the text keeps its inherited colour and the box gets no
/// background. `background: none` is valid and kept.
///
/// A value a comma split cut ([`crate::theme::classes::split_value`]:
/// class styles in state, class and block diagrams) is dropped as well,
/// with an `unsupported-style` warning.
pub(crate) fn css_paint(property: &str, value: &str) -> Result<Option<String>> {
    let value = value.trim();
    if crate::theme::classes::split_value(value) {
        crate::engine::warn(
            crate::engine::WarningKind::UnsupportedStyle,
            format!(
                "the label {property} `{value}` is invalid (a parenthesis stays open or spans a `;`, as after a split at commas); dropped as browsers do"
            ),
        );
        return Ok(None);
    }
    if value.eq_ignore_ascii_case("none") {
        return Ok((property == "background").then(|| value.to_owned()));
    }
    css_color(value).map(Some)
}

/// A CSS colour from a label's styles, at most 64 bytes, as
/// [`zonks_html::style_attribute::is_colour`] reads it. Anything else
/// (other keywords, other functions, `var()`, `url()`) fails explicitly.
pub(crate) fn css_color(value: &str) -> Result<String> {
    // CSS whitespace only: browsers drop a value behind U+00A0.
    let value = value.trim_matches([' ', '\t', '\n', '\r']);
    ensure!(
        value.len() <= 64 && zonks_html::style_attribute::is_colour(value),
        "the label colour {value:?} is not implemented"
    );
    Ok(value.to_owned())
}

/// A plain CSS number or percentage from a label's styles (`opacity`).
pub(crate) fn css_number(value: &str) -> Result<String> {
    let value = value.trim();
    ensure!(value.len() <= 32 && plain_number(value), "the label value {value:?} is not implemented");
    Ok(value.to_owned())
}

/// A number with an optional sign, decimals and a trailing `%`.
fn plain_number(s: &str) -> bool {
    let s = s.strip_suffix('%').unwrap_or(s);
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    let mut parts = s.splitn(2, '.');
    let int = parts.next().unwrap_or("");
    let frac = parts.next();
    (!int.is_empty() || frac.is_some_and(|f| !f.is_empty()))
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.is_none_or(|f| f.chars().all(|c| c.is_ascii_digit()))
}

/// Whether `run` is a run of tabs: placed and measured, but not drawn.
fn is_tab_run(run: &TextRun) -> bool {
    !run.text.is_empty() && run.text.chars().all(|c| c == '\t')
}

/// A line's start in `label`'s box.
fn line_x(label: &TextLabel, line: f64) -> f64 {
    match label.align {
        Align::Start => label.inset,
        Align::Center => (label.width - line) / 2.0,
        Align::CenterOrStart => ((label.width - line) / 2.0).max(0.0),
        Align::End => label.width - label.inset - line,
    }
}

/// Appends `label` with its box at the origin to `parent`: the backgrounds,
/// then one `<text>` with a `<tspan>` per line at its start and baseline and
/// inner ones per run whose font or paint differs from the label's.
pub(crate) fn append_label(w: &mut Dom, parent: NodeId, label: &TextLabel, look: &Look) -> Result<()> {
    let style = label_style(look.style)?;
    let opacity = style.opacity.as_ref().map(|o| format!(" opacity: {o};")).unwrap_or_default();
    let boxes: &[&str] = match look.background {
        Background::None => &[],
        Background::Rect => &["background"],
        Background::Html { paragraph: false } => &["labelBkg"],
        Background::Html { paragraph: true } => &["labelBkg", "labelP"],
    };
    for class in boxes {
        w.append_with(
            parent,
            "rect",
            &[
                ("class", class),
                ("x", "0"),
                ("y", "0"),
                ("width", &n(label.width)),
                ("height", &n(label.height)),
                ("fill", "none"),
                ("style", "stroke: none;"),
            ],
        );
    }
    let rect = |w: &mut Dom, x: f64, y: f64, width: f64, height: f64, fill: &str| {
        // Inline: the stylesheet's rect rules (`.node rect`) must not
        // restyle a text background.
        w.append_with(
            parent,
            "rect",
            &[
                ("x", &n(x)),
                ("y", &n(y)),
                ("width", &n(width)),
                ("height", &n(height)),
                ("style", &format!("fill: {fill}; stroke: none;{opacity}")),
            ],
        );
    };
    if let Some(fill) = &style.background {
        rect(w, 0.0, 0.0, label.width, label.height, fill);
    }
    for fill in &label.fills {
        rect(w, 0.0, fill.y, label.width, fill.height, &fill.color);
    }
    for line in &label.lines {
        let x = line_x(label, line.width);
        for run in &line.runs {
            if let Some(fill) = &run.paint.background {
                let (top, height) = match &run.paint.image {
                    Some(image) => (line.baseline + image.drop - image.height, image.height),
                    None => (line.baseline - label.ascent, label.ascent + label.descent),
                };
                rect(w, x + run.x, top, run.width, height, fill);
            }
        }
    }
    for line in &label.lines {
        let x = line_x(label, line.width);
        for run in &line.runs {
            if let Some(image) = &run.paint.image {
                let color = run.paint.color.as_ref().or(style.color.as_ref());
                append_image(w, parent, image, &run.paint, x + run.x, line.baseline, color, &opacity)?;
            }
        }
    }
    append_marks(w, parent, &label.marks, style.color.as_ref(), &opacity);
    let text = |r: &TextRun| !r.text.is_empty() && r.paint.image.is_none() && !is_tab_run(r);
    if label.lines.iter().all(|l| !l.runs.iter().any(text)) {
        return Ok(());
    }
    let mut text_style = format!(
        "font-family: {}; font-size: {}px; font-weight: {}; font-style: {}; text-anchor: start; dominant-baseline: alphabetic;",
        label.family,
        n(label.size),
        label.weight,
        if label.italic { "italic" } else { "normal" }
    );
    if let Some(color) = &style.color {
        write!(text_style, " fill: {color};")?;
    }
    text_style.push_str(&opacity);
    let class = look.class.split_ascii_whitespace().collect::<Vec<_>>();
    let text_element = w.append(parent, "text");
    if !class.is_empty() {
        w.attr(text_element, "class", class.join(" "));
    }
    w.attrs(
        text_element,
        &[
            ("fill", "currentColor"),
            ("stroke", "none"),
            ("xml:space", "preserve"),
            ("style", &text_style),
        ],
    );
    for line in &label.lines {
        if !line.runs.iter().any(text) {
            continue;
        }
        let start = line_x(label, line.width);
        let row = w.append_with(text_element, "tspan", &[("x", &n(start)), ("y", &n(line.baseline))]);
        // The baseline shift in effect (`dy` moves every later glyph).
        let mut risen = 0.0;
        // The link open around the runs (the element the runs go into),
        // and whether the pen must be placed (after an image, which the
        // text does not advance over).
        let mut open: Option<(&Link, NodeId)> = None;
        let mut place = false;
        for run in &line.runs {
            // An image, or tabs (`white-space: break-spaces`; SVG would
            // draw a tab as a space): the text does not advance over it.
            if run.paint.image.is_some() || is_tab_run(run) {
                place = true;
                continue;
            }
            if run.text.is_empty() {
                continue;
            }
            if open.map(|(link, _)| link) != run.paint.link.as_ref() {
                open = run.paint.link.as_ref().map(|link| (link, append_link(w, row, link)));
            }
            let into = open.map_or(row, |(_, a)| a);
            let x = std::mem::take(&mut place).then(|| n(start + run.x));
            let mut css = String::new();
            if let Some(size) = run.size {
                write!(css, "font-size: {}px; ", n(size))?;
            }
            if run.weight != label.weight {
                write!(css, "font-weight: {}; ", run.weight)?;
            }
            if run.italic != label.italic {
                css.push_str(if run.italic { "font-style: italic; " } else { "font-style: normal; " });
            }
            if run.mono {
                css.push_str("font-family: monospace; ");
            }
            if let Some(color) = &run.paint.color {
                write!(css, "fill: {color}; ")?;
            }
            match (run.paint.underline, run.paint.strike) {
                (true, true) => css.push_str("text-decoration: underline line-through; "),
                (true, false) => css.push_str("text-decoration: underline; "),
                (false, true) => css.push_str("text-decoration: line-through; "),
                (false, false) => {}
            }
            let dy = (run.rise != risen).then(|| n(risen - run.rise));
            risen = run.rise;
            let title = run.paint.title.as_ref();
            if css.is_empty() && title.is_none() && dy.is_none() && x.is_none() {
                w.append_text(into, &run.text);
                continue;
            }
            let tspan = w.append(into, "tspan");
            if let Some(x) = &x {
                w.attr(tspan, "x", x);
            }
            if let Some(dy) = &dy {
                w.attr(tspan, "dy", dy);
            }
            if !css.is_empty() {
                w.attr(tspan, "style", css.trim_end());
            }
            if let Some(title) = title {
                let t = w.append(tspan, "title");
                w.append_text(t, title);
            }
            w.append_text(tspan, &run.text);
        }
    }
    Ok(())
}

/// A [`Fragment`] holding [`append_label`]'s output.
#[cfg(test)]
pub(crate) fn label_fragment(label: &TextLabel, look: &Look) -> Result<crate::output::dom::Fragment> {
    let mut fragment = crate::output::dom::Fragment::new();
    append_label(&mut fragment, crate::output::dom::Fragment::ROOT, label, look)?;
    Ok(fragment)
}

/// A label's marks: the rules filled and the glyphs drawn with the text's
/// colour, each glyph run as a `<text>` in its own face.
fn append_marks(w: &mut Dom, parent: NodeId, marks: &[Mark], text_color: Option<&String>, opacity: &str) {
    let fill = |own: &Option<String>| own.as_ref().or(text_color).map(|c| format!(" fill: {c};")).unwrap_or_default();
    for mark in marks {
        match mark {
            Mark::Rule { x, y, width, height, color } => {
                w.append_with(
                    parent,
                    "rect",
                    &[
                        ("x", &n(*x)),
                        ("y", &n(*y)),
                        ("width", &n(*width)),
                        ("height", &n(*height)),
                        // Inline: the stylesheet's rect rules (`.node
                        // rect`) must not restyle a rule.
                        (
                            "style",
                            &format!(
                                "fill: {}; stroke: none;{opacity}",
                                color.as_ref().or(text_color).map_or("currentColor", String::as_str)
                            ),
                        ),
                    ],
                );
            }
            Mark::Glyphs {
                x,
                y,
                scale,
                family,
                weight,
                italic,
                size,
                text,
                color,
            } => {
                let glyphs = w.append(parent, "text");
                if *scale == (1.0, 1.0) {
                    w.attrs(glyphs, &[("x", &n(*x)), ("y", &n(*y))]);
                } else {
                    w.attr(
                        glyphs,
                        "transform",
                        format!("translate({}, {}) scale({}, {})", n(*x), n(*y), n(scale.0), n(scale.1)),
                    );
                }
                w.attrs(
                    glyphs,
                    &[
                        ("fill", "currentColor"),
                        ("stroke", "none"),
                        ("xml:space", "preserve"),
                        (
                            "style",
                            &format!(
                                "font-family: {}; font-size: {}px; font-weight: {weight}; font-style: {}; text-anchor: start; dominant-baseline: alphabetic;{}{opacity}",
                                css_family(family),
                                n(*size),
                                if *italic { "italic" } else { "normal" },
                                fill(color)
                            ),
                        ),
                    ],
                );
                w.append_text(glyphs, text);
            }
        }
    }
}

/// A family name as a CSS string.
fn css_family(name: &str) -> String {
    format!("\"{}\"", name.replace(['\\', '"'], ""))
}

/// A link around label content appended to `parent` (`xlink:href`, the
/// sanitized target written without decoding it again).
fn append_link(w: &mut Dom, parent: NodeId, link: &Link) -> NodeId {
    let a = w.append(parent, "a");
    w.attr(a, "xlink:href", link.href.as_str());
    if let Some(target) = &link.target {
        w.attr(a, "target", target);
    }
    a
}

/// An image or icon of a label line at `x` with its bottom `drop` below
/// `baseline`, inside its link: an image stretched to its box (an `<img>`
/// with both sizes), an icon as a nested `<svg>` (its `viewBox` fitted and
/// centred, `overflow: visible` as `.label-icon` sets) in the text's
/// colour, a formula as its marks (no link: math labels have none).
#[expect(clippy::too_many_arguments)]
fn append_image(
    w: &mut Dom,
    parent: NodeId,
    image: &Image,
    paint: &Paint,
    x: f64,
    baseline: f64,
    color: Option<&String>,
    opacity: &str,
) -> Result<()> {
    // Before the link: a missing image writes no `<a>`, title or alt.
    if image.source == ImageSource::Missing {
        return Ok(());
    }
    if let ImageSource::Formula(marks) = &image.source {
        let top = baseline + image.drop - image.height;
        let marks: Vec<Mark> = marks.iter().map(|m| m.translated(x, top)).collect();
        append_marks(w, parent, &marks, color, opacity);
        return Ok(());
    }
    let parent = match &paint.link {
        Some(link) => append_link(w, parent, link),
        None => parent,
    };
    let (href, alt) = match &image.source {
        ImageSource::Missing | ImageSource::Formula(_) => unreachable!("returned above"),
        ImageSource::Link { href, alt } => (href, alt),
        ImageSource::Icon(icon) => {
            icon.charge()?;
            // The glyph centred in its box (`text-align: center` in a
            // Font Awesome stylesheet's fixed width).
            let glyph = icon.glyph_em() * image.height;
            // The measured size inline: the stylesheet's `.label-icon {
            // height: 1em }` would size it by the nested viewport's font
            // size instead.
            let mut css = format!("width: {}px; height: {}px;", n(glyph), n(image.height));
            if let Some(color) = color {
                write!(css, " color: {color};")?;
            }
            css.push_str(opacity);
            let (left, top, vw, vh) = icon.view_box;
            let view_box = format!("{left} {top} {vw} {vh}");
            let svg = w.append_with(
                parent,
                "svg",
                &[
                    ("class", "label-icon"),
                    ("x", &n(x + (image.width - glyph) / 2.0)),
                    ("y", &n(baseline + image.drop - image.height)),
                    ("width", &n(glyph)),
                    ("height", &n(image.height)),
                    ("viewBox", &view_box),
                    ("overflow", "visible"),
                    ("style", &css),
                ],
            );
            if let Some(title) = &paint.title {
                let t = w.append(svg, "title");
                w.append_text(t, title);
            }
            w.append_fragment(svg, &icon.paths.nodes);
            return Ok(());
        }
    };
    let element = w.append(parent, "image");
    w.attr(element, "xlink:href", href.as_str());
    w.attrs(
        element,
        &[
            ("x", &n(x)),
            ("y", &n(baseline + image.drop - image.height)),
            ("width", &n(image.width)),
            ("height", &n(image.height)),
            ("preserveAspectRatio", "none"),
        ],
    );
    if let Some(alt) = alt {
        w.attr(element, "aria-label", alt);
    }
    if !opacity.is_empty() {
        w.attr(element, "style", opacity.trim_start());
    }
    if let Some(title) = paint.title.as_ref().or(alt.as_ref()) {
        let t = w.append(element, "title");
        w.append_text(t, title);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
