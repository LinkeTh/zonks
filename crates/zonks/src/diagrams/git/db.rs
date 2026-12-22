//! Mermaid's git graph database (`gitGraphAst.ts`) filled from the Langium
//! AST as `gitGraphParser.ts` does (`populate`).
//!
//! Commit ids, tags, messages and branch names are text, not labels
//! (Mermaid 13, D563): their character references are read and a tag in
//! them is drawn as written. A branch name is kept as written, since
//! `checkout` and `merge` name it so; its rows are read when drawn.
use super::parser::{Ast, Statement};
use crate::diagrams::label::characters;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::HashMap;

/// `commitType`.
pub(crate) const NORMAL: u8 = 0;
pub(crate) const REVERSE: u8 = 1;
pub(crate) const HIGHLIGHT: u8 = 2;
pub(crate) const MERGE: u8 = 3;
pub(crate) const CHERRY_PICK: u8 = 4;

#[derive(Clone, Debug)]
pub(crate) struct Commit {
    pub(crate) id: String,
    pub(crate) message: String,
    pub(crate) seq: usize,
    pub(crate) kind: u8,
    pub(crate) custom_type: Option<u8>,
    pub(crate) custom_id: bool,
    pub(crate) tags: Vec<String>,
    pub(crate) parents: Vec<String>,
    pub(crate) branch: String,
}

/// An insertion-ordered map (JavaScript `Map`: `set` keeps a key's place).
pub(crate) struct Ordered<V> {
    keys: Vec<String>,
    values: HashMap<String, V>,
}

impl<V> Default for Ordered<V> {
    fn default() -> Self {
        Self {
            keys: vec![],
            values: HashMap::new(),
        }
    }
}

impl<V> Ordered<V> {
    pub(crate) fn set(&mut self, key: &str, value: V) {
        if !self.values.contains_key(key) {
            self.keys.push(key.to_owned());
        }
        self.values.insert(key.to_owned(), value);
    }
    pub(crate) fn get(&self, key: &str) -> Option<&V> {
        self.values.get(key)
    }
    pub(crate) fn has(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.keys.iter().map(|k| (k, &self.values[k]))
    }
}

pub(crate) struct GitDb {
    pub(crate) commits: Ordered<Commit>,
    head: Option<String>,
    branch_config: Ordered<Option<f64>>,
    branches: Ordered<Option<String>>,
    curr_branch: String,
    pub(crate) direction: String,
    seq: usize,
    /// Every `id:` a `commit` or `merge` writes: generated ids keep clear
    /// of them.
    written: std::collections::HashSet<String>,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    pub(crate) title: String,
}

/// The 32-bit golden-ratio constant of Mermaid 13's `nextId` (D260).
const GOLDEN: u32 = 0x9e37_79b1;

impl GitDb {
    /// `populate(ast, db)` after `clear()`: `config` is the resolved
    /// configuration (its `gitGraph` section merged over the defaults).
    pub(crate) fn from_ast(ast: &Ast, frontmatter_title: Option<&str>, config: &Value) -> Result<Self> {
        let git = &config["gitGraph"];
        // Values of other types are the defaults.
        let main = git["mainBranchName"].as_str().unwrap_or("main").to_owned();
        let main_order = match &git["mainBranchOrder"] {
            Value::Null => None,
            v => Some(v.as_f64().unwrap_or(0.0)),
        };
        let mut db = GitDb {
            commits: Ordered::default(),
            head: None,
            branch_config: Ordered::default(),
            branches: Ordered::default(),
            curr_branch: main.clone(),
            direction: "LR".into(),
            seq: 0,
            written: ast
                .statements
                .iter()
                .filter_map(|s| match s {
                    Statement::Commit { id, .. } | Statement::Merge { id, .. } => id.clone(),
                    _ => None,
                })
                .collect(),
            acc_title: String::new(),
            acc_description: String::new(),
            title: String::new(),
        };
        db.branch_config.set(&main, main_order);
        db.branches.set(&main, None);
        // The frontmatter title (`Diagram.fromText`), then `populateCommonDb`.
        let common = crate::parse::common::populate(&ast.common, frontmatter_title, None)?;
        (db.title, db.acc_title, db.acc_description) = (common.title.to_string(), common.acc_title, common.acc_description);
        if let Some(dir) = &ast.dir {
            db.direction.clone_from(dir);
        }
        let kind = |k: &Option<String>| match k.as_deref() {
            Some("REVERSE") => Some(REVERSE),
            Some("HIGHLIGHT") => Some(HIGHLIGHT),
            Some(_) => Some(NORMAL),
            None => None,
        };
        for statement in &ast.statements {
            match statement {
                Statement::Commit { id, message, tags, kind: k } => db.commit(
                    id.clone(),
                    message.clone().unwrap_or_default(),
                    kind(k).unwrap_or(NORMAL),
                    Some(tags.clone()),
                )?,
                Statement::Branch { name, order } => db.branch(name, Some(order.unwrap_or(0.0)))?,
                Statement::Merge { branch, id, tags, kind: k } => db.merge(branch, id.clone().unwrap_or_default(), kind(k), Some(tags.clone()))?,
                Statement::Checkout { branch } => db.checkout(branch)?,
                Statement::CherryPicking { id, tags, parent } => {
                    let tags = Some(tags.clone()).filter(|t| !t.is_empty());
                    db.cherry_pick(id.clone(), tags, parent.clone())?
                }
            }
        }
        Ok(db)
    }

