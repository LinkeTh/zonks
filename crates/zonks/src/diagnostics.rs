//! Structured context for render failures. Renderers attach [`Site`]s to
//! their `anyhow` errors (`result.at(Site::Node { .. })`); the engine
//! collects them into the error's message and typed sites, so a failure names
//! where it happened (source position, diagram element, configuration key,
//! pipeline stage) besides what went wrong.
use std::fmt;

/// Where a render failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Site {
    /// A position in the diagram source as given (1-based, columns in
    /// characters).
    Source { line: usize, column: usize },
    /// A node (vertex) of the diagram, by id.
    Node { id: String },
    /// An edge, by id and its endpoints.
    Edge { id: String, from: String, to: String },
    /// A subgraph or cluster, by id.
    Subgraph { id: String },
    /// A configuration key path (`flowchart.curve`, `themeVariables.radius`).
    Config { path: String },
    /// A pipeline stage (`flowchart measurement`).
    Stage(&'static str),
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Site::Source { line, column } => write!(f, "line {line}, column {column}"),
            Site::Node { id } => write!(f, "node `{id}`"),
            Site::Edge { id, from, to } => write!(f, "edge `{id}` ({from} → {to})"),
            Site::Subgraph { id } => write!(f, "subgraph `{id}`"),
            Site::Config { path } => write!(f, "configuration `{path}`"),
            Site::Stage(stage) => write!(f, "{stage}"),
        }
    }
}

/// An error with the site it happened at (see [`At`]).
#[derive(Debug)]
pub(crate) struct Sited {
    pub(crate) site: Site,
    source: anyhow::Error,
}

impl fmt::Display for Sited {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.site.fmt(f)
    }
}

impl std::error::Error for Sited {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

/// Attaches a [`Site`] to a failure.
pub(crate) trait At<T> {
    fn at(self, site: Site) -> anyhow::Result<T>;
    fn at_with(self, site: impl FnOnce() -> Site) -> anyhow::Result<T>;
    /// [`At::at_with`] when the site is known.
    fn at_some(self, site: impl FnOnce() -> Option<Site>) -> anyhow::Result<T>;
}

impl<T, E: Into<anyhow::Error>> At<T> for Result<T, E> {
    fn at(self, site: Site) -> anyhow::Result<T> {
        self.at_with(|| site)
    }
    fn at_with(self, site: impl FnOnce() -> Site) -> anyhow::Result<T> {
        self.map_err(|e| {
            anyhow::Error::new(Sited {
                site: site(),
                source: e.into(),
            })
        })
    }
    fn at_some(self, site: impl FnOnce() -> Option<Site>) -> anyhow::Result<T> {
        self.map_err(|e| match site() {
            Some(site) => anyhow::Error::new(Sited { site, source: e.into() }),
            None => e.into(),
        })
    }
}

/// The kind of a diagram element (ids are unique per kind only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Element {
    Node,
    Edge,
    Subgraph,
}

/// The kind and id of the innermost node, edge or subgraph site of `error`.
pub(crate) fn element_id(error: &anyhow::Error) -> Option<(Element, String)> {
    error
        .chain()
        .filter_map(|link| link.downcast_ref::<Sited>())
        .filter_map(|s| match &s.site {
            Site::Node { id } => Some((Element::Node, id.clone())),
            Site::Subgraph { id } => Some((Element::Subgraph, id.clone())),
            Site::Edge { id, .. } => Some((Element::Edge, id.clone())),
            _ => None,
        })
        .last()
}

/// A source parse failure with its upstream message (Mermaid's parser text)
/// and position in the diagram source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParseFailure {
    pub(crate) message: String,
    /// The byte offset in the parser's input it stopped at.
    pub(crate) offset: Option<usize>,
    /// The line and column in the diagram source, once mapped
    /// ([`SourceMap`]).
    pub(crate) position: Option<(usize, usize)>,
    /// The stage, when the parse stopped at a limit of the input (its
    /// nesting depth) rather than at a syntax error: the render then fails
    /// as `LimitExceeded`.
    pub(crate) limit: Option<&'static str>,
}

impl ParseFailure {
    /// This failure as a limit of the input in `stage`.
    pub(crate) fn input_limit(mut self, stage: &'static str) -> Self {
        self.limit = Some(stage);
        self
    }
}

/// A limit of the input (its nesting depth) that a render stopped at in
/// `stage`: the render fails as `LimitExceeded`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InputLimit {
    pub(crate) message: String,
    pub(crate) stage: &'static str,
}

impl fmt::Display for InputLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for InputLimit {}

/// The stage of the label sanitizer's resource bounds
/// ([`zonks_html::sanitize::SanitizeError::Bound`]).
pub(crate) const LABEL_BOUNDS: &str = "label sanitizing";

/// A limit of the input `stage` stopped at: an [`InputLimit`].
pub(crate) fn input_limit(stage: &'static str, message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(InputLimit {
        message: message.into(),
        stage,
    })
}

impl fmt::Display for ParseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ParseFailure {}

