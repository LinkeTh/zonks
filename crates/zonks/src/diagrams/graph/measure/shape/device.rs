//! Device shapes: `consoleWindow`, `browser` and `bucket`, a group of
//! their outline and glyphs in the theme's border colour.
use super::super::style::styles_to_strings;
use super::super::{Measure, Outline, Painted, Rect};
use super::symbols::position_label;
use super::{ShapeInput, ShapeState};
use crate::output::dom::Fragment;
use crate::svg::common::number as n;
use anyhow::Result;

impl Measure<'_> {
    /// `nodeBorder ?? lineColor ?? 'currentColor'`.
    fn device_ink(&self) -> String {
        let theme = &self.config["themeVariables"];
        theme["nodeBorder"]
            .as_str()
            .or(theme["lineColor"].as_str())
            .unwrap_or("currentColor")
            .to_owned()
    }

    /// `consoleWindow | browser`: a rounded window with a title bar of
    /// `bar` px, the label centred below it.
    pub(super) fn device_window(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput {
            node,
            handler,
            bw,
            bh,
            pw,
            ph,
            ..
        } = *input;
        let console = handler == "consoleWindow";
        let ink = self.device_ink();
        let m = node.padding.as_f64().unwrap_or(12.0);
        let (bar, r) = (if console { 20.0 } else { 18.0 }, 12.0);
        let w = (bw + m * 2.0).max(pw).max(90.0);
        let h = (bh + m * 2.0 + bar).max(ph);
        let (x, y) = (-w / 2.0, -h / 2.0);
        let (_, node_styles) = styles_to_strings(node);
        let mut before = Fragment::new();
        let g = before.append_with(Fragment::ROOT, "g", &[("class", "basic label-container")]);
        state.bounds.rect(x, y, w, h);
        let (rn, wn, hn) = (n(r), n(w), n(h));
        before.append_with(
            g,
            "rect",
            &[
                ("x", &n(x)),
                ("y", &n(y)),
                ("width", &wn),
                ("height", &hn),
                ("rx", &rn),
                ("ry", &rn),
                ("style", &node_styles),
            ],
        );
        if console {
            let glyph = before.append_with(
                g,
                "text",
                &[
                    ("x", &n(x + 12.0)),
                    ("y", &n(y + 16.0)),
                    ("class", "console-glyph"),
                    ("style", &format!("font-family:monospace;font-weight:bold;font-size:14px;fill:{ink}")),
                ],
            );
            before.append_text(glyph, ">_");
        } else {
            let line_y = n(y + bar);
            before.append_with(
                g,
                "line",
                &[
                    ("x1", &n(x)),
                    ("y1", &line_y),
                    ("x2", &n(w / 2.0)),
                    ("y2", &line_y),
                    ("style", &format!("stroke:{ink};stroke-width:1px")),
                ],
            );
            for i in 0..3 {
                before.append_with(
                    g,
                    "circle",
                    &[
                        ("cx", &n(x + 12.0 + f64::from(i) * 9.0)),
                        ("cy", &n(y + bar / 2.0)),
                        ("r", "2.5"),
                        ("style", &format!("fill:{ink};stroke:none")),
                    ],
                );
            }
            before.append_with(
                g,
                "rect",
                &[
                    ("class", "browser-address-bar"),
                    ("x", &n(x + 44.0)),
                    ("y", &n(y + 4.0)),
                    ("width", &n((w - 56.0).max(10.0))),
                    ("height", &n(bar - 8.0)),
                    ("rx", "3"),
                    ("ry", "3"),
                    ("style", &format!("fill:none;stroke:{ink};stroke-width:1px;opacity:0.6")),
                ],
            );
        }
        position_label(input, state, 0.0, y + bar + (h - bar) / 2.0);
        Ok((
            Outline::Rect,
            Painted::Split {
                before,
                after: Fragment::new(),
            },
        ))
    }

    /// `bucket`: a pail under an elliptic rim, the label centred in its body.
    pub(super) fn bucket(&self, input: &ShapeInput<'_>, state: &mut ShapeState) -> Result<(Outline, Painted)> {
        let ShapeInput { node, bw, bh, pw, ph, .. } = *input;
        let ink = self.device_ink();
        let m = node.padding.as_f64().unwrap_or(12.0);
        let w = (bw + m * 2.0).max(pw).max(80.0);
        let ry = (w * 0.08).clamp(5.0, 12.0);
        let h = (bh + m * 2.0 + ry).max(ph);
        let (top, bottom, foot) = (-h / 2.0 + ry, h / 2.0, w * 0.72);
        let d = format!(
            "M{},{top} L{},{bottom} A{},{ry} 0 0 0 {},{bottom} L{},{top} A{},{ry} 0 0 0 {},{top} Z",
            n(-w / 2.0),
            n(-foot / 2.0),
            n(foot / 2.0),
            n(foot / 2.0),
            n(w / 2.0),
            n(w / 2.0),
            n(-w / 2.0),
            top = n(top),
            bottom = n(bottom),
            ry = n(ry),
        );
        let (_, node_styles) = styles_to_strings(node);
        let mut before = Fragment::new();
        let g = before.append_with(Fragment::ROOT, "g", &[("class", "basic label-container")]);
        state.bounds.path(&d, 0.0, 0.0);
        before.append_with(g, "path", &[("d", &d), ("style", &node_styles)]);
        state.bounds.add(Rect {
            x: -w / 2.0,
            y: top - ry,
            w,
            h: 2.0 * ry,
        });
        before.append_with(
            g,
            "ellipse",
            &[
                ("cx", "0"),
                ("cy", &n(top)),
                ("rx", &n(w / 2.0)),
                ("ry", &n(ry)),
                ("style", &format!("fill:none;stroke:{ink};stroke-width:1px")),
            ],
        );
        position_label(input, state, 0.0, top + (bottom - top) / 2.0);
        // The rim's upper half left to right, then the bottom's lower half
        // back (12 segments each).
        let arc = |rx: f64, cy: f64, sign: f64| -> Vec<(f64, f64)> {
            (0..=12)
                .map(|i| {
                    let a = std::f64::consts::PI - f64::from(i) * std::f64::consts::PI / 12.0;
                    (rx * zonks_num::math::cos(a), cy + sign * ry * zonks_num::math::sin(a))
                })
                .collect()
        };
        let mut points = arc(w / 2.0, top, -1.0);
        points.extend(arc(foot / 2.0, bottom, 1.0).into_iter().rev());
        Ok((
            Outline::Polygon(points),
            Painted::Split {
                before,
                after: Fragment::new(),
            },
        ))
    }
}
