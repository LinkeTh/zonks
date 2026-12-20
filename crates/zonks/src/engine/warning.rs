//! Render warnings: input a render accepted with a fallback instead of
//! failing ([`EngineSession::warnings`](super::EngineSession::warnings)).
//! They are collected on the render's thread: the fallbacks sit in free
//! functions (`config::number_or`) that the families call with no render
//! context to report through.
use super::Location;
use std::cell::RefCell;

/// What a [`Warning`] is about; [`WarningKind::as_str`] is its stable code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WarningKind {
    /// A setting of the wrong type (or a string that is no number); its
    /// default is used.
    InvalidSetting,
    /// A setting value zonks does not reproduce; a stand-in is used
    /// (`securityLevel: sandbox` renders as `strict`).
    UnsupportedSetting,
    /// Label markup drawn as its raw text (KaTeX in sequence diagrams) or a
    /// label attribute the layout ignores (`dir="rtl"`, `lang`). Also a
    /// registered icon whose body is outside the drawable allow-list, drawn
    /// as the unknown icon.
    UnsupportedMarkup,
    /// A label style property the layout does not measure (`letter-spacing`);
    /// the label is laid out without it. Also a venn style value CSSOM
    /// rejects (`stroke-width: 5 px`), drawn without it as in Mermaid. Also
    /// a colour form whose CSSOM re-serialization zonks does not port
    /// (`oklch()` in a treemap label style Mermaid re-writes), kept as written.
    /// Also a class style Mermaid splits at a comma inside its value
    /// (`fill:rgb(11, 222, 33)` in treemap, state, block and class
    /// diagrams), dropped as the browser drops it.
    UnsupportedStyle,
    /// Text white space a family collapses or draws as spaces where
    /// Mermaid keeps it (git graph, pie, Ishikawa, timeline, tree view).
    CollapsedWhiteSpace,
    /// A front-matter title the diagram family does not draw.
    IgnoredTitle,
    /// A configuration key the layout does not read (`grid.*`).
    UnknownKey,
    /// A placement for no element of the diagram (`grid.placements`).
    UnknownTarget,
    /// More placement entries than the diagram has occurrences of the id.
    ExtraEntry,
    /// A YAML or JSON scalar where Mermaid needs text (a flowchart
    /// shape-data `label`, a sequence participant `alias`, a sequence actor
    /// link); drawn as its string where Mermaid fails.
    NonTextValue,
    /// A number of the right type outside the range its setting takes (a
    /// negative size or spacing); the message says whether it is clamped
    /// or used as given, as Mermaid uses it.
    OutOfRangeSetting,
    /// A character no supplied font covers (without the `fallback-fonts` feature:
    /// emoji, CJK, many symbols, math glyphs), measured as the primary
    /// face's missing glyph; the SVG keeps the character.
    MissingGlyph,
    /// A declared layout constraint that contradicts the earlier ones, the
    /// groups or the edge sides (an architecture `align` statement); the
    /// layout leaves it out.
    ConflictingConstraint,
    /// A font embedded whole instead of subset (`embed_fonts`): it cannot
    /// be subset (its OS/2 `fsType`, OpenType-SVG glyphs, AAT or Graphite
    /// layout), or the document's CSS draws characters zonks cannot
    /// determine (`content: attr(…)`).
    WholeFont,
    /// Fonts that cannot be embedded (`embed_fonts`: a CSS value or
    /// selector the embedding cannot resolve, a font collection, a face
    /// whose licence forbids embedding, more than 32 MiB of font data);
    /// the SVG is returned without embedded fonts.
    FontsNotEmbedded,
}

impl WarningKind {
    /// The kind's stable code (`invalid-setting`, `unsupported-setting`,
    /// `unsupported-markup`, `unsupported-style`, `collapsed-white-space`,
    /// `ignored-title`, `unknown-key`,
    /// `unknown-target`, `extra-entry`, `non-text-value`,
    /// `out-of-range-setting`, `missing-glyph`, `conflicting-constraint`,
    /// `whole-font`, `fonts-not-embedded`).
    pub fn as_str(self) -> &'static str {
        match self {
            WarningKind::InvalidSetting => "invalid-setting",
            WarningKind::UnsupportedSetting => "unsupported-setting",
            WarningKind::UnsupportedMarkup => "unsupported-markup",
            WarningKind::UnsupportedStyle => "unsupported-style",
            WarningKind::CollapsedWhiteSpace => "collapsed-white-space",
            WarningKind::IgnoredTitle => "ignored-title",
            WarningKind::UnknownKey => "unknown-key",
            WarningKind::UnknownTarget => "unknown-target",
            WarningKind::ExtraEntry => "extra-entry",
            WarningKind::NonTextValue => "non-text-value",
            WarningKind::OutOfRangeSetting => "out-of-range-setting",
            WarningKind::MissingGlyph => "missing-glyph",
            WarningKind::ConflictingConstraint => "conflicting-constraint",
            WarningKind::WholeFont => "whole-font",
            WarningKind::FontsNotEmbedded => "fonts-not-embedded",
        }
    }
}

impl std::fmt::Display for WarningKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Input a render accepted with a fallback; the output is the same as
/// without the warning being collected.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Warning {
    pub kind: WarningKind,
    pub message: String,
    /// Where in the source, when the fallback knows.
    pub location: Option<Location>,
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)?;
        if let Some(Location { line, column }) = self.location {
            write!(f, " (line {line}, column {column})")?;
        }
        write!(f, " [{}]", self.kind)
    }
}

std::thread_local! {
    /// The running render's warnings; `None` outside a render.
    static SINK: RefCell<Option<Vec<Warning>>> = const { RefCell::new(None) };
}

/// Records a warning for the render on this thread (once per kind and
/// message); outside a render it is dropped.
pub(crate) fn warn(kind: WarningKind, message: impl Into<String>) {
    warn_at(kind, message, None);
}

/// [`warn`] at a source position.
pub(crate) fn warn_at(kind: WarningKind, message: impl Into<String>, location: Option<Location>) {
    SINK.with_borrow_mut(|sink| {
        if let Some(list) = sink {
            let warning = Warning {
                kind,
                message: message.into(),
                location,
            };
            if !list.contains(&warning) {
                list.push(warning);
            }
        }
    });
}

/// Warns `collapsed-white-space` when `family`'s text holds tabs or line
/// breaks it draws as spaces where Mermaid keeps them (`white-space: pre`).
/// Elsewhere SVG text collapses white space in Mermaid as well.
pub(crate) fn warn_collapsed(family: &str, text: &str) {
    if text.contains(['\t', '\n', '\r']) {
        warn(
            WarningKind::CollapsedWhiteSpace,
            format!("{family} text draws tabs and line breaks as spaces"),
        );
    }
}

/// The position of offset `at` of the normalized source (whose lines are
/// the source's).
pub(crate) fn position(normalized: &str, at: usize) -> Location {
    let (line, column) = crate::diagnostics::line_column(normalized, at);
    Location { line, column }
}

/// Runs `f` collecting its warnings; the thread's previous collection is
/// restored afterwards, also when `f` panics.
pub(crate) fn collect<T>(f: impl FnOnce() -> T) -> (T, Vec<Warning>) {
    struct Restore(Option<Option<Vec<Warning>>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(previous) = self.0.take() {
                SINK.set(previous);
            }
        }
    }
    let mut restore = Restore(Some(SINK.replace(Some(Vec::new()))));
    let value = f();
    let warnings = SINK.replace(restore.0.take().expect("restored once"));
    (value, warnings.unwrap_or_default())
}
