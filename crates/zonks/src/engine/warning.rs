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
    /// Label markup drawn as its raw text (KaTeX in sequence diagrams).
    UnsupportedMarkup,
    /// A front-matter title the diagram family does not draw.
    IgnoredTitle,
    /// A configuration key the layout does not read (`grid.*`).
    UnknownKey,
    /// A placement for no element of the diagram (`grid.placements`).
    UnknownTarget,
    /// More placement entries than the diagram has occurrences of the id.
    ExtraEntry,
}

impl WarningKind {
    /// The kind's stable code (`invalid-setting`, `unsupported-setting`,
    /// `unsupported-markup`, `ignored-title`, `unknown-key`,
    /// `unknown-target`, `extra-entry`).
    pub fn as_str(self) -> &'static str {
        match self {
            WarningKind::InvalidSetting => "invalid-setting",
            WarningKind::UnsupportedSetting => "unsupported-setting",
            WarningKind::UnsupportedMarkup => "unsupported-markup",
            WarningKind::IgnoredTitle => "ignored-title",
            WarningKind::UnknownKey => "unknown-key",
            WarningKind::UnknownTarget => "unknown-target",
            WarningKind::ExtraEntry => "extra-entry",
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
    SINK.with_borrow_mut(|sink| {
        if let Some(list) = sink {
            let warning = Warning {
                kind,
                message: message.into(),
                location: None,
            };
            if !list.contains(&warning) {
                list.push(warning);
            }
        }
    });
}

/// Runs `f` collecting its warnings; the thread's previous collection is
/// restored afterwards, also when `f` panics.
pub(super) fn collect<T>(f: impl FnOnce() -> T) -> (T, Vec<Warning>) {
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
