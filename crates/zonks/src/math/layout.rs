//! Native MathML geometry, over the parsed DOM and fonts.
use crate::output::svg_text::Mark;
use crate::{
    math::labels as math_labels,
    math::metrics::{MathFonts, Token},
};
use anyhow::{Context, Result, ensure};
use formel::mathmlparser::Form;
mod operator {
    pub use formel::mathmlparser::{Flags, Form};
}
#[expect(dead_code)]
#[path = "../../assets/mathml-core/operator_dict.rs"]
mod dictionary;
use crate::text::html_tree::{ElementRef, Tree};
use dictionary::DICTIONARY;

/// Characters with an inline intrinsic stretch axis (MathML Core, Figure 28: the sorted list of operators with inline
/// stretch axis); every other character stretches along the block axis.
#[rustfmt::skip]
const INLINE_AXIS: [char; 246] = [
    '\u{3D}', '\u{5E}', '\u{5F}', '\u{7E}', '\u{AF}', '\u{2C6}', '\u{2C7}', '\u{2C9}', '\u{2CD}', '\u{2DC}', '\u{2F7}',
    '\u{302}', '\u{332}', '\u{203E}', '\u{20D0}', '\u{20D1}', '\u{20D6}', '\u{20D7}', '\u{20E1}', '\u{2190}',
    '\u{2192}', '\u{2194}', '\u{2198}', '\u{2199}', '\u{219A}', '\u{219B}', '\u{219C}', '\u{219D}', '\u{219E}',
    '\u{21A0}', '\u{21A2}', '\u{21A3}', '\u{21A4}', '\u{21A6}', '\u{21A9}', '\u{21AA}', '\u{21AB}', '\u{21AC}',
    '\u{21AD}', '\u{21AE}', '\u{21B4}', '\u{21B9}', '\u{21BC}', '\u{21BD}', '\u{21C0}', '\u{21C1}', '\u{21C4}',
    '\u{21C6}', '\u{21C7}', '\u{21C9}', '\u{21CB}', '\u{21CC}', '\u{21CD}', '\u{21CE}', '\u{21CF}', '\u{21D0}',
    '\u{21D2}', '\u{21D4}', '\u{21DA}', '\u{21DB}', '\u{21DC}', '\u{21DD}', '\u{21E0}', '\u{21E2}', '\u{21E4}',
    '\u{21E5}', '\u{21E6}', '\u{21E8}', '\u{21F0}', '\u{21F4}', '\u{21F6}', '\u{21F7}', '\u{21F8}', '\u{21F9}',
    '\u{21FA}', '\u{21FB}', '\u{21FC}', '\u{21FD}', '\u{21FE}', '\u{21FF}', '\u{2322}', '\u{2323}', '\u{23B4}',
    '\u{23B5}', '\u{23DC}', '\u{23DD}', '\u{23DE}', '\u{23DF}', '\u{23E0}', '\u{23E1}', '\u{2500}', '\u{2794}',
    '\u{2799}', '\u{279B}', '\u{279C}', '\u{279D}', '\u{279E}', '\u{279F}', '\u{27A0}', '\u{27A1}', '\u{27A5}',
    '\u{27A6}', '\u{27A8}', '\u{27A9}', '\u{27AA}', '\u{27AB}', '\u{27AC}', '\u{27AD}', '\u{27AE}', '\u{27AF}',
    '\u{27B1}', '\u{27B3}', '\u{27B5}', '\u{27B8}', '\u{27BA}', '\u{27BB}', '\u{27BC}', '\u{27BD}', '\u{27BE}',
    '\u{27F4}', '\u{27F5}', '\u{27F6}', '\u{27F7}', '\u{27F8}', '\u{27F9}', '\u{27FA}', '\u{27FB}', '\u{27FC}',
    '\u{27FD}', '\u{27FE}', '\u{27FF}', '\u{2900}', '\u{2901}', '\u{2902}', '\u{2903}', '\u{2904}', '\u{2905}',
    '\u{2906}', '\u{2907}', '\u{290C}', '\u{290D}', '\u{290E}', '\u{290F}', '\u{2910}', '\u{2911}', '\u{2914}',
    '\u{2915}', '\u{2916}', '\u{2917}', '\u{2918}', '\u{2919}', '\u{291A}', '\u{291B}', '\u{291C}', '\u{291D}',
    '\u{291E}', '\u{291F}', '\u{2920}', '\u{2942}', '\u{2943}', '\u{2944}', '\u{2945}', '\u{2946}', '\u{2947}',
    '\u{2948}', '\u{294A}', '\u{294B}', '\u{294E}', '\u{2950}', '\u{2952}', '\u{2953}', '\u{2956}', '\u{2957}',
    '\u{295A}', '\u{295B}', '\u{295E}', '\u{295F}', '\u{2962}', '\u{2964}', '\u{2966}', '\u{2967}', '\u{2968}',
    '\u{2969}', '\u{296A}', '\u{296B}', '\u{296C}', '\u{296D}', '\u{2970}', '\u{2971}', '\u{2972}', '\u{2973}',
    '\u{2974}', '\u{2975}', '\u{297C}', '\u{297D}', '\u{2B04}', '\u{2B05}', '\u{2B0C}', '\u{2B30}', '\u{2B31}',
    '\u{2B32}', '\u{2B33}', '\u{2B34}', '\u{2B35}', '\u{2B36}', '\u{2B37}', '\u{2B38}', '\u{2B39}', '\u{2B3A}',
    '\u{2B3B}', '\u{2B3C}', '\u{2B3D}', '\u{2B3E}', '\u{2B40}', '\u{2B41}', '\u{2B42}', '\u{2B43}', '\u{2B44}',
    '\u{2B45}', '\u{2B46}', '\u{2B47}', '\u{2B48}', '\u{2B49}', '\u{2B4A}', '\u{2B4B}', '\u{2B4C}', '\u{2B60}',
    '\u{2B62}', '\u{2B64}', '\u{2B6A}', '\u{2B6C}', '\u{2B70}', '\u{2B72}', '\u{2B7A}', '\u{2B7C}', '\u{2B80}',
    '\u{2B82}', '\u{2B84}', '\u{2B86}', '\u{2B95}', '\u{FE35}', '\u{FE36}', '\u{FE37}', '\u{FE38}', '\u{1EEF0}',
    '\u{1EEF1}',
];

