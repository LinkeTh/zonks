//! Mermaid configuration resolution: a port of `config.ts` and the
//! configuration steps of `mermaidAPI.initialize`/`render` (defaults, site
//! configuration, frontmatter and `%%{init}%%` directives, sanitization and
//! per-diagram appearance). Theme variables come from `crate::theme`.
mod explicit;
pub(crate) mod js;
mod keys;
pub(crate) mod merge;
mod preprocess;
mod sanitize;
pub(crate) mod theme_values;
pub(crate) mod zonks_defaults;

pub(crate) use explicit::Explicit;
pub(crate) use keys::config_key;
#[cfg(test)]
pub(crate) use keys::config_keys;
use keys::is_config_key;
use merge::assign;
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::sync::LazyLock;

use crate::cache::Caches;

pub(crate) use preprocess::{MAX_TEXTLENGTH_EXCEEDED_MSG, Preprocessed, check_text_size, detect_type, match_front_matter, parser_input, render_text};

/// `preprocessDiagram(source)`: configuration, cleaned code and title.
pub(crate) fn preprocess_diagram(source: &str) -> Result<Preprocessed, String> {
    preprocess::preprocess(source, &is_config_key)
}

/// Mermaid 13's `securityLevel` values (D854).
pub(crate) const SECURITY_LEVELS: [&str; 3] = ["strict", "loose", "stricter"];

/// Settings that belong to `initialize()`, never to a diagram's untrusted
/// front matter or directives.
/// `imageLabels` and `linkSchemes` are integrator-only in Mermaid 13.
const INITIALIZE_ONLY: [&str; 8] = [
    "secure",
    "securityLevel",
    "startOnLoad",
    "maxTextSize",
    "suppressErrorRendering",
    "maxEdges",
    "imageLabels",
    "linkSchemes",
];

/// Whether every label of the diagram type whose configuration section is
/// `section` is read as Markdown (Mermaid 13's `markdownAlwaysOn`): the
/// section's own `markdownAlwaysOn`, else the top-level one, else the
/// type's default, on for `er`, `requirement`, `kanban`, `architecture`,
/// `mindmap` and `state` (the types that read emphasis in plain labels in
/// Mermaid 12) and off elsewhere (`class` included).
pub(crate) fn markdown_always_on(config: &Value, section: &str) -> bool {
    let read = |v: Option<&Value>| v.and_then(|v| v.get("markdownAlwaysOn")).and_then(Value::as_bool);
    read(config.get(section))
        .or_else(|| read(Some(config)))
        .unwrap_or(matches!(section, "er" | "requirement" | "kanban" | "architecture" | "mindmap" | "state"))
}

/// The `labelType` of a label read as Markdown or not.
pub(crate) fn label_type(markdown: bool) -> String {
    if markdown { "markdown" } else { "text" }.to_owned()
}

/// `sanitizeDirective` of a directive or front matter configuration.
pub(crate) fn sanitize_directive_config(config: &mut Value) {
    sanitize::sanitize_directive(config, &is_config_key);
}

/// The user configuration of a render (what renderer gates check): the
/// session's `site` configuration with the render's front matter and
/// directive configuration merged over it, sanitized as `addDirective`
/// does and without the initialize-only settings.
pub(crate) fn user_config(site: &Value, code: &Preprocessed) -> Value {
    let mut patch = code.config.clone();
    sanitize::sanitize_directive(&mut patch, &is_config_key);
    if let Value::Object(object) = &mut patch {
        for key in INITIALIZE_ONLY {
            object.remove(key);
        }
    }
    let mut config = site.clone();
    merge::merge_objects(&mut config, &patch);
    config
}

/// zonks's default configuration, compiled in from `defaults.json`.
///
/// It mirrors the pinned Mermaid's effective `defaultConfig`, keys that
/// Mermaid's own renderers never read included, so that a configuration
/// written for Mermaid sets the same keys here: `gitGraph.nodeLabel`,
/// `timeline.width`, `c4.height` (the fallback for a shape that reports no
/// height; every shape reports one), `c4.c4ShapeInRow`/`c4BoundaryInRow` (the
/// `UpdateLayoutConfig` statement sets those), the `messageMargin` of
/// `sequence`/`journey`/`timeline`, most of `state` (`dividerMargin`,
/// `sizeUnit`, `textHeight`, `titleShift`, `forkWidth`, `forkHeight`,
/// `miniPadding`, `fontSizeFactor`, `labelHeight`, `edgeLengthFactor`,
/// `compositTitleSize`), `er.layoutDirection`, `er.minEntityHeight` and the
/// `requirement.rect_*`/`text_color`/`line_height` keys. The keys of
/// Mermaid's other layout engines (`elk.*`, `layered.*`, `swimlane.*`'s lane
/// options, `architecture`'s fcose settings), of its edge animation
/// (`flowchart.stepDuration`, `stepNumbers`) and of its host page
/// (`logLevel`, `arrowMarkerAbsolute`) have no reader here either; the
/// `lineHops` keys only warn (`engine::dispatch`).
static DEFAULT_CONFIG: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("defaults.json")).expect("bundled default configuration is valid JSON"));

/// The default configuration's value at a dotted `path` (`sequence.width`).
pub(crate) fn default_value(path: &str) -> Option<&'static Value> {
    path.split('.').try_fold(&*DEFAULT_CONFIG, |v, key| v.get(key))
}

