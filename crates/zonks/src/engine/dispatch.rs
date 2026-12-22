//! One render: preprocessing, diagram detection and the dispatch to the
//! family's renderer.

use super::error::{error, failure, unsupported_context};
use super::preprocess;
use super::{EngineError, EngineSession, ErrorCategory};
use crate::config::RenderConfig;
use crate::diagrams;
use crate::fonts::RenderFonts;
use crate::output::Rendered;

type Svg = std::result::Result<Rendered, EngineError>;

/// A gantt chart's width without `gantt.useWidth` or a session width
/// (Mermaid's fallback without a host element).
const GANTT_WIDTH: f64 = 1200.0;
/// The width C4 diagrams wrap their shapes at without a session width.
const C4_WIDTH: f64 = 1440.0;

impl EngineSession {
    /// Preprocesses, detects and renders one diagram.
    /// The render's SVG, and whether it has Mermaid 13's structure already.
    pub(super) fn render_diagram(&self, source: &str, render_id: &str) -> std::result::Result<String, EngineError> {
        if let Some(message) = &self.initialization_error {
            return Err(error(ErrorCategory::Configuration, message));
        }
        let code = preprocess::preprocess(source).map_err(|e| error(ErrorCategory::Preprocess, e))?;
        // The session's (initialize-only) `maxTextSize`, as the work budget
        // reads it, before anything else looks at the code.
        self.config_state
            .max_text_size()
            .map_err(|e| error(ErrorCategory::Unsupported, e))
            .and_then(|limit| crate::config::check_text_size(&code.cleaned, limit).map_err(|e| failure(ErrorCategory::Unsupported, &e)))
            .map_err(|e| unsupported_context(e, &preprocess::body(&code), &crate::config::user_config(&self.configuration, &code)))?;
        // `addDirective` (before detection and parsing): `sanitizeGridPlacements`
        // throws on a directive's invalid grid coordinate whatever the layout.
        let mut directive = code.config.clone();
        crate::config::sanitize_directive_config(&mut directive);
        crate::diagrams::graph::layout::check_placements(&directive).map_err(|e| failure(ErrorCategory::Preprocess, &e))?;
        let processed = preprocess::body(&code);
        if code.title.as_deref().is_some_and(|t| !t.is_empty()) && !draws_title(preprocess::head(&processed)) {
            // The front matter's top-level `title:` line.
            let at = code.normalized[..code.front_matter]
                .find("\ntitle:")
                .map(|at| super::position(&code.normalized, at + 1));
            let head = preprocess::head(&processed);
            let instead = if head.starts_with("ishikawa") {
                "it is only the drawing's accessible title"
            } else {
                "it is ignored"
            };
            super::warn_at(
                super::WarningKind::IgnoredTitle,
                format!("{head} diagrams draw no front-matter title; {instead}"),
                at,
            );
        }
        if let Some(at) = code.unread_front_matter {
            warn_unread_front_matter("this front matter", Some(super::position(&code.normalized, at)));
        }
        if code.detected.is_none() {
            return Err(error(
                ErrorCategory::UnknownDiagram,
                format!("No diagram type detected matching given configuration for text: {processed}"),
            ));
        }
        let user = crate::config::user_config(&self.configuration, &code);
        let resolved = crate::config::Resolved::from_code(&self.config_state, source, code, Some(&self.caches))
            .map_err(|e| error(ErrorCategory::Preprocess, e))?;
        let config = RenderConfig { user, resolved };
        self.render_configured(source, render_id, &processed, &config)
            .map_err(|e| unsupported_context(e, &processed, &config.user))
    }

