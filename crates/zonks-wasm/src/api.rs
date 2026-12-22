//! The JavaScript boundary as plain data: [`RenderOptions`] in (JSON with
//! camelCase keys, unknown keys rejected), SVG or an error object out.
//!
//! Two ways to render: [`render`], one fresh engine session per call (as
//! [`zonks::Options::render`]), and a [`Renderer`], one long-lived session
//! that keeps its fonts, icon packs and caches between renders and renders
//! the same bytes as a fresh session with the same settings.
//!
//! Error objects carry [`RenderError`]'s typed fields: `category`
//! ([`ErrorCategory::as_str`] names), `message` (the cause), `display` (the
//! combined text), `location` (`{line, column}`, 1-based, columns in
//! characters), `node`, `edge` (`{id, from, to}`), `subgraph`, `config`,
//! `stage`, `diagram` and `configured`; absent fields are `null`.
use serde::Deserialize;
use serde_json::{Map, Value, json};
use zonks::engine::{EngineSession, IconPackData, RegisteredIconPack};
use zonks::fonts::FontSet;
use zonks::{ErrorCategory, RenderError};

/// What a caller may set for one render; everything else is
/// [`zonks::Options`]' default (render id `mermaid`, no background, no
/// icon packs). The fonts are the host's ([`font_set`]), not an option.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RenderOptions {
    /// The SVG's `id` and the prefix of its generated ids.
    pub id: Option<String>,
    /// Mermaid site configuration (as `mermaid.initialize` takes it).
    pub config: Option<Map<String, Value>>,
    /// A CSS colour painted behind the diagram.
    pub background: Option<String>,
    /// The layout width where a family needs one (gantt, C4).
    pub width: Option<f64>,
    /// The clock in milliseconds since the Unix epoch (an integer); the
    /// host's clock when absent.
    pub now_unix_ms: Option<i64>,
    /// Embeds the faces the text uses, subset to their characters, as
    /// `@font-face` rules; on when absent.
    #[serde(default = "embed_by_default")]
    pub embed_fonts: bool,
    /// Resolved icon packs (`{name, data}`, as [`icon_pack_from_iconify`]
    /// returns them; `null` is none) for [`render`]. A [`Renderer`] refuses
    /// the key, even `null`: its packs are registered once
    /// ([`Renderer::register_icon_pack`]). The outer `Option` is whether the
    /// key is present.
    #[serde(default, deserialize_with = "present")]
    pub icon_packs: Option<Option<Vec<RegisteredIconPack>>>,
    /// The work units the render may spend (a whole number, not scaled;
    /// `null` lifts the limit); absent: the library's default
    /// ([`zonks::engine::WorkBudget::Default`]: scaled with `maxTextSize`).
    /// The outer `Option` is whether the key is present.
    #[serde(default, deserialize_with = "present")]
    pub work_budget: Option<Option<serde_json::Number>>,
}

/// The work budget of the options' `workBudget` key: absent, the
/// library's default; an integer from 0 to 2^53 (the integers a JavaScript
/// number holds exactly), read exactly before any conversion; `null`,
/// unlimited. Fractions and exponents fail.
pub fn work_budget(key: Option<&Option<serde_json::Number>>) -> Result<zonks::engine::WorkBudget, Value> {
    use zonks::engine::WorkBudget;
    const BOUND: u64 = 1 << 53;
    match key {
        None => Ok(WorkBudget::Default),
        Some(None) => Ok(WorkBudget::Unlimited),
        Some(Some(n)) => match n.as_u64() {
            Some(units) if units <= BOUND => Ok(WorkBudget::Units(units)),
            _ => Err(configuration_error(format!(
                "work budget must be a whole number of units from 0 to 2^53, or null: {n}"
            ))),
        },
    }
}

/// A present key's value (`null` included), for a field that tells
/// whether its key was given.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn embed_by_default() -> bool {
    true
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            id: None,
            config: None,
            background: None,
            width: None,
            now_unix_ms: None,
            embed_fonts: embed_by_default(),
            icon_packs: None,
            work_budget: None,
        }
    }
}

/// Reads render options from JSON; an empty string is the defaults.
pub fn parse_options(json: &str) -> Result<RenderOptions, Value> {
    if json.trim().is_empty() {
        return Ok(RenderOptions::default());
    }
    serde_json::from_str(json).map_err(|e| configuration_error(format!("render options: {e}")))
}