    /// Mermaid 13's `nextId` (D260): `<seq>-` and the first seven of eight
    /// hex digits of `Math.imul(salt, GOLDEN) >>> 0`, the salt starting at
    /// `seq + 1` and stepping by `GOLDEN` while the id is in use or written
    /// in the text (Mermaid 12.4.1 drew the digits from `Math.random`).
    fn next_id(&self) -> String {
        // `salt` is a double in JavaScript; `Math.imul` reads it mod 2^32.
        let mut salt = (self.seq as u32).wrapping_add(1);
        loop {
            let hex = format!("{:08x}", salt.wrapping_mul(GOLDEN));
            let id = format!("{}-{}", self.seq, &hex[..7]);
            if !self.commits.has(&id) && !self.written.contains(&id) {
                return id;
            }
            salt = salt.wrapping_add(GOLDEN);
        }
    }

    fn commit(&mut self, id: Option<String>, msg: String, kind: u8, tags: Option<Vec<String>>) -> Result<()> {
        let id = match id {
            Some(id) => characters(&id),
            None => String::new(),
        };
        let message = characters(&msg);
        let tags = match tags {
            Some(t) => t.iter().map(|t| characters(t)).collect(),
            None => vec![],
        };
        let id = if id.is_empty() { self.next_id() } else { id };
        let commit = Commit {
            id: id.clone(),
            message,
            seq: self.seq,
            kind,
            custom_type: None,
            custom_id: false,
            tags,
            parents: self.head.iter().cloned().collect(),
            branch: self.curr_branch.clone(),
        };
        self.seq += 1;
        self.head = Some(id.clone());
        self.commits.set(&id, commit);
        let branch = self.curr_branch.clone();
        self.branches.set(&branch, Some(id));
        Ok(())
    }

    fn branch(&mut self, name: &str, order: Option<f64>) -> Result<()> {
        ensure!(
            !self.branches.has(name),
            "Trying to create an existing branch. (Help: Either use a new name if you want create a new branch or try using \"checkout {name}\")"
        );
        self.branches.set(name, self.head.clone());
        self.branch_config.set(name, order);
        self.checkout(name)
    }

    fn merge(&mut self, other: &str, custom_id: String, override_type: Option<u8>, tags: Option<Vec<String>>) -> Result<()> {
        let custom_id = characters(&custom_id);
        let current = self
            .branches
            .get(&self.curr_branch)
            .cloned()
            .flatten()
            .and_then(|id| self.commits.get(&id).cloned());
        let other_head = self.branches.get(other).cloned().flatten();
        let other_commit = other_head.as_ref().and_then(|id| self.commits.get(id).cloned());
        if let (Some(c), Some(_)) = (&current, &other_commit) {
            ensure!(c.branch != other, "Cannot merge branch '{other}' into itself.");
        }
        ensure!(self.curr_branch != other, "Incorrect usage of \"merge\". Cannot merge a branch to itself");
        let current = current.with_context(|| format!("Incorrect usage of \"merge\". Current branch ({})has no commits", self.curr_branch))?;
        ensure!(
            self.branches.has(other),
            "Incorrect usage of \"merge\". Branch to be merged ({other}) does not exist"
        );
        let other_commit = other_commit.with_context(|| format!("Incorrect usage of \"merge\". Branch to be merged ({other}) has no commits"))?;
        ensure!(
            current.id != other_commit.id,
            "Incorrect usage of \"merge\". Both branches have same head"
        );
        ensure!(
            custom_id.is_empty() || !self.commits.has(&custom_id),
            "Incorrect usage of \"merge\". Commit with id:{custom_id} already exists, use different custom id"
        );
        let id = if custom_id.is_empty() { self.next_id() } else { custom_id.clone() };
        let parents = match &self.head {
            None => vec![],
            Some(h) => vec![h.clone(), other_head.unwrap_or_default()],
        };
        let commit = Commit {
            id: id.clone(),
            message: format!("merged branch {other} into {}", self.curr_branch),
            seq: self.seq,
            kind: MERGE,
            custom_type: override_type,
            custom_id: !custom_id.is_empty(),
            tags: tags.unwrap_or_default().iter().map(|t| characters(t)).collect(),
            parents,
            branch: self.curr_branch.clone(),
        };
        self.seq += 1;
        self.head = Some(id.clone());
        self.commits.set(&id, commit);
        let branch = self.curr_branch.clone();
        self.branches.set(&branch, Some(id));
        Ok(())
    }