/// A numeric setting as `Number` reads a number or a string (`"800"` is
/// 800), or `default` when it is absent, of another type or not finite
/// (a warning unless absent or `null`).
pub(crate) fn number_or(value: Option<&Value>, default: f64) -> f64 {
    number_at(value, default, None)
}

/// [`number_or`] with the default configuration's value at `path`.
pub(crate) fn number_or_default(value: Option<&Value>, path: &str) -> f64 {
    number_at(value, default_value(path).map_or(0.0, js::number), Some(path))
}

/// `n`, the value of the setting `path`, warning `out-of-range-setting`
/// when it is negative; `effect` says what becomes of it.
pub(crate) fn warn_negative(n: f64, path: &str, effect: &str) -> f64 {
    if n < 0.0 {
        crate::engine::warn(
            crate::engine::WarningKind::OutOfRangeSetting,
            format!("`{path}` is {n}, below 0; {effect}"),
        );
    }
    n
}

/// [`number_or`] whose warning names the setting `path`.
pub(crate) fn number_at(value: Option<&Value>, default: f64, path: Option<&str>) -> f64 {
    let number = value
        .filter(|v| matches!(v, Value::Number(_) | Value::String(_)))
        .map(js::number)
        .filter(|n| n.is_finite());
    match (number, value) {
        (Some(n), _) => n,
        (None, None | Some(Value::Null)) => default,
        (None, Some(v)) => {
            let setting = path.map_or_else(|| "a numeric setting".to_owned(), |p| format!("`{p}`"));
            // A NaN default stands for "unset" (treemap).
            let fallback = if default.is_nan() {
                "it is ignored".to_owned()
            } else {
                format!("{default} is used")
            };
            crate::engine::warn(
                crate::engine::WarningKind::InvalidSetting,
                format!("{setting} is {v}, not a number; {fallback}"),
            );
            default
        }
    }
}

/// `assign({}, defaultConfig)`: the site configuration before `initialize`.
static DEFAULT_SITE: LazyLock<Value> = LazyLock::new(|| assign(json!({}), &DEFAULT_CONFIG));

fn is_theme(name: &Value) -> bool {
    name.as_str().is_some_and(crate::theme::is_builtin)
}

/// `theme[name].getThemeVariables(overrides)`. A derivation that fails (for
/// example on an unparsable colour override) fails, as it throws in Mermaid.
/// With overrides, a session's `caches` memoize the result (without, the
/// built-in themes' variables are computed once per process).
fn theme_variables(theme: &str, overrides: Option<&Value>, caches: Option<&Caches>) -> Result<Value, String> {
    theme_values::derived(overrides, |overrides| plain_theme_variables(theme, overrides, caches))
}

/// [`theme_variables`] of overrides without an `!important`.
fn plain_theme_variables(theme: &str, overrides: Option<&Value>, caches: Option<&Caches>) -> Result<Value, String> {
    let compute = || match crate::theme::variables(theme, overrides) {
        // A native theme paints its background behind the diagram.
        Some(Ok(variables)) if crate::theme::is_native(theme) => theme_values::check_canvas(&variables["background"]).map(|()| variables),
        Some(Ok(variables)) => Ok(variables),
        Some(Err(e)) => Err(format!("the {theme} theme's variables: {e}")),
        None => Err(format!("unknown theme {theme}")),
    };
    match (caches, overrides) {
        (Some(caches), Some(set)) if crate::theme::has_overrides(overrides) => caches.remember(
            &caches.themes,
            (theme.to_owned(), crate::cache::json_key(set)),
            compute,
            |(theme, set), variables| theme.len() + set.len() + crate::cache::json_bytes(variables),
        ),
        _ => compute(),
    }
}

/// Why `config`'s `themeVariables.THEME_COLOR_LIMIT` is refused, if it is:
/// theme derivation and the stylesheets loop up to it (`Number` coerces it),
/// so values above [`crate::engine::MAX_THEME_COLOR_LIMIT`] would bound no
/// work. Smaller values, NaN included, keep their Mermaid meaning. The value
/// is read as the layers will clean it ([`theme_values::count`]).
pub(crate) fn theme_color_limit_error(config: &Value) -> Option<String> {
    const MAX: u32 = crate::engine::MAX_THEME_COLOR_LIMIT;
    let limit = config.get("themeVariables")?.get("THEME_COLOR_LIMIT")?;
    let n = js::number_unicode_trim(&theme_values::count(limit));
    (n > f64::from(MAX)).then(|| {
        format!(
            "themeVariables.THEME_COLOR_LIMIT {} exceeds the maximum of {MAX}",
            zonks_num::number::to_string(n)
        )
    })
}

/// The largest magnitude a numeric setting may have (the paths in
/// [`UNBOUNDED_NUMBERS`] aside): sizes, paddings and margins beyond it
/// would carry the geometry built on them past what an SVG number can hold.
pub(crate) const MAX_SETTING_MAGNITUDE: f64 = 1e9;

/// The settings that are counts, sizes of the input or seeds, by key path,
/// whose range is legitimately larger than [`MAX_SETTING_MAGNITUDE`].
const UNBOUNDED_NUMBERS: [&str; 6] = [
    "maxTextSize",
    "deterministicIDSeed",
    "maxEdges",
    "handDrawnSeed",
    "architecture.seed",
    "cynefin.seed",
];