fn half(x: f64) -> f64 {
    x / 2.0
}

#[derive(Clone, Debug)]
struct Operator {
    left: f64,
    right: f64,
    large: bool,
    horizontal: bool,
    /// The horizontal ink extent (left and right edge) from the box's left
    /// edge, of an inline-axis operator; `None` without ink.
    ink: Option<(f64, f64)>,
}
impl Operator {
    /// The operator of a box placed `dx` to the right inside its parent.
    fn shifted(&self, dx: f64) -> Self {
        Self {
            ink: self.ink.map(|(left, right)| (left + dx, right + dx)),
            ..self.clone()
        }
    }
}
#[derive(Debug)]
struct Box {
    #[cfg(test)]
    tag: String,
    width: f64,
    ascent: f64,
    descent: f64,
    operator: Option<Operator>,
    /// Space-like (MathML Core): `mtext`, `mspace`, or a row-like element
    /// of space-like children only.
    space_like: bool,
    /// Its content may overflow it on purpose (`mpadded`: `\rlap`, an
    /// arrow's padded label), as in Chromium: the drawing does not widen
    /// to the right for it.
    overflows: bool,
    children: Vec<(f64, f64, Box)>,
    /// What draws the box itself (glyphs, rules), from its top left.
    marks: Vec<Mark>,
}
impl Box {
    fn new(_tag: &str, width: f64, ascent: f64, descent: f64) -> Self {
        Self {
            #[cfg(test)]
            tag: _tag.to_owned(),
            width,
            ascent,
            descent,
            operator: None,
            space_like: false,
            overflows: false,
            children: vec![],
            marks: vec![],
        }
    }
    fn height(&self) -> f64 {
        self.ascent + self.descent
    }
    /// The subtree without its marks (`mphantom`): every box keeps its place and size.
    fn hide(&mut self) {
        self.marks.clear();
        if let Some(op) = &mut self.operator {
            op.ink = None;
        }
        for (_, _, child) in &mut self.children {
            child.hide();
        }
    }
    /// `color` on every mark of the subtree without its own.
    fn colour(&mut self, color: &str) {
        for mark in &mut self.marks {
            mark.colour_unset(color);
        }
        for (_, _, child) in &mut self.children {
            child.colour(color);
        }
    }
}
#[derive(Clone, Copy)]
struct Style {
    size: f64,
    display: bool,
    /// The math depth (CSS `math-depth`, MathML `scriptlevel`): each level
    /// deeper scales the font by 0.71.
    level: i32,
}
impl Style {
    /// The style `by` levels deeper (shallower when negative), its font
    /// scaled by 0.71 a level (MathML Core, without a MATH table), compact.
    fn deeper(self, by: i32) -> Self {
        let mut size = self.size;
        for _ in 0..by.unsigned_abs().min(64) {
            size = if by > 0 { size * 0.71 } else { size / 0.71 };
        }
        Self {
            size,
            display: false,
            level: self.level.saturating_add(by),
        }
    }
}

/// A row of `children`. A row of one embellished operator and otherwise
/// space-like children (MathML Core: KaTeX's `CD` arrows,
/// `<mrow><mstyle>…</mstyle><mo>↓</mo><mstyle>…</mstyle></mrow>`) is an
/// embellished operator itself: its parent row spaces it, it does not.
fn row(tag: &str, children: Vec<Box>, force_spacing: bool) -> Box {
    let mut operators = children.iter().enumerate().filter(|(_, c)| !c.space_like);
    let embellished = match (operators.next(), operators.next()) {
        (Some((i, c)), None) => c.operator.clone().map(|op| (i, op)),
        _ => None,
    };
    let spacing = force_spacing || embellished.is_none();
    let mut out = Box::new(tag, 0.0, 0.0, 0.0);
    out.space_like = children.iter().all(|c| c.space_like);
    for child in &children {
        out.ascent = out.ascent.max(child.ascent);
        out.descent = out.descent.max(child.descent);
    }
    let mut core_x = 0.0;
    for (i, child) in children.into_iter().enumerate() {
        if spacing && let Some(op) = &child.operator {
            out.width += op.left;
        }
        let x = out.width;
        if embellished.as_ref().is_some_and(|(core, _)| *core == i) {
            core_x = x;
        }
        out.width += child.width;
        if spacing && let Some(op) = &child.operator {
            out.width += op.right;
        }
        out.children.push((x, out.ascent - child.ascent, child));
    }
    out.operator = embellished.map(|(_, op)| op.shifted(core_x));
    out
}
fn elements(el: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    el.child_elements().filter(|e| e.name() != "annotation").collect()
}

/// What an element's layout reads: its style and inherited operator form,
/// the fonts and its depth, and the font's x-height, rule thickness and
/// math axis at its size.
struct Env<'f, 'a> {
    style: Style,
    inherited_form: Form,
    fonts: &'f MathFonts<'a>,
    depth: usize,
    xh: f64,
    thickness: f64,
    axis: f64,
}

impl Env<'_, '_> {
    /// A child's layout, one level deeper.
    fn layout(&self, el: ElementRef<'_>, style: Style, form: Form) -> Result<Box> {
        layout(el, style, form, self.fonts, self.depth + 1)
    }
}

