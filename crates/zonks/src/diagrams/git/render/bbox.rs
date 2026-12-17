//! `getBBox()`: element boxes from the final attributes (boxes, transforms
//! and their union).

use super::Renderer;
use crate::output::dom::NodeId;
use crate::output::dom::bbox::bounds_of_points;
use crate::svg::Bounds;
use anyhow::{Context, Result, bail, ensure};

impl<'a> Renderer<'a> {
    fn num_attr(&self, node: NodeId, name: &str) -> f64 {
        self.dom.get_attr(node, name).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0)
    }

    /// An element's `getBBox()` in its own coordinates (`None`: nothing,
    /// such as a `<style>` or an empty group). Failed measurements fail.
    pub(super) fn local(&self, node: NodeId) -> Result<Option<Bounds>> {
        let f = |n: &str| self.num_attr(node, n);
        let rect = |x: f64, y: f64, w: f64, h: f64| Ok(Some(Bounds { x, y, w, h }));
        let Some(tag) = self.dom.tag(node) else {
            return Ok(None);
        };
        let attr = |name: &str| self.dom.get_attr(node, name).with_context(|| format!("<{tag}> without {name}"));
        match tag {
            "svg" | "g" => {
                let mut out: Option<Bounds> = None;
                for &c in self.dom.children(node) {
                    if let Some(b) = self.mapped(c)? {
                        crate::output::dom::bbox::grow(&mut out, b);
                    }
                }
                Ok(out)
            }
            "rect" => rect(f("x"), f("y"), f("width"), f("height")),
            "circle" => {
                let r = f("r");
                rect(f("cx") - r, f("cy") - r, 2.0 * r, 2.0 * r)
            }
            "line" => {
                let (x1, y1, x2, y2) = (f("x1"), f("y1"), f("x2"), f("y2"));
                rect(x1.min(x2), y1.min(y2), (x1 - x2).abs(), (y1 - y2).abs())
            }
            "path" => Ok(Some(crate::svg::path::path_with_arcs(attr("d")?)?)),
            "polygon" => {
                let numbers: Vec<f64> = attr("points")?
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.parse::<f64>())
                    .collect::<Result<_, _>>()
                    .context("polygon points")?;
                ensure!(!numbers.is_empty() && numbers.len().is_multiple_of(2), "polygon points");
                Ok(Some(bounds_of_points(numbers.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y)))))
            }
            "text" => {
                let info = self.texts.get(&node).context("unmeasured git text")?;
                let x = self.num_attr(node, "x");
                let y = self.num_attr(node, "y");
                Ok(Some(self.text_bounds(info, x, y)?))
            }
            "style" | "defs" | "desc" | "title" => Ok(None),
            other => bail!("getBBox of <{other}> is not implemented"),
        }
    }

    /// The element's box in its parent's coordinates (its `transform`).
    fn mapped(&self, node: NodeId) -> Result<Option<Bounds>> {
        let Some(b) = self.local(node)? else {
            return Ok(None);
        };
        let Some(t) = self.dom.get_attr(node, "transform") else {
            return Ok(Some(b));
        };
        let ops = parse_transform(t).with_context(|| format!("transform {t:?}"))?;
        // Translations only: offsets.
        if ops.iter().all(|o| matches!(o, Transform::Translate(..))) {
            let mut b = b;
            for o in &ops {
                if let Transform::Translate(x, y) = o {
                    b.x += *x;
                    b.y += *y;
                }
            }
            return Ok(Some(b));
        }
        // Map the corners through the composed matrix.
        let mut m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        for o in &ops {
            let n = match *o {
                Transform::Translate(x, y) => [1.0, 0.0, 0.0, 1.0, x, y],
                // `Translate(cx, cy).Rotate(a).Translate(-cx, -cy)` with
                // Chromium's `Deg2rad` and operation order.
                Transform::Rotate(a, cx, cy) => {
                    let rad = a * std::f64::consts::PI / 180.0;
                    let (s, c) = (zonks_num::math::sin(rad), zonks_num::math::cos(rad));
                    [c, s, -s, c, cx + ((-cx) * c + (-cy) * (-s)), cy + ((-cx) * s + (-cy) * c)]
                }
            };
            m = [
                m[0] * n[0] + m[2] * n[1],
                m[1] * n[0] + m[3] * n[1],
                m[0] * n[2] + m[2] * n[3],
                m[1] * n[2] + m[3] * n[3],
                m[0] * n[4] + m[2] * n[5] + m[4],
                m[1] * n[4] + m[3] * n[5] + m[5],
            ];
        }
        let (x, y, w, h) = (b.x, b.y, b.w, b.h);
        let pts = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|(px, py)| ((m[0] * px + m[2] * py + m[4]), (m[1] * px + m[3] * py + m[5])));
        Ok(Some(bounds_of_points(pts)))
    }
}

enum Transform {
    Translate(f64, f64),
    Rotate(f64, f64, f64),
}

fn parse_transform(t: &str) -> Option<Vec<Transform>> {
    let mut out = vec![];
    let mut rest = t.trim();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let close = rest.find(')')?;
        let name = rest[..open].trim();
        let args: Vec<f64> = rest[open + 1..close]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<f64>().ok())
            .collect::<Option<_>>()?;
        out.push(match (name, args.as_slice()) {
            ("translate", [x, y]) => Transform::Translate(*x, *y),
            ("translate", [x]) => Transform::Translate(*x, 0.0),
            ("rotate", [a, cx, cy]) => Transform::Rotate(*a, *cx, *cy),
            ("rotate", [a]) => Transform::Rotate(*a, 0.0, 0.0),
            _ => return None,
        });
        rest = rest[close + 1..].trim();
    }
    Some(out)
}