    fn cherry_pick(&mut self, source: Option<String>, tags: Option<Vec<String>>, parent: Option<String>) -> Result<()> {
        let source = characters(&source.unwrap_or_default());
        let tags = tags.map(|t| t.iter().map(|t| characters(t)).collect::<Vec<_>>());
        let parent = parent.map(|p| characters(&p)).unwrap_or_default();
        let source_commit = self
            .commits
            .get(&source)
            .filter(|_| !source.is_empty())
            .cloned()
            .context("Incorrect usage of \"cherryPick\". Source commit id should exist and provided")?;
        ensure!(
            parent.is_empty() || source_commit.parents.contains(&parent),
            "Invalid operation: The specified parent commit is not an immediate parent of the cherry-picked commit."
        );
        ensure!(
            !(source_commit.kind == MERGE && parent.is_empty()),
            "Incorrect usage of cherry-pick: If the source commit is a merge commit, an immediate parent commit must be specified."
        );
        // The target id is always empty: cherry-pick onto the current branch.
        ensure!(
            source_commit.branch != self.curr_branch,
            "Incorrect usage of \"cherryPick\". Source commit is already on current branch"
        );
        let current = self
            .branches
            .get(&self.curr_branch)
            .cloned()
            .flatten()
            .filter(|id| !id.is_empty())
            .with_context(|| format!("Incorrect usage of \"cherry-pick\". Current branch ({})has no commits", self.curr_branch))?;
        ensure!(
            self.commits.has(&current),
            "Incorrect usage of \"cherry-pick\". Current branch has no commits"
        );
        let id = self.next_id();
        let tags = match tags {
            Some(t) => t.into_iter().filter(|t| !t.is_empty()).collect(),
            None => vec![format!(
                "cherry-pick:{}{}",
                source_commit.id,
                if source_commit.kind == MERGE {
                    format!("|parent:{parent}")
                } else {
                    String::new()
                }
            )],
        };
        let parents = match &self.head {
            None => vec![],
            Some(h) => vec![h.clone(), source_commit.id.clone()],
        };
        let commit = Commit {
            id: id.clone(),
            message: format!("cherry-picked {} into {}", source_commit.message, self.curr_branch),
            seq: self.seq,
            kind: CHERRY_PICK,
            custom_type: None,
            custom_id: false,
            tags,
            parents,
            branch: self.curr_branch.clone(),
        };
        self.seq += 1;
        self.head = Some(id.clone());
        self.commits.set(&id, commit);
        let branch = self.curr_branch.clone();
        self.branches.set(&branch, Some(id));
        Ok(())
    }

    fn checkout(&mut self, branch: &str) -> Result<()> {
        let head = self
            .branches
            .get(branch)
            .with_context(|| format!("Trying to checkout branch which is not yet created. (Help try using \"branch {branch}\")"))?;
        self.head = head.clone().filter(|id| !id.is_empty()).filter(|id| self.commits.has(id));
        self.curr_branch = branch.to_owned();
        Ok(())
    }

    /// `getBranchesAsObjArray()`: branch names by order (a missing order is
    /// `0.<index>`), stable.
    pub(crate) fn branches_by_order(&self) -> Vec<String> {
        let mut list: Vec<(f64, String)> = self
            .branch_config
            .iter()
            .enumerate()
            .map(|(i, (name, order))| {
                let order = order.unwrap_or_else(|| format!("0.{i}").parse().unwrap_or(0.0));
                (order, name.clone())
            })
            .collect();
        list.sort_by(|a, b| zonks_num::order::num(a.0, b.0));
        list.into_iter().map(|(_, n)| n).collect()
    }
}

#[cfg(test)]
mod tests;
