//! Font Awesome references in labels (`replaceIconSubstring`), drawn from
//! caller-registered Iconify packs; no icons are bundled.
//!
//! `fa:fa-user` is looked up as Mermaid does: first the icon `user` of a
//! registered pack named by the prefix (`fa`), drawn as Mermaid inlines it
//! (`getIconSVG`: an `svg.label-icon` 1em high, as wide as the icon's aspect
//! gives). Otherwise Mermaid emits `<i class="fa fa-user">` for the page's
//! Font Awesome stylesheet; that stylesheet is replaced by the Font Awesome
//! Free Iconify packs, if registered under their Iconify prefixes:
//!
//! | label prefix | Font Awesome style | packs, in order |
//! |---|---|---|
//! | `fa`, `fas` | solid | `fa7-solid`, then `fa7-regular`, `fa7-brands` |
//! | `far` | regular | `fa7-regular` |
//! | `fab` | brands | `fa7-brands` |
//! | `fal`, `fak`, `fad` | light, kit, duotone (not in Free) | none |
//!
//! `fa:`/`fas:` take an icon the solid pack lacks from the first registered
//! pack after it that has it: Font Awesome 4 had no styles, and its names
//! (`fa fa-creative-commons`, a brand icon since version 5) still draw with
//! version 4.7 or the v4 shims, where Font Awesome 7's stylesheet alone
//! would draw nothing. An approximation of the shims (which map names one
//! by one).
//!
//! The fallback is a deliberate difference from Mermaid 12.2.0 with Font
//! Awesome 7's stylesheet alone (mermaid-cli's page, no v4 shims): there
//! `fa fa-creative-commons` leaves its 1.25em box empty, here the brands or
//! regular glyph is drawn in it (when that pack is registered; otherwise
//! the reference is shown as written). The layout is unchanged; only the
//! glyph differs. Mermaid 13 looks icons up in the pack named by the
//! prefix only; zonks keeps the Font Awesome Free fallback on purpose.
//!
//! Font Awesome 7's CSS makes each such icon a 1.25em wide inline box (its
//! glyph centred, the font's em box from 0.875em above to 0.125em below the
//! baseline); the glyph is drawn as the registered path would be. A
//! reference no registered pack holds is shown as written with a
//! `missing-icon` warning, as Mermaid 13 does (`ICON_NOT_RENDERED`); 12
//! failed the render.
use crate::engine::IconPacks;
use anyhow::{Context, Result, bail, ensure};

/// The prefixes label icons take (Mermaid 13's `/(fa[bdklrs]?):fa-/`;
/// `fad`, duotone, is new in 13).
const PREFIXES: [&str; 7] = ["fa", "fab", "fad", "fak", "fal", "far", "fas"];

/// The Font Awesome Free Iconify packs that stand in for the stylesheet's
/// style of `prefix`, in the order an icon is looked up (empty: none).
fn font_packs(prefix: &str) -> &'static [&'static str] {
    match prefix {
        "fa" | "fas" => &["fa7-solid", "fa7-regular", "fa7-brands"],
        "far" => &["fa7-regular"],
        "fab" => &["fa7-brands"],
        _ => &[],
    }
}

/// The width of a Font Awesome 7 icon's inline box (`.fa { width: 1.25em }`).
const FONT_BOX_EM: f64 = 1.25;

/// The most label icon path markup one render draws (every reference
/// counts; the paths of one icon are validated once per render).
pub(crate) const RENDER_BUDGET: usize = 4 * 1024 * 1024;

/// A registered icon's validated paths as a label draws them.
#[derive(Debug, PartialEq)]
pub(crate) struct IconPaths {
    /// The `<path>` elements.
    pub(crate) nodes: crate::output::dom::Fragment,
    /// The length of their markup (what the render's budget counts).
    pub(crate) len: usize,
    /// Rebuilding the body dropped or repainted something that draws.
    pub(crate) simplified: bool,
}

