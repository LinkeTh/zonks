//! The icon symbols and the arrow markers.

use super::Renderer;
use crate::output::dom::{Dom, NodeId};
use anyhow::Result;

impl Renderer<'_> {
    /// `insertComputerIcon`, `insertDatabaseIcon`, `insertClockIcon`.
    pub(super) fn insert_icons(&mut self) {
        let root = Dom::ROOT;
        for (name, attrs, d) in [
            (
                "computer",
                &[("width", "24"), ("height", "24")][..],
                "M2 2v13h20v-13h-20zm18 11h-16v-9h16v9zm-10.228 6l.466-1h3.524l.467 1h-4.457zm14.228 3h-24l2-6h2.104l-1.33 4h18.45l-1.297-4h2.073l2 6zm-5-10h-14v-7h14v7z",
            ),
            (
                "database",
                &[("fill-rule", "evenodd"), ("clip-rule", "evenodd")][..],
                DATABASE_ICON.trim(),
            ),
            (
                "clock",
                &[("width", "24"), ("height", "24")][..],
                "M12 2c5.514 0 10 4.486 10 10s-4.486 10-10 10-10-4.486-10-10 4.486-10 10-10zm0-2c-6.627 0-12 5.373-12 12s5.373 12 12 12 12-5.373 12-12-5.373-12-12-12zm5.848 12.459c.202.038.202.333.001.372-1.907.361-6.045 1.111-6.547 1.111-.719 0-1.301-.582-1.301-1.301 0-.512.77-5.447 1.125-7.445.034-.192.312-.181.343.014l.985 6.238 5.394 1.011z",
            ),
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
    /// `insertArrowFilledHead`.
    pub(super) fn insert_markers(&mut self) -> Result<()> {
        let common = [
            ("markerUnits", "userSpaceOnUse"),
            ("markerWidth", "12"),
            ("markerHeight", "12"),
            ("orient", "auto"),
        ];
        let head = self.marker("arrowhead", &[[("refX", "9"), ("refY", "5")].as_slice(), &common].concat());
        let p = self.dom.append(head, "path");
        self.dom.attr(p, "d", "M 0 0 L 10 5 L 0 10 z");
        let end = self.marker("arrowend", &[[("refX", "1"), ("refY", "5")].as_slice(), &common].concat());
        let p = self.dom.append(end, "path");
        self.dom.attr(p, "d", "M 10 0 L 0 5 L 10 10 z");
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
        for (fill, d) in [("black", "M 9,2 V 6 L16,4 Z"), ("none", "M 0,1 L 6,7 M 6,1 L 0,7")] {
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
        self.dom.attr(p, "d", "M 18,7 L9,13 L14,7 L9,1 Z");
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

/// `insertDatabaseIcon`'s path (`svgDraw.ts`).
const DATABASE_ICON: &str = include_str!("../database-icon.txt");
