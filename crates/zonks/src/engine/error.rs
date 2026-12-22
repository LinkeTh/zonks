//! Render failures: the engine's [`EngineError`] with its sites and context,
//! and the typed [`RenderError`] of the public API.
use serde_json::Value;

/// A render failure as the dispatch reports it: its category, the full
/// message (cause, sites and context), the cause alone and where it
/// happened; the public API converts it into a [`RenderError`].
#[derive(Debug, Clone)]
pub(crate) struct EngineError {
    pub(crate) category: ErrorCategory,
    pub(crate) message: String,
    /// The cause alone (without sites and context).
    pub(crate) cause: String,
    /// The source position, when it maps exactly to the source as given.
    pub(crate) location: Option<Location>,
    pub(crate) sites: Sites,
}

/// Where a failure happened beyond its source position (the first site of
/// each kind), and the context an unsupported input adds.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct Sites {
    pub node: Option<String>,
    pub edge: Option<EdgeSite>,
    pub subgraph: Option<String>,
    /// The configuration key the failure is about (`flowchart.curve`).
    pub config: Option<String>,
    /// The pipeline stage (`flowchart measurement`).
    pub stage: Option<String>,
    /// The diagram keyword (`flowchart`, `sequenceDiagram`), for
    /// unsupported inputs.
    pub diagram: Option<String>,
    /// The configuration keys (leaf paths) the render used, for
    /// unsupported inputs.
    pub configured: Vec<String>,
}

/// What kind of failure a [`RenderError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCategory {
    /// The diagram source does not parse (Mermaid's parser message).
    Parse,
    /// No diagram type matches the source.
    UnknownDiagram,
    /// Front matter, directives or the source size are invalid.
    Preprocess,
    /// The session's configuration is invalid.
    Configuration,
    /// Valid input that zonks does not reproduce (yet); see
    /// [`Sites::config`].
    Unsupported,
    /// An internal failure while rendering.
    Render,
    /// The render exceeded its work budget
    /// ([`EngineSession::set_work_budget`](crate::engine::EngineSession::set_work_budget))
    /// or a limit of the input (math or railroad nesting depth): the input
    /// is too large or too complex for it. [`Sites::stage`] names
    /// where.
    LimitExceeded,
}

impl ErrorCategory {
    /// The category's name (`Error`, `UnknownDiagramError`, `PreprocessError`, `ConfigurationError`,
    /// `UnsupportedFeature`, `NativeRenderError`, `LimitError`).
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCategory::Parse => "Error",
            ErrorCategory::UnknownDiagram => "UnknownDiagramError",
            ErrorCategory::Preprocess => "PreprocessError",
            ErrorCategory::Configuration => "ConfigurationError",
            ErrorCategory::Unsupported => "UnsupportedFeature",
            ErrorCategory::Render => "NativeRenderError",
            ErrorCategory::LimitExceeded => "LimitError",
        }
    }
}

impl std::fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A position in the diagram source as given (1-based; columns count
/// characters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

/// An edge a failure happened at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeSite {
    pub id: String,
    pub from: String,
    pub to: String,
}

/// A failed render.
///
/// [`message`](Self::message) is the cause alone; where it happened is in
/// the typed fields, and `Display` writes the combined text (cause, sites in
/// brackets, then the diagram and configuration context).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RenderError {
    pub category: ErrorCategory,
    /// The cause. For parse errors, Mermaid's parser message with its line
    /// number made to agree with [`location`](Self::location) (Mermaid counts
    /// the lines of its preprocessed parser input).
    pub message: String,
    /// The source position, when it maps exactly to the source as given.
    pub location: Option<Location>,
    /// Where it happened beyond the position, and the context an
    /// unsupported input adds.
    pub sites: Sites,
    display: String,
}

impl RenderError {
    /// Whether this is a source parse diagnostic.
    pub fn is_parse_diagnostic(&self) -> bool {
        self.category == ErrorCategory::Parse
    }

    /// A failure outside a render (invalid host or output options), without
    /// a position or sites: adapters use it for their own input checks so
    /// every failure has one shape.
    pub fn new(category: ErrorCategory, message: impl Into<String>) -> Self {
        let message = message.into();
        RenderError {
            category,
            display: message.clone(),
            message,
            location: None,
            sites: Sites::default(),
        }
    }

    pub(super) fn from_engine(error: EngineError) -> Self {
        let EngineError {
            category,
            message: display,
            cause,
            location,
            sites,
        } = error;
        let message = match location {
            Some(l) if category == ErrorCategory::Parse => with_source_line(&cause, l.line),
            _ => cause,
        };
        RenderError {
            category,
            message,
            location,
            sites,
            display,
        }
    }
}

/// Mermaid's `… error on line N` with `N` replaced by the source line.
fn with_source_line(message: &str, line: usize) -> String {
    const MARKER: &str = "error on line ";
    if let Some(at) = message.find(MARKER) {
        let start = at + MARKER.len();
        let digits = message[start..].chars().take_while(char::is_ascii_digit).count();
        if digits > 0 {
            return format!("{}{line}{}", &message[..start], &message[start + digits..]);
        }
    }
    message.to_owned()
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.category == ErrorCategory::Parse {
            f.write_str(&self.message)
        } else {
            f.write_str(&self.display)
        }
    }
}
impl std::error::Error for RenderError {}

/// An engine failure of `category` without a position or sites.
pub(super) fn error(category: ErrorCategory, message: impl Into<String>) -> EngineError {
    let message = message.into();
    EngineError {
        category,
        cause: message.clone(),
        message,
        location: None,
        sites: Sites::default(),
    }
}