    fn render_configured(
        &self,
        source: &str,
        render_id: &str,
        processed: &str,
        config: &RenderConfig<'_>,
    ) -> std::result::Result<String, EngineError> {
        if let Some(message) = config.resolved.magnitude_error() {
            return Err(error(ErrorCategory::Configuration, message));
        }
        // Every family: a level Mermaid 13 retired or does not know was
        // rewritten to `strict` at initialize.
        if let Some(level) = self
            .configuration
            .get("securityLevel")
            .filter(|level| !level.is_null() && !crate::config::SECURITY_LEVELS.contains(&level.as_str().unwrap_or_default()))
        {
            let message = match level.as_str() {
                Some(retired @ ("antiscript" | "sandbox" | "default")) => {
                    format!("securityLevel `{retired}` is no longer supported; it renders as `strict`")
                }
                _ => format!("securityLevel {level} is not a known level; it renders as `strict`"),
            };
            super::warn(super::WarningKind::UnsupportedSetting, message);
        }
        // Mermaid 13 removed `themeCSS` (its SVG has no stylesheet).
        if config.resolved.config.get("themeCSS").is_some_and(|v| !v.is_null()) {
            super::warn(
                super::WarningKind::UnsupportedSetting,
                "themeCSS is not supported (Mermaid 13 removed it): it is left out; style with classDef, style or themeVariables",
            );
        }
        // Mermaid 13 removed `dompurifyConfig` too (labels need no sanitizer).
        if config.resolved.config.get("dompurifyConfig").is_some_and(|v| !v.is_null()) {
            super::warn(
                super::WarningKind::UnsupportedSetting,
                "dompurifyConfig is not supported (Mermaid 13 removed it): it has no effect",
            );
        }
        for message in config.resolved.dropped_theme_values() {
            super::warn(super::WarningKind::InvalidSetting, message.as_str());
        }
        appearance_warnings(&config.user, &config.resolved.config);
        container_colors_warnings(&config.resolved.config);
        line_hops_warning(&config.resolved);
        layout_name_warning(&config.resolved);
        // Mermaid's `renderKatexUnsanitized` writes KaTeX's `htmlAndMathml`
        // output under `forceLegacyMathML` (or under `legacyMathML` in a host
        // without MathML; zonks assumes MathML, as the reference browser has
        // it). zonks draws every formula from KaTeX's MathML.
        if config.resolved.config.get("forceLegacyMathML").and_then(serde_json::Value::as_bool) == Some(true)
            && crate::math::row::split(processed).is_some()
        {
            super::warn(
                super::WarningKind::UnsupportedSetting,
                "forceLegacyMathML: KaTeX's HTML output is not supported; formulas are drawn from MathML",
            );
        }
        link_schemes_warnings(&config.resolved.config);
        // Per render: the label icons it validates and spends.
        let icons = super::IconPacks::new(self.icon_packs.clone());
        let fonts = RenderFonts::new(&self.fonts, Some(&self.caches));
        let render = Render {
            session: self,
            icons: &icons,
            source,
            render_id,
            config,
            fonts: &fonts,
            depth: 0,
        };
        unmatched_font_warnings(config, &fonts);
        let mut svg = crate::text::sanitize::with_link_policy(&config.resolved.config, || render.dispatch(preprocess::head(processed)))?;
        let native_theme = crate::theme::native_variables(&config.resolved.config);
        if render_id == "id" && native_theme.is_some() {
            crate::output::restore_scope_id(&mut svg).map_err(|e| failure(ErrorCategory::Render, &e))?;
        }
        // The session's background was checked when it was set; a native
        // theme's comes from the configuration.
        let theme_background = native_theme.and_then(|v| v["background"].as_str()).filter(|_| self.background.is_none());
        if let Some(color) = theme_background {
            use crate::diagnostics::{At, Site};
            crate::output::check_background(color)
                .at(Site::Config {
                    path: "themeVariables.background".to_owned(),
                })
                .map_err(|e| failure(ErrorCategory::Configuration, &e))?;
        }
        if let Some(color) = self.background.as_deref().or(theme_background) {
            svg = crate::output::paint_background(svg, color).map_err(|e| failure(ErrorCategory::Render, &e))?;
        }
        // Characters XML rejects become U+FFFD; attribute names must be
        // ones XML can hold; links pass the link policy.
        crate::text::sanitize::with_link_policy(&config.resolved.config, || crate::output::xml_output(svg))
            .map_err(|e| failure(ErrorCategory::Render, &e))
    }
}

/// Warns about `linkSchemes` entries that allow nothing: a value that is no
/// list (the default schemes stay), names that are no lower-case scheme and
/// the schemes no link may have.
fn link_schemes_warnings(config: &serde_json::Value) {
    let Some(value) = config.get("linkSchemes").filter(|v| !v.is_null()) else {
        return;
    };
    let ignored = |what: String| super::warn(super::WarningKind::InvalidSetting, format!("linkSchemes: {what}"));
    let Some(schemes) = value.as_array() else {
        return ignored(format!("{value} is not a list of schemes; http, https and mailto stay allowed"));
    };
    for scheme in schemes {
        let name = scheme.as_str().unwrap_or_default();
        if zonks_html::sanitize::FORBIDDEN_SCHEMES.iter().any(|f| name.eq_ignore_ascii_case(f)) {
            ignored(format!("`{name}` is never allowed in links; it is ignored"));
        } else if !(name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '+' | '-' | '.')))
        {
            ignored(format!("{scheme} is not a scheme (lower case, without `:`); it is ignored"));
        }
    }
}

