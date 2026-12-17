//! `UsecaseModelBuilder.finalize`: symbols, conflicts and the committed
//! model (`usecaseDb` state), in JavaScript `Map` insertion order.
use super::json::Json;
use super::parser::{ElementKind, RelationType};
use super::{Failure, Label, Location};

mod collect;
mod finalize;

pub(crate) use finalize::finalize;

/// A `Map` keyed by id in insertion order (`set` on a present key keeps
/// its position).
#[derive(Clone, Debug)]
pub(crate) struct Ordered<V>(pub(crate) Vec<(String, V)>);

impl<V> Default for Ordered<V> {
    fn default() -> Self {
        Self(vec![])
    }
}

impl<V> Ordered<V> {
    pub(crate) fn get(&self, id: &str) -> Option<&V> {
        self.0.iter().find(|(k, _)| k == id).map(|(_, v)| v)
    }
    fn get_mut(&mut self, id: &str) -> Option<&mut V> {
        self.0.iter_mut().find(|(k, _)| k == id).map(|(_, v)| v)
    }
    fn contains(&self, id: &str) -> bool {
        self.get(id).is_some()
    }
    fn set(&mut self, id: &str, value: V) {
        match self.get_mut(id) {
            Some(v) => *v = value,
            None => self.0.push((id.to_owned(), value)),
        }
    }
    fn delete(&mut self, id: &str) {
        self.0.retain(|(k, _)| k != id);
    }
    pub(crate) fn values(&self) -> impl Iterator<Item = &V> {
        self.0.iter().map(|(_, v)| v)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Actor {
    pub(crate) id: String,
    pub(crate) label: Label,
    /// `normal`, `hollow`, `awesome` or `icon`.
    pub(crate) kind: String,
    pub(crate) icon: Option<String>,
    pub(crate) business: bool,
    pub(crate) stereotype: Option<String>,
    pub(crate) parent_id: Option<String>,
    pub(crate) classes: Vec<String>,
    pub(crate) styles: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct UseCase {
    pub(crate) id: String,
    pub(crate) label: Label,
    pub(crate) shape: String,
    pub(crate) business: bool,
    pub(crate) stereotype: Option<String>,
    pub(crate) parent_id: Option<String>,
    pub(crate) classes: Vec<String>,
    pub(crate) styles: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Boundary {
    pub(crate) id: String,
    pub(crate) label: Label,
    pub(crate) kind: String,
    pub(crate) members: Vec<String>,
    pub(crate) classes: Vec<String>,
    pub(crate) styles: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Relationship {
    pub(crate) id: String,
    pub(crate) explicit_id: bool,
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) kind: RelationType,
    pub(crate) arrow_type: u8,
    pub(crate) label: Option<Label>,
    pub(crate) minlen: f64,
    pub(crate) classes: Vec<String>,
    pub(crate) styles: Vec<String>,
    pub(crate) animate: bool,
    pub(crate) animation: Option<String>,
    /// The parser input offset of the relationship (diagnostics).
    pub(crate) at: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Note {
    pub(crate) id: String,
    pub(crate) target: String,
    pub(crate) label: Label,
    /// The parser input offset of the note's target (diagnostics).
    pub(crate) at: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct JsonNode {
    pub(crate) id: String,
    pub(crate) value: Json,
    pub(crate) classes: Vec<String>,
    pub(crate) styles: Vec<String>,
}

/// The committed model.
#[derive(Clone, Debug, Default)]
pub(crate) struct Model {
    pub(crate) actors: Ordered<Actor>,
    pub(crate) use_cases: Ordered<UseCase>,
    pub(crate) boundaries: Ordered<Boundary>,
    pub(crate) relationships: Vec<Relationship>,
    pub(crate) notes: Ordered<Note>,
    pub(crate) json_nodes: Ordered<JsonNode>,
    pub(crate) class_defs: Ordered<Vec<String>>,
    pub(crate) direction: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    /// The first parser input offset of each actor, use case, boundary and
    /// JSON node id (diagnostics).
    pub(crate) declared: Vec<(String, usize)>,
}

impl Model {
    /// The parser input offset where the layout element `id` of `kind` is
    /// declared: an element or boundary where its id first appears, a note
    /// at its target, a relationship or note edge at its statement.
    pub(crate) fn declared_at(&self, kind: crate::diagnostics::Element, id: &str) -> Option<usize> {
        use crate::diagnostics::Element;
        match kind {
            Element::Node | Element::Subgraph => self
                .declared
                .iter()
                .find(|(k, _)| k == id)
                .map(|(_, at)| *at)
                .or_else(|| self.notes.get(id).map(|n| n.at)),
            Element::Edge => self
                .relationships
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.at)
                .or_else(|| self.notes.get(id.strip_suffix("-edge")?).map(|n| n.at)),
        }
    }
}

/// A builder element state.
#[derive(Clone, Debug)]
struct State {
    kind: ElementKind,
    id: String,
    label: Label,
    location: Location,
    classes: Vec<String>,
    parent: Option<(String, Location)>,
    shape: Option<&'static str>,
    stereotype: Option<String>,
    stereotype_location: Option<Location>,
    business: Option<bool>,
    actor_type: Option<String>,
    icon: Option<String>,
}

#[derive(Clone, Debug)]
struct BoundaryState {
    label: Label,
    location: Location,
    classes: Vec<String>,
    members: Vec<String>,
    kind: Option<String>,
}

#[derive(Clone, Debug)]
struct Origin {
    kind: &'static str,
    location: Location,
    generated: bool,
    label: Option<String>,
}

type Res<T> = Result<T, Failure>;

struct Builder<'a> {
    map: &'a crate::diagnostics::SourceMap<'a>,
    model: Model,
}

fn push_unique(target: &mut Vec<String>, values: &[String]) {
    for v in values {
        if !target.contains(v) {
            target.push(v.clone());
        }
    }
}

fn record_first(first: &mut Vec<(String, usize)>, id: &str, offset: usize) {
    match first.iter_mut().find(|(k, _)| k == id) {
        Some((_, o)) if offset < *o => *o = offset,
        Some(_) => {}
        None => first.push((id.to_owned(), offset)),
    }
}

fn first_of(first: &[(String, usize)], id: &str) -> usize {
    first.iter().find(|(k, _)| k == id).map_or(0, |(_, o)| *o)
}

fn generated_from(o: &Origin) -> Option<String> {
    if o.generated { o.label.clone() } else { None }
}