/// Checks a font set's size limits from the files' lengths alone
/// ([`zonks::fonts::check_sizes`]) with [`font_set`]'s error, so a
/// host refuses oversized input before copying the bytes in.
pub fn check_font_sizes(lengths: impl IntoIterator<Item = usize>) -> Result<(), Value> {
    zonks::fonts::check_sizes(lengths).map_err(|e| font_error(&e))
}

/// The font files a host passes in (TrueType/OpenType bytes, in fallback
/// order) as a checked set with its number of faces; replaces the bundled
/// fonts entirely.
pub fn font_set(files: Vec<Vec<u8>>) -> Result<(FontSet, usize), Value> {
    let fonts = FontSet::new(files);
    let faces = fonts.check().map_err(|e| font_error(&e))?;
    Ok((fonts, faces))
}

/// A font input failure (`{e:#}`: with its causes) as a configuration
/// error object, the one [`font_set`] returns.
pub fn font_error(e: &impl std::fmt::Display) -> Value {
    configuration_error(format!("fonts: {e:#}"))
}

/// Renders `source` to SVG with `options` and `fonts` in a fresh engine
/// session ([`zonks::Options::render`]); `host_now` gives the clock when
/// the options do not pin it.
pub fn render(source: &str, options: RenderOptions, fonts: &FontSet, host_now: impl FnOnce() -> i64) -> Result<String, Value> {
    let options = zonks::Options {
        id: render_id(options.id),
        config: site_config(options.config),
        fonts: fonts.clone(),
        background: options.background,
        now_unix_ms: Some(options.now_unix_ms.unwrap_or_else(host_now)),
        width: options.width,
        embed_fonts: options.embed_fonts,
        icon_packs: options.icon_packs.flatten().unwrap_or_default(),
        work_budget: work_budget(options.work_budget.as_ref())?,
    };
    options.render(source).map_err(|e| error_object(&e))
}

/// The render id, [`zonks::Options`]' default when absent.
fn render_id(id: Option<String>) -> String {
    id.unwrap_or_else(|| zonks::Options::default().id)
}

/// The site configuration, [`zonks::Options`]' default when absent.
fn site_config(config: Option<Map<String, Value>>) -> Value {
    config.map_or_else(|| zonks::Options::default().config, Value::Object)
}

/// One long-lived engine session for a host's renders: fonts and icon
/// packs are set once and kept, and the session's caches (shaped text,
/// stylesheets, theme variables, under its byte budget) make repeated
/// renders faster. A render equals [`render`] in a fresh session with the
/// same fonts, packs and options, whatever was rendered before: every
/// per-render setting comes from that render's options.
pub struct Renderer {
    session: EngineSession,
    /// The site configuration the session was last initialized with; it is
    /// initialized again only when that changes.
    config: Option<Value>,
}

impl Renderer {
    /// A renderer with `fonts` (hosts start from
    /// [`zonks::fonts::default`], the build's set) and no icon packs.
    pub fn new(fonts: FontSet) -> Self {
        Self {
            session: EngineSession::new(fonts),
            config: None,
        }
    }

    /// Replaces the fonts (a set [`font_set`] checked) for every later
    /// render; empties the caches and keeps the icon packs.
    pub fn set_fonts(&mut self, fonts: FontSet) {
        self.session.set_fonts(fonts);
    }

    /// Registers a resolved pack (`{name, data}` as JSON, an entry of
    /// [`RenderOptions::icon_packs`]), replacing one of that name: its
    /// number of icons. An invalid pack fails and changes nothing.
    pub fn register_icon_pack(&mut self, pack_json: &str) -> Result<usize, Value> {
        let pack: RegisteredIconPack = serde_json::from_str(pack_json).map_err(|e| configuration_error(format!("icon pack: {e}")))?;
        self.register(pack)
    }

    /// Registers an Iconify JSON icon set under `name`, resolved as
    /// [`icon_pack_from_iconify`] does: its number of icons.
    pub fn register_iconify_pack(&mut self, name: &str, iconify_json: &str) -> Result<usize, Value> {
        self.register(iconify_pack(name, iconify_json)?)
    }

