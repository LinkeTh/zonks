//! Native Mermaid renderer: Mermaid source in, SVG out, with no JavaScript,
//! browser, network access or host fonts. Syntax follows the pinned
//! Mermaid [`MERMAID_SYNTAX_VERSION`].
//!
//! Every SVG entry point (this library, the `zonks` command line and the
//! tooling) renders through [`engine::EngineSession`]; [`render_with`] only
//! adapts [`Options`] to it.
//!
//! # Render a diagram
//!
//! ```
//! let svg = zonks::render("flowchart LR; A[Source] --> B{Native}", "my-diagram")?;
//! assert!(svg.starts_with("<svg"));
//! # Ok::<(), zonks::RenderError>(())
//! ```
//!
//! # Options
//!
//! [`Options`] carries the Mermaid configuration (as `mermaid.initialize`
//! takes it), the fonts, the background, the clock and the other render
//! inputs. Pin the clock for reproducible output.
//!
//! ```
//! let options = zonks::Options {
//!     config: serde_json::json!({ "theme": "tokyo-night-dark" }),
//!     background: Some("transparent".into()),
//!     now_unix_ms: Some(0),
//!     ..Default::default()
//! };
//! let svg = zonks::render_with("pie title Pets\n\"Dogs\": 3\n\"Cats\": 2", &options)?;
//! # assert!(svg.starts_with("<svg"));
//! # Ok::<(), zonks::RenderError>(())
//! ```
//!
//! Native themes are `zonks`, `yeti`, `nord`, `dracula`, `tokyo-night`,
//! `catppuccin`, `hornet` and `phosphor`, each with a `-dark` variant;
//! Mermaid's own themes work too.
//! `containerColors: true` colours each container (subgraph, composite
//! state, lane, use-case boundary, composite block) from the native theme's
//! palette, in rotation as Mermaid's `redux-color` does
//! (`themeVariables.containerBorderColors` and `containerFillColors` override
//! the colours).
//!
//! # Many renders: keep a session
//!
//! A long-lived [`EngineSession`] caches shaped text, theme variables and
//! the paint derived from them across renders; its output equals a fresh
//! session's.
//!
//! ```
//! use zonks::{EngineSession, fonts};
//!
//! let mut session = EngineSession::new(fonts::default());
//! session.initialize(Some(&serde_json::json!({ "theme": "nord" })));
//! for (i, source) in ["graph TD; A --> B", "sequenceDiagram\nA->>B: hi"].iter().enumerate() {
//!     let svg = session.render_svg(source, &format!("diagram-{i}"))?;
//!     # assert!(svg.starts_with("<svg"));
//! }
//! # Ok::<(), zonks::RenderError>(())
//! ```
//!
//! # Errors
//!
//! Inputs zonks does not implement fail with a [`RenderError`]; there is no
//! fallback drawing. Its [`category`](RenderError::category) says what kind of
//! failure it is, and [`location`](RenderError::location) points into the
//! source where it can.
//!
//! ```
//! use zonks::ErrorCategory;
//!
//! let err = zonks::render("flowchart LR; A -->", "broken").unwrap_err();
//! assert_eq!(err.category, ErrorCategory::Parse);
//! eprintln!("{err}"); // the cause, where it happened, and the diagram context
//! ```
//!
//! # Detect a diagram type
//!
//! ```
//! let kind = zonks::detect("stateDiagram-v2\n[*] --> Idle").unwrap();
//! assert_eq!(kind.keyword, "stateDiagram-v2");
//! ```
//!
//! # Fonts
//!
//! Text is measured and laid out with the fonts in [`Options::fonts`]. The
//! default feature `bundled-fonts` compiles in Noto Sans, Noto Serif and
//! Noto Sans Mono (Latin, Greek and Cyrillic); the default `fallback-fonts`
//! feature adds Noto fallbacks (Arabic, math, emoji, symbols, Devanagari,
//! Hebrew, Coptic and a CJK subset). Your own font files replace the
//! set entirely (`Vec<Vec<u8>>` converts into a [`fonts::FontSet`]); nothing
//! is read from the host. Characters no font covers fail explicitly.
pub(crate) mod cache;
pub(crate) mod config;
pub(crate) mod diagnostics;
pub(crate) mod diagrams;
pub mod engine;
pub mod fonts;
pub(crate) mod icons;
/// Layout inputs and placed geometry for the tooling (feature `inspect`).
#[cfg(feature = "inspect")]
pub mod inspect;
#[cfg(not(feature = "inspect"))]
#[expect(dead_code)]
pub(crate) mod inspect;
pub(crate) mod looks;
pub(crate) mod math;
pub(crate) mod output;
pub(crate) mod parse;
pub(crate) mod random;
pub(crate) mod text;
pub(crate) mod theme;
pub use engine::{EdgeSite, EngineSession, ErrorCategory, Location, RenderError, Sites, Warning, WarningKind};
/// Support for the command line's PNG output (jdi #448); not a stable API yet.
#[doc(hidden)]
pub use output::split_text_by_face;
pub use output::{InlineStylesError, inline_styles};
pub(crate) use zonks_svg as svg;