/// The box of `el` and its descendants.
fn layout(el: ElementRef<'_>, mut style: Style, inherited_form: Form, fonts: &MathFonts<'_>, depth: usize) -> Result<Box> {
    if depth > math_labels::MAX_MATHML_DEPTH {
        return Err(crate::diagnostics::input_limit("math layout", "math layout depth exceeds native bound"));
    }
    let tag = el.name();
    if let Some(display) = el.attr("displaystyle") {
        style.display = match display {
            "true" => true,
            "false" => false,
            _ => anyhow::bail!("unsupported math displaystyle"),
        };
    }
    ensure!(el.attr("mathsize").is_none(), "explicit math size needs its own adapter");
    // `scriptlevel` sets the math depth (`+n`/`-n` relative to the parent's); an invalid value is ignored.
    if let Some(value) = el.attr("scriptlevel").map(str::trim) {
        let relative = value.starts_with(['+', '-']);
        if let Ok(n) = value.strip_prefix('+').unwrap_or(value).parse::<i32>() {
            let display = style.display;
            style = style.deeper(if relative { n } else { n.saturating_sub(style.level) });
            style.display = display;
        }
    }
    // The attributes map to CSS `color` and `background-color`.
    let colour = |attr: &str, property: &str| {
        el.attr(attr)
            .map(|v| crate::output::svg_text::css_paint(property, v))
            .transpose()
            .map(Option::flatten)
    };
    let (color, background) = (colour("mathcolor", "color")?, colour("mathbackground", "background-color")?);
    let (xh, thickness) = fonts.constants(style.size)?;
    let axis = xh / 2.0;
    let cx = Env {
        style,
        inherited_form,
        fonts,
        depth,
        xh,
        thickness,
        axis,
    };
    let mut out = match tag {
        "mi" | "mn" | "mtext" => mtoken(el, tag, &cx),
        "mo" => mo(el, tag, &cx),
        "mspace" => mspace(el, tag, &cx),
        "mpadded" => mpadded(el, tag, &cx),
        "mfrac" => mfrac(el, tag, &cx),
        "mover" | "munder" | "munderover" => munderover(el, tag, &cx),
        "msqrt" => msqrt(el, tag, &cx),
        "msup" | "msub" | "msubsup" => mscripts(el, tag, &cx),
        "mtable" => mtable(el, tag, &cx),
        "math" | "semantics" | "mrow" | "mstyle" | "mtd" | "menclose" | "mphantom" => mrow(el, tag, &cx),
        _ => anyhow::bail!("math layout for {tag} is not implemented"),
    }?;
    if matches!(tag, "mtext" | "mspace") {
        out.space_like = true;
    }
    if let Some(style_attr) = el.attr("style") {
        border(&mut out, style_attr, style.size, xh)?;
    }
    // `mathcolor` reaches every mark inside without its own colour;
    // `mathbackground` fills the box behind them.
    if let Some(color) = &color {
        out.colour(color);
    }
    if let Some(background) = background {
        out.marks.insert(
            0,
            Mark::Rule {
                x: 0.0,
                y: 0.0,
                width: out.width,
                height: out.height(),
                color: Some(background),
            },
        );
    }
    // `mphantom` (`\phantom`; `\hphantom` and `\vphantom` wrap it in an `mpadded`) keeps its box and draws nothing,
    // its own background and border included (Chromium: `visibility: hidden`).
    if tag == "mphantom" {
        out.hide();
    }
    Ok(out)
}

/// The `border` of an element's `style` (KaTeX's `\fcolorbox` writes
/// `border: 0.04em solid <colour>`) around its box, which grows by the
/// border on each side, as in CSS. The width is snapped as Chromium snaps
/// borders: below one pixel to one, else down to whole pixels. Other
/// declarations are ignored.
fn border(out: &mut Box, style_attr: &str, size: f64, xh: f64) -> Result<()> {
    let Some(value) = style_attr.split(';').find_map(|d| {
        let (name, value) = d.split_once(':')?;
        name.trim().eq_ignore_ascii_case("border").then_some(value.trim())
    }) else {
        return Ok(());
    };
    let (mut width, mut solid, mut color) = (None, false, None);
    for part in value.split_ascii_whitespace() {
        if part.eq_ignore_ascii_case("solid") {
            solid = true;
        } else if let Some(w) = length(part, size, xh).ok().flatten() {
            width = Some(w);
        } else {
            color = Some(crate::output::svg_text::css_color(part)?);
        }
    }
    ensure!(solid, "math border {value:?} is not implemented (solid only)");
    let width = width.context("math border width required")?;
    let w = if width <= 0.0 {
        return Ok(());
    } else if width < 1.0 {
        1.0
    } else {
        width.floor()
    };
    for mark in &mut out.marks {
        *mark = mark.translated(w, w);
    }
    for (x, y, _) in &mut out.children {
        *x += w;
        *y += w;
    }
    out.operator = out.operator.take().map(|op| op.shifted(w));
    out.width += 2.0 * w;
    out.ascent += w;
    out.descent += w;
    let (width, height) = (out.width, out.height());
    for (x, y, rw, rh) in [
        (0.0, 0.0, width, w),
        (0.0, height - w, width, w),
        (0.0, w, w, height - 2.0 * w),
        (width - w, w, w, height - 2.0 * w),
    ] {
        out.marks.push(Mark::Rule {
            x,
            y,
            width: rw,
            height: rh,
            color: color.clone(),
        });
    }
    Ok(())
}

