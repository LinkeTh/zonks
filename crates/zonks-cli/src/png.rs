//! PNG output: the rendered SVG rasterized with resvg, its text drawn from
//! the render's own fonts (`FontSet::database`: the same faces and family
//! resolution; no system fonts). A text line that draws characters from
//! more than one face is split into one positioned chunk per face run,
//! each naming its face ([`zonks::split_text_by_face`]), and usvg's own
//! fallback is off for those spans ([`PinnedFaces`]): usvg shapes a span's
//! whole text in the first face that has a missing character (a label with
//! `→` came out in Noto Sans Mono), keeps missing glyphs where the fallback
//! shapes to another glyph count (joined scripts, emoji sequences), and
//! merges the spans of one chunk by byte counts.
//! Before rasterizing, what is left of a
//! stylesheet (the engine writes presentation attributes) is resolved into
//! `style` attributes ([`zonks::inline_styles`]: resvg matches only part
//! of CSS's selectors), and a filter that references no
//! `<filter>` element is dropped, as browsers ignore it (resvg would skip
//! the element), and `rem` lengths become px (usvg knows no `rem`). Images
//! embedded as `data:` URIs are drawn; linked images are not loaded: such
//! an `<image>` fails.
use anyhow::{Context, Result, bail, ensure};
use resvg::usvg::roxmltree::{Document, Node};
use resvg::{tiny_skia, usvg};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::Arc;
use zonks::fonts::{FontSet, fontdb};

/// Rasters above this many pixels fail (four bytes each in memory).
pub(crate) const PIXEL_LIMIT: u64 = 64 * 1024 * 1024;

/// `svg` as a PNG at `scale` pixels per SVG pixel, over the root element's
/// background colour where it has one (a rasterizer paints no CSS
/// background of the root).
pub(crate) fn rasterize(svg: &str, fonts: &FontSet, scale: f32) -> Result<Vec<u8>> {
    let (tree, background) = parse(svg, fonts)?;
    let size = tree.size();
    let (width, height) = ((size.width() * scale).ceil().max(1.0), (size.height() * scale).ceil().max(1.0));
    ensure!(
        f64::from(width) * f64::from(height) <= PIXEL_LIMIT as f64,
        "the PNG would be {width}×{height} pixels, above the limit of {PIXEL_LIMIT}; lower --scale"
    );
    let mut pixmap = tiny_skia::Pixmap::new(width as u32, height as u32).context("the PNG raster could not be allocated")?;
    if let Some(color) = background {
        pixmap.fill(color);
    }
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().context("PNG encoding failed")
}

/// `svg` as the usvg tree [`rasterize`] draws, with the root's
/// background colour.
fn parse(svg: &str, fonts: &FontSet) -> Result<(usvg::Tree, Option<tiny_skia::Color>)> {
    let inlined = zonks::inline_styles(svg)?;
    // Each face a span names, under a family name of its own.
    let mut pinned: HashMap<String, fontdb::ID> = HashMap::new();
    let split = zonks::split_text_by_face(&inlined, fonts, |face| {
        let name = format!("zonks-png-face-{}", pinned.len());
        pinned.insert(name.clone(), face);
        name
    });
    // Text the cascade cannot read draws as usvg resolves it.
    let inlined = match split {
        Ok(split) => split.into_owned(),
        Err(_) => {
            pinned.clear();
            inlined
        }
    };
    let doc = Document::parse(&inlined).context("the SVG is not well-formed XML")?;
    fn href<'a>(n: Node<'a, '_>) -> &'a str {
        n.attributes().find(|a| a.name() == "href").map_or("", |a| a.value())
    }
    if let Some(image) = doc
        .descendants()
        .find(|&n| n.tag_name().name() == "image" && !href(n).starts_with("data:"))
    {
        bail!("PNG output does not load linked images ({:?}); render to SVG instead", href(image));
    }
    let background = doc.root_element().attribute("style").map(background).transpose()?.flatten();
    let svg = &for_usvg(&inlined, &doc)?;
    let options = usvg::Options {
        font_family: "sans-serif".into(),
        ..usvg::Options::default()
    };
    let font = PinnedFaces::new(fonts.database(), pinned);
    let resolvers = usvg::Resolvers {
        // No file system access from the document's references.
        image_href: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: &font,
    };
    let tree = usvg::Tree::from_str(svg, &options, &resolvers).context("the rendered SVG could not be read for PNG output")?;
    Ok((tree, background))
}

