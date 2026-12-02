//! One render: preprocessing, diagram detection and the dispatch to the
//! family's renderer.
use serde_json::Value;

use super::error::{error, failure, unsupported_context};
use super::preprocess;
use super::{EngineError, EngineSession, ErrorCategory};
use crate::config::RenderConfig;
use crate::diagrams;
use crate::fonts::RenderFonts;

type Svg = std::result::Result<String, EngineError>;

/// A gantt chart's width without `gantt.useWidth` or a session width
/// (Mermaid's fallback without a host element).
const GANTT_WIDTH: f64 = 1200.0;
/// The width C4 diagrams wrap their shapes at without a session width.
const C4_WIDTH: f64 = 1440.0;

impl EngineSession {
    /// Preprocesses, detects and renders one diagram.
    pub(super) fn render_diagram(&self, source: &str, render_id: &str) -> Svg {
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
        if code.detected.is_none() {
            return Err(error(
                ErrorCategory::UnknownDiagram,
                format!("No diagram type detected matching given configuration for text: {processed}"),
            ));
        }
        let user = crate::config::user_config(&self.configuration, &code);
        let title = code.title.clone();
        let resolved = crate::config::Resolved::from_code(&self.config_state, source, code, Some(&self.caches))
            .map_err(|e| error(ErrorCategory::Preprocess, e))?;
        let config = RenderConfig { user, resolved };
        self.render_configured(source, render_id, &processed, title.as_deref(), &config)
            .map_err(|e| unsupported_context(e, &processed, &config.user))
    }

    fn render_configured(&self, source: &str, render_id: &str, processed: &str, title: Option<&str>, config: &RenderConfig<'_>) -> Svg {
        if let Some(message) = crate::config::setting_magnitude_error(&config.resolved.config) {
            return Err(error(ErrorCategory::Configuration, message));
        }
        if config.resolved.config.get("securityLevel").and_then(Value::as_str) == Some("sandbox") {
            use crate::diagnostics::{At, Site};
            return Err(anyhow::anyhow!("securityLevel sandbox (the iframe wrapper) is not implemented"))
                .at(Site::Config {
                    path: "securityLevel".to_owned(),
                })
                .map_err(|e| failure(ErrorCategory::Unsupported, &e));
        }
        // Per render: the label icons it validates and spends.
        let icons = super::IconPacks::new(self.icon_packs.clone());
        let fonts = RenderFonts::new(&self.fonts, Some(&self.caches));
        let mut svg = Render {
            session: self,
            icons: &icons,
            source,
            title,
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
            svg = crate::output::background(&svg, color).map_err(|e| failure(ErrorCategory::Render, &e))?;
        }
        // Characters XML rejects become U+FFFD; attribute names must be
        // ones XML can hold.
        crate::output::xml_output(svg).map_err(|e| failure(ErrorCategory::Render, &e))
    }
}

/// A preprocessed render on its way to the family's renderer.
struct Render<'a> {
    session: &'a EngineSession,
    /// The session's icon packs, for this render.
    icons: &'a super::IconPacks,
    /// The source as given (renderers read its preprocessing through
    /// `RenderConfig::code_for`).
    source: &'a str,
    /// The front matter title.
    title: Option<&'a str>,
    render_id: &'a str,
    config: &'a RenderConfig<'a>,
    fonts: &'a RenderFonts<'a>,
}

/// A document a renderer wrote as text, not through the SVG tree: its
/// attribute white space as references ([`crate::output::attribute_whitespace`]).
fn text(result: anyhow::Result<String>) -> anyhow::Result<String> {
    result.map(|svg| match crate::output::attribute_whitespace(&svg) {
        std::borrow::Cow::Borrowed(_) => svg,
        std::borrow::Cow::Owned(written) => written,
    })
}

/// A renderer's failure as an unsupported input.
fn unsupported(result: anyhow::Result<String>) -> Svg {
    result.map_err(|e| failure(ErrorCategory::Unsupported, &e))
}

/// How a family treats a front matter title.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Titles {
    /// The renderer handles it itself.
    Own,
    /// Painted (or deliberately ignored, as Mermaid does) by the renderer.
    Painted,
    /// Not implemented: a titled source fails.
    Rejected,
}

/// Which diagram heads (the first word after preprocessing) a family
/// renders.
enum Heads {
    List(&'static [&'static str]),
    /// The railroad dialects (`railroad::Dialect::of`).
    Railroad,
}