/// A token element (`mi`, `mn`, `mtext`).
fn mtoken(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env { style, fonts, .. } = *cx;
    // As in Chromium (MathML Core), `mathvariant` values other than
    // `normal` are ignored.
    let text = el.text();
    // An empty token is an empty box: KaTeX wraps `\overset`/`\underset` over an ordinary base in an `<mi>`, whose
    // HTML-parsed `<mover>` Mermaid's DOMPurify drops (see `math_labels::element`).
    if text.is_empty() {
        return Ok(Box::new(tag, 0.0, 0.0, 0.0));
    }
    let token = fonts.token(tag, &text, el.attr("mathvariant") == Some("normal"), style.size)?;
    if tag == "mtext"
        && let Some(width) = negative_space(&text)
    {
        // Its TeX width, no ink; the line height stays the space glyphs'.
        return Ok(Box::new(tag, width * style.size, token.ascent, token.descent));
    }
    let mut out = Box::new(tag, token.width, token.ascent, token.descent);
    out.marks = glyphs(fonts, &token, style.size, token.ascent, 1.0)?;
    Ok(out)
}

/// The TeX width in em of one of KaTeX's negative spaces, `None` for any
/// other text.
///
/// KaTeX writes a space of exactly -1mu, -3mu, -4mu or -5mu in text or
/// display style (`\mkern-1mu`; `\!` and `\negthinspace`, `\negmedspace`,
/// `\negthickspace` in math mode, `\kern-0.1667em`; in a script style the
/// em width differs and it is an `mspace`) not as a negative `mspace` but as an `mtext` of
/// MathML 2's negative space entities: a positive space character followed
/// by U+2063 INVISIBLE SEPARATOR (`mathml_tree::get_space_character` in
/// zonks-katex). Chromium shapes that text, so `\!` widens the formula by a
/// thin space. Deliberate deviation (jdi #597, maintainer 2026-12-21, as
/// for the negative `mspace` of jdi #586): zonks gives the `mtext` its TeX
/// width, so what follows moves left; see [`draw`] for the label's extent.
///
/// Only an `mtext` whose whole text is one of these pairs counts, since
/// KaTeX gives every space its own `mtext`. A positive space (`\,`, `\:`,
/// `\;`, `\ `) has no U+2063 and keeps its glyph's width; so does a user's
/// U+2009 among other text (`\text{a\u{2009}\u{2063}b}` is one `mtext`).
/// A user's U+2009 U+2063 that KaTeX sets as an `mtext` of its own (the two
/// characters in math mode, or `\text{\u{2009}\u{2063}}`) gives KaTeX's
/// MathML byte for byte and reads as the negative space too.
fn negative_space(text: &str) -> Option<f64> {
    match text {
        "\u{200A}\u{2063}" => Some(-1.0 / 18.0),
        "\u{2009}\u{2063}" => Some(-3.0 / 18.0),
        "\u{205F}\u{2063}" => Some(-4.0 / 18.0),
        "\u{2005}\u{2063}" => Some(-5.0 / 18.0),
        _ => None,
    }
}

/// The glyph marks of `token` at `size` with their baseline `y` below the
/// box top, stretched vertically by `scale` around the box top.
fn glyphs(fonts: &MathFonts<'_>, token: &Token, size: f64, y: f64, scale: f64) -> Result<Vec<Mark>> {
    token
        .runs
        .iter()
        .map(|run| {
            let (family, weight, italic) = fonts.style(run.face)?;
            Ok(Mark::Glyphs {
                x: run.x,
                y,
                scale: (1.0, scale),
                family,
                weight,
                italic,
                size,
                text: run.text.clone(),
                color: None,
            })
        })
        .collect()
}

/// An operator (`mo`): its dictionary entry, stretching and spacing.
fn mo(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env {
        style,
        inherited_form,
        fonts,
        axis,
        ..
    } = *cx;
    let text = el.text();
    // MathML Core looks up and stretches single characters only; other text (none too) is set as a run with the
    // default spacing. `'\0'` is in no table.
    let ch = if text.chars().count() == 1 {
        text.chars().next().unwrap_or_default()
    } else {
        '\0'
    };
    let form = el
        .attr("form")
        .map(str::parse::<Form>)
        .transpose()
        .map_err(|e| anyhow::anyhow!(e))?
        .unwrap_or(inherited_form);
    let entry = DICTIONARY
        .iter()
        .find(|e| e.character == ch && e.form == form)
        .or_else(|| DICTIONARY.iter().find(|e| e.character == ch && e.form == Form::Infix))
        .or_else(|| DICTIONARY.iter().find(|e| e.character == ch && e.form == Form::Prefix))
        .or_else(|| DICTIONARY.iter().find(|e| e.character == ch && e.form == Form::Postfix));
    let flags = entry.map_or(0, |e| e.flags);
    let stretch = ch != '\0' && el.attr("stretchy").map_or(flags & 4 != 0, |v| v == "true");
    let special = stretch || flags & 32 != 0 && style.display;
    let horizontal = stretch && INLINE_AXIS.binary_search(&ch).is_ok();
    // Inline-axis operators stretch only as a part of an under/over script (`munderover`); elsewhere they keep their
    // glyph. Block-axis ones keep their glyph too: Mermaid's Chromium has no MATH font, so it stretches nothing.
    let token = if special {
        fonts.operator(&text, style.size)?
    } else if text.is_empty() {
        Token {
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
            runs: vec![],
        }
    } else {
        fonts.token("mtext", &text, true, style.size)?
    };
    let (mut ascent, mut descent) = (token.ascent, token.descent);
    if special && flags & 1 != 0 {
        let h = ascent + descent;
        ascent = half(h) + axis;
        descent = h - ascent;
    }
    let em = (style.size + 0.5).floor();
    let space = |attr: &str, default: u8| -> Result<f64> {
        if let Some(value) = el.attr(attr) {
            Ok(value.strip_suffix("em").context("math operator spacing in em required")?.parse::<f64>()? * style.size)
        } else {
            Ok(f64::from(default) * em / 18.0)
        }
    };
    let mut out = Box::new(tag, token.width, ascent, descent);
    // The glyph's ink top on the box top.
    out.marks = glyphs(fonts, &token, style.size, token.ascent, 1.0)?;
    // A stretchy bar is a rule over its ink, so it stays a line when stretched.
    let bar = horizontal && "_\u{AF}\u{2C9}\u{2CD}\u{332}\u{203E}".contains(ch);
    if bar {
        out.marks = vec![Mark::Rule {
            x: 0.0,
            y: 0.0,
            width: token.width,
            height: out.height(),
            color: None,
        }];
    }
    let ink = match (horizontal, bar) {
        (false, _) => None,
        (true, true) => Some((0.0, token.width)),
        (true, false) => fonts.ink_x(&token, style.size)?,
    };
    out.operator = Some(Operator {
        left: space("lspace", entry.map_or(5, |e| e.lspace))?,
        right: space("rspace", entry.map_or(5, |e| e.rspace))?,
        large: flags & 32 != 0,
        horizontal,
        ink,
    });
    Ok(out)
}

