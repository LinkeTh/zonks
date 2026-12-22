//! The looks `config.look` selects: shape symbols that replace a handler's
//! geometry, rules applied to the drawn node shapes, and stylesheet rules. The
//! tables are generated (`cargo xtask looks`) from
//! `crates/zonks/assets/looks/*.json`; an unknown look draws `default`.
use serde_json::Value;

mod generated;
pub(crate) mod geometry;

/// One look.
#[derive(Debug)]
pub(crate) struct Look {
    pub(crate) name: &'static str,
    /// Applied in order to every drawn node shape.
    pub(crate) rules: &'static [Rule],
    /// Stylesheet rules (with `${themeVariable}` references) after the shared ones.
    pub(crate) css: &'static str,
    /// The same rules as the paint the painters write (`css`, mapped by
    /// `cargo xtask looks`), in order.
    pub(crate) paint: &'static [LookPaint],
    /// The drop shadow its CSS points shapes at (`${svgId}-look-shadow`).
    pub(crate) shadow: Option<Shadow>,
    /// Shapes drawn from the look's own symbols, by handler, sorted.
    pub(crate) symbols: &'static [(&'static str, Symbol)],
}

/// A look's CSS rule as paint: what it reaches and its declarations (values
/// with `${svgId}` and `${themeVariable}` references).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LookPaint {
    pub(crate) target: LookTarget,
    pub(crate) declarations: &'static [(&'static str, &'static str)],
}

/// What a look rule reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LookTarget {
    /// `[data-look="<look>"].node <tag>` for each tag (specificity (2,1)).
    NodeTags(&'static [&'static str]),
    /// `[data-look="<look>"].node .<class>` (specificity (3,0)).
    NodeClass(&'static str),
    /// `[data-look="<look>"].node .<class>, …` for each class.
    NodeClasses(&'static [&'static str]),
    /// `${svgId}-look-shadow feDropShadow`: the look shadow's flood colour.
    ShadowFlood,
}

/// A look's drop shadow (`<feDropShadow>`; its colour is set by the CSS).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shadow {
    pub(crate) dx: f64,
    pub(crate) dy: f64,
    pub(crate) deviation: f64,
}

/// A rule on the drawn node shapes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rule {
    /// Every corner sharper than about 12° rounded with this cut length.
    Fillet { cut: f64 },
    /// Closed outlines stepped on a grid of this size; open strokes snap to it.
    Pixel { grid: f64 },
    /// Turned by `rotate` degrees about the centre, then sheared by `x` degrees.
    Skew { x: f64, rotate: f64 },
    /// Bodies drawn as two parallel rules: an `outer` stroke with a `channel` in the fill colour.
    Inline { outer: f64, channel: f64 },
}

impl Look {
    /// Whether the look redraws shape elements as paths.
    pub(crate) fn reshapes(&self) -> bool {
        self.rules.iter().any(|r| matches!(r, Rule::Fillet { .. } | Rule::Pixel { .. }))
    }

    /// The look's skew, if it has one.
    pub(crate) fn skew(&self) -> Option<(f64, f64)> {
        self.rules.iter().find_map(|r| match *r {
            Rule::Skew { x, rotate } => Some((x, rotate)),
            _ => None,
        })
    }
}

/// How a symbol layer is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Body,
    Line,
    Ring,
    Solid,
    /// An accent filled in the stroke colour, 40 % opaque.
    Facet,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Layer {
    pub(crate) style: Style,
    pub(crate) points: &'static [(f64, f64)],
}

/// A shape in the 160 × 100 reference frame, fitted to the measured node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Symbol {
    /// Reference bounds as left, top, right, bottom.
    pub(crate) bounds: [f64; 4],
    /// Clear interior label rectangle, or the bounds for external captions and unlabelled symbols.
    pub(crate) label: [f64; 4],
    /// Exterior attachment boundary, including the reserved label area of open symbols.
    pub(crate) contour: &'static [(f64, f64)],
    pub(crate) layers: &'static [Layer],
}

impl Look {
    /// The look's symbol for a resolved shape handler.
    pub(crate) fn symbol(&self, handler: &str) -> Option<Symbol> {
        self.symbols.binary_search_by(|(h, _)| (*h).cmp(handler)).ok().map(|i| self.symbols[i].1)
    }
}

/// The look names, `default` first.
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    generated::LOOKS.iter().map(|l| l.name)
}

/// The look named `name`.
pub(crate) fn find(name: &str) -> Option<&'static Look> {
    generated::LOOKS.iter().find(|l| l.name == name)
}

/// The look the render configuration selects; an unknown one draws `default`.
pub(crate) fn of(config: &Value) -> &'static Look {
    config.get("look").and_then(Value::as_str).and_then(find).unwrap_or(&generated::LOOKS[0])
}

#[cfg(test)]
mod tests;