impl From<String> for ParseFailure {
    fn from(message: String) -> Self {
        Self {
            message,
            offset: None,
            position: None,
            limit: None,
        }
    }
}

/// A failure as the engine reports it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Described {
    /// The cause, followed by its sites in brackets.
    pub(crate) message: String,
    /// The cause alone.
    pub(crate) cause: String,
    /// The innermost source position, if any.
    pub(crate) location: Option<crate::engine::Location>,
    /// The sites as typed fields (the first of each kind).
    pub(crate) sites: crate::engine::Sites,
    /// Whether the failure is a source parse error.
    pub(crate) parse: bool,
    /// The stage of the limit of the input the failure is, if it is one.
    pub(crate) limit: Option<&'static str>,
}

/// A zonks-flow failure as its kind and its diagnostics' messages
/// (`invalid layout input: …`); its `Display` is the `Debug` form, which the
/// engine's own diagnostics quote.
fn layout_message(error: &zonks_flow::LayoutError) -> String {
    use zonks_flow::LayoutError as E;
    let (kind, diagnostics) = match error {
        E::InvalidInput(ds) => ("invalid layout input", ds.as_slice()),
        E::InvalidGeometry(ds) => ("invalid layout geometry", ds.as_slice()),
        E::ConstraintConflict(d) => ("conflicting layout constraints", std::slice::from_ref(d)),
        E::SearchExhausted(d) => ("layout search exhausted", std::slice::from_ref(d)),
        E::BudgetExhausted(d) => ("layout budget exhausted", std::slice::from_ref(d)),
        E::Internal(d) => ("internal layout error", std::slice::from_ref(d)),
        E::WorkLimit(d) => ("layout work limit", std::slice::from_ref(d)),
    };
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|d| if d.message.is_empty() { d.code.as_str() } else { d.message.as_str() })
        .collect();
    if messages.is_empty() {
        kind.to_owned()
    } else {
        format!("{kind}: {}", messages.join("; "))
    }
}

/// The message and structured sites of `error`'s context chain: messages
/// that are not sites form the cause (outermost first, as `{:#}`), sites
/// are listed after it, innermost first.
pub(crate) fn describe(error: &anyhow::Error) -> Described {
    let mut cause = vec![];
    let mut sites = vec![];
    let mut parse = None;
    let mut limit = None;
    for link in error.chain() {
        if let Some(sited) = link.downcast_ref::<Sited>() {
            sites.push(sited.site.clone());
        } else if let Some(input) = link.downcast_ref::<InputLimit>() {
            limit = limit.or(Some(input.stage));
            cause.push(input.message.clone());
        } else if let Some(zonks_html::sanitize::SanitizeError::Bound(message)) = link.downcast_ref() {
            limit = limit.or(Some(LABEL_BOUNDS));
            cause.push(message.clone());
        } else if let Some(failure) = link.downcast_ref::<ParseFailure>() {
            limit = limit.or(failure.limit);
            parse = Some(failure.clone());
            cause.push(failure.message.clone());
        } else if let Some(layout) = link.downcast_ref::<zonks_flow::LayoutError>() {
            cause.push(layout_message(layout));
        } else {
            cause.push(link.to_string());
        }
    }
    if let Some((line, column)) = parse.as_ref().and_then(|p| p.position) {
        sites.push(Site::Source { line, column });
    }
    sites.reverse();
    let mut fields = crate::engine::Sites::default();
    let mut location = None;
    for site in &sites {
        match site {
            Site::Source { line, column } => {
                location.get_or_insert(crate::engine::Location {
                    line: *line,
                    column: *column,
                });
            }
            Site::Node { id } => {
                fields.node.get_or_insert_with(|| id.clone());
            }
            Site::Edge { id, from, to } => {
                fields.edge.get_or_insert_with(|| crate::engine::EdgeSite {
                    id: id.clone(),
                    from: from.clone(),
                    to: to.clone(),
                });
            }
            Site::Subgraph { id } => {
                fields.subgraph.get_or_insert_with(|| id.clone());
            }
            Site::Config { path } => {
                fields.config.get_or_insert_with(|| path.clone());
            }
            Site::Stage(stage) => {
                fields.stage.get_or_insert_with(|| (*stage).to_owned());
            }
        }
    }
    let cause = cause.join(": ");
    let mut message = cause.clone();
    // Parse failures keep Mermaid's message; their position is `location`.
    if parse.is_none() && !sites.is_empty() {
        let listed: Vec<String> = sites.iter().map(Site::to_string).collect();
        message = format!("{message} [{}]", listed.join("; "));
    }
    Described {
        message,
        cause,
        location,
        sites: fields,
        parse: parse.is_some() && limit.is_none(),
        limit,
    }
}

/// The 1-based line and column (in characters) of byte `offset` in `text`.
pub(crate) fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