/// Whether the family of `head` draws a front-matter title.
fn draws_title(head: &str) -> bool {
    !matches!(
        head,
        "block" | "block-beta" | "kanban" | "ishikawa" | "ishikawa-beta" | "mindmap" | "treeView-beta" | "treeView"
    ) && diagrams::railroad::Dialect::of(head).is_none()
}

/// A preprocessed render on its way to the family's renderer.
struct Render<'a> {
    session: &'a EngineSession,
    /// The session's icon packs, for this render.
    icons: &'a super::IconPacks,
    /// The source as given (renderers read its preprocessing through
    /// `RenderConfig::code_for`).
    source: &'a str,
    render_id: &'a str,
    config: &'a RenderConfig<'a>,
    fonts: &'a RenderFonts<'a>,
    /// How deep the diagram is embedded (0: the document's own diagram).
    depth: usize,
}

/// A renderer's failure as an unsupported input.
fn unsupported(result: anyhow::Result<Rendered>) -> Svg {
    result.map_err(|e| failure(ErrorCategory::Unsupported, &e))
}

/// Which diagram heads (the first word after preprocessing) a family
/// renders.
enum Heads {
    List(&'static [&'static str]),
    /// Heads matched ASCII case-insensitively, as the family's grammar does.
    IgnoreCase(&'static [&'static str]),
    /// The railroad dialects (`railroad::Dialect::of`).
    Railroad,
}