/// The font resolver of [`rasterize`]: the set's database with each
/// pinned face also under its span's family name, and no fallback in
/// spans naming one (their characters are all the face's own).
struct PinnedFaces {
    inner: usvg::FontdbResolver,
    names: HashSet<String>,
}

impl PinnedFaces {
    fn new(database: Arc<fontdb::Database>, pinned: HashMap<String, fontdb::ID>) -> Self {
        if pinned.is_empty() {
            return Self {
                inner: usvg::FontdbResolver::new(move || database),
                names: HashSet::new(),
            };
        }
        let mut extended = (*database).clone();
        for (name, face) in &pinned {
            if let Some(info) = database.face(*face) {
                let mut info = info.clone();
                info.families = vec![(name.clone(), fontdb::Language::English_UnitedStates)];
                extended.push_face_info(info);
            }
        }
        Self {
            inner: usvg::FontdbResolver::new(move || extended),
            names: pinned.into_keys().collect(),
        }
    }
}

impl usvg::FontResolver for PinnedFaces {
    fn select_font(&self, font: &usvg::Font) -> Option<usvg::FontKey> {
        self.inner.select_font(font)
    }

    fn select_fallback(&self, c: char, font: &usvg::Font, used: &[usvg::FontKey]) -> Option<usvg::FontKey> {
        match font.families().first() {
            Some(usvg::FontFamily::Named(name)) if self.names.contains(name) => None,
            _ => self.inner.select_fallback(c, font, used),
        }
    }

    fn load(&self, key: usvg::FontKey) -> Option<usvg::FontData> {
        self.inner.load(key)
    }
}