/// One diagram family: the heads it renders, its front matter title policy
/// and its renderer.
struct Family {
    heads: Heads,
    titles: Titles,
    render: fn(&Render<'_>, &str) -> Svg,
}

impl Family {
    fn renders(&self, head: &str) -> bool {
        match self.heads {
            Heads::List(heads) => heads.contains(&head),
            Heads::Railroad => diagrams::railroad::Dialect::of(head).is_some(),
        }
    }
}

/// The families, in dispatch order: a head goes to the first family that
/// renders it.
const FAMILIES: &[Family] = &[
    Family {
        heads: Heads::List(&["usecase-beta"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::usecase::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["venn-beta"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::venn::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["agentflow", "agentflow-beta"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::agentflow::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["gitGraph"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::git::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["erDiagram"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::er::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["requirementDiagram"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::requirement::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["packet", "packet-beta"]),
        titles: Titles::Own,
        render: |r, _| unsupported(text(diagrams::packet::svg(r.source, r.render_id, r.config))),
    },
    Family {
        heads: Heads::List(&["radar-beta", "radar-beta:"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::radar::render(r.source, r.render_id, r.config)),
    },
    Family {
        heads: Heads::List(&["journey"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::journey::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["wardley-beta"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::wardley::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["timeline"]),
        titles: Titles::Own,
        render: |r, _| unsupported(diagrams::timeline::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::Railroad,
        titles: Titles::Rejected,
        render: |r, head| {
            let dialect = diagrams::railroad::Dialect::of(head).expect("a railroad head");
            unsupported(diagrams::railroad::render(r.source, r.render_id, dialect, r.config, r.fonts))
        },
    },
    Family {
        heads: Heads::List(&["stateDiagram-v2", "stateDiagram"]),
        // The general state renderer paints the title.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::state::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["kanban"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::kanban::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["treeView-beta"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::treeview::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["sankey", "sankey-beta"]),
        // Set, but not drawn.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::sankey::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["treemap", "treemap-beta"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::treemap::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["eventmodeling"]),
        // Set, but not drawn.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::eventmodeling::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["mindmap"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::mindmap::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["block", "block-beta"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::block::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["xychart", "xychart-beta"]),
        // `setDiagramTitle` before parsing.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::xychart::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"]),
        // `c4Db` has no `setDiagramTitle`: the title is ignored.
        titles: Titles::Painted,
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
        heads: Heads::List(&["info"]),
        // info has no title.
        titles: Titles::Painted,
        render: |r, _| unsupported(text(diagrams::info::svg(r.source, r.render_id, r.config))),
    },
    Family {
        heads: Heads::List(&["ishikawa", "ishikawa-beta"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::ishikawa::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["quadrantChart"]),
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::quadrant::render(r.source, r.render_id, r.config)),
    },
    Family {
        // Swimlanes are flowcharts with the swimlane layout.
        heads: Heads::List(&["swimlane-beta"]),
        titles: Titles::Rejected,
        render: |r, _| unsupported(diagrams::flowchart::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["gantt"]),
        titles: Titles::Painted,
        render: |r, _| r.gantt(),
    },
    Family {
        heads: Heads::List(&["architecture-beta"]),
        // Set, but not drawn.
        titles: Titles::Painted,
        render: |r, _| unsupported(text(diagrams::architecture::svg(r.source, r.render_id, r.config, r.fonts, r.icons))),
    },
    Family {
        // Mermaid's sequence renderer, also for ZenUML.
        heads: Heads::List(&["sequenceDiagram", "zenuml"]),
        // `SequenceDB` takes the title; the renderer paints it.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::sequence::general::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["classDiagram", "classDiagram-v2"]),
        // The general class renderer paints the title.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::class::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
    Family {
        heads: Heads::List(&["pie"]),
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::pie::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["cynefin-beta", "cynefin-beta:"]),
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::cynefin::render(r.source, r.render_id, r.config, r.fonts)),
    },
    Family {
        heads: Heads::List(&["graph", "flowchart", "flowchart-elk"]),
        // The general renderer paints the title.
        titles: Titles::Painted,
        render: |r, _| unsupported(diagrams::flowchart::general::render(r.source, r.render_id, r.config, r.fonts, r.icons)),
    },
];

impl Render<'_> {
    /// The family's renderer for `head`, after its front matter title
    /// policy.
    fn dispatch(&self, head: &str) -> Svg {
        let family = FAMILIES.iter().find(|f| f.renders(head));
        let titles = family.map_or(Titles::Rejected, |f| f.titles);
        if self.title.is_some() && titles == Titles::Rejected {
            return Err(error(
                ErrorCategory::Unsupported,
                "frontmatter diagram titles are not implemented for this family",
            ));
        }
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