    fn register(&mut self, pack: RegisteredIconPack) -> Result<usize, Value> {
        let icons = pack.data.icons.len();
        self.session.register_icon_pack(pack).map_err(|e| error_object(&e))?;
        Ok(icons)
    }

    /// Unregisters the pack named `name`; whether there was one.
    pub fn remove_icon_pack(&mut self, name: &str) -> bool {
        self.session.remove_icon_pack(name)
    }

    /// Unregisters every icon pack.
    pub fn clear_icon_packs(&mut self) {
        self.session.clear_icon_packs();
    }

    /// Sets the caches' byte budget (a whole number of bytes, 0 keeps
    /// nothing; [`zonks::engine::DEFAULT_CACHE_BUDGET`] by default) and
    /// empties them. Any other number fails and changes nothing.
    pub fn set_cache_budget(&mut self, bytes: f64) -> Result<(), Value> {
        // 2^32 on wasm32 (`usize::MAX as f64` is exact there), 2^64
        // natively (it rounds up to that, and adding 1 changes nothing):
        // every whole number below converts exactly.
        let bound = usize::MAX as f64 + 1.0;
        if !(bytes.is_finite() && bytes >= 0.0 && bytes.fract() == 0.0 && bytes < bound) {
            return Err(configuration_error(format!(
                "cache budget must be a whole number of bytes from 0 to {}: {bytes}",
                usize::MAX
            )));
        }
        self.session.set_cache_budget(bytes as usize);
        Ok(())
    }

    /// The work units the last render spent, to size `workBudget`: a
    /// render that failed spent up to where it stopped; one refused before
    /// rendering (invalid options) leaves the previous render's count.
    pub fn last_render_work(&self) -> f64 {
        self.session.last_render_work() as f64
    }

    /// The last render's warnings as `{kind, message, location}` objects
    /// (`kind`: [`zonks::WarningKind::as_str`]; `location` as errors', or
    /// `null`).
    pub fn last_render_warnings(&self) -> Value {
        let warnings = self.session.warnings().iter().map(|w| {
            let location = w.location.map(|l| json!({ "line": l.line, "column": l.column }));
            json!({ "kind": w.kind.as_str(), "message": w.message, "location": location })
        });
        Value::Array(warnings.collect())
    }

    /// Empties the caches (later renders are the same, only slower until
    /// the caches fill again).
    pub fn clear_caches(&mut self) {
        self.session.clear_caches();
    }

    /// The estimated bytes the caches hold.
    pub fn cache_bytes(&self) -> usize {
        self.session.cache_bytes()
    }

    /// Renders `source` to SVG with `options` (`iconPacks` fail: see
    /// [`RenderOptions::icon_packs`]); `host_now` gives the clock when the
    /// options do not pin it. The settings are applied in
    /// [`zonks::render_with`]'s order, so an invalid one fails as in a
    /// fresh session.
    pub fn render(&mut self, source: &str, options: RenderOptions, host_now: impl FnOnce() -> i64) -> Result<String, Value> {
        if options.icon_packs.is_some() {
            return Err(configuration_error(
                "render options: a Renderer does not take `iconPacks` (register the packs once with registerIconPack)".into(),
            ));
        }
        // Checked before any setting changes the session.
        let budget = work_budget(options.work_budget.as_ref())?;
        let now = options.now_unix_ms.unwrap_or_else(host_now);
        apply_settings(&mut self.session, now, options.width, options.background).map_err(|e| error_object(&e))?;
        self.session.set_embed_fonts(options.embed_fonts);
        self.session.set_work_budget(budget);
        let config = site_config(options.config);
        if self.config.as_ref() != Some(&config) {
            self.session.initialize(Some(&config));
            self.config = Some(config);
        }
        self.session.render_svg(source, &render_id(options.id)).map_err(|e| error_object(&e))
    }
}

/// The checked per-render settings, in [`zonks::render_with`]'s order.
fn apply_settings(session: &mut EngineSession, now_unix_ms: i64, width: Option<f64>, background: Option<String>) -> Result<(), RenderError> {
    session.set_clock(Some(now_unix_ms))?;
    session.set_width(width)?;
    session.set_background(background)
}