/// Maps offsets of a parser's input back to the diagram source as given.
/// Only exact mappings are made: the input must be the cleaned text, or a
/// rewrite of it line by line (`parser_input`'s entity placeholders and
/// dropped declaration semicolons) whose line is unchanged up to and
/// including the character at the position; and the cleaned lines up to the position must equal, in
/// order, the source lines after the front matter that preprocessing kept
/// (comment and directive lines are removed, the start is trimmed). A
/// position that cannot be mapped exactly is not reported.
/// Lines are counted in the normalized source (`cleanupText`), whose line
/// breaks are the source's with `\r\n` and a lone `\r` read as one.
pub(crate) struct SourceMap<'a> {
    /// The normalized source after its front matter block.
    body: &'a str,
    /// The line [`Self::body`] starts on.
    first_line: usize,
    cleaned: &'a str,
    /// The text whose lines match the source's: `cleaned` itself, or the
    /// text before embedded blocks' bodies were blanked in it.
    lines: &'a str,
    input: &'a str,
    exact: bool,
}

impl<'a> SourceMap<'a> {
    /// `input` is what the parser read from the preprocessed `code`.
    pub(crate) fn new(code: &'a crate::config::Preprocessed, input: &'a str) -> Self {
        Self::with_cleaned(code, &code.cleaned, input)
    }

    /// As [`Self::new`] for a parser that reads `cleaned` (such as
    /// `code.withComments`) in place of the cleaned code. Source lines are
    /// matched as for the cleaned code (comment, directive and leading blank
    /// lines skipped), so positions after a line `cleaned` keeps but the
    /// cleaned code drops map nothing.
    pub(crate) fn with_cleaned(code: &'a crate::config::Preprocessed, cleaned: &'a str, input: &'a str) -> Self {
        Self {
            body: &code.normalized[code.front_matter..],
            first_line: line_column(&code.normalized, code.front_matter).0,
            cleaned,
            lines: cleaned,
            input,
            exact: input.strip_suffix('\n') == Some(cleaned) || input == cleaned,
        }
    }

    /// As [`Self::with_cleaned`] for `blanked`, `cleaned` with embedded
    /// blocks' bodies blanked (`graph::embed::extract`: same offsets, same
    /// lines): positions outside the bodies map as for `cleaned`.
    pub(crate) fn with_blanked(code: &'a crate::config::Preprocessed, cleaned: &'a str, blanked: &'a str, input: &'a str) -> Self {
        Self {
            lines: cleaned,
            ..Self::with_cleaned(code, blanked, input)
        }
    }

    /// The cleaned text's offset for input offset `offset` of a rewritten
    /// input. Only `parser_input`'s rewrite maps (it keeps every line;
    /// other rewrites, which may drop or join lines, map nothing): the end
    /// of the input's content is the cleaned text's end; another offset maps
    /// when its line is unchanged up to and including the character there,
    /// so an offset at or after a rewrite on its line maps nothing.
    fn cleaned_offset(&self, offset: usize) -> Option<usize> {
        if self.input != crate::config::parser_input(self.cleaned) {
            return None;
        }
        if offset >= self.input.trim_end_matches(['\n', '\r']).len() {
            return Some(self.cleaned.len());
        }
        let before = self.input.get(..offset)?;
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let prefix = &before[line_start..];
        let cleaned_start = match before.matches('\n').count() {
            0 => 0,
            n => self.cleaned.match_indices('\n').nth(n - 1)?.0 + 1,
        };
        let mapped = cleaned_start + prefix.len();
        let same_char = self.input[offset..].chars().next() == self.cleaned.get(mapped..)?.chars().next();
        (self.cleaned[cleaned_start..].starts_with(prefix) && same_char).then_some(mapped)
    }

    /// [`Self::position`] as a source [`Site`].
    pub(crate) fn site(&self, offset: usize) -> Option<Site> {
        let (line, column) = self.position(offset)?;
        Some(Site::Source { line, column })
    }

    /// The source line and column of parser input offset `offset`; the end
    /// of input (after the parser's appended newline, or trailing line
    /// breaks) is the end of the last line with content.
    pub(crate) fn position(&self, offset: usize) -> Option<(usize, usize)> {
        let offset = if self.exact { offset } else { self.cleaned_offset(offset)? };
        let content = self.cleaned.trim_end_matches(['\n', '\r']).len();
        let offset = if offset > content && offset <= self.cleaned.len() + 1 {
            content
        } else {
            offset
        };
        if offset > self.cleaned.len() || !self.cleaned.is_char_boundary(offset) {
            return None;
        }
        let (line, column) = line_column(self.cleaned, offset);
        // Source lines preprocessing keeps, after leading blank ones.
        let kept = self
            .body
            .split('\n')
            .enumerate()
            .filter(|(_, l)| !l.trim_start().starts_with("%%"))
            .skip_while(|(_, l)| l.trim().is_empty());
        for (i, ((n, original), cleaned)) in kept.zip(self.lines.split('\n')).enumerate() {
            // The first kept line may have lost its leading white space.
            let shift = if i == 0 && original.trim_start() == cleaned {
                original.chars().count() - cleaned.chars().count()
            } else if original == cleaned {
                0
            } else {
                return None;
            };
            if i + 1 == line {
                return Some((self.first_line + n, column + shift));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
