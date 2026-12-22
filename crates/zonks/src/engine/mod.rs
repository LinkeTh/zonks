//! Stateful native engine boundary. The session holds inputs (site
//! configuration, fonts, icon packs, clock, layout width, background) and
//! caches that only memoize (`crate::cache`); every render starts from fresh
//! per-diagram state (ids, counters, random streams, the resolved
//! configuration), so the same input and options render the same bytes,
//! whatever was rendered before. `initialize` replaces site configuration
//! and failures cannot poison later calls.
mod dispatch;
mod error;
mod preprocess;
#[cfg(test)]
mod tests;
mod warning;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The widest layout width [`EngineSession::set_width`] accepts.
const MAX_WIDTH: f64 = 100_000.0;

pub use crate::cache::DEFAULT_CACHE_BUDGET;
pub(crate) use error::EngineError;
pub use error::{EdgeSite, ErrorCategory, Location, RenderError, Sites};
pub(crate) use preprocess::{diagram_head, preprocess};
#[cfg(test)]
pub(crate) use warning::collect as collect_warnings;
pub use warning::{Warning, WarningKind};
pub(crate) use warning::{position, warn, warn_at, warn_collapsed};

/// Resolved static Iconify data, registered instead of executable loaders.
/// `name` is the prefix diagrams use (`name:icon`). Font Awesome references
/// in labels (`fa:fa-user`, `fab:fa-github`) draw from the pack named by
/// their prefix when it has the icon, as Mermaid's `replaceIconSubstring`
/// looks them up, else from Font Awesome Free's Iconify packs registered
/// under their own prefixes (`fa7-solid` for `fa`/`fas`, `fa7-regular` for
/// `far`, `fa7-brands` for `fab`) in place of the Font Awesome stylesheet.
/// No pack is bundled.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredIconPack {
    pub name: String,
    pub data: IconPackData,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct IconPackData {
    pub prefix: String,
    pub width: u32,
    pub height: u32,
    /// The default `viewBox` offsets (Iconify's `left`, `top`; 0 when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<i32>,
    pub icons: std::collections::BTreeMap<String, IconData>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct IconData {
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<i32>,
}

/// The default work budget per 50,000 characters of `maxTextSize`, in
/// units of deterministic work (layout searches, sweeps, moves, merges and
/// pairwise counts, shaped text, block sizing, the output's size;
/// [`zonks_flow::meter`]): 2^25. A render's default budget
/// ([`WorkBudget::Default`]) is this times `maxTextSize / 50,000` when the
/// session's `maxTextSize` (an initialize-only setting) is larger than
/// Mermaid's default of 50,000, else this (also for a `maxTextSize` that
/// coerces to NaN). A layout's units stand for about 40 ns each
/// ([`zonks_flow::meter`]), so this is about 1.3 s of layout; over whole
/// renders (text, output) units track time only within about an order of
/// magnitude.
pub const DEFAULT_WORK_BUDGET: u64 = 1 << 25;
/// The `maxTextSize` [`DEFAULT_WORK_BUDGET`] is the budget for (Mermaid's
/// default).
pub const DEFAULT_MAX_TEXT_SIZE: f64 = 50_000.0;

/// How much work a render may spend ([`EngineSession::set_work_budget`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkBudget {
    /// [`DEFAULT_WORK_BUDGET`], scaled with the session's `maxTextSize`.
    #[default]
    Default,
    /// This many units, whatever `maxTextSize` is.
    Units(u64),
    /// No limit.
    Unlimited,
}