/// A registered icon as a label draws it: its paths (rebuilt after
/// validation, shared within the render) in its `viewBox` (`left`,
/// `top`, `width`, `height`), and its inline box.
#[derive(Clone, Debug)]
pub(crate) struct LabelIcon {
    pub(crate) paths: std::sync::Arc<IconPaths>,
    pub(crate) view_box: (i32, i32, u32, u32),
    /// The inline box's width in em (the glyph's own, or the Font Awesome
    /// stylesheet's fixed width).
    pub(crate) box_em: f64,
    /// The render's label icon output so far ([`LabelIcon::charge`]).
    spent: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl PartialEq for LabelIcon {
    fn eq(&self, other: &Self) -> bool {
        (&self.paths.nodes, self.view_box, self.box_em.to_bits()) == (&other.paths.nodes, other.view_box, other.box_em.to_bits())
    }
}

impl LabelIcon {
    /// Charges one drawn occurrence of the paths to the render's budget
    /// (measurement passes do not count).
    pub(crate) fn charge(&self) -> Result<()> {
        let len = self.paths.len;
        let spent = self.spent.fetch_add(len, std::sync::atomic::Ordering::Relaxed).saturating_add(len);
        ensure!(
            spent <= RENDER_BUDGET,
            "label icons exceed the render's budget of {RENDER_BUDGET} bytes of path markup"
        );
        Ok(())
    }