/// Settings the default configuration has no numeric value for whose readers
/// still take numbers from strings: railroad's `sanitizeNumberValue` (over
/// `config.railroad` and the `themeVariables.railroad` overrides), and the
/// treeView label size. Railroad falls back to its default on a non-finite
/// value, as Mermaid's does, and treeView refuses one itself, so only a
/// finite value beyond the bound is refused here.
const NUMERIC_STRING_PATHS: [&str; 10] = [
    "railroad.fontSize",
    "railroad.padding",
    "railroad.verticalSeparation",
    "railroad.horizontalSeparation",
    "railroad.arcRadius",
    "railroad.markerRadius",
    "railroad.strokeWidth",
    "themeVariables.railroad.fontSize",
    "themeVariables.railroad.strokeWidth",
    "themeVariables.treeView.labelFontSize",
];

/// Why `config` is refused for one of its numbers, if it is: the first
/// setting (in document order) that is not finite or whose magnitude
/// exceeds [`MAX_SETTING_MAGNITUDE`], by its key path. A string counts only
/// where its reader is numeric ([`numeric_reader`]), by what that reader
/// makes of it ([`string_number`]): `"1.7e308px"` as a font size is refused
/// as `1.7e308` is, a branch name or a URL is text.
pub(crate) fn setting_magnitude_error(config: &Value) -> Option<String> {
    // An explicit stack: front matter can nest deeply. Each entry carries
    // its depth and its key; `keys` holds the key path of the entry being
    // looked at, spelled (and looked up in the defaults) only for a value
    // that may be refused.
    // The root's key (depth 0) is never part of a path.
    let mut stack: Vec<(usize, PathKey<'_>, &Value)> = vec![(0, PathKey::Index(0), config)];
    let mut keys: Vec<PathKey<'_>> = vec![];
    while let Some((depth, key, value)) = stack.pop() {
        keys.truncate(depth.saturating_sub(1));
        if depth > 0 {
            keys.push(key);
        }
        let number = match value {
            Value::Object(map) => {
                let children = map.iter().map(|(k, v)| (depth + 1, PathKey::Key(k), v));
                stack.extend(children.rev());
                continue;
            }
            Value::Array(items) => {
                let children = items.iter().enumerate().map(|(i, v)| (depth + 1, PathKey::Index(i), v));
                stack.extend(children.rev());
                continue;
            }
            Value::Number(n) => n.as_f64(),
            // Whether the reader is numeric matters only for a number that
            // may be refused.
            Value::String(text) => string_number(text).filter(|v| refusable(*v) && numeric_reader(&keys)),
            Value::Null | Value::Bool(_) => None,
        };
        // Only a value that is not finite or beyond the smaller bound can be
        // refused.
        let Some(v) = number.filter(|v| refusable(*v)) else {
            continue;
        };
        let path = spelled_path(&keys);
        let unbounded = UNBOUNDED_NUMBERS.contains(&path.as_str());
        let bound = if unbounded { f64::MAX } else { MAX_SETTING_MAGNITUDE };
        let falls_back = NUMERIC_STRING_PATHS.contains(&path.as_str());
        let refused = if v.is_finite() { v.abs() > bound } else { !falls_back };
        if refused {
            let spelled = match value {
                Value::String(_) => value.to_string(),
                _ => zonks_num::number::to_string(v),
            };
            let range = if unbounded {
                "a finite number"
            } else {
                "a finite number of magnitude at most 1e9"
            };
            return Some(format!("configuration `{path}` {spelled} is not {range}"));
        }
    }
    None
}

/// One key of a setting's key path: an object key or an array index.
#[derive(Clone, Copy)]
enum PathKey<'a> {
    Key(&'a str),
    Index(usize),
}

/// The key path as settings are named (`themeVariables.fontSize`).
fn spelled_path(keys: &[PathKey<'_>]) -> String {
    let mut path = String::new();
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            path.push('.');
        }
        match key {
            PathKey::Key(k) => path.push_str(k),
            PathKey::Index(n) => path.push_str(&n.to_string()),
        }
    }
    path
}

/// Whether [`setting_magnitude_error`] may refuse `v` (depending on its
/// setting): it is not finite or beyond [`MAX_SETTING_MAGNITUDE`].
fn refusable(v: f64) -> bool {
    !v.is_finite() || v.abs() > MAX_SETTING_MAGNITUDE
}

