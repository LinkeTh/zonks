//! `ArchitectureDB` (`architectureDb.ts`) populated from the parse
//! (`parser.rs`, `architectureParser.ts`).
use super::parser::Ast;
use anyhow::{Result, bail};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dir {
    L,
    R,
    T,
    B,
}

impl Dir {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "L" => Dir::L,
            "R" => Dir::R,
            "T" => Dir::T,
            "B" => Dir::B,
            _ => return None,
        })
    }
    pub(crate) fn x(self) -> bool {
        matches!(self, Dir::L | Dir::R)
    }
    pub(crate) fn y(self) -> bool {
        !self.x()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Service,
    Junction,
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) kind: Kind,
    pub(crate) icon: Option<String>,
    pub(crate) icon_text: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) parent: Option<String>,
    /// Indexes into [`Db::edges`].
    pub(crate) edges: Vec<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub(crate) id: String,
    pub(crate) icon: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) parent: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Edge {
    /// Path ID after the render prefix; its label carries this same data-id.
    pub(crate) dom_id: String,
    pub(crate) lhs: String,
    pub(crate) lhs_dir: Dir,
    pub(crate) lhs_into: bool,
    pub(crate) lhs_group: bool,
    pub(crate) rhs: String,
    pub(crate) rhs_dir: Dir,
    pub(crate) rhs_into: bool,
    pub(crate) rhs_group: bool,
    pub(crate) title: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Hint {
    pub(crate) row: bool,
    pub(crate) members: Vec<String>,
    /// Where the `align` statement starts in the source, when it maps.
    pub(crate) location: Option<crate::engine::Location>,
}

#[derive(Default, Debug)]
pub(crate) struct Db {
    /// Services and junctions in insertion order (`nodes`, a `Map`).
    pub(crate) nodes: Vec<Node>,
    pub(crate) groups: Vec<Group>,
    pub(crate) edges: Vec<Edge>,
    pub(crate) hints: Vec<Hint>,
    /// `registeredIds`: id → "node" | "group".
    registered: Vec<(String, &'static str)>,
}

impl Db {
    fn registered(&self, id: &str) -> Option<&'static str> {
        self.registered.iter().find(|r| r.0 == id).map(|r| r.1)
    }

    pub(crate) fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn check_parent(&self, kind: &str, id: &str, parent: Option<&String>) -> Result<()> {
        if self.registered(id).is_some() {
            bail!("The {kind} id [{id}] is already in use by another {}", self.registered(id).unwrap());
        }
        if let Some(p) = parent {
            if id == p {
                bail!("The {kind} [{id}] cannot be placed within itself");
            }
            match self.registered(p) {
                None => bail!("The {kind} [{id}]'s parent does not exist. Please make sure the parent is created before this {kind}"),
                Some("node") => bail!("The {kind} [{id}]'s parent is not a group"),
                _ => {}
            }
        }
        Ok(())
    }

    /// `populateDb(ast, db)` after `populateCommonDb`; `locate` maps a
    /// parser input offset to the source.
    pub(crate) fn populate(ast: &Ast, locate: impl Fn(usize) -> Option<crate::engine::Location>) -> Result<Db> {
        let mut db = Db::default();
        for g in &ast.groups {
            db.check_parent("group", &g.id, g.parent.as_ref())?;
            db.registered.push((g.id.clone(), "group"));
            db.groups.push(Group {
                id: g.id.clone(),
                icon: g.icon.clone(),
                title: g.title.clone(),
                parent: g.parent.clone(),
            });
        }
        for (list, kind) in [(&ast.services, Kind::Service), (&ast.junctions, Kind::Junction)] {
            for s in list {
                let service = kind == Kind::Service;
                let word = if service { "service" } else { "junction" };
                db.check_parent(word, &s.id, s.parent.as_ref())?;
                db.registered.push((s.id.clone(), "node"));
                db.nodes.push(Node {
                    id: s.id.clone(),
                    kind: kind.clone(),
                    icon: s.icon.clone().filter(|_| service),
                    icon_text: s.icon_text.clone().filter(|_| service),
                    title: s.title.clone().filter(|_| service),
                    parent: s.parent.clone(),
                    edges: vec![],
                });
            }
        }
        // Legal IDs can contain underscores: a_b -> c and a -> b_c have
        // the same DOM stem. Keep declaration order within each stem.
        let mut suffixes = HashMap::<String, usize>::new();
        let mut ungrouped: Vec<(String, Option<usize>)> = vec![];
        for e in &ast.edges {
            let (lhs, rhs) = (&e.lhs, &e.rhs);
            let dir = |d: &str, side: &str| -> Result<Dir> {
                Dir::parse(d)
                    .ok_or_else(|| anyhow::anyhow!("Invalid direction given for {side} hand side of edge {lhs}--{rhs}. Expected (L,R,T,B) got {d}"))
            };
            let lhs_dir = dir(&e.lhs_dir, "left")?;
            let rhs_dir = dir(&e.rhs_dir, "right")?;
            let exists = |id: &str| db.node(id).is_some() || db.groups.iter().any(|g| g.id == id);
            if !exists(lhs) {
                bail!("The left-hand id [{lhs}] does not yet exist. Please create the service/group before declaring an edge to it.");
            }
            if !exists(rhs) {
                bail!("The right-hand id [{rhs}] does not yet exist. Please create the service/group before declaring an edge to it.");
            }
            // D504: an end naming a group is an error of its own (v12 threw a `TypeError`).
            for (side, id) in [("left", lhs), ("right", rhs)] {
                if db.node(id).is_none() {
                    bail!("The {side}-hand id [{id}] is a group. Add {{group}} to a service inside it instead.");
                }
            }
            let (lg, rg) = (db.node(lhs).and_then(|n| n.parent.clone()), db.node(rhs).and_then(|n| n.parent.clone()));
            let same = matches!((&lg, &rg), (Some(a), Some(b)) if a == b);
            if e.lhs_group && same {
                bail!("The left-hand id [{lhs}] is modified to traverse the group boundary, but the edge does not pass through two groups.");
            }
            if e.rhs_group && same {
                bail!("The right-hand id [{rhs}] is modified to traverse the group boundary, but the edge does not pass through two groups.");
            }
            // D504: `{group}` on an end in no group is ignored (v12 still moved the end).
            let mut flags = [e.lhs_group, e.rhs_group];
            for (k, (id, parent)) in [(lhs, &lg), (rhs, &rg)].into_iter().enumerate() {
                if flags[k] && parent.is_none() {
                    flags[k] = false;
                    ungrouped.push((id.clone(), e.group_at[k]));
                }
            }
            let i = db.edges.len();
            let suffix = suffixes.entry(format!("{lhs}_{rhs}")).or_default();
            let dom_id = format!("L_{lhs}_{rhs}_{suffix}");
            *suffix += 1;
            db.edges.push(Edge {
                dom_id,
                lhs: lhs.clone(),
                lhs_dir,
                lhs_into: e.lhs_into,
                lhs_group: flags[0],
                rhs: rhs.clone(),
                rhs_dir,
                rhs_into: e.rhs_into,
                rhs_group: flags[1],
                title: e.title.clone(),
            });
            for id in [lhs, rhs] {
                if let Some(n) = db.nodes.iter_mut().find(|n| n.id == *id) {
                    n.edges.push(i);
                }
            }
        }
        if let Some((first, at)) = ungrouped.first() {
            let why = |id: &str| format!("`{{group}}` after `{id}` is ignored: `{id}` is in no group, so the edge has no group border to meet");
            let mut message = format!("{}. Put `{first}` in a group with `in`, or drop the `{{group}}`.", why(first));
            for (id, _) in &ungrouped[1..] {
                message.push_str(&format!(" Also: {}.", why(id)));
            }
            crate::engine::warn_at(crate::engine::WarningKind::ConflictingConstraint, message, at.and_then(&locate));
        }
        for a in &ast.alignments {
            let (direction, members) = (&a.direction, &a.members);
            if members.len() < 2 {
                bail!("An align directive requires at least two members; got {}", members.len());
            }
            let mut seen: Vec<&String> = vec![];
            for id in members {
                if db.registered(id) != Some("node") {
                    bail!("align {direction} references [{id}], which is not a service or junction");
                }
                if seen.contains(&id) {
                    bail!("align {direction} lists [{id}] more than once");
                }
                seen.push(id);
            }
            db.hints.push(Hint {
                row: direction == "row",
                members: members.clone(),
                location: locate(a.at),
            });
        }
        Ok(db)
    }
}

#[cfg(test)]
mod tests;
