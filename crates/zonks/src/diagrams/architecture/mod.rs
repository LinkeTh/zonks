//! Mermaid's architecture diagram: `ArchitectureDB` from the parse
//! ([`parser`], [`db`]), laid out by zonks-flow ([`flow`]; every
//! `layout` name, `fcose` too, is an alias of it) and drawn after
//! `svgDraw.ts` ([`paint`]) from the [`Placement`].
mod db;
mod flow;
mod paint;
mod parser;

pub(crate) use paint::render;

use crate::svg::Bounds;
use anyhow::{Result, bail};
use db::Db;
use serde_json::Value;

/// The width group titles wrap at on zonks-flow (Mermaid wraps them at
/// their laid-out group's width, only known after sizing them):
/// [`crate::config::zonks_defaults::ARCHITECTURE_GROUP_TITLE_WIDTH`].
pub(crate) const LABEL_WIDTH: f64 = crate::config::zonks_defaults::ARCHITECTURE_GROUP_TITLE_WIDTH;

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

/// A drawn edge: its points from the `lhs` to the `rhs` end and the centre of its label.
pub(crate) struct EdgePath {
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) label: (f64, f64),
}

/// The common database and `ArchitectureDB` of a source.
fn parse_db_with(code: &crate::config::Preprocessed, config: &Value) -> Result<(crate::parse::common::CommonDb, Db)> {
    // `langium_input_with`, keeping the source map for the `align` positions.
    let text = crate::config::render_text(&code.cleaned, config).map_err(anyhow::Error::msg)?;
    let input = crate::config::parser_input(text);
    let map = crate::diagnostics::SourceMap::new(code, &input);
    let ast = parser::parse(&input).map_err(|e| crate::parse::located(e, &map))?;
    let common = crate::parse::common::populate(&ast.common, code.title.as_deref(), config)?;
    let locate = |at| map.position(at).map(|(line, column)| crate::engine::Location { line, column });
    Ok((common, Db::populate(&ast, locate)?))
}

/// The `architecture` configuration fields the renderer reads.
pub(crate) struct Conf {
    pub(crate) padding: f64,
    pub(crate) icon_size: f64,
    pub(crate) font_size: f64,
    pub(crate) ideal_edge_length_multiplier: f64,
    pub(crate) use_max_width: bool,
    /// The width a service caption wraps at: Mermaid's `iconSize × 1.5`
    /// when `iconSize` is set, else
    /// [`crate::config::zonks_defaults::ARCHITECTURE_CAPTION_WIDTH`].
    pub(crate) caption_width: f64,
}

impl Conf {
    /// The width `drawEdges` wraps an edge label at: the edge's length, over
    /// 1.5 between vertical sides, half its horizontal extent between a
    /// horizontal and a vertical side. Mermaid measures the laid-out edge,
    /// which fcose keeps near the gap its placement constraints ask for
    /// (`idealEdgeLengthMultiplier * iconSize`); that gap stands in for it.
    /// A loop's extent is that between its service's ports.
    // shortcut: a junction's loop has its ends at its center in Mermaid (no
    // extent); pass the node kind in if labelled junction loops matter.
    pub(crate) fn label_width(&self, edge: &db::Edge) -> f64 {
        let (lx, rx) = (edge.lhs_dir.x(), edge.rhs_dir.x());
        let length = if edge.lhs != edge.rhs {
            self.ideal_edge_length_multiplier * self.icon_size
        } else if edge.lhs_dir == edge.rhs_dir {
            0.0
        } else if lx == rx {
            self.icon_size
        } else {
            self.icon_size / 2.0
        };
        match (lx, rx) {
            (true, true) => length,
            (false, false) => length / 1.5,
            _ => length / 2.0,
        }
    }
}

/// The configuration; `icon_size_set` says whether the user set
/// `architecture.iconSize`.
pub(crate) fn conf(c: &Value, icon_size_set: bool) -> Result<Conf> {
    let n = |k: &str| crate::config::number_or_default(c.get(k), &format!("architecture.{k}"));
    let icon_size = n("iconSize");
    Ok(Conf {
        padding: n("padding"),
        icon_size,
        caption_width: if icon_size_set {
            icon_size * 1.5
        } else {
            crate::config::zonks_defaults::ARCHITECTURE_CAPTION_WIDTH
        },
        font_size: n("fontSize"),
        ideal_edge_length_multiplier: n("idealEdgeLengthMultiplier"),
        use_max_width: c.get("useMaxWidth").is_none_or(crate::config::js::truthy),
    })
}

/// What the layout rejects as Mermaid's cytoscape does (`addEdges`): an
/// edge id `lhs-rhs` used twice or by a group, service or junction. (A
/// loop with a `{group}` end never gets here: it does not pass through two
/// groups.)
pub(crate) fn check_edges(db: &Db) -> Result<()> {
    let mut ids: Vec<String> = vec![];
    for e in &db.edges {
        let id = format!("{}-{}", e.lhs, e.rhs);
        if ids.contains(&id) || db.groups.iter().any(|g| g.id == id) || db.nodes.iter().any(|n| n.id == id) {
            bail!("Can not create second element with ID `{id}`");
        }
        ids.push(id);
    }
    Ok(())
}