/// The value at `keys` in the defaults, as a JSON pointer finds it
/// (`serde_json`'s reading of an array index: no sign, no leading zero).
fn default_at(keys: &[PathKey<'_>]) -> Option<&'static Value> {
    let index = |token: &str| -> Option<usize> {
        if token.starts_with('+') || (token.starts_with('0') && token.len() != 1) {
            return None;
        }
        token.parse().ok()
    };
    keys.iter().try_fold(&*DEFAULT_CONFIG, |target, key| match (target, key) {
        (Value::Object(map), PathKey::Key(k)) => map.get(*k),
        (Value::Object(map), PathKey::Index(i)) => map.get(&i.to_string()),
        (Value::Array(list), PathKey::Key(k)) => index(k).and_then(|i| list.get(i)),
        (Value::Array(list), PathKey::Index(i)) => list.get(*i),
        _ => None,
    })
}

/// Whether the setting at `keys` is read as a number: its default is a
/// number or a numeric string (`"16px"`, `"0.7"`: the theme's sizes and
/// widths, which the families read with `parseFloat`), or it is one of
/// [`NUMERIC_STRING_PATHS`].
fn numeric_reader(keys: &[PathKey<'_>]) -> bool {
    match default_at(keys) {
        Some(Value::Number(_)) => true,
        Some(Value::String(text)) => crate::parse::parse_float(text).is_some(),
        _ => NUMERIC_STRING_PATHS.contains(&spelled_path(keys).as_str()),
    }
}

/// The number a numeric reader can take from `text`: the larger-magnitude
/// reading of `Number(text)` (as [`js::number`] reads it) and the longest decimal prefix (as `"16px"`
/// reads, [`crate::parse::parse_float`]). That prefix omits `parseFloat`'s
/// `Infinity`: the prefix readers take nothing from it (they read none, or
/// fall back on it), while `Number("Infinity")` is still infinite. `None`
/// when neither reads a number.
fn string_number(text: &str) -> Option<f64> {
    // Both readers need a number's start (`f64::from_str` also reads `inf`,
    // `infinity` and `nan`) after white space and a sign. Control
    // characters, spaces and signs are skipped, and a non-ASCII character
    // (possibly white space) turns the refusal off, which keeps it loose.
    let start = text
        .bytes()
        .find(|&b| !b.is_ascii() || !(b <= b' ' || matches!(b, b'+' | b'-')))
        .filter(u8::is_ascii);
    if start.is_some_and(|b| !matches!(b, b'0'..=b'9' | b'.' | b'i' | b'I' | b'n' | b'N')) {
        return None;
    }
    string_number_read(text)
}

/// [`string_number`] without its quick refusal.
fn string_number_read(text: &str) -> Option<f64> {
    let whole = zonks_num::string::trim(text).parse::<f64>().ok();
    match (whole, crate::parse::parse_float(text)) {
        (Some(w), _) if !w.is_finite() => Some(w),
        (Some(w), Some(p)) => Some(if w.abs() >= p.abs() { w } else { p }),
        (w, p) => w.or(p),
    }
}

/// The keys Mermaid 13 resolves by layer (diagram text, `initialize`,
/// defaults), a section's value before the top-level one in each layer:
/// a top-level value in the diagram beats a section's from `initialize`.
const APPEARANCE_KEYS: [&str; 4] = ["theme", "look", "layout", "markdownAlwaysOn"];

fn usable_appearance(key: &str, value: &Value) -> bool {
    match key {
        "theme" => value.as_str() == Some("null") || is_theme(value),
        // A registered look (`crate::looks`); any other falls through to `default`.
        "look" => value.as_str().and_then(crate::looks::find).is_some(),
        "markdownAlwaysOn" => value.is_boolean(),
        _ => true,
    }
}

/// Mermaid's global configuration state (`config.ts`) between renders: the
/// site configuration after `initialize`. A render's directive and diagram
/// scope apply on top of it without changing it, as `render` resets them;
/// the current configuration (`updateCurrentConfig`) is computed only when a
/// render reads it.
pub(crate) struct ConfigState {
    site: Site,
    site_delta: Value,
    /// `initialize`'s options (`assign({}, options)`), before the theme's
    /// variables are derived: what the user set at the site.
    from_initialize: std::sync::Arc<Value>,
    /// What `initialize` dropped of them ([`theme_values::drop_unusable`]).
    dropped: Vec<String>,
    /// The last renders' resolved configurations, most recent first: a
    /// pure function of this state, the render's configuration and its
    /// diagram type, so `initialize` (a new state) resets it.
    resolved: std::cell::RefCell<Vec<ResolvedEntry>>,
}

/// The renders' resolved configurations [`ConfigState`] keeps.
const RESOLVED_ENTRIES: usize = 4;

/// One resolved configuration by its inputs.
struct ResolvedEntry {
    /// The render's front matter and directive configuration, as
    /// preprocessing found it (before sanitizing).
    input: Value,
    diagram_type: &'static str,
    settled: Settled,
}

/// What resolving a render's settings gives.
#[derive(Clone)]
struct Settled {
    /// The configuration, as a cache key.
    config: crate::cache::JsonText,
    /// [`setting_magnitude_error`] of `config`.
    magnitude_error: Option<String>,
    /// The settings the user set ([`Explicit`]).
    explicit: Explicit,
    /// The theme values dropped on the way ([`theme_values::drop_unusable`]).
    dropped: std::sync::Arc<[String]>,
}

/// The site configuration: [`DEFAULT_SITE`], or what `setSiteConfig(conf)`
/// makes of it (`assign(defaults, conf)`, the theme's variables in place),
/// kept as its inputs. A render builds it into its own copy of the
/// configuration ([`Site::build`]), so it is copied once per render; the
/// settings read outside a render are kept as the site holds them.
enum Site {
    Default,
    Set {
        /// `setSiteConfig`'s `conf`; with `variables`, its
        /// `themeVariables` object is left empty: [`Site::build`] replaces
        /// the merged object by `variables` anyway, and an empty object
        /// moves the key as the full one does.
        conf: Value,
        /// The theme's variables (`conf`'s theme is one).
        variables: Option<Value>,
        /// The site's `secure` and `maxTextSize` (absent ones left out).
        settings: Map<String, Value>,
    },
}

/// The site settings read outside a render.
const SITE_SETTINGS: [&str; 2] = ["secure", "maxTextSize"];

impl Site {
    /// The site configuration.
    fn build(&self) -> Cow<'static, Value> {
        match self {
            Site::Default => Cow::Borrowed(&DEFAULT_SITE),
            Site::Set { conf, variables, .. } => {
                let mut site = assign(DEFAULT_SITE.clone(), conf);
                if let Some(variables) = variables {
                    site["themeVariables"] = variables.clone();
                }
                Cow::Owned(site)
            }
        }
    }

    /// A top-level setting of [`SITE_SETTINGS`].
    fn setting(&self, key: &str) -> Option<&Value> {
        debug_assert!(SITE_SETTINGS.contains(&key));
        match self {
            Site::Default => DEFAULT_SITE.get(key),
            Site::Set { settings, .. } => settings.get(key),
        }
    }
}

/// The top-level setting `key` of `assign(DEFAULT_SITE, conf)`: `assign`
/// merges each top-level key of `conf` into the same key alone, so the
/// key's merge on its own gives it.
fn site_setting(conf: &Value, key: &str) -> Option<Value> {
    let alone = |value: &Value| {
        let mut map = Map::new();
        if let Some(v) = value.get(key) {
            map.insert(key.to_owned(), v.clone());
        }
        Value::Object(map)
    };
    assign(alone(&DEFAULT_SITE), &alone(conf)).get(key).cloned()
}

impl ConfigState {
    pub(crate) fn new() -> Self {
        Self {
            site: Site::Default,
            site_delta: json!({}),
            from_initialize: Default::default(),
            dropped: vec![],
            resolved: Default::default(),
        }
    }

    /// Drops the kept resolved configurations (with the session's caches).
    pub(crate) fn forget_resolved(&mut self) {
        self.resolved.get_mut().clear();
    }

    /// The kept entry for `input` and `diagram_type`, moved to the front.
    fn recall(&self, input: &Value, diagram_type: &str) -> Option<Settled> {
        let mut entries = self.resolved.borrow_mut();
        let i = entries
            .iter()
            .position(|e| e.diagram_type == diagram_type && crate::cache::same_text(&e.input, input))?;
        entries[..=i].rotate_right(1);
        Some(entries[0].settled.clone())
    }

    fn keep(&self, entry: ResolvedEntry) {
        let mut entries = self.resolved.borrow_mut();
        entries.truncate(RESOLVED_ENTRIES - 1);
        entries.insert(0, entry);
    }

    /// `mermaidAPI.initialize(userOptions)`.
    #[cfg(test)]
    pub(crate) fn initialize(&mut self, user: &Value) -> Result<(), String> {
        self.initialize_in(user, None)
    }

    /// Initialize site settings with theme variables memoized in a session's
    /// `caches`. Fails where Mermaid's `initialize` throws: a theme whose
    /// variables cannot be derived; the state is then unchanged.
    pub(crate) fn initialize_in(&mut self, user: &Value, caches: Option<&Caches>) -> Result<(), String> {
        let mut options = assign(json!({}), user);
        crate::theme::canonicalize(&mut options);
        let Value::Object(object) = &mut options else {
            return Ok(());
        };
        // Mermaid 13's levels are `strict`, `loose` and `stricter`; the
        // retired ones (`antiscript`, `sandbox`, `default`) and unknown
        // values render as `strict` (`engine::dispatch` warns).
        if object
            .get("securityLevel")
            .is_some_and(|level| !level.is_null() && !SECURITY_LEVELS.contains(&level.as_str().unwrap_or_default()))
        {
            object.insert("securityLevel".into(), "strict".into());
        }
        let mut dropped = vec![];
        theme_values::drop_unusable(&mut options, &mut dropped);
        let object = options.as_object_mut().expect("options is an object");
        // Legacy location of the font family.
        if js::truthy_opt(object.get("fontFamily")) && !js::truthy_opt(object.get("themeVariables").and_then(|v| v.get("fontFamily"))) {
            let family = object["fontFamily"].clone();
            let variables = object.entry("themeVariables").or_insert_with(|| json!({}));
            if !variables.is_object() {
                *variables = json!({});
            }
            variables["fontFamily"] = family;
        }
        let theme = object.get("theme").cloned();
        let named = theme.as_ref().filter(|t| is_theme(t)).and_then(Value::as_str);
        let name = named.unwrap_or_else(|| DEFAULT_CONFIG["theme"].as_str().unwrap_or("default"));
        let variables = loop {
            let overrides = object.get_mut("themeVariables");
            match theme_variables(name, overrides.as_deref(), caches) {
                Ok(variables) => break variables,
                Err(e) if theme_values::drop_underivable(&mut [overrides], &e, &mut dropped) => {}
                Err(e) => return Err(e),
            }
        };
        let from_initialize = assign(json!({}), &options);
        let object = options.as_object_mut().expect("options is an object");
        let user_overrides = crate::theme::has_overrides(object.get("themeVariables"));
        if named.is_none() && theme.as_ref().is_some_and(|t| !t.is_null() && t.as_str() != Some("null")) {
            object.insert("theme".into(), Value::from(name));
        }
        // A built-in theme's own variables reproduce themselves as overrides
        // (`builtin_variables_are_their_own_fixed_point`), so `setSiteConfig`
        // needs no second derivation of them.
        let derived = (!user_overrides && object.get("theme").is_some_and(is_theme)).then(|| variables.clone());
        object.insert("themeVariables".into(), variables);
        self.set_site(options, derived, caches)?;
        self.from_initialize = std::sync::Arc::new(from_initialize);
        self.dropped = dropped;
        Ok(())
    }

    /// `setSiteConfig(conf)`; on failure the state is unchanged. `derived`
    /// is what deriving `conf`'s theme with its `themeVariables` gives, when
    /// the caller knows it.
    fn set_site(&mut self, conf: Value, derived: Option<Value>, caches: Option<&Caches>) -> Result<(), String> {
        let variables = match conf.get("theme").filter(|t| is_theme(t)) {
            Some(_) if derived.is_some() => derived,
            Some(theme) => Some(theme_variables(
                theme.as_str().expect("a theme name is a string"),
                conf.get("themeVariables"),
                caches,
            )?),
            None => None,
        };
        let settings = SITE_SETTINGS
            .iter()
            .filter_map(|&key| Some((key.to_owned(), site_setting(&conf, key)?)))
            .collect();
        self.site_delta = assign(json!({}), &conf);
        let mut conf = conf;
        if variables.is_some()
            && let Some(merged @ Value::Object(_)) = conf.get_mut("themeVariables")
        {
            *merged = json!({});
        }
        self.site = Site::Set { conf, variables, settings };
        Ok(())
    }

    fn secure(&self) -> Vec<String> {
        self.site
            .setting("secure")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }

    /// `updateCurrentConfig(siteConfig, directives)` for the (sanitized)
    /// `directives` and the diagram `scope`; `dropped` takes the colours the
    /// diagram's theme cannot derive others from.
    fn current(&self, directives: &[Value], scope: Option<&str>, caches: Option<&Caches>, dropped: &mut Vec<String>) -> Result<Value, String> {
        // `assign({}, site)`: a settled copy of the site, settled in place
        // when the site was built for this render.
        let site = self.site.build();
        let site_theme = site.get("theme").cloned();
        let site_canvas = site.get("themeVariables").and_then(|v| v.get("background")).cloned();
        let mut cfg = match site {
            Cow::Borrowed(site) => assign(json!({}), site),
            Cow::Owned(site) => merge::assign_owned(site),
        };
        let mut sum = json!({});
        for directive in directives {
            sum = assign(sum, directive);
        }
        cfg = assign(cfg, &sum);
        self.resolve_appearance(&mut cfg, &sum, directives, scope);
        let overridden = js::truthy_opt(sum.get("theme")) || cfg.get("theme") != site_theme.as_ref();
        if overridden && cfg.get("theme").is_some_and(|t| js::truthy(t) && is_theme(t)) {
            let initialize = assign(json!({}), &self.from_initialize);
            let mut base = initialize
                .get("themeVariables")
                .filter(|v| js::truthy(v))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let mut extra = sum.get("themeVariables").cloned();
            let theme = cfg["theme"].as_str().unwrap().to_owned();
            cfg["themeVariables"] = loop {
                let variables = match &extra {
                    Some(extra) => assign(base.clone(), extra),
                    None => base.clone(),
                };
                match theme_variables(&theme, Some(&variables), caches) {
                    Ok(variables) => break variables,
                    // The diagram's colour goes first: the site's then applies.
                    Err(e) if theme_values::drop_underivable(&mut [extra.as_mut(), Some(&mut base)], &e, dropped) => {}
                    Err(e) => return Err(e),
                }
            };
        } else if let Some(canvas) = site_canvas
            && crate::theme::native_variables(&cfg).is_some()
            && let Err(e) = theme_values::check_canvas(&cfg["themeVariables"]["background"])
            && theme_values::drop_underivable(&mut [sum.get_mut("themeVariables")], &e, dropped)
        {
            // The site's theme stays, and with it its canvas.
            cfg["themeVariables"]["background"] = canvas;
        }
        Ok(cfg)
    }

    /// `resolveAppearance(cfg, sumOfDirectives)` for the diagram `scope`.
    fn resolve_appearance(&self, cfg: &mut Value, sum: &Value, directives: &[Value], scope: Option<&str>) {
        let Some(scope) = scope else {
            return;
        };
        let mut layers: Vec<&Value> = vec![sum];
        layers.extend(directives.iter().rev());
        layers.push(&self.site_delta);
        layers.push(&*DEFAULT_CONFIG);
        // The section a type reads below its own (Mermaid 13's chained
        // sections), as far as zonks resolves it: `markdownAlwaysOn`.
        let below = match scope {
            "swimlane" | "agentflow" => Some("flowchart"),
            "zenuml" => Some("sequence"),
            _ => None,
        };
        for key in APPEARANCE_KEYS {
            let below = below.filter(|_| key == "markdownAlwaysOn");
            let found = layers.iter().find_map(|layer| {
                let section = |name: &str| layer.get(name).and_then(|s| s.get(key));
                [section(scope), below.and_then(section), layer.get(key)]
                    .into_iter()
                    .flatten()
                    .find(|value| usable_appearance(key, value))
                    .cloned()
            });
            if let Some(value) = found {
                for name in [Some(scope), below].into_iter().flatten() {
                    if let Some(Value::Object(section)) = cfg.get_mut(name)
                        && section.contains_key(key)
                    {
                        section.insert(key.into(), value.clone());
                    }
                }
                cfg[key] = value;
            }
        }
    }

    /// `addDirective(directive)`'s preparation of a directive, including
    /// `updateCurrentConfig`'s `sanitize`; `dropped` takes the theme values
    /// left out.
    fn directive(&self, mut directive: Value, dropped: &mut Vec<String>) -> Value {
        theme_values::drop_unusable(&mut directive, dropped);
        let held = theme_values::Held::take(&mut directive, dropped);
        sanitize::sanitize_directive(&mut directive, &is_config_key);
        held.restore(&mut directive);
        if let Value::Object(object) = &mut directive
            && js::truthy_opt(object.get("fontFamily"))
            && !js::truthy_opt(object.get("themeVariables").and_then(|v| v.get("fontFamily")))
        {
            let family = object["fontFamily"].clone();
            let mut variables = match object.get("themeVariables") {
                Some(Value::Object(v)) => v.clone(),
                _ => Map::new(),
            };
            variables.insert("fontFamily".into(), family);
            object.insert("themeVariables".into(), Value::Object(variables));
        }
        sanitize::sanitize(&mut directive, &self.secure());
        directive
    }

    /// The site configuration's `maxTextSize` as Mermaid coerces it
    /// ([`preprocess::max_text_size`]). It is an initialize-only setting:
    /// front matter and directives cannot change it.
    pub(crate) fn max_text_size(&self) -> Result<f64, String> {
        preprocess::max_text_size(&Value::Object(
            self.site
                .setting("maxTextSize")
                .map(|v| Map::from_iter([("maxTextSize".to_owned(), v.clone())]))
                .unwrap_or_default(),
        ))
    }

    /// `getConfig()` with the given directives and diagram scope.
    fn effective_with(&self, directives: &[Value], scope: Option<&str>, caches: Option<&Caches>, dropped: &mut Vec<String>) -> Result<Value, String> {
        let mut config = merge::assign_owned(self.current(directives, scope, caches, dropped)?);
        theme_values::mark_important(&mut config);
        Ok(config)
    }

    /// `getConfig()` outside a render.
    #[cfg(test)]
    pub(crate) fn effective(&self) -> Value {
        self.effective_with(&[], None, None, &mut vec![])
            .expect("the site configuration's theme variables")
    }

    /// What one render of `source` sets after `reset()`: the combined
    /// frontmatter and directive configuration (`addDirective`) and the
    /// diagram scope (`setDiagramConfigScope`).
    fn render_layers(&self, code: &Preprocessed, dropped: &mut Vec<String>) -> (Value, Option<String>) {
        // Detection sees the preprocessed text (normalized newlines).
        let scope = code.detected.map(|d| config_key(d).to_owned());
        (self.directive(code.config.clone(), dropped), scope)
    }

    /// The configuration steps of `render(id, source)`: preprocessing,
    /// `reset`, diagram scope and the combined directive. Returns the scoped
    /// configuration the diagram renders with.
    #[cfg(test)]
    pub(crate) fn begin_render(&self, source: &str) -> Result<Value, String> {
        let code = preprocess::preprocess(source, &is_config_key)?;
        let (directive, scope) = self.render_layers(&code, &mut vec![]);
        self.effective_with(&[directive], scope.as_deref(), None, &mut vec![])
    }
}

/// The estimated bytes of a family's theme record kept in a session's
/// caches ([`Resolved::shared`]).
pub(crate) const SHARED_THEME_BYTES: usize = 16 * 1024;

/// The configuration a diagram renders with: Mermaid's `getConfig()` inside
/// `render`, after `initialize`, frontmatter and directives, with defaults and
/// theme variables applied.
pub(crate) struct Resolved<'a> {
    pub(crate) config: std::sync::Arc<Value>,
    /// What the settings resolved to (sharing `config`).
    settled: Settled,
    pub(crate) diagram_type: &'static str,
    /// The session's caches (theme variables, the painters' shared values).
    caches: Option<&'a Caches>,
    /// The render's source and its preprocessing, computed once
    /// ([`Self::code_for`]).
    source: String,
    code: Preprocessed,
}

#[cfg(test)]
impl Resolved<'static> {
    /// Resolve the configuration of one render of `source` on `state`, which
    /// stays unchanged, outside a session.
    pub(crate) fn render(state: &ConfigState, source: &str) -> Result<Self, String> {
        Resolved::render_in(state, source, None)
    }
}