/// An `mspace` of an `em` width. A negative width stays negative and moves
/// what follows left, as TeX's `\kern-1em` means (deliberate deviation,
/// jdi #586: Chromium clamps it to 0); see [`draw`] for the label's extent.
fn mspace(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env { style, .. } = *cx;
    let width = el.attr("width").unwrap_or("0em");
    Ok(Box::new(
        tag,
        width.strip_suffix("em").context("math space em required")?.parse::<f64>()? * style.size,
        0.0,
        0.0,
    ))
}

/// A CSS length in `em`, `ex`, `px` or an absolute unit (`pt`, `pc`, `in`,
/// `cm`, `mm`, `Q`; KaTeX's `\colorbox` writes `pt`) at font `size` with
/// x-height `xh` (the primary face's, as Chromium reads `ex`); `None` for a
/// percentage or an invalid value, which the attribute ignores.
///
/// `\raisebox` writes its length as the user wrote it, in any TeX unit
/// (jdi #585); the TeX-only ones (`mu`, `bp`, `dd`, `cc`, `nd`, `nc`, `sp`)
/// are invalid CSS and ignored, as in Chromium, and TeX's `pt` reads as
/// CSS's. Other CSS units (`ch`, `rem`, viewport units, …), which KaTeX
/// never writes, fail.
fn length(value: &str, size: f64, xh: f64) -> Result<Option<f64>> {
    let value = value.trim();
    let (number, unit) = value.split_at(value.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').len());
    let Ok(number) = number.parse::<f64>() else {
        return Ok(None);
    };
    // CSS units are ASCII case-insensitive; the absolute ones in px (96 px = 1 in).
    Ok(match unit.to_ascii_lowercase().as_str() {
        "em" => Some(number * size),
        "ex" => Some(number * xh),
        "px" => Some(number),
        "pt" => Some(number * 96.0 / 72.0),
        "pc" => Some(number * 16.0),
        "in" => Some(number * 96.0),
        "cm" => Some(number * 96.0 / 2.54),
        "mm" => Some(number * 96.0 / 25.4),
        "q" => Some(number * 96.0 / 101.6),
        "" if number == 0.0 => Some(0.0),
        "" | "%" | "mu" | "bp" | "dd" | "cc" | "nd" | "nc" | "sp" => None,
        _ => anyhow::bail!("math length unit {unit:?} needs its own adapter"),
    })
}

/// An `mpadded` attribute's length: a CSS length ([`length`]), or a multiple
/// of a MathML 3 pseudo-unit, `width`, `height` or `depth` of the content
/// `inner` (KaTeX's `\llap` writes `lspace="-1width"`); `true` for the latter.
fn padded_length(value: &str, inner: &Box, size: f64, xh: f64) -> Result<Option<(f64, bool)>> {
    let value = value.trim();
    for (unit, natural) in [("width", inner.width), ("height", inner.ascent), ("depth", inner.descent)] {
        if let Some(number) = value.strip_suffix(unit) {
            return Ok(number.trim_end().parse::<f64>().ok().map(|n| (n * natural, true)));
        }
    }
    Ok(length(value, size, xh)?.map(|l| (l, false)))
}

/// `mpadded` (MathML Core): the row of its children in a box of the
/// requested width, height and depth, moved right by `lspace` and up by
/// `voffset`.
///
/// Deliberate deviation (jdi #460): a size written with a `+` or `-` sign
/// (KaTeX's extensible arrows pad their labels with `width="+0.6em"`) is an
/// increment over the content's own size, as MathML 3 defines it; Chromium
/// (MathML Core) reads it as an absolute CSS length, so the label of
/// `\xrightarrow` overflows its arrow there.
///
/// Deliberate deviation (jdi #557): the MathML 3 pseudo-units `width`,
/// `height` and `depth` (the content's own size) are read, and an `lspace`
/// in them may be negative, so `\llap` (`lspace="-1width" width="0"`)
/// overlaps to the left and `\clap` (`-0.5width`) centres, as KaTeX means
/// them. MathML Core has no pseudo-units: Chromium ignores those attributes
/// and draws the content right of the zero-width box, as `\rlap`.
fn mpadded(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let inner = mrow(el, tag, cx)?;
    let attr = |name: &str| el.attr(name).map_or(Ok(None), |v| padded_length(v, &inner, cx.style.size, cx.xh));
    // The size `name` requests for a content size of `natural`, if any.
    let size = |name: &str, natural: f64| -> Result<Option<f64>> {
        let Some(value) = el.attr(name).map(str::trim) else {
            return Ok(None);
        };
        Ok(
            match value
                .strip_prefix('+')
                .map(|v| (1.0, v))
                .or_else(|| value.strip_prefix('-').map(|v| (-1.0, v)))
            {
                Some((sign, v)) => padded_length(v, &inner, cx.style.size, cx.xh)?.map(|(l, _)| (natural + sign * l).max(0.0)),
                None => padded_length(value, &inner, cx.style.size, cx.xh)?.map(|(l, _)| l),
            },
        )
    };
    // A negative CSS width is invalid; the other sizes clamp to 0.
    let width = size("width", inner.width)?.filter(|w| *w >= 0.0).unwrap_or(inner.width);
    let ascent = size("height", inner.ascent)?.map_or(inner.ascent, |h| h.max(0.0));
    let descent = size("depth", inner.descent)?.map_or(inner.descent, |d| d.max(0.0));
    // A negative CSS `lspace` clamps to 0 (Chromium); one in pseudo-units stays (MathML 3).
    let lspace = attr("lspace")?.map_or(0.0, |(l, pseudo)| if pseudo { l } else { l.max(0.0) });
    let voffset = attr("voffset")?.map_or(0.0, |(v, _)| v);
    let mut out = Box::new(tag, width, ascent, descent);
    out.operator = inner.operator.map(|op| op.shifted(lspace));
    out.space_like = inner.space_like;
    out.overflows = true;
    for (x, y, child) in inner.children {
        out.children.push((x + lspace, y + ascent - voffset - inner.ascent, child));
    }
    Ok(out)
}

/// Draws `node` `factor` times wider, moved by `dx`: glyphs scaled, rules
/// widened. Its box keeps its size, as Chromium's does without a MATH font.
fn stretch_x(node: &mut Box, factor: f64, dx: f64) {
    for mark in &mut node.marks {
        match mark {
            Mark::Glyphs { x, scale, .. } => {
                *x = *x * factor + dx;
                scale.0 *= factor;
            }
            Mark::Rule { x, width, .. } => {
                *x = *x * factor + dx;
                *width *= factor;
            }
        }
    }
    for (x, _, child) in &mut node.children {
        *x = *x * factor + dx;
        stretch_x(child, factor, 0.0);
    }
}

/// A fraction (`mfrac`) with the default bar.
fn mfrac(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env { style, thickness, axis, .. } = *cx;
    ensure!(el.attr("linethickness").is_none(), "custom fraction bar is not implemented");
    let children = elements(el);
    ensure!(children.len() == 2, "fraction requires two children");
    let child_style = style.deeper(if style.display { 0 } else { 1 });
    let a = cx.layout(children[0], child_style, Form::Infix)?;
    let b = cx.layout(children[1], child_style, Form::Infix)?;
    let gap = thickness * if style.display { 3.0 } else { 1.0 };
    let up = (axis + half(thickness) + gap + a.descent).max(0.0);
    let down = (half(thickness) + gap + b.ascent - axis).max(0.0);
    let ascent = (up + a.ascent).max(-down + b.ascent).max(0.0);
    let descent = (-up + a.descent).max(down + b.descent).max(0.0);
    let width = a.width.max(b.width);
    let ax = 1.0 + half(width - a.width);
    let bx = 1.0 + half(width - b.width);
    let ay = ascent - up - a.ascent;
    let by = ascent + down - b.ascent;
    let mut out = Box::new(tag, width + 2.0, ascent, descent);
    out.children = vec![(ax, ay, a), (bx, by, b)];
    // The bar on the math axis, across the content.
    out.marks = vec![Mark::Rule {
        x: 1.0,
        y: ascent - axis - half(thickness),
        width,
        height: thickness,
        color: None,
    }];
    Ok(out)
}

/// `mover`, `munder` and `munderover`.
fn munderover(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env {
        style,
        inherited_form,
        thickness,
        axis,
        ..
    } = *cx;
    let children = elements(el);
    let both = tag == "munderover";
    ensure!(children.len() == if both { 3 } else { 2 }, "under/over child count is invalid");
    let mut base = cx.layout(children[0], style, inherited_form)?;
    let fallback = base.operator.as_ref().is_none_or(|op| !op.large && !op.horizontal);
    let extra = if fallback { thickness } else { 0.0 };
    let gap = if fallback { 3.0 * thickness } else { 0.0 };
    let accent = el.attr("accent") == Some("true");
    let accent_under = el.attr("accentunder") == Some("true");
    let child_style = |accent| style.deeper(if accent { 0 } else { 1 });
    let mut under = if tag != "mover" {
        Some(cx.layout(children[1], child_style(accent_under), Form::Postfix)?)
    } else {
        None
    };
    let mut over = if tag != "munder" {
        Some(cx.layout(children[if both { 2 } else { 1 }], child_style(accent), Form::Postfix)?)
    } else {
        None
    };
    let width = base
        .width
        .max(under.as_ref().map_or(0.0, |n| n.width))
        .max(over.as_ref().map_or(0.0, |n| n.width));
    // Inline-axis stretchy operators are drawn across the widest part (MathML Core): their ink, without the glyph's
    // side bearings, from edge to edge. shortcut: their glyph is scaled horizontally (as the vertical delimiters are
    // scaled), not assembled from the font's parts; upgrade with a math font's MATH table.
    for part in [Some(&mut base), under.as_mut(), over.as_mut()].into_iter().flatten() {
        let (part_width, ink) = (part.width, part.operator.as_ref().filter(|op| op.horizontal).map(|op| op.ink));
        if let Some(ink) = ink
            && part_width > 0.0
            && part_width < width
        {
            let (left, right) = ink.unwrap_or((0.0, part_width));
            let factor = width / (right - left);
            let dx = -half(width - part_width);
            stretch_x(part, factor, dx - left * factor);
            if let Some(op) = &mut part.operator {
                op.ink = Some((dx, dx + width));
            }
        }
    }
    let top = over.as_ref().map_or(0.0, |n| {
        extra + n.height() + if fallback && accent { (axis - base.ascent).max(0.0) } else { gap }
    });
    let ascent = (top + base.ascent).max(0.0);
    let under_y = ascent + base.descent + if fallback && accent_under { 0.0 } else { gap };
    let descent = (base.descent
        + under
            .as_ref()
            .map_or(0.0, |n| n.height() + extra + if fallback && accent_under { 0.0 } else { gap }))
    .max(0.0);
    let mut out = Box::new(tag, width, ascent, descent);
    out.operator = base.operator.as_ref().map(|op| op.shifted(half(width - base.width)));
    out.children.push((half(width - base.width), top, base));
    if let Some(under) = under {
        out.children.push((half(width - under.width), under_y, under));
    }
    if let Some(over) = over {
        out.children.push((half(width - over.width), extra, over));
    }
    Ok(out)
}

/// A square root (`msqrt`) over the row of its children.
fn msqrt(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env {
        style, fonts, xh, thickness, ..
    } = *cx;
    let mut boxes = vec![];
    let children = elements(el);
    for (i, child) in children.iter().enumerate() {
        let form = if i == 0 {
            Form::Prefix
        } else if i + 1 == children.len() {
            Form::Postfix
        } else {
            Form::Infix
        };
        boxes.push(cx.layout(*child, style, form)?);
    }
    let base = row("anonymous", boxes, false);
    let surd = fonts.operator("√", style.size)?;
    let extra = thickness;
    let rule = thickness;
    let gap = if style.display { thickness + xh / 4.0 } else { 5.0 * thickness / 4.0 };
    let ascent = base.ascent + extra + rule + gap;
    let descent = base.descent.max(surd.ascent + surd.descent + extra - ascent);
    let mut out = Box::new(tag, surd.width + base.width, ascent, descent);
    // The radical sign from below the gap to the box bottom (its glyph
    // stretched vertically to that height), the overbar above the gap.
    let ink = surd.ascent + surd.descent;
    ensure!(ink > 0.0, "a radical glyph without ink");
    let scale = ((ascent + descent - extra) / ink).max(1.0);
    out.marks = glyphs(fonts, &surd, style.size, extra + surd.ascent * scale, scale)?;
    out.marks.push(Mark::Rule {
        x: surd.width,
        y: extra,
        width: base.width,
        height: rule,
        color: None,
    });
    // The source anonymous row is absent from the DOM box trace.
    for (x, y, child) in base.children {
        out.children.push((x + surd.width, y + ascent - base.ascent, child));
    }
    Ok(out)
}

/// `msup`, `msub` and `msubsup`.
fn mscripts(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env {
        style, inherited_form, xh, ..
    } = *cx;
    let children = elements(el);
    let both = tag == "msubsup";
    ensure!(children.len() == if both { 3 } else { 2 }, "script child count is invalid");
    let base = cx.layout(children[0], style, inherited_form)?;
    let script_style = style.deeper(1);
    let sub = if tag != "msup" {
        Some(cx.layout(children[1], script_style, Form::Infix)?)
    } else {
        None
    };
    let sup = if tag != "msub" {
        Some(cx.layout(children[if both { 2 } else { 1 }], script_style, Form::Infix)?)
    } else {
        None
    };
    let mut down = sub
        .as_ref()
        .map_or(0.0, |s| (xh / 3.0).max(base.descent + (xh / 2.0)).max(s.ascent - (4.0 * xh / 5.0)));
    let mut up = sup
        .as_ref()
        .map_or(0.0, |s| (xh).max(base.ascent - (xh / 2.0)).max((xh / 4.0) + s.descent));
    let space = ((style.size + 0.5).floor() / 5.0).floor();
    if let (Some(sub), Some(sup)) = (&sub, &sup) {
        let mut gap = (down - sub.ascent) + (up - sup.descent);
        if gap < space {
            let delta = ((4.0 * xh / 5.0) - (up - sup.descent)).max(0.0).min(space - gap);
            up += delta;
            gap += delta;
            if gap < space {
                down += space - gap;
            }
        }
    }
    let ascent = base.ascent.max(sup.as_ref().map_or(0.0, |s| s.ascent + up)).max(0.0);
    let descent = base.descent.max(sub.as_ref().map_or(0.0, |s| s.descent + down)).max(0.0);
    let width = base.width + space + sub.as_ref().map_or(0.0, |s| s.width).max(sup.as_ref().map_or(0.0, |s| s.width));
    let mut out = Box::new(tag, width, ascent, descent);
    out.operator = base.operator.clone();
    let x = base.width;
    let y = ascent - base.ascent;
    out.children.push((0.0, y, base));
    if let Some(sub) = sub {
        out.children.push((x, ascent + down - sub.ascent, sub));
    }
    if let Some(sup) = sup {
        out.children.push((x, ascent - up - sup.ascent, sup));
    }
    Ok(out)
}

/// A bounded `mtable` of `mtr` rows and `mtd` cells. A short row (KaTeX's
/// `\\\\` gives a one-cell empty row) leaves its missing cells empty, as
/// MathML table layout does; a row may have no cells.
fn mtable(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env { style, xh, axis, .. } = *cx;
    let rows = elements(el);
    ensure!(!rows.is_empty() && rows.len() <= 32, "bounded math table rows required");
    let mut cells = vec![];
    let mut columns = vec![];
    for row in rows {
        ensure!(row.name() == "mtr", "math table row required");
        let mut boxes = vec![];
        for (i, cell) in elements(row).into_iter().enumerate() {
            ensure!(cell.name() == "mtd" && i < 32, "bounded math table cell required");
            let node = cx.layout(cell, style, Form::Infix)?;
            if columns.len() <= i {
                columns.push(0.0_f64);
            }
            columns[i] = columns[i].max(node.width);
            boxes.push(node);
        }
        cells.push(boxes);
    }
    let (px, py) = ((style.size * 0.4), (xh * 0.5));
    let width = columns.iter().map(|c| c + 2.0 * px).sum();
    let mut children = vec![];
    let mut top = 0.0;
    for cells in cells {
        // A row without cells (KaTeX ends `CD` with `<mtr/>`) has no cell padding: 0 high, as in Chromium.
        let py = if cells.is_empty() { 0.0 } else { py };
        let ascent = cells.iter().map(|c| c.ascent).fold(0.0_f64, f64::max) + py;
        let descent = cells.iter().map(|c| c.descent).fold(0.0_f64, f64::max) + py;
        let mut row = Box::new("mtr", width, ascent, descent);
        let mut left = 0.0;
        for (mut cell, col) in cells.into_iter().zip(&columns) {
            let offset_x = px + half(col - cell.width);
            let offset_y = ascent - cell.ascent;
            for (x, y, _) in &mut cell.children {
                *x += offset_x;
                *y += offset_y;
            }
            cell.width = col + 2.0 * px;
            cell.ascent = ascent;
            cell.descent = descent;
            let w = cell.width;
            row.children.push((left, 0.0, cell));
            left += w;
        }
        let h = row.height();
        children.push((0.0, top, row));
        top += h;
    }
    let ascent = half(top) + axis;
    let mut out = Box::new(tag, width, ascent, top - ascent);
    out.children = children;
    Ok(out)
}

/// A row of children, with operator forms by position.
fn mrow(el: ElementRef<'_>, tag: &str, cx: &Env<'_, '_>) -> Result<Box> {
    let Env { style, inherited_form, .. } = *cx;
    let children = elements(el);
    if children.len() > 512 {
        return Err(crate::diagnostics::input_limit("math layout", "math row exceeds native bound"));
    }
    let mut boxes = vec![];
    for (i, child) in children.iter().enumerate() {
        let form = if children.len() == 1 {
            inherited_form
        } else if i == 0 {
            Form::Prefix
        } else if i + 1 == children.len() {
            Form::Postfix
        } else {
            Form::Infix
        };
        boxes.push(cx.layout(*child, style, form)?);
    }
    Ok(row(tag, boxes, tag == "math"))
}
#[cfg(test)]
fn measure(tex: &str, fonts: &MathFonts<'_>) -> Result<Box> {
    measure_at(tex, fonts, 14.0)
}

fn measure_at(tex: &str, fonts: &MathFonts<'_>, size: f64) -> Result<Box> {
    let raw = math_labels::render(tex)?;
    let html = Tree::parse_fragment_scripting(&raw, "body");
    let root = html
        .node(html.fragment_root())
        .descendants()
        .filter_map(|n| n.element())
        .find(|e| e.name() == "math")
        .context("native MathML root")?;
    layout(
        root,
        Style {
            size,
            display: true,
            level: 0,
        },
        Form::Infix,
        fonts,
        0,
    )
}

/// A laid-out formula: its box and the marks that draw it, from the box's
/// top left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawing {
    pub width: f64,
    pub height: f64,
    pub marks: Vec<Mark>,
}