    /// The drawn icon's width at a height of 1 em: Iconify's `iconToSVG`
    /// with `height: 1em` (`calculateSize`: the aspect rounded up to
    /// 1/100).
    pub(crate) fn glyph_em(&self) -> f64 {
        glyph_em(self.view_box.2, self.view_box.3)
    }
}

fn glyph_em(width: u32, height: u32) -> f64 {
    let ratio = f64::from(width) / f64::from(height);
    if ratio == 1.0 { 1.0 } else { (ratio * 100.0).ceil() / 100.0 }
}

/// The reference an `<i>`'s `class` holds (`fa fa-user`): `(prefix, name)`.
pub(crate) fn reference(class: &str) -> Option<(&str, &str)> {
    let mut parts = class.split_ascii_whitespace();
    let (prefix, icon) = (parts.next()?, parts.next()?);
    let name = icon.strip_prefix("fa-")?;
    (parts.next().is_none()
        && PREFIXES.contains(&prefix)
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    .then_some((prefix, name))
}

/// The pack `prefix:fa-name` is drawn from and its inline box (`None`: the
/// glyph's own).
fn find<'p>(packs: &'p IconPacks, prefix: &'p str, name: &str) -> Result<(&'p str, Option<f64>)> {
    let reference = format!("{prefix}:fa-{name}");
    let (pack_name, box_em) = if packs.get(prefix).is_some_and(|p| p.icons.contains_key(name)) {
        (prefix, None)
    } else {
        let fonts = font_packs(prefix);
        if fonts.is_empty() {
            bail!(
                "the Font Awesome icon `{reference}` in a label needs a registered icon pack named `{prefix}` with the icon `{name}` (no icons are bundled)"
            );
        }
        let registered: Vec<&str> = fonts.iter().copied().filter(|f| packs.contains_key(*f)).collect();
        ensure!(
            !registered.is_empty() || packs.contains_key(prefix),
            "the Font Awesome icon `{reference}` in a label needs a registered icon pack: `{prefix}` or Font Awesome Free's {} (Iconify JSON; no icons are bundled)",
            fonts.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(" or ")
        );
        let found = registered
            .iter()
            .copied()
            .find(|f| packs.get(*f).is_some_and(|p| p.icons.contains_key(name)));
        match found {
            Some(pack) => (pack, Some(FONT_BOX_EM)),
            None => {
                // Every pack searched: the prefix's (when registered) first.
                let searched: Vec<&str> = packs.get(prefix).map(|_| prefix).into_iter().chain(registered).collect();
                ensure!(
                    searched.len() == 1,
                    "the icon `{name}` (`{reference}`) is in none of the registered icon packs {}",
                    searched.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ")
                );
                // One pack: the error below names it.
                (searched[0], Some(FONT_BOX_EM))
            }
        }
    };
    let pack = packs
        .get(pack_name)
        .with_context(|| format!("the icon `{name}` (`{reference}`) is not in the registered icon pack `{prefix}`"))?;
    ensure!(
        pack.icons.contains_key(name),
        "the icon `{name}` (`{reference}`) is not in the registered icon pack `{pack_name}`"
    );
    Ok((pack_name, box_em))
}

/// A label icon no registered pack holds (the message names what was
/// looked for): Mermaid 13 shows the reference as written
/// (`ICON_NOT_RENDERED`).
#[derive(Debug)]
pub(crate) struct MissingIcon(pub(crate) String);

impl std::fmt::Display for MissingIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MissingIcon {}

/// The icon `prefix:fa-name` refers to (see the module documentation); a
/// [`MissingIcon`] error when no registered pack holds it.
pub(crate) fn lookup(packs: &IconPacks, prefix: &str, name: &str) -> Result<LabelIcon> {
    let (pack_name, box_em) = find(packs, prefix, name).map_err(|e| anyhow::Error::new(MissingIcon(format!("{e:#}"))))?;
    let pack = packs.get(pack_name).context("a found pack")?;
    let icon = pack.icons.get(name).context("a found icon")?;
    let paths = {
        let mut cache = packs.label_cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        cache
            .entry((pack_name.to_owned(), name.to_owned()))
            .or_insert_with(|| {
                paths(&icon.body)
                    .map(std::sync::Arc::new)
                    .map_err(|e| format!("the registered icon `{pack_name}:{name}` in a label: {e:#}"))
            })
            .clone()
            .map_err(anyhow::Error::msg)?
    };
    if paths.simplified {
        crate::engine::warn(
            crate::engine::WarningKind::UnsupportedMarkup,
            format!(
                "the registered icon `{pack_name}:{name}` in a label is drawn simplified: its body holds markup outside the drawable shapes (dropped) or `url(…)` paints (drawn in the text colour)"
            ),
        );
    }
    let view_box = pack.view_box(icon);
    Ok(LabelIcon {
        paths,
        view_box,
        box_em: box_em.unwrap_or_else(|| glyph_em(view_box.2, view_box.3)),
        spent: packs.label_bytes.clone(),
    })
}

/// What Mermaid 13's icon body converter keeps: shapes and groups.
const SHAPES: [&str; 8] = ["g", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon"];
/// Elements that draw nothing, dropped without a warning.
const SILENT: [&str; 3] = ["title", "desc", "metadata"];
/// Attributes that point at another element: dropped, the icon simplified.
const REFERENCES: [&str; 6] = ["clip-path", "mask", "filter", "marker-start", "marker-mid", "marker-end"];
/// Deeper elements are dropped (Mermaid 13's `MAX_DEPTH`).
const MAX_DEPTH: usize = 32;
/// The most elements a body keeps; the rest are dropped.
const MAX_ELEMENTS: usize = 4096;

/// An icon body rebuilt as Mermaid 13's converter (`convertBody`) does:
/// shape and group elements with checked geometry, transforms and
/// presentation attributes (a `style` declaration counts as one and wins)
/// are kept, everything else is dropped (`defs`, gradients, `use`, `image`,
/// `text`, scripts, ids, classes); a `url(…)` paint becomes `currentColor`.
/// What draws differently for it marks the result `simplified` (its
/// `ICON_SIMPLIFIED`). Each shape's paint is inline (`fill` as given or
/// inherited, else `currentColor`; `stroke` likewise, else none) so diagram
/// rules on `path` (cluster and edge-label styles) cannot repaint it, as
/// `.node .label-icon path { fill: currentColor }` intends. Differences: a
/// body that is no well-formed XML draws nothing (Mermaid's scanner keeps
/// what it read before the error); `text` is dropped (zonks draws no icon
/// text); path data with exponents is dropped.
fn paths(body: &str) -> Result<IconPaths> {
    use crate::output::dom::Fragment;
    struct Rebuild {
        nodes: Fragment,
        simplified: bool,
        elements: usize,
    }
    /// The paint a shape inherits from its groups.
    #[derive(Clone, Copy)]
    struct Inherited<'a> {
        fill: Option<&'a str>,
        stroke: Option<&'a str>,
    }
    fn walk<'a>(out: &mut Rebuild, node: roxmltree::Node<'a, 'a>, parent: crate::output::dom::NodeId, depth: usize, inherited: Inherited<'_>) {
        for child in node.children().filter(roxmltree::Node::is_element) {
            let tag = child.tag_name().name();
            let svg = child.tag_name().namespace() == Some(SVG_NS);
            if svg && SILENT.contains(&tag) {
                continue;
            }
            if !svg || !SHAPES.contains(&tag) || depth >= MAX_DEPTH || out.elements >= MAX_ELEMENTS {
                out.simplified = true;
                continue;
            }
            out.elements += 1;
            // Presentation attributes, then the `style` declarations, which win.
            let mut attrs: Vec<(&str, String)> = vec![];
            for a in child.attributes().filter(|a| a.namespace().is_none() && a.name() != "style") {
                attrs.retain(|(n, _)| *n != a.name());
                attrs.push((a.name(), a.value().to_owned()));
            }
            if let Some(style) = child.attribute("style") {
                for decl in style.split(';') {
                    if let Some((name, value)) = decl.split_once(':') {
                        let name = name.trim().to_ascii_lowercase();
                        let value = value.replace("!important", "").trim().to_owned();
                        if let Some(known) = child_attr_name(&name) {
                            attrs.retain(|(n, _)| *n != known);
                            attrs.push((known, value));
                        } else {
                            out.simplified = true;
                        }
                    }
                }
            }
            if attrs.iter().any(|(n, v)| *n == "display" && v.trim() == "none") {
                continue;
            }
            let geometry = super::path::geometry(tag).unwrap_or_default();
            let mut kept: Vec<(&str, String)> = vec![];
            let mut fill = None;
            let mut stroke = None;
            let mut drawn = true;
            for (name, value) in &attrs {
                let value = value.trim();
                if geometry.contains(name) {
                    match checked_geometry(name, value) {
                        Some(v) => kept.push((name, v)),
                        None => {
                            out.simplified = true;
                            // A shape without its path or points draws nothing.
                            drawn &= !matches!(*name, "d" | "points");
                        }
                    }
                } else if *name == "fill" || *name == "stroke" {
                    let paint = checked_paint(value).or_else(|| {
                        out.simplified = true;
                        // `url(…)` paints become `currentColor`; others drop.
                        value.starts_with("url").then(|| "currentColor".to_owned())
                    });
                    if *name == "fill" {
                        fill = paint;
                    } else {
                        stroke = paint;
                    }
                } else if *name == "transform" {
                    match checked_transform(value) {
                        Some(v) => kept.push(("transform", v)),
                        None => out.simplified = true,
                    }
                } else if REFERENCES.contains(name) {
                    out.simplified |= value != "none";
                } else if super::path::check_presentation(name, value).is_ok() {
                    kept.push((name, value.to_owned()));
                } else if PRESENTATION.contains(name) {
                    out.simplified = true;
                }
                // Ids, classes, handlers, `xmlns` and the like draw nothing.
            }
            if tag == "path" && !kept.iter().any(|(n, _)| *n == "d") {
                drawn = false;
            }
            if !drawn {
                continue;
            }
            let fill_owned = fill;
            let stroke_owned = stroke;
            let here = Inherited {
                fill: fill_owned.as_deref().or(inherited.fill),
                stroke: stroke_owned.as_deref().or(inherited.stroke),
            };
            let mut list: Vec<(&str, &str)> = kept.iter().map(|(n, v)| (*n, v.as_str())).collect();
            let style;
            if tag != "g" {
                style = format!(
                    "fill: {}; stroke: {};",
                    here.fill.unwrap_or("currentColor"),
                    here.stroke.unwrap_or("none")
                );
                list.push(("style", &style));
            }
            let id = out.nodes.append_with(parent, tag, &list);
            if tag == "g" {
                walk(out, child, id, depth + 1, here);
            } else if child.children().any(|c| c.is_element() && !SILENT.contains(&c.tag_name().name())) {
                // Shapes hold no elements that draw (`animate` and the like).
                out.simplified = true;
            }
        }
    }
    let wrapped = format!("<svg xmlns=\"{SVG_NS}\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">{body}</svg>");
    let mut out = Rebuild {
        nodes: Fragment::new(),
        simplified: false,
        elements: 0,
    };
    match roxmltree::Document::parse(&wrapped) {
        Ok(doc) => walk(&mut out, doc.root_element(), Fragment::ROOT, 0, Inherited { fill: None, stroke: None }),
        Err(_) => out.simplified = true,
    }
    let len = out.nodes.markup().len();
    Ok(IconPaths {
        nodes: out.nodes,
        len,
        simplified: out.simplified,
    })
}

const SVG_NS: &str = "http://www.w3.org/2000/svg";

/// The presentation properties a body may set (others are dropped without
/// changing how the icon draws).
const PRESENTATION: [&str; 16] = [
    "fill",
    "stroke",
    "stroke-width",
    "stroke-miterlimit",
    "stroke-dashoffset",
    "stroke-dasharray",
    "stroke-linecap",
    "stroke-linejoin",
    "opacity",
    "fill-opacity",
    "stroke-opacity",
    "fill-rule",
    "clip-rule",
    "transform",
    "display",
    "color",
];

/// A `style` declaration's property as the attribute name it sets, `None`
/// for one that is no presentation attribute.
fn child_attr_name(name: &str) -> Option<&'static str> {
    PRESENTATION.iter().copied().find(|p| *p == name)
}