impl<'a> Resolved<'a> {
    /// [`Resolved::render`] memoizing in a session's `caches`.
    #[cfg(test)]
    pub(crate) fn render_in(state: &ConfigState, source: &str, caches: Option<&'a Caches>) -> Result<Self, String> {
        let code = preprocess::preprocess(source, &is_config_key)?;
        Resolved::from_code(state, source, code, caches)
    }

    /// Resolve settings with the already-preprocessed `source`.
    /// Resolutions are kept on `state` (see [`ConfigState::recall`]) unless
    /// the session's cache budget keeps nothing.
    pub(crate) fn from_code(state: &ConfigState, source: &str, code: Preprocessed, caches: Option<&'a Caches>) -> Result<Self, String> {
        let resolved = |settled: Settled, diagram_type, code| Self {
            config: settled.config.value.clone(),
            settled,
            diagram_type,
            caches,
            source: source.to_owned(),
            code,
        };
        if let Some(diagram_type) = code.detected
            && let Some(settled) = state.recall(&code.config, diagram_type)
        {
            return Ok(resolved(settled, diagram_type, code));
        }
        let mut dropped = state.dropped.clone();
        let (directive, scope) = state.render_layers(&code, &mut dropped);
        if let Some(error) = theme_color_limit_error(&directive) {
            return Err(error);
        }
        let directives = [directive];
        let explicit = Explicit::new(state.from_initialize.clone(), std::sync::Arc::new(directives[0].clone()));
        let mut config = state.effective_with(&directives, scope.as_deref(), caches, &mut dropped)?;
        let diagram_type = code.detected.ok_or("no diagram type detected")?;
        match user_layout(state, &directives, diagram_type) {
            // The merged top-level value is already in place.
            Some(UserLayout::TopLevel) => {}
            Some(UserLayout::Section(layout)) => config["layout"] = layout,
            None => {
                if let Some(layout) = crate::diagrams::graph::data::default_layout(diagram_type) {
                    config["layout"] = Value::from(layout);
                }
            }
        }
        let magnitude_error = setting_magnitude_error(&config);
        let settled = Settled {
            config: crate::cache::JsonText::new(std::sync::Arc::new(config)),
            magnitude_error,
            explicit,
            dropped: dropped.into(),
        };
        if caches.is_none_or(Caches::keeps) {
            state.keep(ResolvedEntry {
                input: code.config.clone(),
                diagram_type,
                settled: settled.clone(),
            });
        }
        Ok(resolved(settled, diagram_type, code))
    }