/// `svg` (parsed as `doc`) with each `filter` attribute and `filter`
/// declaration of a `style` attribute that references no `<filter>`
/// element replaced by `none`, the root's `background` and
/// `background-color` declarations dropped (the raster is filled with the
/// colour [`background`] reads; usvg would paint it again, misreading CSS
/// Color 4 forms), and each paint ([`usvg_paint`]) as usvg reads it; only
/// attribute values change. A paint usvg cannot read as browsers do fails.
fn for_usvg(svg: &str, doc: &Document) -> Result<String> {
    let filters: HashSet<&str> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "filter")
        .filter_map(|n| n.attribute("id"))
        .collect();
    let missing = |value: &str| {
        let Some(inner) = value.trim().strip_prefix("url(") else {
            return false;
        };
        let Some(inner) = inner.strip_suffix(')') else {
            return false;
        };
        let inner = inner.trim().trim_matches(['"', '\'']);
        inner.strip_prefix('#').is_some_and(|id| !filters.contains(id))
    };
    let mut edits = vec![];
    for n in doc.descendants().filter(Node::is_element) {
        for a in n.attributes() {
            match a.name() {
                "filter" if missing(a.value()) => edits.push((a.range_value(), "none".to_owned())),
                name if PAINTS.contains(&name) => {
                    if let Some(paint) = usvg_paint(a.value())? {
                        edits.push((a.range_value(), escape(&paint)));
                    }
                }
                name if LENGTHS.contains(&name) => {
                    if let Some(length) = rem_as_px(a.value()) {
                        edits.push((a.range_value(), escape(&length)));
                    }
                }
                "style" => {
                    let mut changed = false;
                    let root = n == doc.root_element();
                    let mut declarations = vec![];
                    for declaration in a.value().split(';') {
                        match declaration.split_once(':') {
                            Some((name, value)) if name.trim() == "filter" && missing(value) => {
                                changed = true;
                                declarations.push(format!("{name}: none"));
                            }
                            Some((name, _)) if root && matches!(name.trim(), "background" | "background-color") => changed = true,
                            Some((name, value)) if PAINTS.contains(&name.trim()) => match usvg_paint(value)? {
                                Some(paint) => {
                                    changed = true;
                                    declarations.push(format!("{name}: {paint}"));
                                }
                                None => declarations.push(declaration.to_owned()),
                            },
                            Some((name, value)) if LENGTHS.contains(&name.trim()) => match rem_as_px(value) {
                                Some(length) => {
                                    changed = true;
                                    declarations.push(format!("{name}:{length}"));
                                }
                                None => declarations.push(declaration.to_owned()),
                            },
                            _ => declarations.push(declaration.to_owned()),
                        }
                    }
                    if changed {
                        edits.push((a.range_value(), escape(&declarations.join(";"))));
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = String::with_capacity(svg.len());
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&svg[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&svg[at..]);
    Ok(out)
}

/// The properties (and presentation attributes) holding lengths that usvg
/// reads, whose `rem` units [`rem_as_px`] resolves (`font` for its size).
const LENGTHS: [&str; 31] = [
    "font-size",
    "font",
    "stroke-width",
    "stroke-dasharray",
    "stroke-dashoffset",
    "letter-spacing",
    "word-spacing",
    "baseline-shift",
    "x",
    "y",
    "dx",
    "dy",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "fx",
    "fy",
    "fr",
    "width",
    "height",
    "refX",
    "refY",
    "markerWidth",
    "markerHeight",
    "textLength",
];

/// The font size `rem` stands for: the page root's default, as browsers
/// draw Mermaid's SVG inside an HTML page (and as zonks measures `rem`).
const REM_PX: f64 = 16.0;

/// `value` with each `rem` length (`5rem`, `-.5REM`, `1e1rem`) as px
/// ([`REM_PX`]); `None` when it has none. svgtypes knows no `rem`: usvg
/// drops such a length (a `font-size` falls back to the inherited size).
/// Quoted text (a family name in `font`) stays.
fn rem_as_px(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let ident = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'#' | b'.') || !b.is_ascii();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut out = String::new();
    let (mut copied, mut at, mut quote) = (0, 0, None);
    while at < bytes.len() {
        let b = bytes[at];
        if let Some(q) = quote {
            quote = (b != q).then_some(q);
            at += 1;
            continue;
        }
        if matches!(b, b'"' | b'\'') {
            quote = Some(b);
            at += 1;
            continue;
        }
        // A number starts here: not inside a word, a hex colour or another number.
        let signed = usize::from(matches!(b, b'+' | b'-'));
        let starts = (at == 0 || !ident(bytes[at - 1])) && (digit(at + signed) || bytes.get(at + signed) == Some(&b'.') && digit(at + signed + 1));
        if !starts {
            at += 1;
            continue;
        }
        let mut end = at + signed;
        while digit(end) {
            end += 1;
        }
        if bytes.get(end) == Some(&b'.') && digit(end + 1) {
            end += 1;
            while digit(end) {
                end += 1;
            }
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            if digit(end + 1 + sign) {
                end += 1 + sign;
                while digit(end) {
                    end += 1;
                }
            }
        }
        let unit = end + 3;
        let rem = value.get(end..unit).is_some_and(|u| u.eq_ignore_ascii_case("rem")) && bytes.get(unit).is_none_or(|&b| !ident(b));
        match value[at..end].parse::<f64>() {
            Ok(n) if rem && (n * REM_PX).is_finite() => {
                out.push_str(&value[copied..at]);
                out.push_str(&(n * REM_PX).to_string());
                out.push_str("px");
                copied = unit;
                at = unit;
            }
            _ => at = end,
        }
    }
    (copied > 0).then(|| out + &value[copied..])
}

/// The properties (and presentation attributes) whose colours
/// [`usvg_paint`] checks.
const PAINTS: [&str; 6] = ["fill", "stroke", "color", "stop-color", "flood-color", "lighting-color"];

/// A paint value (`!important` kept) rewritten so svgtypes reads it as
/// browsers do: a space-separated `rgb()`/`hsl()` in the comma form
/// ([`svgtypes_color`]), `rebeccapurple` as hex; `None` for a value usvg
/// reads as it is (other keywords and hex, a legacy comma form, `url()`). Other colour functions
/// (`hwb()`, `lab()`, `oklch()`, `color()`, `color-mix()`, relative
/// colours, `none` channels) fail: usvg cannot paint them exactly.
fn usvg_paint(value: &str) -> Result<Option<String>> {
    let (colour, important) = value.split_once('!').map_or((value, None), |(v, i)| (v, Some(i)));
    let colour = colour.trim();
    let Some((name, arguments)) = colour.split_once('(') else {
        // svgtypes lacks `rebeccapurple`.
        return Ok(colour.eq_ignore_ascii_case("rebeccapurple").then(|| "#663399".to_owned()));
    };
    let name = name.trim().to_ascii_lowercase();
    if name == "url" || matches!(name.as_str(), "rgb" | "rgba" | "hsl" | "hsla") && arguments.contains(',') {
        return Ok(None);
    }
    let rewritten = matches!(name.as_str(), "rgb" | "rgba" | "hsl" | "hsla")
        .then(|| svgtypes_color(colour))
        .flatten()
        .filter(|c| svgtypes::Color::from_str(c).is_ok())
        .with_context(|| format!("PNG output cannot paint the colour {colour:?}; render to SVG instead"))?;
    Ok(Some(match important {
        Some(important) => format!("{rewritten} !{important}"),
        None => rewritten,
    }))
}

/// `text` as an attribute value in either quote.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The colour of the last `background-color` (or `background`) declaration
/// of the root element's `style`, as zonks writes the canvas colour; a
/// `background` with more than a colour paints none. A `background-color`
/// this cannot read as browsers do fails rather than paint another colour.
fn background(style: &str) -> Result<Option<tiny_skia::Color>> {
    let Some((property, value)) = style
        .split(';')
        .filter_map(|declaration| {
            let (property, value) = declaration.split_once(':')?;
            matches!(property.trim(), "background-color" | "background").then_some((property.trim(), value))
        })
        .next_back()
    else {
        return Ok(None);
    };
    let value = value.split_once('!').map_or(value, |(v, _)| v).trim();
    match svgtypes_color(value).and_then(|v| svgtypes::Color::from_str(&v).ok()) {
        Some(color) => Ok(Some(tiny_skia::Color::from_rgba8(color.red, color.green, color.blue, color.alpha))),
        None if property == "background" => Ok(None),
        None => bail!("PNG output cannot paint the background colour {value:?}; render to SVG instead"),
    }
}

/// `value` as svgtypes reads it the way browsers do: CSS Color 4's
/// space-separated `rgb()`/`hsl()` (mixed numbers and percentages, unitless
/// saturation and lightness, a percentage alpha) rewritten to the comma
/// form, `rebeccapurple` (missing from svgtypes) as hex. `None` for a
/// colour function browsers drop (legacy `rgb()` mixing numbers and
/// percentages, legacy `hsl()` with unitless saturation or lightness) and
/// for those svgtypes cannot read exactly (other colour functions,
/// relative colours, `none` channels).
fn svgtypes_color(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    if lower == "rebeccapurple" {
        return Some("#663399".into());
    }
    let Some((name, args)) = lower.strip_suffix(')').and_then(|v| v.split_once('(')) else {
        return Some(lower);
    };
    let hsl = match name {
        "rgb" | "rgba" => false,
        "hsl" | "hsla" => true,
        _ => return None,
    };
    let legacy = args.contains(',');
    let (channels, alpha): (Vec<&str>, Option<&str>) = if legacy {
        let mut parts: Vec<&str> = args.split(',').map(str::trim).collect();
        let alpha = (parts.len() == 4).then(|| parts.pop()).flatten();
        (parts, alpha)
    } else {
        let (channels, alpha) = args.split_once('/').map_or((args, None), |(c, a)| (c, Some(a.trim())));
        (channels.split_whitespace().collect(), alpha)
    };
    let [first, second, third] = channels[..] else {
        return None;
    };
    // A number, `%` divided by 100 where `percent` is that scale.
    let number = |arg: &str, percent: f64| -> Option<(f64, bool)> {
        let (n, is_percent) = arg.strip_suffix('%').map_or((arg, false), |n| (n, true));
        let n: f64 = n.parse().ok().filter(|n: &f64| n.is_finite())?;
        Some((if is_percent { n * percent / 100.0 } else { n }, is_percent))
    };
    let alpha = match alpha {
        Some(a) => number(a, 1.0)?.0,
        None => 1.0,
    };
    if hsl {
        let (s, s_percent) = number(second, 100.0)?;
        let (l, l_percent) = number(third, 100.0)?;
        (!legacy || s_percent && l_percent).then(|| format!("hsla({first}, {s}%, {l}%, {alpha})"))
    } else {
        let [(r, r_percent), (g, g_percent), (b, b_percent)] = [number(first, 255.0)?, number(second, 255.0)?, number(third, 255.0)?];
        (!legacy || r_percent == g_percent && g_percent == b_percent).then(|| format!("rgba({r}, {g}, {b}, {alpha})"))
    }
}

#[cfg(test)]
mod tests;