/// The diagram type (`{keyword, family}`), or `null` when no detector
/// matches. Detection does not mean the diagram renders.
pub fn detect(source: &str) -> Value {
    zonks::detect(source).map_or(Value::Null, |t| json!({ "keyword": t.keyword, "family": t.family }))
}

/// This build: the crate version, the Mermaid syntax it follows, whether
/// the default Noto fonts are compiled in and whether the Noto fallbacks are
/// (`fallbackFonts`; `noto` is its former name).
pub fn version() -> Value {
    json!({
        "zonks": env!("CARGO_PKG_VERSION"),
        "mermaidSyntax": zonks::MERMAID_SYNTAX_VERSION,
        "bundledFonts": zonks::fonts::BUNDLES_FONTS,
        "fallbackFonts": zonks::fonts::BUNDLES_FALLBACKS,
        "noto": zonks::fonts::BUNDLES_FALLBACKS,
    })
}

/// The built-in theme names `config.theme` accepts.
pub fn themes() -> Value {
    json!(zonks::themes().collect::<Vec<_>>())
}

/// The look names `config.look` accepts, `default` first.
pub fn looks() -> Value {
    json!(zonks::looks().collect::<Vec<_>>())
}

/// An Iconify JSON icon set as a resolved pack registered under `name`
/// (an entry of [`RenderOptions::icon_packs`]).
pub fn icon_pack_from_iconify(name: &str, iconify_json: &str) -> Result<Value, Value> {
    let pack = iconify_pack(name, iconify_json)?;
    serde_json::to_value(pack).map_err(|e| configuration_error(format!("icon pack {name:?}: {e}")))
}

fn iconify_pack(name: &str, iconify_json: &str) -> Result<RegisteredIconPack, Value> {
    let data = IconPackData::from_iconify_json(iconify_json).map_err(|e| configuration_error(format!("icon pack {name:?}: {e:#}")))?;
    Ok(RegisteredIconPack { name: name.to_owned(), data })
}

/// A [`RenderError`] as the boundary's error object.
pub fn error_object(e: &RenderError) -> Value {
    json!({
        "category": e.category.as_str(),
        "message": e.message,
        "display": e.to_string(),
        "location": e.location.as_ref().map(|l| json!({ "line": l.line, "column": l.column })),
        "node": e.sites.node,
        "edge": e.sites.edge.as_ref().map(|s| json!({ "id": s.id, "from": s.from, "to": s.to })),
        "subgraph": e.sites.subgraph,
        "config": e.sites.config,
        "stage": e.sites.stage,
        "diagram": e.sites.diagram,
        "configured": e.sites.configured,
    })
}

/// The longest text other than a source the JavaScript boundary copies in
/// (options, packs, Iconify sets, pack names, a source to detect): 64 MiB,
/// above any input the library accepts (16 MiB of icon bodies in all).
pub const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;

/// What a render reads for a source longer than
/// [`zonks::engine::MAX_SOURCE_BYTES`] (one the host need not copy in):
/// any such source fails the same way, at the same point of the render.
pub fn oversized_source() -> String {
    " ".repeat(zonks::engine::MAX_SOURCE_BYTES + 1)
}

