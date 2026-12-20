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
            super::warn_at(
                super::WarningKind::IgnoredTitle,
                format!("{} diagrams draw no front-matter title; it is ignored", preprocess::head(&processed)),
                at,
            );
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
        // Every family: `sandbox` was rewritten to `strict` at initialize.
        if self.configuration.get("securityLevel").and_then(serde_json::Value::as_str) == Some("sandbox") {
            super::warn(
                super::WarningKind::UnsupportedSetting,
                "securityLevel `sandbox` (Mermaid's iframe) renders as `strict`",
            );
        }
        appearance_warnings(&config.user, &config.resolved.config);
        container_colors_warnings(&config.resolved.config);
        line_hops_warning(&config.resolved);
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
        let security = config.resolved.config.get("securityLevel");
        let known = security.is_none_or(|v| matches!(v.as_str(), Some("strict" | "antiscript" | "loose")));
        if !known {
            let e = crate::diagnostics::unsupported_setting(
                "securityLevel",
                security
                    .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                    .unwrap_or_default(),
            );
            return Err(failure(ErrorCategory::Unsupported, &e));
        }
        // Per render: the label icons it validates and spends.
        let icons = super::IconPacks::new(self.icon_packs.clone());
        let fonts = RenderFonts::new(&self.fonts, Some(&self.caches));
        let mut svg = Render {
            session: self,
            icons: &icons,
            source,
            render_id,
            config,
            fonts: &fonts,
        }
        .dispatch(preprocess::head(processed))?;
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
        // ones XML can hold.
        crate::output::xml_output(svg).map_err(|e| failure(ErrorCategory::Render, &e))
    }
}

/// Whether the family of `head` draws a front-matter title.
fn draws_title(head: &str) -> bool {
    !matches!(
        head,
        "block" | "block-beta" | "kanban" | "ishikawa" | "ishikawa-beta" | "mindmap" | "treeView-beta"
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
        heads: Heads::List(&["usecase-beta"]),
        render: |r, _| unsupported(diagrams::usecase::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["venn-beta"]),
        render: |r, _| unsupported(diagrams::venn::render(r.source, r.render_id, r.config, r.fonts)),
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
        render: |r, _| unsupported(diagrams::packet::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["radar-beta", "radar-beta:"]),
        render: |r, _| unsupported(diagrams::radar::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["journey"]),
        render: |r, _| unsupported(diagrams::journey::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["wardley-beta"]),
        render: |r, _| unsupported(diagrams::wardley::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["timeline"]),
        render: |r, _| unsupported(diagrams::timeline::render(r.source, r.render_id, r.config, r.fonts)),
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
        render: |r, _| unsupported(diagrams::state::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["kanban"]),
        render: |r, _| unsupported(diagrams::kanban::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["treeView-beta"]),
        render: |r, _| unsupported(diagrams::treeview::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["sankey", "sankey-beta"]),
        render: |r, _| unsupported(diagrams::sankey::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["treemap", "treemap-beta"]),
        render: |r, _| unsupported(diagrams::treemap::render(r.source, r.render_id, r.config, r.fonts).map(Rendered::text)),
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
        render: |r, _| unsupported(diagrams::xychart::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"]),
        render: |r, _| {
            unsupported(diagrams::c4::render(
                r.source,
                r.render_id,
                r.config,
                r.fonts,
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
        render: |r, _| unsupported(diagrams::ishikawa::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["quadrantChart"]),
        render: |r, _| unsupported(diagrams::quadrant::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        // Swimlanes are flowcharts with the swimlane layout.
        heads: Heads::List(&["swimlane-beta"]),
        render: |r, _| unsupported(diagrams::flowchart::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["gantt"]),
        render: |r, _| r.gantt(),
    },
    Family {
        heads: Heads::List(&["architecture-beta"]),
        render: |r, _| unsupported(diagrams::architecture::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        // Mermaid's sequence renderer, also for ZenUML.
        heads: Heads::List(&["sequenceDiagram", "zenuml"]),
        render: |r, _| unsupported(diagrams::sequence::general::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["classDiagram", "classDiagram-v2"]),
        render: |r, _| unsupported(diagrams::class::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["pie"]),
        render: |r, _| unsupported(diagrams::pie::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["cynefin-beta", "cynefin-beta:"]),
        render: |r, _| unsupported(diagrams::cynefin::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["graph", "flowchart", "flowchart-elk"]),
        render: |r, _| unsupported(diagrams::flowchart::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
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
