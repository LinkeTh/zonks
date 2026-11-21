//! The visitor outputs: the drafts of the builder calls.
use crate::diagrams::usecase::{Label, Location};

/// A metadata value: an identifier or string, or `true`/`false`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MetaValue {
    Str(String),
    Bool(bool),
}

#[derive(Clone, Debug)]
pub(crate) struct Property {
    pub(crate) key: String,
    pub(crate) value: MetaValue,
    pub(crate) location: Location,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Metadata {
    pub(crate) properties: Vec<Property>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementKind {
    Actor,
    Usecase,
}

impl ElementKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Actor => "actor",
            Self::Usecase => "usecase",
        }
    }
}

/// `actorDraft` / `entityDraft`.
#[derive(Clone, Debug)]
pub(crate) struct ElementDraft {
    pub(crate) id: String,
    pub(crate) kind: ElementKind,
    pub(crate) label: Label,
    pub(crate) location: Location,
    pub(crate) generated: bool,
    pub(crate) parent: Option<(String, Location)>,
    pub(crate) shape: Option<&'static str>,
    pub(crate) metadata: Option<Metadata>,
    pub(crate) stereotype: Option<String>,
    pub(crate) classes: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct BoundaryDraft {
    pub(crate) id: String,
    pub(crate) label: Label,
    pub(crate) location: Location,
    pub(crate) generated: bool,
    pub(crate) classes: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct JsonDraft {
    pub(crate) id: String,
    /// The object literal (parsed by the builder's caller).
    pub(crate) literal: (usize, usize),
    pub(crate) location: Location,
    pub(crate) classes: Vec<String>,
}

/// `endpoint(entity, declaration)`.
#[derive(Clone, Debug)]
pub(crate) struct Endpoint {
    pub(crate) id: String,
    pub(crate) label: Label,
    pub(crate) location: Location,
    pub(crate) generated: bool,
    pub(crate) declaration: bool,
    pub(crate) classes_on_reference: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelationType {
    Association,
    Include,
    Extend,
    Generalization,
}

impl RelationType {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Association => "association",
            Self::Include => "include",
            Self::Extend => "extend",
            Self::Generalization => "generalization",
        }
    }
}

/// `ARROW_TYPE`.
pub(crate) mod arrow {
    pub(crate) const SOLID_ARROW: u8 = 0;
    pub(crate) const BACK_ARROW: u8 = 1;
    pub(crate) const LINE_SOLID: u8 = 2;
    pub(crate) const CIRCLE_ARROW: u8 = 3;
    pub(crate) const CROSS_ARROW: u8 = 4;
    pub(crate) const CIRCLE_ARROW_REVERSED: u8 = 5;
    pub(crate) const CROSS_ARROW_REVERSED: u8 = 6;
}

#[derive(Clone, Debug)]
pub(crate) struct Arrow {
    pub(crate) kind: RelationType,
    pub(crate) arrow_type: u8,
    pub(crate) label: Option<Label>,
    pub(crate) minlen: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct RelationDraft {
    pub(crate) source: Endpoint,
    pub(crate) target: Endpoint,
    pub(crate) location: Location,
    pub(crate) explicit_id: Option<(String, Location)>,
    pub(crate) arrow: Arrow,
}

#[derive(Clone, Debug)]
pub(crate) struct NoteDraft {
    pub(crate) target: String,
    pub(crate) target_location: Location,
    pub(crate) label: Label,
}

#[derive(Clone, Debug)]
pub(crate) struct MetadataAssignment {
    pub(crate) target: String,
    pub(crate) target_location: Location,
    pub(crate) metadata: Metadata,
}

/// `class a, b c`: the targets (with locations) and the classes.
pub(crate) type ClassAssignment = (Vec<(String, Location)>, Vec<String>);

/// The builder calls of a parse, in order.
#[derive(Debug, Default)]
pub(crate) struct Drafts {
    pub(crate) elements: Vec<ElementDraft>,
    pub(crate) boundaries: Vec<BoundaryDraft>,
    pub(crate) json: Vec<JsonDraft>,
    pub(crate) relationships: Vec<RelationDraft>,
    pub(crate) notes: Vec<NoteDraft>,
    pub(crate) metadata_assignments: Vec<MetadataAssignment>,
    pub(crate) class_definitions: Vec<(Vec<String>, Vec<String>)>,
    pub(crate) class_assignments: Vec<ClassAssignment>,
    pub(crate) style_assignments: Vec<(String, Location, Vec<String>)>,
    pub(crate) directions: Vec<String>,
    pub(crate) acc_title: Option<String>,
    pub(crate) acc_description: Option<String>,
}