/// The Mermaid release whose diagram syntax zonks follows.
pub const MERMAID_SYNTAX_VERSION: &str = "13.0.0";

/// The built-in theme names `config.theme` accepts, the native ones
/// (`zonks`, `zonks-dark`, …) first, then Mermaid's.
pub fn themes() -> impl Iterator<Item = &'static str> {
    theme::names()
}

/// The look names `config.look` accepts, `default` (the default) first; any
/// other value draws `default`.
pub fn looks() -> impl Iterator<Item = &'static str> {
    looks::names()
}

/// A diagram's type as Mermaid's detectors see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramType {
    /// The first word as written (`flowchart`, `graph`, `stateDiagram-v2`,
    /// `xychart-beta`, `railroad-ebnf-beta`).
    pub keyword: String,
    /// Mermaid's diagram type id, from its detectors in registration order
    /// (`flowchart-v2`, `flowchart-elk`, `stateDiagram`, `sequence`, `c4`,
    /// `railroadEbnf`, `error`, …). Detection does not mean zonks
    /// renders the diagram.
    pub family: &'static str,
}

/// The diagram type of `source` without rendering it, as Mermaid's
/// `detectType` sees it after front matter, directives and comments.
/// `None` when no detector matches. Like Mermaid's, detection skips front
/// matter by its `---` fences without reading it; [`detect_checked`] also
/// reads it.
pub fn detect(source: &str) -> Option<DiagramType> {
    let family = detected_family(source)?;
    let keyword = engine::preprocess(source).map(|code| engine::diagram_head(&code)).unwrap_or_default();
    Some(DiagramType { keyword, family })
}

/// [`detect`] after the preprocessing a render does: malformed front matter
/// or directives and oversized sources fail as in a render
/// ([`ErrorCategory::Preprocess`]), a source no detector matches with
/// [`ErrorCategory::UnknownDiagram`].
pub fn detect_checked(source: &str) -> Result<DiagramType, RenderError> {
    let code = engine::preprocess(source).map_err(|e| RenderError::new(ErrorCategory::Preprocess, e))?;
    let family = detected_family(source).ok_or_else(|| RenderError::new(ErrorCategory::UnknownDiagram, "no diagram type detected"))?;
    Ok(DiagramType {
        keyword: engine::diagram_head(&code),
        family,
    })
}

// Both detection entry points run Mermaid's detectors on the original text.
fn detected_family(source: &str) -> Option<&'static str> {
    config::detect_type(source).filter(|id| *id != "---")
}

