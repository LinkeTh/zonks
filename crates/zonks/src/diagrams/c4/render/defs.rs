//! The icon symbols (the arrowheads are drawn in place, `paint::arrow`).

use super::Renderer;
use crate::output::dom::Dom;

impl Renderer<'_> {
    /// `insertComputerIcon`, `insertDatabaseIcon`, `insertClockIcon`.
    pub(super) fn insert_icons(&mut self) {
        let root = Dom::ROOT;
        for (name, attrs, d) in [
            ("computer", &[("width", "24"), ("height", "24")][..], COMPUTER_ICON),
            ("database", &[("fill-rule", "evenodd"), ("clip-rule", "evenodd")][..], DATABASE_ICON),
            ("clock", &[("width", "24"), ("height", "24")][..], CLOCK_ICON),
        ] {
            let defs = self.dom.append(root, "defs");
            let symbol = self.dom.append(defs, "symbol");
            self.dom.attr(symbol, "id", format!("{}-{name}", self.id));
            for (k, v) in attrs {
                self.dom.attr(symbol, k, *v);
            }
            let path = self.dom.append(symbol, "path");
            self.dom.attr(path, "transform", "scale(.5)");
            self.dom.attr(path, "d", d);
        }
    }
}

/// The icon paths: our own drawings in the same 24-unit box, the ones the
/// sequence renderer draws (`sequence/svg_draw/defs.rs`).
const COMPUTER_ICON: &str = "M3 3h18v12h-18zm2 2v8h14v-8zm5 10h4v3h-4zm-4 3h12v2h-12z";
const CLOCK_ICON: &str = "M12 2a10 10 0 1 1 0 20a10 10 0 1 1 0-20zM12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16zM11 6h2v7h-2zM12 11h5v2h-5z";
const DATABASE_ICON: &str = "M4 5a8 3 0 0 1 16 0v14a8 3 0 0 1-16 0zm2 0a6 1.8 0 1 0 12 0a6 1.8 0 1 0-12 0zm-2 4.5a8 3 0 0 0 16 0v1.2a8 3 0 0 1-16 0zm0 4.5a8 3 0 0 0 16 0v1.2a8 3 0 0 1-16 0z";
