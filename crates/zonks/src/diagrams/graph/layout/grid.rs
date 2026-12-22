//! Mermaid's `layout: grid` (12.4): the `grid.*` settings as `readGridConfig`
//! normalizes them, and every item's cell from its inline metadata
//! (flowcharts and agentflow) and `grid.placements`, keyed by the item's
//! placement id (`placementId`, else its id), arrays for repeated ids in
//! source order. Coordinates are checked as `validateGridCoordinate` checks
//! them. zonks-flow places the cells (`Placement::Cells`).
use super::{Item, ItemKind, endpoint};
use crate::config::js;
use crate::diagrams::graph::data::LayoutData;
use anyhow::{Result, bail};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use zonks_flow::{self as flow, CellAlign, CellPlacement, CellSpacing};

/// The normalized `grid` settings the layout and the painter read.
pub(super) struct Settings {
    pub(super) spacing: CellSpacing,
    pub(super) curve: &'static str,
    pub(super) corner_radius: f64,
    horizontal: CellAlign,
    vertical: CellAlign,
    placements: BTreeMap<String, Vec<Map<String, Value>>>,
}

/// The `grid` keys `readGridConfig` reads.
const KEYS: [&str; 12] = [
    "columns",
    "rowGap",
    "columnGap",
    "cellGap",
    "containerPadding",
    "titleGap",
    "curve",
    "edgeCornerRadius",
    "lineHops",
    "horizontalAlign",
    "verticalAlign",
    "placements",
];

fn unknown_key(path: &str) {
    crate::engine::warn(
        crate::engine::WarningKind::UnknownKey,
        format!("`{path}` is not a grid setting; it is ignored"),
    );
}

/// `GRID_CURVES`: the shared edge renderer's named curves.
pub(crate) const CURVES: [&str; 13] = [
    "basis",
    "bumpX",
    "bumpY",
    "cardinal",
    "catmullRom",
    "linear",
    "monotoneX",
    "monotoneY",
    "natural",
    "step",
    "stepAfter",
    "stepBefore",
    "rounded",
];

fn horizontal(value: Option<&Value>) -> Option<CellAlign> {
    match value.and_then(Value::as_str)? {
        "left" => Some(CellAlign::Start),
        "center" => Some(CellAlign::Center),
        "right" => Some(CellAlign::End),
        _ => None,
    }
}

fn vertical(value: Option<&Value>) -> Option<CellAlign> {
    match value.and_then(Value::as_str)? {
        "top" => Some(CellAlign::Start),
        "center" => Some(CellAlign::Center),
        "bottom" => Some(CellAlign::End),
        _ => None,
    }
}

/// `readGridConfig(data)`: invalid values take their defaults; placements
/// stay as authored (their coordinates are checked, not coerced).
pub(super) fn settings(config: &Value) -> Settings {
    let raw = config.get("grid").filter(|v| v.is_object());
    for key in raw.and_then(Value::as_object).into_iter().flat_map(Map::keys) {
        if !KEYS.contains(&key.as_str()) {
            unknown_key(&format!("grid.{key}"));
        }
    }
    let get = |key: &str| raw.and_then(|g| g.get(key));
    let size = |key: &str, default: f64| get(key).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(default);
    let defaults = CellSpacing::default();
    let placements = match get("placements") {
        Some(Value::Object(map)) => map
            .iter()
            .map(|(key, value)| {
                let entries = match value {
                    Value::Array(items) => items.iter().map(|v| own_placement(key, v)).collect(),
                    other => vec![own_placement(key, other)],
                };
                (key.clone(), entries)
            })
            .collect(),
        _ => BTreeMap::new(),
    };
    Settings {
        spacing: CellSpacing {
            // `Math.trunc` of a nonnegative finite number.
            columns: get("columns")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map_or(0, |v| v.trunc().min(f64::from(u32::MAX)) as u32),
            row_gap: size("rowGap", defaults.row_gap),
            column_gap: size("columnGap", defaults.column_gap),
            cell_gap: size("cellGap", defaults.cell_gap),
            container_padding: size("containerPadding", defaults.container_padding),
            title_gap: size("titleGap", defaults.title_gap),
        },
        curve: get("curve")
            .and_then(Value::as_str)
            .and_then(|c| CURVES.iter().find(|&&k| k == c).copied())
            .unwrap_or("rounded"),
        // `resolveEdgeCornerRadius`.
        corner_radius: size("edgeCornerRadius", 5.0),
        // `grid.lineHops` is not read: crossings are drawn plain (no hops);
        // `engine::dispatch` warns about an explicit one other than `false`.
        horizontal: horizontal(get("horizontalAlign")).unwrap_or(CellAlign::Center),
        vertical: vertical(get("verticalAlign")).unwrap_or(CellAlign::Center),
        placements,
    }
}