/// Checks a render ID as every render does first: an XML name of ASCII
/// letters, digits, `_`, `-`, `.` and `:` that starts with a letter or `_`,
/// at most 1024 bytes ([`ErrorCategory::Configuration`] otherwise).
pub fn check_render_id(id: &str) -> Result<(), RenderError> {
    svg::common::check_render_id(id).map_err(|e| RenderError::new(ErrorCategory::Configuration, format!("{e:#}: {id:?}")))
}
/// Immutable inputs of one render. The default fonts are the bundled set
/// ([`fonts::default()`]), which is empty without the default feature
/// `bundled-fonts` (text then fails until fonts are supplied); explicit
/// fonts replace it entirely, and nothing is discovered from the host.
#[derive(Clone)]
pub struct Options {
    pub id: String,
    /// Mermaid site configuration (as `mermaid.initialize` takes it).
    pub config: serde_json::Value,
    pub fonts: fonts::FontSet,
    /// A CSS colour painted behind the diagram (`background-color` on the root
    /// `<svg>`); `None` uses the effective theme canvas (transparent for Mermaid themes).
    pub background: Option<String>,
    /// The clock date-relative output reads (gantt's today marker and
    /// relative dates), in milliseconds since the Unix epoch. `None` uses
    /// the system clock; pin it for reproducible output.
    pub now_unix_ms: Option<i64>,
    /// The width diagrams are laid out for, in pixels, where a family needs
    /// one: a gantt chart's width without `gantt.useWidth` (default 1200)
    /// and the width C4 diagrams wrap their shapes at (default 1440).
    pub width: Option<f64>,
    /// Embeds the faces the text uses, each subset to the characters it
    /// draws, as `@font-face` rules with `data:` URLs, so viewers without
    /// them draw the text as it was laid out. On by default; off, the SVG
    /// names the families and each viewer draws with its own fonts.
    pub embed_fonts: bool,
    /// Static icon packs (Iconify data) the diagrams may draw from, each
    /// registered under its name ([`engine::EngineSession::register_icon_pack`]);
    /// none by default (no icons are bundled).
    pub icon_packs: Vec<engine::RegisteredIconPack>,
    /// The work units the render may spend
    /// ([`engine::EngineSession::set_work_budget`]); by default
    /// [`engine::DEFAULT_WORK_BUDGET`] scaled with `maxTextSize`.
    pub work_budget: engine::WorkBudget,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            id: "mermaid".into(),
            config: serde_json::json!({}),
            fonts: fonts::default(),
            background: None,
            now_unix_ms: None,
            width: None,
            embed_fonts: true,
            icon_packs: vec![],
            work_budget: engine::WorkBudget::Default,
        }
    }
}
/// Renders one diagram to SVG with a fresh engine session.
pub fn render_with(source: &str, options: &Options) -> Result<String, RenderError> {
    render_with_packs(source, options, options.icon_packs.iter().cloned(), None)
}

impl Options {
    /// Renders one diagram with a fresh session, transferring ownership of the icon packs.
    pub fn render(mut self, source: &str) -> Result<String, RenderError> {
        let packs = std::mem::take(&mut self.icon_packs);
        render_with_packs(source, &self, packs, None)
    }
    /// [`Options::render`], also returning the render's warnings
    /// ([`EngineSession::warnings`]; none when a setting failed before it).
    pub fn render_with_warnings(mut self, source: &str) -> (Result<String, RenderError>, Vec<Warning>) {
        let packs = std::mem::take(&mut self.icon_packs);
        let mut warnings = Vec::new();
        let result = render_with_packs(source, &self, packs, Some(&mut warnings));
        (result, warnings)
    }
}

fn render_with_packs(
    source: &str,
    options: &Options,
    packs: impl IntoIterator<Item = engine::RegisteredIconPack>,
    warnings: Option<&mut Vec<Warning>>,
) -> Result<String, RenderError> {
    let mut session = EngineSession::new(options.fonts.clone());
    session.set_clock(options.now_unix_ms)?;
    session.set_width(options.width)?;
    session.set_background(options.background.clone())?;
    session.set_embed_fonts(options.embed_fonts);
    session.set_work_budget(options.work_budget);
    for pack in packs {
        session.register_icon_pack(pack)?;
    }
    session.initialize(Some(&options.config));
    let result = session.render_svg(source, &options.id);
    if let Some(warnings) = warnings {
        *warnings = session.warnings().to_vec();
    }
    result
}
/// [`render_with`] with the default options and `render_id`.
pub fn render(source: &str, render_id: &str) -> Result<String, RenderError> {
    render_with(
        source,
        &Options {
            id: render_id.into(),
            ..Options::default()
        },
    )
}
#[cfg(test)]
mod tests;