/// One diagram family: the heads it renders and its renderer. A front
/// matter title is the renderer's (drawn, or ignored where the family
/// draws none).
struct Family {
    heads: Heads,
    render: fn(&Render<'_>, &str) -> Svg,
}

impl Family {
    fn renders(&self, head: &str) -> bool {
        match self.heads {
            Heads::List(heads) => heads.contains(&head),
            Heads::IgnoreCase(heads) => heads.iter().any(|h| h.eq_ignore_ascii_case(head)),
            Heads::Railroad => diagrams::railroad::Dialect::of(head).is_some(),
        }
    }
}

/// The families, in dispatch order: a head goes to the first family that
/// renders it.
const FAMILIES: &[Family] = &[
    Family {
        heads: Heads::List(&["usecase-beta", "usecase"]),
        render: |r, _| unsupported(diagrams::usecase::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["venn-beta", "venn"]),
        render: |r, _| unsupported(diagrams::venn::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["agentflow", "agentflow-beta"]),
        render: |r, _| unsupported(diagrams::agentflow::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["gitGraph"]),
        render: |r, _| unsupported(diagrams::git::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["erDiagram"]),
        render: |r, _| unsupported(diagrams::er::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["requirementDiagram"]),
        render: |r, _| unsupported(diagrams::requirement::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["packet", "packet-beta"]),
        render: |r, _| unsupported(diagrams::packet::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["radar-beta", "radar-beta:", "radar", "radar:"]),
        render: |r, _| unsupported(diagrams::radar::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["journey"]),
        render: |r, _| unsupported(diagrams::journey::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["wardley-beta", "wardley"]),
        render: |r, _| unsupported(diagrams::wardley::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["timeline"]),
        render: |r, _| unsupported(diagrams::timeline::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::Railroad,
        render: |r, head| {
            let dialect = diagrams::railroad::Dialect::of(head).expect("a railroad head");
            unsupported(diagrams::railroad::render(r.source, r.render_id, dialect, r.config, r.fonts))
        },
    },
    Family {
        heads: Heads::List(&["stateDiagram-v2", "stateDiagram"]),
        render: |r, _| unsupported(diagrams::state::general::render(r.source, r.render_id, r.config, r.fonts, r.icons, r)),
    },
    Family {
        heads: Heads::List(&["kanban"]),
        render: |r, _| unsupported(diagrams::kanban::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["treeView-beta", "treeView"]),
        render: |r, _| unsupported(diagrams::treeview::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["json", "json-beta", "yaml", "yaml-beta"]),
        render: |r, _| unsupported(diagrams::json::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["sankey", "sankey-beta"]),
        render: |r, _| unsupported(diagrams::sankey::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["treemap", "treemap-beta"]),
        render: |r, _| unsupported(diagrams::treemap::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["eventmodeling"]),
        render: |r, _| unsupported(diagrams::eventmodeling::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["mindmap"]),
        render: |r, _| unsupported(diagrams::mindmap::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["block", "block-beta"]),
        render: |r, _| unsupported(diagrams::block::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["xychart", "xychart-beta"]),
        render: |r, _| unsupported(diagrams::xychart::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"]),
        render: |r, _| {
            unsupported(diagrams::c4::render(
                r.source,
                r.render_id,
                r.config,
                r.fonts,
                r.icons,
                r.session.width.unwrap_or(C4_WIDTH),
            ))
        },
    },
    Family {
        // Mermaid 13's own C4 language, drawn by the C4 renderer.
        heads: Heads::List(&["c4-beta"]),
        render: |r, _| {
            unsupported(diagrams::c4::render_beta(
                r.source,
                r.render_id,
                r.config,
                r.fonts,
                r.icons,
                r.session.width.unwrap_or(C4_WIDTH),
            ))
        },
    },
    Family {
        // Mermaid's detector: the whole text is `error`, in any case.
        heads: Heads::IgnoreCase(&["error"]),
        render: |r, _| unsupported(diagrams::error::render(r.render_id, r.config)),
    },
    Family {
        heads: Heads::List(&["info"]),
        render: |r, _| unsupported(diagrams::info::render(r.source, r.render_id, r.config)),
    },
    Family {
        heads: Heads::IgnoreCase(&["ishikawa", "ishikawa-beta"]),
        render: |r, _| unsupported(diagrams::ishikawa::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["quadrantChart"]),
        render: |r, _| unsupported(diagrams::quadrant::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        // Swimlanes are flowcharts with the swimlane layout.
        heads: Heads::List(&["swimlane-beta", "swimlane"]),
        render: |r, _| unsupported(diagrams::flowchart::general::render(r.source, r.render_id, r.config, r.fonts, r.icons, r)),
    },
    Family {
        heads: Heads::List(&["gantt"]),
        render: |r, _| r.gantt(),
    },
    Family {
        heads: Heads::List(&["architecture-beta", "architecture"]),
        render: |r, _| unsupported(diagrams::architecture::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        // Mermaid's sequence renderer, also for ZenUML.
        heads: Heads::List(&["sequenceDiagram", "zenuml"]),
        render: |r, _| unsupported(diagrams::sequence::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["classDiagram", "classDiagram-v2"]),
        render: |r, _| unsupported(diagrams::class::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["pie"]),
        render: |r, _| unsupported(diagrams::pie::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["cynefin-beta", "cynefin-beta:", "cynefin", "cynefin:"]),
        render: |r, _| unsupported(diagrams::cynefin::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["graph", "flowchart", "flowchart-elk"]),
        render: |r, _| unsupported(diagrams::flowchart::general::render(r.source, r.render_id, r.config, r.fonts, r.icons, r)),
    },
];

impl Render<'_> {
    /// The family's renderer for `head`.
    fn dispatch(&self, head: &str) -> Svg {
        let family = FAMILIES.iter().find(|f| f.renders(head));
        match family {
            Some(family) => (family.render)(self, head),
            None => Err(error(
                ErrorCategory::Unsupported,
                format!("native engine renderer does not implement diagram family {head}"),
            )),
        }
    }

    /// Gantt charts on the session's clock and layout width.
    fn gantt(&self) -> Svg {
        let session = self.session;
        let now = session.now_unix_ms.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0)
        });
        unsupported(diagrams::gantt::render(
            self.source,
            self.render_id,
            self.config,
            self.fonts,
            self.icons,
            diagrams::gantt::Host {
                width: session.width.unwrap_or(GANTT_WIDTH),
                now,
            },
        ))
    }
}

/// A `theme` or `look` (top level or in a diagram's section) that names
/// neither a built-in one nor one of Mermaid's is ignored, as in Mermaid: the
/// render uses the one that applies without it, so each gets a warning naming
/// that one. Mermaid's `classic`, `handDrawn` and `neo` looks are accepted
/// silently and skipped the same way (`neo` is `default` renamed).
fn appearance_warnings(user: &serde_json::Value, resolved: &serde_json::Value) {
    use serde_json::Value;
    const MERMAID_LOOKS: [&str; 3] = ["classic", "handDrawn", "neo"];
    let Value::Object(object) = user else {
        return;
    };
    for key in ["theme", "look"] {
        let sections = object
            .iter()
            .filter_map(|(section, value)| Some((format!("{section}.{key}"), value.as_object()?.get(key)?)));
        let used = if key == "theme" {
            resolved.get("theme").and_then(Value::as_str).unwrap_or("default")
        } else {
            crate::looks::of(resolved).name
        };
        for (setting, value) in object.get(key).map(|v| (key.to_owned(), v)).into_iter().chain(sections) {
            let known = match value {
                Value::Null => true,
                Value::String(name) if key == "theme" => name == "null" || crate::theme::is_builtin(name),
                Value::String(name) => crate::looks::find(name).is_some() || MERMAID_LOOKS.contains(&name.as_str()),
                _ => false,
            };
            if !known {
                let name = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
                super::warn(
                    super::WarningKind::InvalidSetting,
                    format!("{setting} `{name}` is not a built-in {key}; it is ignored and `{used}` is used"),
                );
            }
        }
    }
}

/// Warns for each font setting of the user whose list names no supplied
/// family and ends in no generic one: its text is laid out in `serif`, a
/// browser's font for it (`FaceSet::font_or_standard`).
fn unmatched_font_warnings(config: &RenderConfig<'_>, fonts: &crate::fonts::RenderFonts<'_>) {
    use serde_json::Value;
    // A set that does not index fails the render where it is read.
    let Ok(book) = fonts.book() else { return };
    let resolved = &config.resolved;
    let explicit = resolved.explicit();
    // A top-level `fontFamily` is the theme's as well.
    let drawn = resolved.config.pointer("/themeVariables/fontFamily");
    let theme = ["fontFamily", "themeVariables.fontFamily"]
        .into_iter()
        .find(|path| explicit.contains(path) && explicit.get(path) == drawn)
        .map(|path| (path.to_owned(), drawn));
    let name = crate::config::config_key(resolved.diagram_type);
    let section = resolved.config.get(name).and_then(Value::as_object);
    let own = section
        .into_iter()
        .flatten()
        .filter(|(key, _)| key.ends_with("ontFamily"))
        .map(|(key, value)| (format!("{name}.{key}"), Some(value)))
        .filter(|(path, _)| explicit.contains(path));
    for (path, families) in theme.into_iter().chain(own) {
        if let Some(families) = families.and_then(Value::as_str)
            && let Ok(false) = book.has_family_of(families)
        {
            super::warn(
                super::WarningKind::UnsupportedSetting,
                format!(
                    "{path} `{families}` names no supplied font; the text is laid out in `serif` (end the list with a generic family such as `sans-serif`)"
                ),
            );
        }
    }
}

/// The `layout` names Mermaid 13 (`mermaid-max`, with the ELK, grid and
/// tidy-tree layouts) knows for every graph family: core's `layered` (and
/// 12's `dagre`), its peers `compass` and `swimlane`, and the plugins'.
/// zonks lays each out with its own engines (`graph::data::layout_algorithm`).
const LAYOUT_NAMES: [&str; 15] = [
    "layered",
    "dagre",
    "compass",
    "swimlane",
    "tidy-tree",
    "grid",
    "elk",
    "elk.layered",
    "elk.stress",
    "elk.force",
    "elk.mrtree",
    "elk.sporeOverlap",
    "elk.box",
    "elk.rectpacking",
    "elk.radial",
];

/// Mermaid 13 draws a graph family whose `layout` names no layout it knows
/// with the family's default layout and warns (`LAYOUT_UNKNOWN`); zonks
/// does the same. Mindmaps also know `tree` (their default) and 12's
/// `cose-bilkent`; `zonks-flow` is zonks's own name.
fn layout_name_warning(resolved: &crate::config::Resolved<'_>) {
    use serde_json::Value;
    let diagram_type = resolved.diagram_type;
    if crate::diagrams::graph::data::default_layout(diagram_type).is_none() {
        return;
    }
    let known =
        |name: &str| LAYOUT_NAMES.contains(&name) || name == "zonks-flow" || (diagram_type == "mindmap" && matches!(name, "tree" | "cose-bilkent"));
    let name = match resolved.config.get("layout") {
        None | Some(Value::Null) => return,
        Some(Value::String(name)) if known(name) => return,
        Some(Value::String(name)) => name.clone(),
        Some(other) => other.to_string(),
    };
    super::warn(
        super::WarningKind::InvalidSetting,
        format!("layout `{name}` is not a known layout; the diagram's default layout is used"),
    );
}

/// Mermaid 12.4.1 draws edge crossings as hops (arcs or gaps) after the
/// `elk`, `layered`, `swimlane` and `grid` layouts, each reading its own
/// section's `lineHops`; zonks draws them plain (no hops yet). A `lineHops`
/// the user set for the layout Mermaid would use warns unless it is `false`,
/// the one value Mermaid's `normalizeLineHops` reads as off (`true`, `arc`,
/// `gap` and any other value draw hops). Unset, the defaults draw hops in
/// Mermaid too and stay silent; the keys of a layout Mermaid does not use
/// draw nothing there either.
fn line_hops_warning(resolved: &crate::config::Resolved<'_>) {
    use serde_json::Value;
    let diagram_type = resolved.diagram_type;
    // The families whose Mermaid renderer reads `layout` (not architecture).
    if diagram_type == "architecture" || crate::diagrams::graph::data::default_layout(diagram_type).is_none() {
        return;
    }
    let layout = resolved.config.get("layout").and_then(Value::as_str).unwrap_or_default();
    // `zonks-flow` stands in for an unset layout: Mermaid's default `elk`, the
    // swimlane diagrams' own `swimlane`; `flowchart-elk` always lays out in elk.
    let mermaid_layout = match (diagram_type, layout) {
        ("flowchart-elk", _) => "elk",
        ("swimlane", "zonks-flow") => "swimlane",
        (_, "zonks-flow") => "elk",
        (_, layout) => layout,
    };
    let key = match mermaid_layout {
        "elk" => "elk.lineHops",
        layout if layout.starts_with("elk.") => "elk.lineHops",
        "layered" => "layered.lineHops",
        "swimlane" => "swimlane.lineHops",
        "grid" => "grid.lineHops",
        _ => return,
    };
    match resolved.explicit().get(key) {
        None | Some(Value::Bool(false)) => {}
        Some(value) => {
            let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            super::warn(
                super::WarningKind::UnsupportedSetting,
                format!("{key} `{value}`: line hops are not supported; crossings are drawn plain"),
            );
        }
    }
}

/// `containerColors` takes `true` or `false`, and colours containers only
/// with a theme that names container colours (the native themes, or
/// `themeVariables.containerBorderColors`); the colour themes colour them
/// anyway.
fn container_colors_warnings(config: &serde_json::Value) {
    use serde_json::Value;
    match config.get("containerColors") {
        None | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => {
            let theme = config.get("theme").and_then(Value::as_str);
            let colour_theme = matches!(theme, Some("redux-color" | "redux-dark-color"));
            let own = config.pointer("/themeVariables/containerBorderColors");
            if !colour_theme && own.is_some_and(|v| v.as_array().is_none_or(Vec::is_empty)) {
                super::warn(
                    super::WarningKind::InvalidSetting,
                    "themeVariables.containerBorderColors is not a list of colours; containers keep the theme's colours",
                );
            } else if !colour_theme && crate::diagrams::graph::paint::container_colors(config).is_none() {
                super::warn(
                    super::WarningKind::UnsupportedSetting,
                    format!(
                        "containerColors: the theme `{}` has no container colours: use a native theme or set themeVariables.containerBorderColors",
                        theme.unwrap_or("default")
                    ),
                );
            }
        }
        Some(other) => super::warn(
            super::WarningKind::InvalidSetting,
            format!("`containerColors` is {other}, not true or false; containers keep the theme's colours"),
        ),
    }
}

/// The diagram configuration sections of an embedded block's own `layer`
/// (front matter and directives): a key that is a diagram section (one
/// with `useMaxWidth`) or the block type's own, without its `theme` and
/// `layout`; one warning names what else it set, which the host decides
/// (Mermaid 13's `EMBED_CONFIG_IGNORED`).
fn block_sections(layer: &serde_json::Value, detected: &str, id: &str) -> serde_json::Value {
    use serde_json::Value;
    let own = crate::config::config_key(detected);
    let mut kept = serde_json::Map::new();
    let mut dropped = vec![];
    for (key, value) in layer.as_object().into_iter().flatten() {
        let section = key == own || crate::config::default_value(&format!("{key}.useMaxWidth")).is_some();
        match value {
            Value::Object(fields) if section => {
                let mut fields = fields.clone();
                for inner in ["theme", "layout"] {
                    if fields.remove(inner).is_some() {
                        dropped.push(format!("`{key}.{inner}`"));
                    }
                }
                kept.insert(key.clone(), Value::Object(fields));
            }
            _ => dropped.push(format!("`{key}`")),
        }
    }
    if !dropped.is_empty() {
        super::warn(
            super::WarningKind::IgnoredSetting,
            format!(
                "the `mermaid {id}` block can set only diagram sections (such as `sequence`), not {}; ignored: the rest comes from the host",
                dropped.join(", ")
            ),
        );
    }
    Value::Object(kept)
}

/// Front matter the diagram is drawn without (Mermaid 13's
/// `FRONT_MATTER_IGNORED`).
fn warn_unread_front_matter(what: &str, at: Option<super::Location>) {
    super::warn_at(
        super::WarningKind::IgnoredSetting,
        format!("{what} is not read: a block closes with a `---` line at the opening's indentation, and only the first one counts"),
        at,
    );
}

impl crate::diagrams::graph::embed::Host for Render<'_> {
    /// An embedded block's diagram: preprocessed and detected on its own,
    /// configured as its host (the host's front matter and directives
    /// included) with the block's own diagram sections on top, and
    /// rendered by its family one level deeper, sharing the render's
    /// fonts, icons, warnings and work budget.
    fn render(
        &self,
        body: &str,
        render_id: &str,
        origin: &crate::diagrams::graph::embed::Origin,
    ) -> anyhow::Result<crate::diagrams::graph::embed::Inner> {
        use crate::diagrams::graph::embed::{Inner, MAX_DEPTH};
        let id = &origin.id;
        let depth = self.depth + 1;
        if depth > MAX_DEPTH {
            return Err(crate::diagnostics::input_limit(
                "embedded diagram nesting",
                format!("the `mermaid {id}` block is nested more than {MAX_DEPTH} deep"),
            ));
        }
        let fail = |e: EngineError| anyhow::Error::new(super::error::EmbeddedFailure(super::error::in_block(e, origin)));
        let session = self.session;
        let mut code = preprocess::preprocess(body).map_err(|e| fail(error(ErrorCategory::Preprocess, e)))?;
        let Some(detected) = code.detected else {
            return Err(fail(error(
                ErrorCategory::UnknownDiagram,
                format!("a `mermaid` block must start with a diagram type: the `mermaid {id}` block does not"),
            )));
        };
        if code.unread_front_matter.is_some() {
            warn_unread_front_matter(&format!("front matter of the `mermaid {id}` block"), None);
        }
        let host = self.config.code_for(self.source)?;
        let mut layer = host.config.clone();
        let mut own = block_sections(&code.config, detected, id);
        // Checked before it is merged: a dropped setting leaves the host's.
        let mut dropped = vec![];
        crate::config::theme_values::drop_unusable(&mut own, &mut dropped);
        for message in dropped {
            super::warn(super::WarningKind::InvalidSetting, message);
        }
        crate::config::merge::deep_merge(&mut layer, &own);
        code.config = layer;
        let processed = preprocess::body(&code);
        let user = crate::config::user_config(&session.configuration, &code);
        let resolved = crate::config::Resolved::from_code(&session.config_state, body, code, Some(&session.caches))
            .map_err(|e| fail(error(ErrorCategory::Preprocess, e)))?;
        let config = RenderConfig { user, resolved };
        if let Some(message) = config.resolved.magnitude_error() {
            return Err(fail(error(ErrorCategory::Configuration, message)));
        }
        let inner = Render {
            session,
            icons: self.icons,
            source: body,
            render_id,
            config: &config,
            fonts: self.fonts,
            depth,
        };
        unmatched_font_warnings(&config, self.fonts);
        let svg = inner
            .dispatch(preprocess::head(&processed))
            .map_err(|e| fail(unsupported_context(e, &processed, &config.user)))?;
        Inner::new(
            &svg,
            render_id
                .strip_prefix(self.render_id)
                .and_then(|id| id.strip_prefix('-'))
                .unwrap_or(render_id),
        )
    }
}
