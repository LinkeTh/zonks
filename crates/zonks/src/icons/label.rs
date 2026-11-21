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
//! | `fal`, `fak` | light, kit (not in Free) | none |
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
//! the render fails). The layout is unchanged; only the glyph
//! differs.
//!
//! Font Awesome 7's CSS makes each such icon a 1.25em wide inline box (its
//! glyph centred, the font's em box from 0.875em above to 0.125em below the
//! baseline); the glyph is drawn as the registered path would be. Missing
//! packs or icons fail explicitly.
use crate::engine::IconPacks;
use anyhow::{Context, Result, bail, ensure};

/// The prefixes `replaceIconSubstring` matches (`/(fa[bklrs]?):fa-/`).
const PREFIXES: [&str; 6] = ["fa", "fab", "fak", "fal", "far", "fas"];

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
}

/// A registered icon as a label draws it: its paths (rebuilt after
/// validation, shared within the render) in its `viewBox` of `width` ×
/// `height`, and its inline box.
#[derive(Clone, Debug)]
pub(crate) struct LabelIcon {
    pub(crate) paths: std::sync::Arc<IconPaths>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// The inline box's width in em (the glyph's own, or the Font Awesome
    /// stylesheet's fixed width).
    pub(crate) box_em: f64,
    /// The render's label icon output so far ([`LabelIcon::charge`]).
    spent: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl PartialEq for LabelIcon {
    fn eq(&self, other: &Self) -> bool {
        (&self.paths.nodes, self.width, self.height, self.box_em.to_bits()) == (&other.paths.nodes, other.width, other.height, other.box_em.to_bits())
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
        glyph_em(self.width, self.height)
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

/// The icon `prefix:fa-name` refers to (see the module documentation).
pub(crate) fn lookup(packs: &IconPacks, prefix: &str, name: &str) -> Result<LabelIcon> {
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
    let icon = pack
        .icons
        .get(name)
        .with_context(|| format!("the icon `{name}` (`{reference}`) is not in the registered icon pack `{pack_name}`"))?;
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
    let (width, height) = (icon.width.unwrap_or(pack.width), icon.height.unwrap_or(pack.height));
    Ok(LabelIcon {
        paths,
        width,
        height,
        box_em: box_em.unwrap_or_else(|| glyph_em(width, height)),
        spent: packs.label_bytes.clone(),
    })
}

/// A path-only icon body (`<path d fill>` elements, as Iconify's Font
/// Awesome sets are) rebuilt from its parsed form. The paint is
/// inline (`fill` as given, else `currentColor`; no stroke) so diagram
/// rules on `path` (cluster and edge-label styles) cannot repaint it, as
/// `.node .label-icon path { fill: currentColor }` intends.
fn paths(body: &str) -> Result<IconPaths> {
    use crate::output::dom::Fragment;
    let wrapped = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{body}</svg>");
    let doc = roxmltree::Document::parse(&wrapped)?;
    let mut nodes = Fragment::new();
    for child in doc.root_element().children() {
        if child.is_text() && child.text().is_none_or(|s| s.trim().is_empty()) {
            continue;
        }
        ensure!(
            child.has_tag_name(("http://www.w3.org/2000/svg", "path")) && child.children().next().is_none(),
            "only path elements are implemented in label icons"
        );
        let mut d = None;
        let mut fill = None;
        for a in child.attributes() {
            match (a.namespace(), a.name()) {
                (None, "d") => d = Some(a.value()),
                (None, "fill") => fill = Some(a.value()),
                _ => bail!("the icon path attribute {:?} is not implemented", a.name()),
            }
        }
        // Canonical: XML white space (character references included, as
        // the parser resolved them) collapses to single spaces, so the
        // cached markup is what the SVG carries.
        let d = d
            .context("icon path data required")?
            .split(['\t', '\n', '\r', ' '])
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let d = d.as_str();
        super::path::check_path(d, true)?;
        let fill = fill.unwrap_or("currentColor");
        super::path::check_fill(fill)?;
        nodes.append_with(Fragment::ROOT, "path", &[("d", d), ("style", &format!("fill: {fill}; stroke: none;"))]);
    }
    ensure!(!nodes.children(Fragment::ROOT).is_empty(), "icon path required");
    let len = nodes.markup().len();
    Ok(IconPaths { nodes, len })
}

#[cfg(test)]
mod tests;