/// A failure of the boundary's own inputs, shaped like [`error_object`].
pub fn configuration_error(message: String) -> Value {
    error_object(&RenderError::new(ErrorCategory::Configuration, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The boundary's own failures have the render errors' keys and values.
    #[test]
    fn configuration_errors_have_the_error_object_shape() {
        assert_eq!(
            configuration_error("bad".into()),
            json!({
                "category": "ConfigurationError", "message": "bad", "display": "bad", "location": null,
                "node": null, "edge": null, "subgraph": null, "config": null, "stage": null,
                "diagram": null, "configured": [],
            })
        );
    }

    /// The lists name what the configuration accepts, each a working value.
    #[test]
    fn themes_and_looks_are_reported() {
        let themes = themes();
        let themes: Vec<&str> = themes.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(&themes[..2], ["zonks", "zonks-dark"]);
        assert!(themes.contains(&"neo") && themes.contains(&"forest"));
        let looks = looks();
        let looks: Vec<&str> = looks.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(looks[0], "default");
        assert_eq!(looks.len(), 10, "{looks:?}");
        for look in looks {
            let svg = render_json("flowchart LR\n  A --> B", &format!(r#"{{"config": {{"look": "{look}"}}}}"#)).unwrap();
            assert!(svg.contains(&format!("data-look=\"{look}\"")), "{look}");
        }
    }

    const NOW: i64 = 1_700_000_000_000;

    fn render_json(source: &str, options: &str) -> Result<String, Value> {
        render(source, parse_options(options)?, &FontSet::default(), || NOW)
    }

    #[test]
    fn renders_like_the_library() {
        let svg = render_json("flowchart LR\n  A --> B", r#"{"id": "p1"}"#).unwrap();
        let native = zonks::render_with(
            "flowchart LR\n  A --> B",
            &zonks::Options {
                id: "p1".into(),
                now_unix_ms: Some(NOW),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(svg, native);
        assert!(svg.starts_with("<svg") && svg.contains(r#"id="p1""#));
    }

    #[test]
    fn empty_options_are_the_defaults() {
        let svg = render_json("pie\n  \"a\": 1", "").unwrap();
        assert!(svg.contains(r#"id="mermaid""#));
    }

    #[test]
    fn the_host_clock_only_without_a_pinned_one() {
        let gantt = "gantt\n  dateFormat YYYY-MM-DD\n  section S\n  t :a, 2023-11-01, 30d";
        let pinned = parse_options(&format!(r#"{{"nowUnixMs": {NOW}}}"#)).unwrap();
        let fonts = FontSet::default();
        let a = render(gantt, pinned, &fonts, || panic!("host clock read")).unwrap();
        let b = render(gantt, RenderOptions::default(), &fonts, || NOW).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn options_are_checked() {
        for (options, needle) in [
            (r#"{"theme": "dark"}"#, "unknown field `theme`"),
            (r#"{"config": []}"#, "invalid type"),
            (r#"{"nowUnixMs": 1.5}"#, "invalid type"),
            ("{", "EOF"),
        ] {
            let e = render_json("pie\n  \"a\": 1", options).unwrap_err();
            assert_eq!(e["category"], "ConfigurationError", "{options}");
            assert!(e["message"].as_str().unwrap().contains(needle), "{e}");
        }
        let e = render_json("pie\n  \"a\": 1", r#"{"id": "1bad"}"#).unwrap_err();
        assert_eq!(e["category"], "ConfigurationError");
    }

    #[test]
    fn errors_keep_their_fields() {
        let e = render_json("flowchart LR\n  A[unterminated --> B", "").unwrap_err();
        assert_eq!(e["category"], "Error");
        assert_eq!(e["location"]["line"], 2, "{e}");
        assert!(e["display"].as_str().unwrap().contains(e["message"].as_str().unwrap()));
        let e = render_json("notADiagram", "").unwrap_err();
        assert_eq!(e["category"], "UnknownDiagramError");
        assert_eq!(e["configured"], json!([]));
    }

    #[test]
    fn the_work_budget_option() {
        let pie = "pie\n  \"a long label\": 1";
        let svg = render_json(pie, "").unwrap();
        // A tiny budget fails as a typed error; null lifts the limit; the
        // output within the budget is the default's.
        let e = render_json(pie, r#"{"workBudget": 1}"#).unwrap_err();
        assert_eq!(e["category"], "LimitError", "{e}");
        assert_eq!(e["stage"], "text shaping", "{e}");
        assert_eq!(render_json(pie, r#"{"workBudget": null}"#).unwrap(), svg);
        // 2^53 is the largest; 2^53 + 1 (which a JavaScript number rounds
        // to 2^53) is refused, not rounded.
        let largest = render_json(pie, r#"{"workBudget": 9007199254740992}"#);
        assert_eq!(largest.unwrap(), svg);
        for bad in ["-1", "1.5", "5.0", "1e3", "1e300", "\"5\"", "9007199254740993", "18446744073709551616"] {
            let e = render_json(pie, &format!(r#"{{"workBudget": {bad}}}"#)).unwrap_err();
            assert_eq!(e["category"], "ConfigurationError", "{bad}: {e}");
        }
        // A renderer takes it per render and reports what a render spent.
        let mut renderer = Renderer::new(FontSet::default());
        let options = |json: &str| parse_options(json).unwrap();
        assert_eq!(renderer.render(pie, options(""), || NOW).unwrap(), svg);
        let spent = renderer.last_render_work();
        assert!(spent > 0.0);
        let tight = format!(r#"{{"workBudget": {}}}"#, spent - 1.0);
        let e = renderer.render(pie, options(&tight), || NOW).unwrap_err();
        assert_eq!(e["category"], "LimitError");
        // The next render without the key has the default budget again.
        assert_eq!(renderer.render(pie, options(""), || NOW).unwrap(), svg);
        assert_eq!(renderer.last_render_work(), spent);
        assert_eq!(renderer.last_render_warnings(), json!([]));
        let titled = "---\ntitle: T\n---\nmindmap\n  root\n";
        renderer.render(titled, options(""), || NOW).unwrap();
        assert_eq!(renderer.last_render_warnings()[0]["kind"], "ignored-title");
        assert_eq!(renderer.last_render_warnings()[0]["location"], json!({ "line": 2, "column": 1 }));
    }

    #[test]
    fn detection_and_version() {
        assert_eq!(detect("graph TD; A-->B"), json!({ "keyword": "graph", "family": "flowchart-v2" }));
        assert_eq!(detect("hello"), Value::Null);
        assert_eq!(version()["mermaidSyntax"], zonks::MERMAID_SYNTAX_VERSION);
        // The library's effective feature, however it was enabled.
        assert_eq!(version()["fallbackFonts"], zonks::fonts::BUNDLES_FALLBACKS);
        assert_eq!(version()["noto"], version()["fallbackFonts"]);
    }

    #[test]
    fn fonts_are_the_hosts() {
        let bundled: Vec<Vec<u8>> = FontSet::default().bytes().map(<[u8]>::to_vec).collect();
        let (fonts, faces) = font_set(bundled).unwrap();
        // 10 Noto faces, or more when the workspace build enables `fallback-fonts`.
        assert_eq!(faces, FontSet::default().check().unwrap());
        let source = "flowchart LR\n  A --> B";
        let passed = render(source, RenderOptions::default(), &fonts, || NOW).unwrap();
        assert_eq!(passed, render_json(source, "").unwrap());
        // No fonts: text fails explicitly, text-free diagrams render.
        let (none, _) = font_set(vec![]).unwrap();
        let e = render(source, RenderOptions::default(), &none, || NOW).unwrap_err();
        assert!(e["message"].as_str().unwrap().contains("no supplied font"), "{e}");
        assert!(render("info", RenderOptions::default(), &none, || NOW).is_ok());
        let e = font_set(vec![b"not a font".to_vec()]).unwrap_err();
        assert_eq!(e["category"], "ConfigurationError");
        assert!(e["message"].as_str().unwrap().contains("unreadable font data"), "{e}");
    }

    #[test]
    fn icon_packs_cross_as_data() {
        let iconify = r#"{"prefix": "fa", "icons": {"dot": {"body": "<path d=\"M0 0h16v16H0z\"/>"}}}"#;
        let pack = icon_pack_from_iconify("fa", iconify).unwrap();
        assert_eq!(pack["data"]["width"], 16);
        let source = "flowchart LR\n  A[\"fa:fa-dot dot\"] --> B";
        let options = json!({ "iconPacks": [pack] }).to_string();
        let svg = render_json(source, &options).unwrap();
        assert!(svg.contains("M0 0h16v16H0z"), "{svg}");
        // Without the pack the reference is shown as written.
        let svg = render_json(source, "").unwrap();
        assert!(svg.contains("fa:fa-dot dot") && !svg.contains("M0 0h16v16H0z"), "{svg}");
        let e = icon_pack_from_iconify("fa", "[]").unwrap_err();
        assert_eq!(e["category"], "ConfigurationError");
    }

    fn pack(name: &str, path: &str) -> Value {
        let body = format!("<path d=\"{path}\"/>");
        let iconify = json!({ "prefix": name, "icons": { "dot": { "body": body } } });
        icon_pack_from_iconify(name, &iconify.to_string()).unwrap()
    }

    /// One step of a host's session.
    enum Step {
        Render(&'static str, Value),
        Register(Value),
        Remove(&'static str),
        Fonts(Vec<Vec<u8>>),
        Budget(f64),
        Clear,
    }

    /// A sequence of renders on one [`Renderer`], with options, packs, fonts
    /// and budgets changing between them, equals fresh sessions' renders
    /// with the same settings (the registered packs passed as `iconPacks`).
    #[test]
    fn a_renderer_renders_like_fresh_sessions() {
        use Step::*;
        let bundled: Vec<Vec<u8>> = FontSet::default().bytes().map(<[u8]>::to_vec).collect();
        let flow = "flowchart LR\n  A[Start] --> B{Choice}\n  B --> C[\"fa:fa-dot dot\"]";
        let gantt = "gantt\n  dateFormat YYYY-MM-DD\n  section S\n  t :a, 2023-11-01, 30d";
        let sequence = "sequenceDiagram\n  Alice->>Bob: Hello\n  Bob-->>Alice: Hi";
        let mono = json!({ "config": { "fontFamily": "Noto Sans Mono, Noto Sans" } });
        let steps = [
            Render(flow, json!({})),
            Register(pack("fa", "M0 0h16v16H0z")),
            Render(flow, json!({ "id": "d1" })),
            Render(flow, json!({ "id": "d1", "config": { "theme": "dark" } })),
            Render(sequence, json!({ "config": { "theme": "dark" }, "background": "white" })),
            Render(gantt, json!({ "nowUnixMs": NOW, "width": 800.0 })),
            Render(gantt, json!({})),
            Render(flow, json!({ "background": "red;}" })),
            Render(flow, json!({ "width": -1.0, "background": "red;}" })),
            Render("flowchart LR\n  A[unterminated --> B", json!({})),
            Render(flow, json!({ "id": "1bad" })),
            Render(flow, json!({ "config": { "themeVariables": { "THEME_COLOR_LIMIT": 257 } } })),
            Render(flow, json!({ "embedFonts": true, "config": { "fontFamily": "Noto Sans Mono" } })),
            Register(pack("fa", "M1 1h8v8H1z")),
            Register(pack("other", "M2 2h4v4H2z")),
            Render(flow, json!({})),
            Budget(0.0),
            Render(sequence, json!({})),
            Render(sequence, json!({})),
            Budget(4096.0),
            Render(flow, mono.clone()),
            // Noto Sans Mono alone (and back): the caches empty.
            Fonts(bundled[8..10].to_vec()),
            Render(flow, mono.clone()),
            Render(flow, json!({})),
            Fonts(bundled.clone()),
            Render(flow, mono.clone()),
            Remove("fa"),
            Render(flow, json!({})),
            Clear,
            Render(sequence, json!({ "id": "again" })),
        ];
        let mut renderer = Renderer::new(FontSet::default());
        let mut fonts = FontSet::default();
        let mut packs = std::collections::BTreeMap::new();
        let mut budget = zonks::engine::DEFAULT_CACHE_BUDGET;
        let mut rendered = 0;
        for (i, step) in steps.into_iter().enumerate() {
            match step {
                Render(source, options) => {
                    let mut fresh_options = options.clone();
                    fresh_options["iconPacks"] = packs.values().cloned().collect();
                    let fresh = render(source, parse_options(&fresh_options.to_string()).unwrap(), &fonts, || NOW);
                    let got = renderer.render(source, parse_options(&options.to_string()).unwrap(), || NOW);
                    assert_eq!(got, fresh, "step {i}: {source} {options}");
                    rendered += usize::from(got.is_ok());
                }
                Register(pack) => {
                    assert_eq!(renderer.register_icon_pack(&pack.to_string()), Ok(1));
                    packs.insert(pack["name"].as_str().unwrap().to_owned(), pack);
                }
                Remove(name) => {
                    assert!(renderer.remove_icon_pack(name));
                    assert!(!renderer.remove_icon_pack(name));
                    packs.remove(name);
                }
                Fonts(files) => {
                    let (set, _) = font_set(files).unwrap();
                    renderer.set_fonts(set.clone());
                    assert_eq!(renderer.cache_bytes(), 0);
                    fonts = set;
                }
                Budget(bytes) => {
                    renderer.set_cache_budget(bytes).unwrap();
                    budget = bytes as usize;
                }
                Clear => {
                    renderer.clear_icon_packs();
                    renderer.clear_caches();
                    assert_eq!(renderer.cache_bytes(), 0);
                    packs.clear();
                }
            }
            assert!(renderer.cache_bytes() <= budget, "step {i}");
        }
        // Every step but the failing ones (a missing icon is shown as written).
        assert_eq!(rendered, 15);
        assert!(renderer.cache_bytes() > 0);
    }

    #[test]
    fn a_renderer_checks_its_inputs() {
        let mut renderer = Renderer::new(FontSet::default());
        let source = "flowchart LR\n  A --> B";
        for options in [r#"{"iconPacks": []}"#, r#"{"iconPacks": null}"#] {
            let options = parse_options(options).unwrap();
            let e = renderer.render(source, options, || NOW).unwrap_err();
            assert_eq!(e["category"], "ConfigurationError");
            let message = e["message"].as_str().unwrap();
            assert!(message.contains("registerIconPack"), "{e}");
        }
        // The free render takes `null` as none.
        assert!(render_json(source, r#"{"iconPacks": null}"#).is_ok());
        assert!(renderer.set_cache_budget(usize::MAX as f64 / 2.0).is_ok());
        for bytes in [-1.0, 0.5, f64::NAN, f64::INFINITY, usize::MAX as f64 * 2.0] {
            let e = renderer.set_cache_budget(bytes).unwrap_err();
            assert_eq!(e["category"], "ConfigurationError", "{bytes}");
        }
        assert!(renderer.set_cache_budget(1e6).is_ok());
        let zero_width = r#"{"name": "x", "data": {"prefix": "x", "width": 0, "height": 16, "icons": {"a": {"body": "<g/>"}}}}"#;
        for pack in ["{", r#"{"name": "x"}"#, zero_width] {
            let e = renderer.register_icon_pack(pack).unwrap_err();
            assert_eq!(e["category"], "ConfigurationError", "{pack}");
        }
        let e = renderer.register_iconify_pack("fa", "[]").unwrap_err();
        assert_eq!(e["category"], "ConfigurationError");
        let iconify = r#"{"prefix": "fa", "icons": {"a": {"body": "<g/>"}, "b": {"body": "<g/>"}}}"#;
        assert_eq!(renderer.register_iconify_pack("fa", iconify), Ok(2));
        // The renderer stays usable after every failure.
        let svg = renderer.render(source, RenderOptions::default(), || NOW);
        assert_eq!(svg, render_json(source, ""));
    }

    /// The stand-in for a source over the limit fails as any such source
    /// does, after the options and the render id, on both paths.
    #[test]
    fn an_oversized_source_fails_as_the_library_fails_it() {
        let limit = zonks::engine::MAX_SOURCE_BYTES;
        let real = format!("flowchart LR\n{}", "A --> B\n".repeat(limit / 8 + 1));
        assert!(real.len() > limit && oversized_source().len() > limit);
        let mut renderer = Renderer::new(FontSet::default());
        for options in ["", r#"{"id": "1bad"}"#, r#"{"width": -1}"#, "{"] {
            let free = |source: &str| render(source, parse_options(options)?, &FontSet::default(), || NOW);
            let expected = free(&real).unwrap_err();
            assert_eq!(free(&oversized_source()).unwrap_err(), expected, "{options}");
            let mut session = |source: &str| renderer.render(source, parse_options(options)?, || NOW);
            assert_eq!(session(&real).unwrap_err(), expected, "{options}");
            assert_eq!(session(&oversized_source()).unwrap_err(), expected, "{options}");
        }
        let e = render_json(&oversized_source(), "").unwrap_err();
        assert_eq!(
            (e["category"].as_str(), e["message"].as_str()),
            (Some("PreprocessError"), Some("source exceeds 1 MiB"))
        );
    }

    #[test]
    fn font_sizes_fail_before_the_bytes_are_read() {
        let limit = zonks::fonts::MAX_FONT_FILES;
        let many = check_font_sizes(vec![0; limit + 1]).unwrap_err();
        assert_eq!(many, font_set(vec![vec![]; limit + 1]).unwrap_err());
        assert_eq!(many["category"], "ConfigurationError");
        let large = check_font_sizes([zonks::fonts::MAX_FONT_BYTES, 1]).unwrap_err();
        let message = large["message"].as_str().unwrap();
        assert!(message.contains("256 MiB"), "{large}");
        assert!(check_font_sizes([1, 2, 3]).is_ok());
    }
}
