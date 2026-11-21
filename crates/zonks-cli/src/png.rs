//! PNG output: the rendered SVG rasterized with resvg, its text drawn from
//! the render's own fonts (`FontSet::database`: the same faces and family
//! resolution; no system fonts). Before rasterizing, the stylesheet is
//! resolved into `style` attributes ([`zonks::inline_styles`]: resvg
//! matches only part of CSS's selectors), and a filter that references no
//! `<filter>` element is dropped, as browsers ignore it (resvg would skip
//! the element). Linked images are not loaded: an `<image>` fails.
use anyhow::{Context, Result, bail, ensure};
use resvg::usvg::roxmltree::{Document, Node};
use resvg::{tiny_skia, usvg};
use std::collections::HashSet;
use std::str::FromStr;
use zonks::fonts::FontSet;

/// Rasters above this many pixels fail (four bytes each in memory).
pub(crate) const PIXEL_LIMIT: u64 = 64 * 1024 * 1024;

/// `svg` as a PNG at `scale` pixels per SVG pixel, over the root element's
/// background colour where it has one (a rasterizer paints no CSS
/// background of the root).
pub(crate) fn rasterize(svg: &str, fonts: &FontSet, scale: f32) -> Result<Vec<u8>> {
    let inlined = zonks::inline_styles(svg)?;
    let doc = Document::parse(&inlined).context("the SVG is not well-formed XML")?;
    if let Some(image) = doc.descendants().find(|n| n.tag_name().name() == "image") {
        let href = image.attributes().find(|a| a.name() == "href");
        bail!(
            "PNG output does not load linked images ({:?}); render to SVG instead",
            href.map_or("", |a| a.value())
        );
    }
    let background = doc.root_element().attribute("style").and_then(background);
    let svg = &without_missing_filters(&inlined, &doc);
    let options = usvg::Options {
        fontdb: fonts.database(),
        font_family: "sans-serif".into(),
        // No file system access from the document's references.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_str(svg, &options).context("the rendered SVG could not be read for PNG output")?;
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

/// `svg` (parsed as `doc`) with each `filter` attribute and `filter`
/// declaration of a `style` attribute that references no `<filter>`
/// element replaced by `none`; only attribute values change.
fn without_missing_filters(svg: &str, doc: &Document) -> String {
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
    let edits = doc.descendants().filter(Node::is_element).flat_map(|n| {
        n.attributes().filter_map(|a| match a.name() {
            "filter" if missing(a.value()) => Some((a.range_value(), "none".to_owned())),
            "style" => {
                let mut changed = false;
                let style = a
                    .value()
                    .split(';')
                    .map(|declaration| match declaration.split_once(':') {
                        Some((name, value)) if name.trim() == "filter" && missing(value) => {
                            changed = true;
                            format!("{name}: none")
                        }
                        _ => declaration.to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(";");
                changed.then(|| (a.range_value(), escape(&style)))
            }
            _ => None,
        })
    });
    let mut out = String::with_capacity(svg.len());
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(&svg[at..range.start]);
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(&svg[at..]);
    out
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
/// `background` with more than a colour paints none.
fn background(style: &str) -> Option<tiny_skia::Color> {
    let value = style
        .split(';')
        .filter_map(|declaration| {
            let (property, value) = declaration.split_once(':')?;
            matches!(property.trim(), "background-color" | "background").then_some(value)
        })
        .next_back()?;
    let value = value.split_once('!').map_or(value, |(v, _)| v).trim();
    let color = svgtypes::Color::from_str(value).ok()?;
    Some(tiny_skia::Color::from_rgba8(color.red, color.green, color.blue, color.alpha))
}

#[cfg(test)]
mod tests;