    /// The settings the user set for this render ([`Explicit`]).
    pub(crate) fn explicit(&self) -> &Explicit {
        &self.settled.explicit
    }

    /// The theme values the user set that were dropped, each described.
    pub(crate) fn dropped_theme_values(&self) -> &[String] {
        &self.settled.dropped
    }

    /// [`setting_magnitude_error`] of the configuration.
    pub(crate) fn magnitude_error(&self) -> Option<&str> {
        self.settled.magnitude_error.as_deref()
    }

    /// `preprocessDiagram(source)`: the render's own preprocessing when
    /// `source` is the source it resolved, else computed for `source`.
    pub(crate) fn code_for(&self, source: &str) -> Result<Cow<'_, Preprocessed>, String> {
        if source == self.source {
            Ok(Cow::Borrowed(&self.code))
        } else {
            preprocess::preprocess(source, &is_config_key).map(Cow::Owned)
        }
    }

    /// `compute`'s value, which derives from the configuration, the render
    /// id `svg_id`, the class definitions and what `kind` names (a
    /// family's name and its other inputs as text; one value type per
    /// kind), kept in the session's caches (an estimated `bytes` beyond
    /// the key) and shared by the renders with the same inputs.
    pub(crate) fn shared<T: std::any::Any + Send + Sync>(
        &self,
        kind: &str,
        svg_id: &str,
        classes: &[crate::theme::classes::ClassDef],
        bytes: usize,
        compute: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<std::sync::Arc<T>> {
        let Some(caches) = self.caches else {
            return compute().map(std::sync::Arc::new);
        };
        let value = caches.remember(
            &caches.shared,
            (self.settled.config.clone(), kind.to_owned(), classes.to_vec(), svg_id.to_owned()),
            || compute().map(|v| std::sync::Arc::new(v) as crate::cache::SharedValue),
            |(config, kind, classes, id), _| {
                crate::cache::json_bytes(&config.value) + kind.len() + id.len() + bytes + classes.iter().map(|c| c.bytes()).sum::<usize>()
            },
        )?;
        Ok(value.downcast::<T>().expect("one value type per kind"))
    }

    /// Mermaid 12's `<style>` text of the diagram (`createUserStyles`) for
    /// the SVG element id `svg_id` (without `#`): the rules the painters'
    /// attributes are checked against.
    #[cfg(test)]
    pub(crate) fn stylesheet_with(&self, svg_id: &str, classes: &[crate::theme::classes::ClassDef]) -> anyhow::Result<String> {
        crate::theme::stylesheet::create_user_styles(&self.config, self.diagram_type, classes, svg_id).map_err(anyhow::Error::msg)
    }
}

