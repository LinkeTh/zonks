//! The sequence grammar's statement objects (what its actions hand to
//! `yy.apply`), typed: the parser emits them flat, in source order, and
//! `SequenceDb::apply` applies them.
use super::db::{LineType, Placement};

/// `parseMessage(str)`: a text with its `wrap:`/`nowrap:` prefix removed
/// (`wrap` absent when neither is given).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Text {
    pub(crate) text: String,
    pub(crate) wrap: Option<bool>,
}

/// `parseBoxData(str)`: the box title (sanitized; `None` when empty), its
/// colour and its `wrap:`/`nowrap:` prefix.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoxData {
    pub(crate) text: Option<String>,
    pub(crate) color: String,
    pub(crate) wrap: Option<bool>,
}

/// How a declared participant is drawn (`draw`; the figures beyond
/// `participant` and `actor` are ZenUML's annotators).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Draw {
    Participant,
    Actor,
    Database,
    Boundary,
    Control,
    Entity,
    Collections,
    Queue,
}

impl Draw {
    /// The `draw` value (the participant's `type`).
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Participant => "participant",
            Self::Actor => "actor",
            Self::Database => "database",
            Self::Boundary => "boundary",
            Self::Control => "control",
            Self::Entity => "entity",
            Self::Collections => "collections",
            Self::Queue => "queue",
        }
    }
}

/// A participant declaration (`{type: 'addParticipant', actor, …}`): an
/// actor named in a statement has only its key.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Participant {
    pub(crate) actor: String,
    /// `draw` (a declaration).
    pub(crate) draw: Option<Draw>,
    /// The `@{ … }` metadata text.
    pub(crate) config: Option<String>,
    /// The `as` alias.
    pub(crate) description: Option<Text>,
}

impl Participant {
    /// An actor a statement names (`actor`: `{type: 'addParticipant', actor}`).
    pub(crate) fn named(actor: String) -> Self {
        Self {
            actor,
            draw: None,
            config: None,
            description: None,
        }
    }
}

/// The actors a note is attached to: one beside it (`left of`, `right of`),
/// or `over` one or two (`[].concat(pair, pair).slice(0, 2)`: a single actor
/// twice).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NoteActors {
    Beside(String),
    Over(String, String),
}

/// What `links`, `link`, `properties` and `details` add to an actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActorTextKind {
    /// `addLinks`: a JSON object of links.
    Links,
    /// `addALink`: one `label @ url` link.
    Link,
    /// `addProperties`: a JSON object of properties.
    Properties,
    /// `addDetails`: an element of the host document.
    Details,
}

/// One statement object of the grammar, by its `type`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Statement {
    /// `sequenceIndex`: `autonumber` (`start` and `step` as `Number(text)`;
    /// `None` when absent or not finite).
    SequenceIndex { start: Option<f64>, step: Option<f64>, visible: bool },
    /// `addParticipant`.
    AddParticipant(Participant),
    /// `createParticipant`.
    CreateParticipant(Participant),
    /// `destroyParticipant`.
    DestroyParticipant(String),
    /// `activeStart`, `activeEnd`, `centralConnection` and
    /// `centralConnectionReverse`: a signal of one actor.
    ActorSignal { line: LineType, actor: String },
    /// `addNote`.
    AddNote { actors: NoteActors, placement: Placement, text: Text },
    /// `addLinks`, `addALink`, `addProperties`, `addDetails`.
    ActorText { kind: ActorTextKind, actor: String, text: Text },
    /// `addMessage` (`centralConnection` absent: `None`).
    AddMessage {
        from: String,
        to: String,
        line: LineType,
        msg: Text,
        activate: bool,
        central: Option<LineType>,
    },
    /// `boxStart`.
    BoxStart(BoxData),
    /// `boxEnd`.
    BoxEnd,
    /// The start of a block or a section (`loopStart`, `rectStart`,
    /// `optStart`, `breakStart`, `altStart`, `else`, `parStart`, `and`,
    /// `criticalStart`, `option`) with its text.
    BlockStart { line: LineType, text: Text },
    /// The end of a block (`loopEnd`, `rectEnd`, `optEnd`, `breakEnd`,
    /// `altEnd`, `parEnd`, `criticalEnd`). `anchor` (ZenUML only; the
    /// sequence grammar has none) is the participant an empty block is
    /// drawn around, the end message's `from`.
    BlockEnd { line: LineType, anchor: Option<String> },
}
