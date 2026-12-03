//! The icon symbols and the arrow markers.

use super::Renderer;
use crate::output::dom::{Dom, NodeId};
use anyhow::Result;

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

    /// `insertArrowHead`, `insertArrowEnd`, `insertArrowCrossHead`,
    /// `insertArrowFilledHead`: our own notched darts on Mermaid's ids, sizes
    /// and reference points, so edge endpoints stay where they are.
    pub(super) fn insert_markers(&mut self) -> Result<()> {
        let common = [
            ("markerUnits", "userSpaceOnUse"),
            ("markerWidth", "12"),
            ("markerHeight", "12"),
            ("orient", "auto"),
        ];
        let head = self.marker("arrowhead", &[[("refX", "9"), ("refY", "5")].as_slice(), &common].concat());
        let p = self.dom.append(head, "path");
        self.dom.attr(p, "d", "M 0 0.5 L 10 5 L 0 9.5 L 2.5 5 z");
        let end = self.marker("arrowend", &[[("refX", "1"), ("refY", "5")].as_slice(), &common].concat());
        let p = self.dom.append(end, "path");
        self.dom.attr(p, "d", "M 10 0.5 L 0 5 L 10 9.5 L 7.5 5 z");
        let cross = self.marker(
            "crosshead",
            &[
                ("markerWidth", "15"),
                ("markerHeight", "8"),
                ("orient", "auto"),
                ("refX", "16"),
                ("refY", "4"),
            ],
        );
        for (fill, d) in [
            ("black", "M 10,1.5 L 16,4 L 10,6.5 L 11.5,4 Z"),
            ("none", "M 1,1.5 L 6,6.5 M 6,1.5 L 1,6.5"),
        ] {
            let p = self.dom.append(cross, "path");
            self.dom.attr(p, "fill", fill);
            self.dom.attr(p, "stroke", "#000000");
            self.dom.style(p, "stroke-dasharray", Some("0, 0"))?;
            self.dom.attr(p, "stroke-width", "1px");
            self.dom.attr(p, "d", d);
        }
        let filled = self.marker(
            "filled-head",
            &[
                ("refX", "18"),
                ("refY", "7"),
                ("markerWidth", "20"),
                ("markerHeight", "28"),
                ("orient", "auto"),
            ],
        );
        let p = self.dom.append(filled, "path");
        self.dom.attr(p, "d", "M 18,7 L 9,12.5 L 12,7 L 9,1.5 Z");
        Ok(())
    }

    /// A `<marker>` in its own `<defs>`.
    pub(super) fn marker(&mut self, name: &str, attrs: &[(&str, &str)]) -> NodeId {
        let defs = self.dom.append(Dom::ROOT, "defs");
        let m = self.dom.append(defs, "marker");
        self.dom.attr(m, "id", format!("{}-{name}", self.id));
        for (k, v) in attrs {
            self.dom.attr(m, k, *v);
        }
        m
    }
}

/// The icon paths: our own drawings in the same 24-unit box, the ones the
/// sequence renderer draws (`sequence/svg_draw/defs.rs`).
const COMPUTER_ICON: &str = "M3 3h18v12h-18zm2 2v8h14v-8zm5 10h4v3h-4zm-4 3h12v2h-12z";
const CLOCK_ICON: &str = "M12 2a10 10 0 1 1 0 20a10 10 0 1 1 0-20zM12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16zM11 6h2v7h-2zM12 11h5v2h-5z";
const DATABASE_ICON: &str = "M4 5a8 3 0 0 1 16 0v14a8 3 0 0 1-16 0zm2 0a6 1.8 0 1 0 12 0a6 1.8 0 1 0-12 0zm-2 4.5a8 3 0 0 0 16 0v1.2a8 3 0 0 1-16 0zm0 4.5a8 3 0 0 0 16 0v1.2a8 3 0 0 1-16 0z";