/// The layout the user configured for a `diagram_type` render, which
/// renderers read from the top-level `layout`: the last directive (then
/// `initialize`) that sets one wins, and within one of them the diagram
/// section's `layout` (`mindmap: {layout: ...}`) wins over the top-level
/// one. Mermaid reads only the top-level key; the section key is an
/// zonks extension, so that a section layout is not silently replaced
/// by the family's default.
fn user_layout(state: &ConfigState, directives: &[Value], diagram_type: &str) -> Option<UserLayout> {
    let section = config_key(diagram_type);
    directives
        .iter()
        .rev()
        .chain(std::iter::once(&*state.from_initialize))
        .find_map(|layer| match layer.get(section).and_then(|s| s.get("layout")) {
            Some(layout) => Some(UserLayout::Section(layout.clone())),
            None => layer.get("layout").map(|_| UserLayout::TopLevel),
        })
}

/// Where [`user_layout`] found the layout.
enum UserLayout {
    TopLevel,
    Section(Value),
}

/// What a renderer receives: the user configuration (site, frontmatter and
/// directives, which renderer gates check) and the resolved one. Dereferences
/// to the user configuration, so renderers that only gate on user keys keep
/// taking `&Value`.
pub(crate) struct RenderConfig<'a> {
    pub(crate) user: Value,
    pub(crate) resolved: Resolved<'a>,
}

impl std::ops::Deref for RenderConfig<'_> {
    type Target = Value;
    fn deref(&self) -> &Value {
        &self.user
    }
}

impl RenderConfig<'_> {
    /// The settings the user set for this render: whether a key such as
    /// `kanban.sectionWidth` was written (then it keeps Mermaid's meaning)
    /// or comes from the defaults (then a [`zonks_defaults`] value may
    /// apply). See [`Explicit`].
    pub(crate) fn explicit(&self) -> &Explicit {
        self.resolved.explicit()
    }

    /// See [`Resolved::code_for`].
    pub(crate) fn code_for(&self, source: &str) -> anyhow::Result<Cow<'_, Preprocessed>> {
        self.resolved.code_for(source).map_err(anyhow::Error::msg)
    }
}

#[cfg(test)]
mod style_tests;

#[cfg(test)]
mod layout_tests;

#[cfg(test)]
mod magnitude_tests;
#[cfg(test)]
mod site_tests;
