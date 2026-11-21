//! Mermaid's architecture diagram: `ArchitectureDB` from the parse
//! ([`parser`], [`db`]), laid out by zonks-flow ([`flow`]; every
//! `layout` name, `fcose` too, is an alias of it) and drawn after
//! `svgDraw.ts` ([`paint`]) from the [`Placement`].
mod db;
mod flow;
mod paint;
mod parser;

pub(crate) use paint::svg;

use crate::svg::Bounds;
use anyhow::{Context, Result, bail, ensure};
use db::Db;
use serde_json::Value;

/// The width edge labels wrap at on zonks-flow (Mermaid wraps them at
/// their laid-out edge's length, only known after sizing them).
pub(crate) const LABEL_WIDTH: f64 = 200.0;

/// Where the painter draws: per `db.nodes` entry its box (a service with its caption,
/// a junction's rectangle), per group its box and title origin, per edge
/// its path.
pub(crate) struct Placement {
    pub(crate) nodes: Vec<Bounds>,
    pub(crate) groups: Vec<GroupBox>,
    pub(crate) edges: Vec<EdgePath>,
}

pub(crate) struct GroupBox {
    pub(crate) rect: Bounds,
    /// The point the group icon and title are drawn from
    /// (`Painter::group_title`), and the title's wrapping width.
    pub(crate) title: (f64, f64),
    pub(crate) title_width: f64,
}

/// A drawn edge: its points from the `lhs` to the `rhs` end and the centre of its upright label.
pub(crate) struct EdgePath {
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) label: (f64, f64),
}

/// The common database and `ArchitectureDB` of a source.
fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<(crate::parse::common::CommonDb, Db)> {
    let (ast, title) = crate::parse::langium_input_with(code, config, parser::parse)?;
    let common = crate::parse::common::populate(&ast.common, title.as_deref(), config)?;
    Ok((common, Db::populate(&ast)?))
}

/// The `architecture` configuration fields the renderer reads.
pub(crate) struct Conf {
    pub(crate) padding: f64,
    pub(crate) icon_size: f64,
    pub(crate) font_size: f64,
    pub(crate) use_max_width: bool,
}

/// The configuration.
pub(crate) fn conf(c: &Value) -> Result<Conf> {
    let n = |k: &str| -> Result<f64> {
        c.get(k)
            .and_then(Value::as_f64)
            .with_context(|| format!("non-numeric architecture.{k} is not implemented"))
    };
    Ok(Conf {
        padding: n("padding")?,
        icon_size: n("iconSize")?,
        font_size: n("fontSize")?,
        use_max_width: c.get("useMaxWidth").is_none_or(crate::config::js::truthy),
    })
}

/// What the layout rejects as Mermaid's cytoscape does (`addEdges`): an
/// edge id `lhs-rhs` used twice or by a group, service or junction; and
/// edges from a node to itself (cytoscape draws loops, which are not
/// implemented).
pub(crate) fn check_edges(db: &Db) -> Result<()> {
    let mut ids: Vec<String> = vec![];
    for e in &db.edges {
        let id = format!("{}-{}", e.lhs, e.rhs);
        if ids.contains(&id) || db.groups.iter().any(|g| g.id == id) || db.nodes.iter().any(|n| n.id == id) {
            bail!("Can not create second element with ID `{id}`");
        }
        ensure!(
            e.lhs != e.rhs,
            "architecture edges from a node to itself (cytoscape loops) are not implemented"
        );
        ids.push(id);
    }
    Ok(())
}