impl WorkBudget {
    /// The units this budget allows a render under `max_text_size` (the
    /// session's, as Mermaid coerces it); `None` for no limit.
    pub fn units(self, max_text_size: f64) -> Option<u64> {
        match self {
            WorkBudget::Default => {
                let scale = if max_text_size > DEFAULT_MAX_TEXT_SIZE {
                    max_text_size / DEFAULT_MAX_TEXT_SIZE
                } else {
                    1.0
                };
                // Saturating (`as` clamps, and the scale is finite or +inf).
                Some((DEFAULT_WORK_BUDGET as f64 * scale) as u64)
            }
            WorkBudget::Units(units) => Some(units),
            WorkBudget::Unlimited => None,
        }
    }
}
/// Bytes of SVG output per work unit.
const OUTPUT_BYTES_PER_UNIT: usize = 8;
/// The largest source a render reads, in UTF-8 bytes (larger ones fail
/// with category `Preprocess`: `source exceeds 1 MiB`).
pub const MAX_SOURCE_BYTES: usize = 1024 * 1024;
/// The most icons (aliases included) one pack holds.
pub const MAX_PACK_ICONS: usize = 4096;
/// The most icon body bytes one pack holds (aliases' copies included).
pub const MAX_PACK_BYTES: usize = 4 * 1024 * 1024;
/// The most bytes one icon's body holds.
pub const MAX_ICON_BODY_BYTES: usize = 256 * 1024;
/// The most icon packs a session holds.
pub const MAX_ICON_PACKS: usize = 64;
/// The most icon body bytes all of a session's packs hold together
/// (aliases' copies included).
pub const MAX_ICON_BYTES: usize = 16 * 1024 * 1024;
/// The largest `themeVariables.THEME_COLOR_LIMIT` (the palette size theme
/// derivation and the stylesheets loop over; Mermaid's default is 12) a
/// configuration, front matter or directive may set.
pub const MAX_THEME_COLOR_LIMIT: u32 = 256;

/// The registered packs by name.
pub(crate) type PackMap = std::collections::BTreeMap<String, IconPackData>;

/// A render's validated label icon paths by pack and icon (or why the
/// icon cannot be drawn).
type LabelCache = std::collections::BTreeMap<(String, String), std::result::Result<std::sync::Arc<crate::icons::label::IconPaths>, String>>;

/// A registered icon as `append_icon_svg` draws it: its `viewBox`
/// (Iconify's `left top width height`) and body.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RegisteredSvg<'a> {
    pub(crate) view_box: (i32, i32, u32, u32),
    pub(crate) body: &'a str,
}

/// The registered packs as one render reads them, with the label icons it
/// validated (`icons::label`: each icon parsed once per render, its paths
/// shared) and the label icon output it has spent.
pub(crate) struct IconPacks {
    packs: std::sync::Arc<PackMap>,
    pub(crate) label_cache: std::sync::Mutex<LabelCache>,
    pub(crate) label_bytes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl IconPacks {
    pub(crate) fn new(packs: std::sync::Arc<PackMap>) -> Self {
        Self {
            packs,
            label_cache: Default::default(),
            label_bytes: Default::default(),
        }
    }

    /// `getIconSVG`'s registered icon: the pack `prefix`'s icon `name` as
    /// `append_icon_svg` draws it (`viewBox` and body, checked
    /// as `icons::path::viewport` allows) and its content box `size` pixels square; `None`
    /// when the pack lacks it (Mermaid's `isIconAvailable`; Mermaid draws
    /// its built-in or unknown icon), and with an `unsupported-markup`
    /// warning when its body is outside that allow-list (drawn as unknown).
    pub(crate) fn registered(&self, prefix: &str, name: &str, size: f64) -> Option<(RegisteredSvg<'_>, crate::svg::Bounds)> {
        let pack = self.packs.get(prefix)?;
        let data = pack.icons.get(name)?;
        let view_box = pack.view_box(data);
        match crate::icons::path::viewport(&data.body, view_box, size) {
            Ok(bbox) => Some((RegisteredSvg { view_box, body: &data.body }, bbox)),
            Err(e) => {
                warn(
                    WarningKind::UnsupportedMarkup,
                    format!("the registered icon `{prefix}:{name}` draws as the unknown icon: {e:#}"),
                );
                None
            }
        }
    }
}

impl std::ops::Deref for IconPacks {
    type Target = PackMap;
    fn deref(&self) -> &PackMap {
        &self.packs
    }
}

/// No registered packs (tests of families that take some).
#[cfg(test)]
pub(crate) static NO_ICON_PACKS: std::sync::LazyLock<IconPacks> = std::sync::LazyLock::new(|| IconPacks::new(Default::default()));

impl IconPackData {
    /// `icon`'s `viewBox` (`left`, `top`, `width`, `height`): its own
    /// values, else the pack's, else Iconify's defaults (0, 0).
    pub(crate) fn view_box(&self, icon: &IconData) -> (i32, i32, u32, u32) {
        (
            icon.left.or(self.left).unwrap_or(0),
            icon.top.or(self.top).unwrap_or(0),
            icon.width.unwrap_or(self.width),
            icon.height.unwrap_or(self.height),
        )
    }