/// `ownPlacementFrom`: the own `row` and `column` (any value) and the valid
/// alignments of a placement object.
fn own_placement(id: &str, value: &Value) -> Map<String, Value> {
    let Value::Object(map) = value else {
        return Map::new();
    };
    for key in map
        .keys()
        .filter(|k| !["row", "column", "horizontalAlign", "verticalAlign"].contains(&k.as_str()))
    {
        unknown_key(&format!("grid.placements.{id}.{key}"));
    }
    let mut own = Map::new();
    for key in ["row", "column"] {
        if let Some(v) = map.get(key) {
            own.insert(key.into(), v.clone());
        }
    }
    if horizontal(map.get("horizontalAlign")).is_some() {
        own.insert("horizontalAlign".into(), map["horizontalAlign"].clone());
    }
    if vertical(map.get("verticalAlign")).is_some() {
        own.insert("verticalAlign".into(), map["verticalAlign"].clone());
    }
    own
}

/// `validateGridCoordinate`: an omitted coordinate or a safe integer
/// (`1.0` is one); anything else fails with `GRID_INVALID_COORDINATE`.
fn coordinate(placement: &str, node: &str, field: &str, value: Option<&Value>) -> Result<Option<i64>> {
    let Some(value) = value else {
        return Ok(None);
    };
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    if let Some(v) = value.as_f64().filter(|v| v.fract() == 0.0 && v.abs() <= MAX_SAFE) {
        return Ok(Some(v as i64));
    }
    let (received, kind) = match value {
        Value::String(s) => (Value::String(s.clone()).to_string(), "string"),
        Value::Number(_) => (js::string(value), "number"),
        Value::Bool(b) => (b.to_string(), "boolean"),
        Value::Null => ("null".into(), "null"),
        Value::Array(_) => ("[array]".into(), "object"),
        Value::Object(_) => ("[object]".into(), "object"),
    };
    let context = if node == placement {
        String::new()
    } else {
        format!(" (node \"{node}\")")
    };
    bail!("GRID_INVALID_COORDINATE: Invalid {field} for placement \"{placement}\"{context}: expected a safe integer; received {received} ({kind}).")
}

/// `validateGridPlacementCoordinates(config.grid.placements, [])` (also
/// `sanitizeGridPlacements` on every directive, whatever the layout): an
/// array entry is named by its index.
pub(crate) fn check_placements(config: &Value) -> Result<()> {
    let Some(Value::Object(map)) = config.pointer("/grid/placements") else {
        return Ok(());
    };
    for (key, value) in map {
        let entries = match value {
            Value::Array(items) => items.iter().enumerate().map(|(i, v)| (format!("{key}[{i}]"), v)).collect(),
            other => vec![(key.clone(), other)],
        };
        for (id, entry) in entries {
            if let Value::Object(entry) = entry {
                for field in ["row", "column"] {
                    coordinate(&id, &id, field, entry.get(field))?;
                }
            }
        }
    }
    Ok(())
}

impl Settings {
    /// Every engine item's cell, in data order (`buildGridSourceOrder`):
    /// inline metadata over the placement map, field by field, the map's
    /// entries taken by each placement id's occurrences in source order.
    pub(super) fn cells(&self, data: &LayoutData, items: &[Item]) -> Result<Vec<CellPlacement>> {
        let mut occurrences = BTreeMap::<&str, usize>::new();
        let mut cells = Vec::with_capacity(items.len());
        for (i, (node, item)) in data.nodes.iter().zip(items).enumerate() {
            if matches!(item.kind, ItemKind::Wrapper { .. }) {
                continue;
            }
            let id = node.placement_id.as_deref().unwrap_or(&node.id);
            let occurrence = occurrences.entry(id).or_default();
            let empty = Map::new();
            let mapped = self.placements.get(id).and_then(|p| p.get(*occurrence)).unwrap_or(&empty);
            *occurrence += 1;
            let inline = node.metadata.as_ref().unwrap_or(&empty);
            let field = |key: &str| inline.get(key).or_else(|| mapped.get(key));
            let cell = CellPlacement {
                row: coordinate(id, &node.id, "row", field("row"))?,
                column: coordinate(id, &node.id, "column", field("column"))?,
                horizontal: horizontal(inline.get("horizontalAlign"))
                    .or_else(|| horizontal(mapped.get("horizontalAlign")))
                    .unwrap_or(self.horizontal),
                vertical: vertical(inline.get("verticalAlign"))
                    .or_else(|| vertical(mapped.get("verticalAlign")))
                    .unwrap_or(self.vertical),
                ..CellPlacement::new(endpoint(items, i))
            };
            cells.push(cell);
        }
        for (id, entries) in &self.placements {
            match occurrences.get(id.as_str()).copied().unwrap_or(0) {
                0 => crate::engine::warn(
                    crate::engine::WarningKind::UnknownTarget,
                    format!("`grid.placements.{id}` places no node of the diagram; it is ignored"),
                ),
                used if entries.len() > used => crate::engine::warn(
                    crate::engine::WarningKind::ExtraEntry,
                    format!(
                        "`grid.placements.{id}` has {} entries for {used} occurrences; the rest are ignored",
                        entries.len()
                    ),
                ),
                _ => {}
            }
        }
        Ok(cells)
    }
}

/// The grid's layout options on top of `options`.
pub(super) fn options(settings: &Settings, options: flow::LayoutOptions) -> flow::LayoutOptions {
    flow::LayoutOptions {
        placement: flow::Placement::Cells,
        cells: settings.spacing,
        ..options
    }
}

#[cfg(test)]
mod tests;