/// A geometry attribute's value as kept: path data canonical (XML white
/// space collapsed, as the parser resolved character references) and
/// within the path bounds, points in pairs, other numbers plain and within
/// the coordinate bounds (sizes not negative).
fn checked_geometry(name: &str, value: &str) -> Option<String> {
    match name {
        "d" => {
            let d = value
                .split(['\t', '\n', '\r', ' '])
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            super::path::check_path(&d, true).ok().map(|_| d)
        }
        "points" => super::path::check_points(value).ok().map(|_| value.to_owned()),
        _ => {
            let size = matches!(name, "r" | "rx" | "ry" | "width" | "height");
            super::path::check_number(value)
                .ok()
                .filter(|v| !size || *v >= 0.0)
                .map(|_| value.to_owned())
        }
    }
}

/// A paint kept as written (`currentColor`, `none`, `#` hex) or as the
/// colour it parses to; `None` for anything else (`url(…)`).
fn checked_paint(value: &str) -> Option<String> {
    if super::path::check_fill(value).is_ok() {
        return Some(value.to_owned());
    }
    let color: svgtypes::Color = value.parse().ok()?;
    Some(if color.alpha == 255 {
        format!("#{:02x}{:02x}{:02x}", color.red, color.green, color.blue)
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", color.red, color.green, color.blue, color.alpha)
    })
}

/// A transform list as one `matrix(…)`, its values within the coordinate
/// bounds.
fn checked_transform(value: &str) -> Option<String> {
    let t: svgtypes::Transform = value.parse().ok()?;
    let values = [t.a, t.b, t.c, t.d, t.e, t.f];
    values.iter().all(|v| v.is_finite() && v.abs() <= 1_000_000.0).then(|| {
        format!(
            "matrix({})",
            values.iter().map(|v| crate::svg::common::number(*v)).collect::<Vec<_>>().join(" ")
        )
    })
}

#[cfg(test)]
mod tests;