    /// An Iconify JSON icon set (`IconifyJSON`, e.g. an `@iconify-json/*`
    /// package's `icons.json`) as static pack data. Metadata (`info`,
    /// `categories`, `chars`, …) is ignored; the default size is Iconify's
    /// 16×16; an alias without transformations becomes a copy of its
    /// parent with its own `viewBox` values (`width`, `height`, `left`,
    /// `top`) over the parent's. Rotations and flips of an icon or alias are
    /// not implemented and fail.
    pub fn from_iconify_json(text: &str) -> Result<Self> {
        use anyhow::Context;
        use serde_json::Map;
        let value: Value = serde_json::from_str(text).context("not JSON")?;
        let set = value.as_object().context("an Iconify set is a JSON object")?;
        const METADATA: [&str; 10] = [
            "info",
            "lastModified",
            "categories",
            "themes",
            "prefixes",
            "suffixes",
            "chars",
            "not_found",
            "provider",
            "hidden",
        ];
        for key in set.keys() {
            ensure!(
                METADATA.contains(&key.as_str()) || ["prefix", "icons", "aliases", "width", "height", "left", "top"].contains(&key.as_str()),
                "the Iconify property {key:?} is not implemented"
            );
        }
        let dimension = |object: &Map<String, Value>, key: &str| -> Result<Option<u32>> {
            object
                .get(key)
                .map(|v| {
                    v.as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .with_context(|| format!("the Iconify {key} {v} is not a whole number"))
                })
                .transpose()
        };
        let offset = |object: &Map<String, Value>, key: &str| -> Result<Option<i32>> {
            object
                .get(key)
                .map(|v| {
                    v.as_i64()
                        .and_then(|n| i32::try_from(n).ok())
                        .with_context(|| format!("the Iconify {key} {v} is not a whole number"))
                })
                .transpose()
        };
        // Rotations and flips change the drawing.
        let plain = |object: &Map<String, Value>, what: &str| -> Result<()> {
            for (key, neutral) in [("rotate", json!(0)), ("hFlip", json!(false)), ("vFlip", json!(false))] {
                ensure!(
                    object.get(key).is_none_or(|v| *v == neutral),
                    "{what}: the Iconify {key} is not implemented"
                );
            }
            Ok(())
        };
        plain(set, "the icon set")?;
        let prefix = set
            .get("prefix")
            .and_then(Value::as_str)
            .context("an Iconify set needs a prefix")?
            .to_owned();
        let width = dimension(set, "width")?.unwrap_or(16);
        let height = dimension(set, "height")?.unwrap_or(16);
        let mut icons = std::collections::BTreeMap::new();
        let entries = set.get("icons").and_then(Value::as_object).context("an Iconify set needs icons")?;
        for (name, icon) in entries {
            let icon = icon.as_object().with_context(|| format!("the icon {name:?} is not an object"))?;
            for key in icon.keys() {
                ensure!(
                    ["body", "width", "height", "left", "top", "rotate", "hFlip", "vFlip", "hidden"].contains(&key.as_str()),
                    "the icon {name:?}: the Iconify property {key:?} is not implemented"
                );
            }
            plain(icon, &format!("the icon {name:?}"))?;
            let body = icon
                .get("body")
                .and_then(Value::as_str)
                .with_context(|| format!("the icon {name:?} needs a body"))?;
            icons.insert(
                name.clone(),
                IconData {
                    body: body.to_owned(),
                    width: dimension(icon, "width")?,
                    height: dimension(icon, "height")?,
                    left: offset(icon, "left")?,
                    top: offset(icon, "top")?,
                },
            );
        }
        // The budgets hold before any alias's body is copied.
        let mut bytes: usize = icons.values().map(|i: &IconData| i.body.len()).sum();
        ensure!(bytes <= MAX_PACK_BYTES, "icon data budget exceeded");
        let aliases = match set.get("aliases") {
            Some(v) => v.as_object().context("Iconify aliases are an object")?.clone(),
            None => Map::new(),
        };
        ensure!(icons.len() + aliases.len() <= MAX_PACK_ICONS, "invalid icon pack inventory");
        for name in aliases.keys() {
            // The chain to an icon (Iconify's own depth limit is 36).
            let mut at = name;
            let mut dimensions = (None, None, None, None);
            for _ in 0..36 {
                let alias = aliases
                    .get(at)
                    .and_then(Value::as_object)
                    .with_context(|| format!("the alias {at:?} is not an object"))?;
                for key in alias.keys() {
                    ensure!(
                        ["parent", "width", "height", "left", "top", "rotate", "hFlip", "vFlip", "hidden"].contains(&key.as_str()),
                        "the alias {at:?}: the Iconify property {key:?} is not implemented"
                    );
                }
                plain(alias, &format!("the alias {at:?}"))?;
                dimensions.0 = dimensions.0.or(dimension(alias, "width")?);
                dimensions.1 = dimensions.1.or(dimension(alias, "height")?);
                dimensions.2 = dimensions.2.or(offset(alias, "left")?);
                dimensions.3 = dimensions.3.or(offset(alias, "top")?);
                at = alias
                    .get("parent")
                    .and_then(Value::as_str)
                    .and_then(|p| entries.get_key_value(p).or(aliases.get_key_value(p)))
                    .map(|(k, _)| k)
                    .with_context(|| format!("the alias {at:?} has no known parent"))?;
                if let Some(icon) = icons.get(at) {
                    bytes += icon.body.len();
                    ensure!(bytes <= MAX_PACK_BYTES, "icon data budget exceeded");
                    let copy = IconData {
                        body: icon.body.clone(),
                        width: dimensions.0.or(icon.width),
                        height: dimensions.1.or(icon.height),
                        left: dimensions.2.or(icon.left),
                        top: dimensions.3.or(icon.top),
                    };
                    icons.insert(name.clone(), copy);
                    break;
                }
            }
            ensure!(icons.contains_key(name), "the alias {name:?} does not reach an icon");
        }
        Ok(Self {
            prefix,
            width,
            height,
            left: offset(set, "left")?,
            top: offset(set, "top")?,
            icons,
        })
    }
}

/// One engine: site configuration, fonts, icon packs and render settings,
/// with caches a long-lived session reuses across renders (shaped text,
/// theme variables with overrides, the paint derived from them) under one
/// byte budget. Every render starts from fresh per-diagram state and renders the same
/// bytes as in a fresh session. A session has one owner at a time (it is
/// `Send`, not `Sync`).
pub struct EngineSession {
    configuration: Value,
    /// Mermaid's configuration state after `initialize`; renders resolve on
    /// it without changing it.
    config_state: crate::config::ConfigState,
    initialization_error: Option<String>,
    fonts: crate::fonts::FontSet,
    /// The clock (milliseconds since the Unix epoch); `None`: the system
    /// clock.
    now_unix_ms: Option<i64>,
    /// The width a diagram is laid out for, where a family needs one.
    width: Option<f64>,
    /// The root's `background-color`.
    background: Option<String>,
    /// Whether the used fonts are embedded as `@font-face` rules.
    embed_fonts: bool,
    icon_packs: std::sync::Arc<PackMap>,
    caches: crate::cache::Caches,
    /// The work units a render may spend.
    work_budget: WorkBudget,
    /// The work units the last render spent.
    last_work: u64,
    /// The last render's warnings.
    warnings: Vec<Warning>,
    /// Whether layered layouts run their quality passes
    /// (`zonks_flow::LayoutOptions::refinement`).
    layout_refinement: bool,
}
std::thread_local! {
    /// The render's `layout_refinement` on its thread (`render_svg`), read
    /// where the families build their layout options.
    static LAYOUT_REFINEMENT: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}
/// Whether the render on this thread runs the layered layouts' quality
/// passes ([`EngineSession::set_layout_refinement`]).
pub(crate) fn layout_refinement() -> bool {
    LAYOUT_REFINEMENT.with(std::cell::Cell::get)
}
// A session moves between threads (one owner at a time).
const _: fn() = || {
    fn send<T: Send>() {}
    send::<EngineSession>();
};
impl EngineSession {
    /// The supplied set is the entire font universe; this never discovers
    /// fonts or supplements a caller's explicit resources with bundled assets.
    pub fn new(fonts: impl Into<crate::fonts::FontSet>) -> Self {
        let fonts = fonts.into();
        Self {
            configuration: json!({}),
            config_state: crate::config::ConfigState::new(),
            initialization_error: None,
            fonts,
            now_unix_ms: None,
            width: None,
            background: None,
            embed_fonts: true,
            icon_packs: Default::default(),
            caches: crate::cache::Caches::new(DEFAULT_CACHE_BUDGET),
            work_budget: WorkBudget::Default,
            last_work: 0,
            warnings: Vec::new(),
            layout_refinement: true,
        }
    }
    /// Sets the work units each render may spend
    /// ([`WorkBudget::Default`] unless set: [`DEFAULT_WORK_BUDGET`] scaled
    /// with `maxTextSize`; an explicit number of units is not scaled). A
    /// render beyond it fails with [`ErrorCategory::LimitExceeded`] instead
    /// of running on; within it, the output does not depend on the budget.
    /// The units are deterministic: the same input and settings spend the
    /// same units on every machine and target, warm session or fresh.
    pub fn set_work_budget(&mut self, budget: WorkBudget) {
        self.work_budget = budget;
    }
    /// The work budget as set.
    pub fn work_budget(&self) -> WorkBudget {
        self.work_budget
    }
    /// The units the next render may spend (`None`: no limit): the budget
    /// as set, a default one scaled with the session's `maxTextSize`
    /// (initialize-only: no diagram's front matter or directives change
    /// it).
    pub fn effective_work_budget(&self) -> Option<u64> {
        // A `maxTextSize` the render fails on scales nothing.
        let max_text_size = self.config_state.max_text_size().unwrap_or(DEFAULT_MAX_TEXT_SIZE);
        self.work_budget.units(max_text_size)
    }
    /// The work units the last render spent: the same on every run for a
    /// render that completes. For one that failed, what it spent up to
    /// where it stopped: the same on every run and just over the budget.
    pub fn last_render_work(&self) -> u64 {
        self.last_work
    }
    /// The last [`render_svg`](Self::render_svg)'s warnings: input it
    /// accepted with a fallback (a mistyped setting's default, markup drawn
    /// as text, an ignored title), in the order met. A failed render keeps
    /// those met before it stopped.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
    /// Replaces the session's fonts (anything `Into<FontSet>`) for every
    /// later render and empties its caches (shaped text is keyed on the
    /// font set); renders then equal a fresh session's with these fonts.
    pub fn set_fonts(&mut self, fonts: impl Into<crate::fonts::FontSet>) {
        self.fonts = fonts.into();
        self.caches.clear();
        self.config_state.forget_resolved();
    }
    /// The byte budget of the session's caches ([`DEFAULT_CACHE_BUDGET`]
    /// unless set), over estimated entry sizes; a cache that would exceed
    /// it is cleared. Clears the caches; 0 keeps nothing.
    pub fn set_cache_budget(&mut self, bytes: usize) {
        self.caches = crate::cache::Caches::new(bytes);
        self.config_state.forget_resolved();
    }
    /// Empties the session's caches (renders stay the same, only slower
    /// until they fill again).
    pub fn clear_caches(&mut self) {
        self.caches.clear();
        self.config_state.forget_resolved();
    }
    /// The estimated bytes the session's caches hold.
    pub fn cache_bytes(&self) -> usize {
        self.caches.used()
    }
    /// Pins the clock date-relative output reads (gantt's today marker and
    /// relative dates), in milliseconds since the Unix epoch; `None` uses the
    /// system clock.
    pub fn set_clock(&mut self, now_unix_ms: Option<i64>) -> std::result::Result<(), RenderError> {
        if now_unix_ms.is_some_and(|ms| ms.unsigned_abs() > 8_640_000_000_000_000) {
            return Err(RenderError::new(ErrorCategory::Configuration, "clock outside the representable dates"));
        }
        self.now_unix_ms = now_unix_ms;
        Ok(())
    }
    /// The width diagrams are laid out for, in pixels, where a family needs
    /// one: a gantt chart's width without `gantt.useWidth` (default 1200)
    /// and the width C4 diagrams wrap their shapes at (default 1440).
    pub fn set_width(&mut self, width: Option<f64>) -> std::result::Result<(), RenderError> {
        if width.is_some_and(|w| !(w.is_finite() && (1.0..=MAX_WIDTH).contains(&w))) {
            return Err(RenderError::new(
                ErrorCategory::Configuration,
                format!("width must be between 1 and {MAX_WIDTH} pixels"),
            ));
        }
        self.width = width;
        Ok(())
    }
    /// Paints `color` (a CSS colour as
    /// [`zonks_html::style_attribute::is_colour`] reads it, not built on
    /// `currentColor`) behind every diagram: a
    /// `background-color` on the root `<svg>` style. `None` uses the effective theme canvas
    /// (transparent for Mermaid themes).
    pub fn set_background(&mut self, color: Option<String>) -> std::result::Result<(), RenderError> {
        if let Some(color) = &color {
            crate::output::check_background(color).map_err(|e| RenderError::new(ErrorCategory::Configuration, format!("{e:#}")))?;
        }
        self.background = color;
        Ok(())
    }
    /// Registers resolved static data under `pack.name` (replacing a pack of
    /// that name); production never executes foreign loaders. A pack beyond
    /// the limits ([`MAX_ICON_PACKS`], [`MAX_PACK_ICONS`],
    /// [`MAX_PACK_BYTES`], [`MAX_ICON_BYTES`]) or with invalid names or
    /// dimensions fails with a [`RenderError`] of category `Configuration`.
    pub fn register_icon_pack(&mut self, pack: RegisteredIconPack) -> std::result::Result<(), RenderError> {
        self.check_icon_pack(&pack)
            .map_err(|e| RenderError::new(ErrorCategory::Configuration, format!("icon pack {:?}: {e:#}", pack.name)))?;
        std::sync::Arc::make_mut(&mut self.icon_packs).insert(pack.name, pack.data);
        Ok(())
    }
    /// Why `pack` cannot be registered in this session, if it cannot.
    fn check_icon_pack(&self, pack: &RegisteredIconPack) -> Result<()> {
        let name = |s: &str| !s.is_empty() && s.len() <= 128 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let dimension = |n: u32| (1..=4096).contains(&n);
        ensure!(name(&pack.name) && name(&pack.data.prefix), "invalid icon pack name");
        ensure!(
            self.icon_packs.contains_key(&pack.name) || self.icon_packs.len() < MAX_ICON_PACKS,
            "too many icon packs"
        );
        ensure!(dimension(pack.data.width) && dimension(pack.data.height), "invalid icon pack dimensions");
        ensure!(
            !pack.data.icons.is_empty() && pack.data.icons.len() <= MAX_PACK_ICONS,
            "invalid icon pack inventory"
        );
        for (id, icon) in &pack.data.icons {
            ensure!(
                name(id) && !icon.body.is_empty() && icon.body.len() <= MAX_ICON_BODY_BYTES && !icon.body.contains('\0'),
                "invalid icon body/name"
            );
            ensure!(
                icon.width.is_none_or(dimension) && icon.height.is_none_or(dimension),
                "invalid icon dimensions"
            );
        }
        let bytes: usize = pack.data.icons.values().map(|i| i.body.len()).sum();
        let previous: usize = self
            .icon_packs
            .iter()
            .filter(|(name, _)| **name != pack.name)
            .flat_map(|(_, p)| p.icons.values())
            .map(|i| i.body.len())
            .sum();
        ensure!(bytes <= MAX_PACK_BYTES && previous + bytes <= MAX_ICON_BYTES, "icon data budget exceeded");
        Ok(())
    }
    pub fn icon_pack(&self, name: &str) -> Option<&IconPackData> {
        self.icon_packs.get(name)
    }
    /// Unregisters the pack registered under `name`; whether there was one.
    pub fn remove_icon_pack(&mut self, name: &str) -> bool {
        // No copy of the other packs when there is nothing to remove.
        self.icon_packs.contains_key(name) && std::sync::Arc::make_mut(&mut self.icon_packs).remove(name).is_some()
    }
    /// Unregisters every icon pack.
    pub fn clear_icon_packs(&mut self) {
        self.icon_packs = Default::default();
    }
    pub fn initialize(&mut self, config: Option<&Value>) {
        self.configuration = config.cloned().unwrap_or_else(|| json!({}));
        crate::theme::canonicalize(&mut self.configuration);
        self.initialization_error = if self.configuration.is_object() {
            crate::config::theme_color_limit_error(&self.configuration)
        } else {
            Some("initialize configuration must be an object".into())
        };
        self.config_state = crate::config::ConfigState::new();
        // A refused colour limit is not applied (its theme would loop over it).
        if self.initialization_error.is_none() {
            self.initialization_error = self.config_state.initialize_in(&self.configuration, Some(&self.caches)).err();
        }
    }
    /// Embeds the faces the SVG's text uses (each subset to the characters
    /// it draws, as `@font-face` rules with `data:` URLs) so viewers draw
    /// it with the fonts it was laid out with; on by default.
    pub fn set_embed_fonts(&mut self, embed: bool) {
        self.embed_fonts = embed;
    }
    /// Runs the layered layouts' quality passes on top of their base
    /// layout (`zonks_flow::LayoutOptions::refinement`); on by default. Off,
    /// layouts are faster and may take more crossings and bends: for
    /// measuring the base layout.
    pub fn set_layout_refinement(&mut self, refine: bool) {
        self.layout_refinement = refine;
    }
    /// Renders one diagram to SVG (well-formed XML) or a [`RenderError`];
    /// the bytes equal a fresh session's with the same settings.
    pub fn render_svg(&mut self, source: &str, render_id: &str) -> std::result::Result<String, RenderError> {
        let meter = std::sync::Arc::new(zonks_flow::meter::Meter::new(self.effective_work_budget()));
        // A panic (caught by the caller) leaves none.
        self.warnings.clear();
        let result = {
            // Restores the thread's flag even when the render panics (and the panic is caught).
            struct Restore(bool);
            impl Drop for Restore {
                fn drop(&mut self) {
                    LAYOUT_REFINEMENT.with(|r| r.set(self.0));
                }
            }
            let _restore = Restore(LAYOUT_REFINEMENT.with(|r| r.replace(self.layout_refinement)));
            let (result, warnings) = warning::collect(|| {
                zonks_flow::meter::scope(Some(meter.clone()), || {
                    zonks_html::label::markup_memo(|| self.render_metered(source, render_id))
                })
            });
            self.warnings = warnings;
            result
        };
        self.last_work = meter.spent();
        // A crossed limit fails the render whatever its result: a charge
        // that failed inside a fallback may have been taken for an
        // ordinary failure.
        if meter.exceeded() {
            let stage = meter.stage().map_or("render", |s| s.as_str());
            let mut error = RenderError::new(
                ErrorCategory::LimitExceeded,
                format!(
                    "the render exceeded its work budget of {} units ({stage}); \
                     the diagram is too large or too complex for it",
                    meter.limit()
                ),
            );
            error.sites.stage = Some(stage.to_owned());
            return Err(error);
        }
        result
    }
    fn render_metered(&mut self, source: &str, render_id: &str) -> std::result::Result<String, RenderError> {
        // One check for every renderer, before the source is read: the ID
        // is written into element ids, fragment URLs and the stylesheet's
        // scope.
        crate::check_render_id(render_id)?;
        let mut svg = self.render_diagram(source, render_id).map_err(RenderError::from_engine)?;
        // The document's size stands for the measuring and painting that
        // built it (linear in it, not charged on the way, but for the pixel
        // look's cell rows, `looks::geometry::pixel`); a crossed limit
        // fails the render.
        let _ = zonks_flow::meter::charge((svg.len() / OUTPUT_BYTES_PER_UNIT) as u64, zonks_flow::meter::Stage::Output);
        // Every renderer writes well-formed XML (the SVG tree's serializer,
        // or text with its attribute white space as references).
        debug_assert!(
            roxmltree::Document::parse(&svg).is_ok(),
            "a renderer wrote SVG that is not well-formed XML"
        );
        if self.embed_fonts && !zonks_flow::meter::current().is_some_and(|m| m.exceeded()) {
            // Embedding is on by default: what it cannot resolve leaves the
            // SVG as rendered, not the render failed. It is not charged to
            // the work budget (jdi #360): it is linear in the output, which
            // the `Output` charge above stands for, and its font data is
            // bounded by `MAX_EMBEDDED_BYTES`, so a render that fits its
            // budget keeps its fonts and spends the same units either way.
            let fonts = crate::fonts::RenderFonts::new(&self.fonts, Some(&self.caches));
            match zonks_flow::meter::scope(None, || crate::output::embed_fonts(&svg, &fonts)) {
                Ok(std::borrow::Cow::Owned(embedded)) => svg = embedded,
                Ok(std::borrow::Cow::Borrowed(_)) => {}
                Err(e) => warn(WarningKind::FontsNotEmbedded, format!("the fonts are not embedded: {e:#}")),
            }
        }
        Ok(svg)
    }
}