/// The display-mode layout of `tex` at `size` px, drawn.
///
/// A box left of the formula's own (a leading `\llap`, `\clap` or a `CD`
/// left label, whose negative `lspace` in pseudo-units is a deliberate
/// deviation, jdi #557; content a negative `mspace` moves left) widens the
/// drawing to the left and moves its origin there, so the label that
/// measures it holds that content (jdi #584). Content past the right, top
/// or bottom edge of an `mpadded` (`\rlap`, `\smash`) overflows, as in
/// Chromium.
///
/// Deliberate deviation (jdi #586): a negative `mspace` width (`\kern-1em`,
/// `\hspace{-1em}`, `\mkern-18mu`; KaTeX writes them all in `em`) keeps
/// TeX's meaning and moves what follows left, where Chromium clamps it to
/// 0; so does KaTeX's negative space `mtext` (`\!`, `\negmedspace`,
/// `\negthickspace`, jdi #597, see [`negative_space`]), which Chromium
/// draws as a positive space. A box of no or negative width spans nothing,
/// so the drawing reaches from the leftmost to the rightmost edge of the
/// boxes with a width (and at least from the formula's origin to its right
/// edge): content a trailing negative space leaves past the formula's right
/// edge (`a\kern-1em`) widens it too, and the drawing is never narrower
/// than 0.
pub(crate) fn draw(tex: &str, fonts: &MathFonts<'_>, size: f64) -> Result<Drawing> {
    /// The marks of `node` at (`x`, `y`) into `out`; the leftmost and
    /// rightmost edge of its subtree's boxes with a positive width into
    /// `left` and `right` (`None` inside an `mpadded`, whose content
    /// overflows on the right as in Chromium).
    fn flatten(node: &Box, x: f64, y: f64, out: &mut Vec<Mark>, left: &mut f64, mut right: Option<&mut f64>) {
        if node.width > 0.0 {
            *left = left.min(x);
            if let Some(right) = right.as_deref_mut() {
                *right = right.max(x + node.width);
            }
        }
        for mark in &node.marks {
            out.push(mark.translated(x, y));
        }
        let mut right = right.filter(|_| !node.overflows);
        for (cx, cy, child) in &node.children {
            flatten(child, x + cx, y + cy, out, left, right.as_deref_mut());
        }
    }
    let node = measure_at(tex, fonts, size)?;
    let mut marks = vec![];
    let mut left = 0.0_f64;
    let mut right = node.width;
    flatten(&node, 0.0, 0.0, &mut marks, &mut left, Some(&mut right));
    let overhang = -left;
    if overhang > 0.0 {
        marks = marks.iter().map(|m| m.translated(overhang, 0.0)).collect();
    }
    // A child's edge summed in another order can pass the formula's by a
    // rounding error; only a real reach past it widens the drawing.
    let right = if right - node.width > 1e-9 { right } else { node.width };
    Ok(Drawing {
        width: (right + overhang).max(0.0),
        height: node.height(),
        marks,
    })
}

#[cfg(test)]
mod tests;
