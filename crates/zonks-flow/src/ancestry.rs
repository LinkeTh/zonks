//! Walks up a containment tree (scopes or groups) given by each id's
//! parent: ancestry tests, the lowest common ancestor, the ids between an
//! id and one of its ancestors, and the scopes an edge spans, for the
//! planning of the hierarchy (`Hierarchy::build`).
use crate::model::{Endpoint, GroupId, ScopeId};
use std::marker::PhantomData;

/// A tree given by each id's parent (`None`: a root). The parent relation
/// must be acyclic, or the walks do not end: the engine builds trees only
/// after `validate::input` rejected containment cycles
/// (`Hierarchy::build` runs after it).
pub(crate) struct Tree<Id, F> {
    parent: F,
    id: PhantomData<fn(Id)>,
}

impl<Id: Copy + Eq, F: Fn(Id) -> Option<Id>> Tree<Id, F> {
    pub(crate) fn new(parent: F) -> Self {
        Self { parent, id: PhantomData }
    }

    /// `first` and its ancestors, nearest first (nothing for `None`).
    pub(crate) fn chain(&self, first: Option<Id>) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(first, move |&id| (self.parent)(id))
    }

    /// `id` and its ancestors, nearest first.
    pub(crate) fn up_from(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        self.chain(Some(id))
    }

    /// Whether `ancestor` is `id` or one of its ancestors.
    pub(crate) fn is_ancestor(&self, ancestor: Id, id: Id) -> bool {
        self.up_from(id).any(|a| a == ancestor)
    }

    /// The nearest common ancestor of `a` and `b` (`a` itself when it
    /// contains `b`). Ids of one tree always have one.
    pub(crate) fn common_ancestor(&self, a: Id, b: Id) -> Id {
        self.up_from(a).find(|&s| self.is_ancestor(s, b)).expect("the ids share a root")
    }

    /// `from` and its ancestors below `ancestor` (excluded), nearest
    /// first; `ancestor` must contain `from`.
    pub(crate) fn below(&self, from: Id, ancestor: Id) -> impl Iterator<Item = Id> + '_ {
        self.up_from(from).take_while(move |&s| s != ancestor)
    }
}

/// The scopes an edge spans: its ends' scopes and their nearest common
/// ancestor, the scope that owns the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) start: ScopeId,
    pub(crate) end: ScopeId,
    pub(crate) owner: ScopeId,
}

impl<F: Fn(ScopeId) -> Option<ScopeId>> Tree<ScopeId, F> {
    /// The span of an edge from `source` to `target`: each end's scope is
    /// the scope that contains it (`parent_of`), or the group's own scope
    /// (`scope_of`) for a group end whose other end lies on or inside it
    /// (the edge then starts or ends inside the group); the owner is their
    /// common ancestor.
    pub(crate) fn span(
        &self,
        source: Endpoint,
        target: Endpoint,
        parent_of: impl Fn(Endpoint) -> ScopeId,
        scope_of: impl Fn(GroupId) -> ScopeId,
    ) -> Span {
        let mut start = parent_of(source);
        let mut end = parent_of(target);
        if source != target {
            if let Endpoint::Group(g) = source
                && self.is_ancestor(scope_of(g), end)
            {
                start = scope_of(g);
            }
            if let Endpoint::Group(g) = target
                && self.is_ancestor(scope_of(g), start)
            {
                end = scope_of(g);
            }
        }
        Span {
            start,
            end,
            owner: self.common_ancestor(start, end),
        }
    }
}

#[cfg(test)]
mod tests;