/// Adds what a renderer declined to an unsupported-input failure: the
/// diagram family and the configuration keys the render used (leaf paths
/// of the user configuration, front matter and directives), as the sites
/// `diagram` and `configured` and as a trailer of the message.
pub(super) fn unsupported_context(mut error: EngineError, source: &str, configuration: &Value) -> EngineError {
    if !matches!(error.category, ErrorCategory::Unsupported | ErrorCategory::Render) {
        return error;
    }
    let diagram = super::preprocess::head(source);
    let mut configured = vec![];
    fn leaves(value: &Value, prefix: &str, out: &mut Vec<String>) {
        match value {
            Value::Object(map) if !map.is_empty() && prefix.matches('.').count() < 2 => {
                for (key, value) in map {
                    let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                    leaves(value, &path, out);
                }
            }
            _ if !prefix.is_empty() => out.push(prefix.to_owned()),
            _ => {}
        }
    }
    leaves(configuration, "", &mut configured);
    let shown: Vec<&str> = configured.iter().take(8).map(String::as_str).collect();
    let more = if configured.len() > shown.len() { ", …" } else { "" };
    error.message = if shown.is_empty() {
        format!("{} ({diagram}, default configuration)", error.message)
    } else {
        format!("{} ({diagram}, configured: {}{more})", error.message, shown.join(", "))
    };
    error.sites.diagram = Some(diagram.to_owned());
    error.sites.configured = configured;
    error
}

/// A renderer's failure with the sites its context chain names
/// ([`crate::diagnostics`]); a source parse failure reports Mermaid's
/// parser message as category `Parse` with its position, and an engine
/// invariant failure (zonks-flow's `LayoutError::Internal`: a bug, not
/// a property of the input) as `Render`, whatever `category` says.
pub(super) fn failure(category: ErrorCategory, e: &anyhow::Error) -> EngineError {
    // An embedded block's failure is the block's own, as its render
    // reported it.
    if let Some(EmbeddedFailure(inner)) = e.chain().find_map(|link| link.downcast_ref::<EmbeddedFailure>()) {
        return inner.clone();
    }
    let mut d = crate::diagnostics::describe(e);
    // A limit of the input (its nesting depth or size) is the budget's
    // category, with the limit's own stage (not a stage a site around it
    // names, such as the measurement that read the label).
    if let Some(stage) = d.limit {
        d.sites.stage = Some(stage.to_owned());
    }
    EngineError {
        category: if d.limit.is_some() {
            ErrorCategory::LimitExceeded
        } else if d.parse {
            ErrorCategory::Parse
        } else if internal(e) {
            ErrorCategory::Render
        } else {
            category
        },
        cause: if d.parse { d.message.clone() } else { d.cause },
        message: d.message,
        location: d.location,
        sites: d.sites,
    }
}

/// The failure of an embedded diagram block's render, carried through its
/// host's renderer unchanged ([`failure`] returns it).
#[derive(Debug)]
pub(super) struct EmbeddedFailure(pub(super) EngineError);

impl std::fmt::Display for EmbeddedFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.message)
    }
}

impl std::error::Error for EmbeddedFailure {}

/// `e`, a failure inside the block `origin`, placed in the host's source:
/// its position moves to the author's line and column (the body's line,
/// plus the indentation the block removed), and the message names the
/// block.
pub(super) fn in_block(mut e: EngineError, origin: &crate::diagrams::graph::embed::Origin) -> EngineError {
    let moved = e.location.as_ref().zip(origin.line).map(|(at, first)| Location {
        line: first + at.line - 1,
        column: at.column + origin.indent,
    });
    let replace = |text: &str| match (&e.location, &moved) {
        (Some(at), Some(to)) => text.replacen(
            &format!("line {}, column {}", at.line, at.column),
            &format!("line {}, column {}", to.line, to.column),
            1,
        ),
        _ => text.to_owned(),
    };
    let block = format!(" (in the `mermaid {}` block)", origin.id);
    e.message = replace(&e.message) + &block;
    e.cause = replace(&e.cause) + &block;
    e.location = moved;
    e
}

/// Whether `e`'s chain holds an engine invariant failure: zonks-flow's
/// `LayoutError::Internal` (a layout breaking what the engine guarantees,
/// including a scene it built that fails an engine invariant of its
/// validator, `validate::check_kind`). A scene failing an input limit of
/// the validator is `InvalidGeometry` and stays as the renderer reports it.
fn internal(e: &anyhow::Error) -> bool {
    e.chain()
        .any(|link| matches!(link.downcast_ref::<zonks_flow::LayoutError>(), Some(zonks_flow::LayoutError::Internal(_))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_invariant_failures_are_render_errors() {
        let bug = anyhow::Error::new(zonks_flow::LayoutError::Internal(zonks_flow::Diagnostic::new(
            "order-replay",
            "replay mismatch",
        )))
        .context("flowchart layout (zonks-flow)");
        assert_eq!(failure(ErrorCategory::Unsupported, &bug).category, ErrorCategory::Render);
        let limit = anyhow::Error::new(zonks_flow::LayoutError::InvalidGeometry(vec![zonks_flow::Diagnostic::new(
            "route-marker",
            "marker longer than its segment",
        )]));
        assert_eq!(failure(ErrorCategory::Unsupported, &limit).category, ErrorCategory::Unsupported);
        let plain = anyhow::anyhow!("shape bowTieRect is not implemented");
        assert_eq!(failure(ErrorCategory::Unsupported, &plain).category, ErrorCategory::Unsupported);
    }
}
