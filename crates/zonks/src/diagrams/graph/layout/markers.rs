//! Marker envelopes per family for zonks-flow: the length along the
//! edge and the width across it that each marker the family's painter draws
//! needs at its end. A name a family's table lacks fails explicitly.
//!
//! Point, circle and cross markers (`markers.svg`, shared by flowcharts,
//! agentflow and use cases) keep the flowchart adapter's envelopes. The
//! others take their drawn extent from the family's marker
//! definitions: along the edge the part outside the end point (an end
//! marker's `refX`, a start marker's `markerWidth - refX`), across it
//! `markerHeight`, in user units (ER and requirement markers are scaled by
//! the stroke width, 1px; a `viewBox` maps to its fitted size).
//! `envelopes_hold_the_painted_markers` checks every envelope against those
//! definitions (both ends, both looks, strokes included).
use zonks_flow::Marker;

/// A family's markers by arrow type (`arrowTypeStart`/`arrowTypeEnd`), in
/// parts the family shares with others.
pub(super) type Table = &'static [&'static [(&'static str, Marker)]];

const fn marker(length: f64, width: f64) -> Marker {
    Marker {
        length,
        width,
        stacks: false,
    }
}

/// A filled arrowhead: overlapping copies still read as arrowheads, so a
/// crowded side packs its ends `zonks_flow` packing's quarter clearance apart.
/// The class `dependency` head is filled too (shaped like the state barb) but
/// stays `marker`: every class relation marker follows one rule.
const fn stacked(length: f64, width: f64) -> Marker {
    Marker { length, width, stacks: true }
}

/// No marker.
const NONE: Marker = marker(0.0, 0.0);

/// `markers.svg`: no marker, point, circle and cross. The point's neo
/// `-margin` variants reach furthest: the start's 11.5 × 14 triangle
/// (`refX` 1) beyond the painter's 4 pull-back, 14.5 along and 14 across.
const SHARED: &[(&str, Marker)] = &[
    ("", NONE),
    ("none", NONE),
    ("arrow_open", NONE),
    ("arrow_point", stacked(14.5, 14.0)),
    ("arrow_circle", marker(20.0, 16.0)),
    ("arrow_cross", marker(20.0, 16.0)),
];

/// The flowchart's barbs (the point's plain envelope).
const BARBS: &[(&str, Marker)] = &[("arrow_barb", stacked(12.0, 12.0)), ("arrow_barb_neo", stacked(12.0, 12.0))];

/// `agentflow-markers.svg`: the hierarchy arrow (`refX` 10 of 12, 10 high;
/// its stroked miter tips 10.3 along and 10.8 across).
const AGENTFLOW: &[(&str, Marker)] = &[("arrow_hierarchy", marker(10.5, 11.0))];

/// `usecase-markers.svg`: the generalization triangle. The painter pulls the
/// line back by `markerOffsets`' 17.25 and the triangle (`refX` 18, tip at
/// x 1) fills that gap up to the node, so it reaches the pull-back plus about
/// one unit along the edge; the neo `-margin` variant's 2-wide stroke takes
/// 18.25 along and 16 across (its 20 × 14 `viewBox` fits its 20 × 28 box at
/// scale 1).
const USECASE: &[(&str, Marker)] = &[("extension", marker(18.5, 16.0))];

/// `er-markers.svg` / `er-markers-neo.svg` (the same geometry); `md_parent`
/// draws no marker.
const ER: &[(&str, Marker)] = &[
    ("", NONE),
    ("md_parent", NONE),
    ("only_one", marker(18.0, 18.0)),
    ("zero_or_one", marker(30.0, 18.0)),
    ("one_or_more", marker(27.0, 36.0)),
    ("zero_or_more", marker(39.0, 36.0)),
];

/// `requirement-markers.svg` / `requirement-markers-neo.svg`: contains
/// (start, `refX` 0 of 20) and the arrow (end, `refX` 20), 20 high; the
/// arrow's stroked tip reaches 20.2 along and 20.9 across.
const REQUIREMENT: &[(&str, Marker)] = &[
    ("", NONE),
    ("requirement_contains", marker(20.0, 20.0)),
    ("requirement_arrow", marker(20.5, 21.0)),
];

/// `class-markers.svg`, in user units (`markerUnits="userSpaceOnUse"`).
/// The painter pulls the line back by `markerOffsets` (aggregation,
/// extension, composition 17.25, dependency 6, lollipop 13.5) and the marker
/// reaches from there toward the node. Each envelope holds the largest of
/// both ends and both looks, strokes and miter joins included
/// (`envelopes_hold_the_painted_markers`): the neo look's `-margin`
/// variants reach furthest (the aggregation start, `refX` 15 of a 1-18
/// diamond stroked 2 wide, 22.05 from the dock; the composition start 20.25;
/// the extension's 2-wide triangle 16 across; the lollipop's 2-wide circle
/// 14.5 along).
const CLASS: &[(&str, Marker)] = &[
    ("", NONE),
    ("none", NONE),
    ("aggregation", marker(22.5, 14.5)),
    ("extension", marker(18.5, 16.0)),
    ("composition", marker(20.5, 14.0)),
    ("dependency", marker(18.0, 14.0)),
    ("lollipop", marker(14.5, 14.0)),
];

/// `state-markers.svg` / `state-markers-neo.svg`: the barb end marker
/// (`refX` 19 of 20, 14 high); a note's edge has none.
const STATE: &[(&str, Marker)] = &[("", NONE), ("arrow_barb", stacked(19.0, 14.0)), ("arrow_barb_neo", stacked(19.0, 14.0))];

/// The table of `diagram_type`, when zonks-flow lays it out.
pub(super) fn table(diagram_type: &str) -> Option<Table> {
    match diagram_type {
        "flowchart-v2" | "swimlane" => Some(&[SHARED, BARBS]),
        "agentflow" => Some(&[SHARED, AGENTFLOW]),
        "usecase" => Some(&[SHARED, USECASE]),
        "er" => Some(&[ER]),
        "requirement" => Some(&[REQUIREMENT]),
        "classDiagram" => Some(&[CLASS]),
        "stateDiagram" => Some(&[STATE]),
        _ => None,
    }
}

/// `name`'s envelope in `table`.
pub(super) fn size(table: Table, name: &str) -> Option<Marker> {
    table.iter().flat_map(|part| part.iter()).find(|(n, _)| *n == name).map(|&(_, m)| m)
}

#[cfg(test)]
mod tests {
    /// Every arrow type a family's database writes has an envelope.
    #[test]
    fn families_cover_their_arrow_types() {
        let cases: &[(&str, &[&str])] = &[
            ("flowchart-v2", &["", "none", "arrow_open", "arrow_point", "arrow_circle", "arrow_cross"]),
            ("agentflow", &["none", "arrow_point", "arrow_circle", "arrow_cross", "arrow_hierarchy"]),
            ("usecase", &["none", "arrow_point", "arrow_circle", "arrow_cross", "extension"]),
            ("er", &["only_one", "zero_or_one", "one_or_more", "zero_or_more", "md_parent"]),
            ("requirement", &["", "requirement_contains", "requirement_arrow"]),
            (
                "classDiagram",
                &["none", "aggregation", "extension", "composition", "dependency", "lollipop"],
            ),
            ("stateDiagram", &["", "arrow_barb", "arrow_barb_neo"]),
        ];
        for (family, names) in cases {
            let table = super::table(family).expect(family);
            for name in *names {
                assert!(super::size(table, name).is_some(), "{family} {name}");
            }
        }
        assert!(super::table("mindmap").is_none());
    }

    type Pt = (f64, f64);

    /// A stroked piece of a marker outline: a straight segment, or a curve
    /// by its control points (ends included).
    enum Piece {
        Line(Pt, Pt),
        Curve(Vec<Pt>),
    }
    impl Piece {
        fn start(&self) -> Pt {
            match self {
                Piece::Line(a, _) => *a,
                Piece::Curve(p) => p[0],
            }
        }
        /// The direction leaving the piece's start and the one arriving at
        /// its end.
        fn tangents(&self) -> (Pt, Pt) {
            let pts: Vec<Pt> = match self {
                Piece::Line(a, b) => vec![*a, *b],
                Piece::Curve(p) => p.clone(),
            };
            let first = pts.iter().find(|q| **q != pts[0]).copied();
            let last = pts.iter().rev().find(|q| **q != pts[pts.len() - 1]).copied();
            let unit = |a: Pt, b: Pt| {
                let l = zonks_num::math::hypot(b.0 - a.0, b.1 - a.1);
                ((b.0 - a.0) / l, (b.1 - a.1) / l)
            };
            (
                first.map_or((0.0, 0.0), |q| unit(pts[0], q)),
                last.map_or((0.0, 0.0), |q| unit(q, pts[pts.len() - 1])),
            )
        }
    }

    /// A subpath: its pieces and whether it closes.
    type Subpath = (Vec<Piece>, bool);

    /// The exact bounds of a quadratic or cubic Bézier curve.
    fn curve_bounds(p: &[Pt]) -> (Pt, Pt) {
        let range = |v: Vec<f64>| -> (f64, f64) {
            let at = |t: f64| -> f64 {
                let s = 1.0 - t;
                if v.len() == 3 {
                    s * s * v[0] + 2.0 * s * t * v[1] + t * t * v[2]
                } else {
                    s * s * s * v[0] + 3.0 * s * s * t * v[1] + 3.0 * s * t * t * v[2] + t * t * t * v[3]
                }
            };
            // The ends and the roots of the derivative.
            let mut ts = vec![0.0, 1.0];
            if v.len() == 3 {
                let d = v[0] - 2.0 * v[1] + v[2];
                if d.abs() > 1e-12 {
                    ts.push((v[0] - v[1]) / d);
                }
            } else {
                let a = -v[0] + 3.0 * v[1] - 3.0 * v[2] + v[3];
                let b = 2.0 * (v[0] - 2.0 * v[1] + v[2]);
                let c = v[1] - v[0];
                if a.abs() < 1e-12 {
                    if b.abs() > 1e-12 {
                        ts.push(-c / b);
                    }
                } else {
                    let disc = b * b - 4.0 * a * c;
                    if disc >= 0.0 {
                        let r = disc.sqrt();
                        ts.extend([(-b + r) / (2.0 * a), (-b - r) / (2.0 * a)]);
                    }
                }
            }
            ts.into_iter()
                .filter(|t| (0.0..=1.0).contains(t))
                .map(at)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)))
        };
        let x = range(p.iter().map(|q| q.0).collect());
        let y = range(p.iter().map(|q| q.1).collect());
        ((x.0, y.0), (x.1, y.1))
    }

    /// Points bounding the stroke of `subpaths` at `width`: each segment's
    /// stroked sides, each curve's bounds grown by half the width, and the
    /// miter tips of the joins (limit 4, beyond which they bevel); butt
    /// caps.
    fn stroke_extremes(subpaths: &[Subpath], width: f64) -> Vec<Pt> {
        let h = width / 2.0;
        let mut out = vec![];
        for (pieces, closed) in subpaths {
            for piece in pieces {
                match piece {
                    Piece::Line(a, b) => {
                        let l = zonks_num::math::hypot(b.0 - a.0, b.1 - a.1);
                        if l < 1e-12 {
                            continue;
                        }
                        let n = (-(b.1 - a.1) / l * h, (b.0 - a.0) / l * h);
                        for q in [a, b] {
                            out.push((q.0 + n.0, q.1 + n.1));
                            out.push((q.0 - n.0, q.1 - n.1));
                        }
                    }
                    Piece::Curve(p) => {
                        let (lo, hi) = curve_bounds(p);
                        out.push((lo.0 - h, lo.1 - h));
                        out.push((hi.0 + h, hi.1 + h));
                    }
                }
            }
            let joins = pieces.len().saturating_sub(1) + usize::from(*closed && !pieces.is_empty());
            for i in 0..joins {
                let (into, from) = (&pieces[i], &pieces[(i + 1) % pieces.len()]);
                let (_, t_in) = into.tangents();
                let (t_out, _) = from.tangents();
                let v = from.start();
                let cos = -(t_in.0 * t_out.0 + t_in.1 * t_out.1);
                let half_sin = ((1.0 - cos.clamp(-1.0, 1.0)) / 2.0).sqrt();
                let ratio = 1.0 / half_sin;
                let bisector = (t_in.0 - t_out.0, t_in.1 - t_out.1);
                let l = zonks_num::math::hypot(bisector.0, bisector.1);
                if half_sin < 1e-9 || ratio > 4.0 || l < 1e-9 {
                    continue;
                }
                let reach = h * ratio / l;
                out.push((v.0 + bisector.0 * reach, v.1 + bisector.1 * reach));
            }
        }
        out
    }

    /// Path data `d` as subpaths.
    fn path_pieces(d: &str) -> Vec<Subpath> {
        let mut tokens: Vec<Result<f64, char>> = vec![];
        let mut number = String::new();
        let flush = |number: &mut String, tokens: &mut Vec<Result<f64, char>>| {
            if !number.is_empty() {
                tokens.push(Ok(number.parse().expect("path number")));
                number.clear();
            }
        };
        for c in d.chars() {
            if c.is_ascii_alphabetic() {
                flush(&mut number, &mut tokens);
                tokens.push(Err(c));
            } else if c == '-' && !number.is_empty() {
                flush(&mut number, &mut tokens);
                number.push(c);
            } else if c.is_ascii_digit() || c == '.' || c == '-' {
                number.push(c);
            } else {
                flush(&mut number, &mut tokens);
            }
        }
        flush(&mut number, &mut tokens);
        let mut out: Vec<Subpath> = vec![];
        let (mut cur, mut begin, mut command) = ((0.0, 0.0), (0.0, 0.0), 'M');
        let mut i = 0;
        while i < tokens.len() {
            if let Err(c) = tokens[i] {
                command = c;
                i += 1;
                if c.eq_ignore_ascii_case(&'z') {
                    if let Some(last) = out.last_mut() {
                        if cur != begin {
                            last.0.push(Piece::Line(cur, begin));
                        }
                        last.1 = true;
                    }
                    cur = begin;
                    continue;
                }
            }
            let relative = command.is_ascii_lowercase();
            let args = match command.to_ascii_uppercase() {
                'H' | 'V' => 1,
                'M' | 'L' => 2,
                'Q' => 4,
                'C' => 6,
                other => panic!("unsupported path command {other}"),
            };
            let v: Vec<f64> = tokens[i..i + args].iter().map(|t| t.expect("path argument")).collect();
            i += args;
            let base = if relative { cur } else { (0.0, 0.0) };
            let points: Vec<Pt> = match command.to_ascii_uppercase() {
                'H' => vec![(base.0 + v[0], cur.1)],
                'V' => vec![(cur.0, base.1 + v[0])],
                _ => v.chunks(2).map(|c| (base.0 + c[0], base.1 + c[1])).collect(),
            };
            let end = *points.last().expect("a point");
            match command.to_ascii_uppercase() {
                'M' => {
                    out.push((vec![], false));
                    begin = end;
                    // Further pairs are line-tos.
                    command = if relative { 'l' } else { 'L' };
                }
                'Q' | 'C' => {
                    let mut p = vec![cur];
                    p.extend(points);
                    out.last_mut().expect("a subpath").0.push(Piece::Curve(p));
                }
                _ => out.last_mut().expect("a subpath").0.push(Piece::Line(cur, end)),
            }
            cur = end;
        }
        out
    }

    /// The painted extent of marker `id` in `svg` beside its end's dock:
    /// how far it reaches out along the edge and how wide it is across
    /// (twice its larger side), the painter's pull-back `offset` and the
    /// strokes included, without the viewport's clipping (conservative).
    fn painted(svg: &str, id: &str, start: bool, offset: f64) -> Option<(f64, f64)> {
        // The assets are fragments: a sequence of `<defs>` and markers.
        let svg = format!("<svg>{svg}</svg>");
        let doc = roxmltree::Document::parse(&svg).expect("marker definitions");
        let marker = doc.descendants().find(|n| n.has_tag_name("marker") && n.attribute("id") == Some(id))?;
        let num = |name: &str, default: f64| marker.attribute(name).map_or(default, |v| v.trim().parse::<f64>().expect(name));
        let (ref_x, ref_y) = (num("refX", 0.0), num("refY", 0.0));
        // A `viewBox` fits the marker box (`xMidYMid meet`); the
        // translation cancels against the reference point's.
        let scale = marker.attribute("viewBox").map_or(1.0, |v| {
            let b: Vec<f64> = v
                .split([' ', ','])
                .filter(|s| !s.is_empty())
                .map(|s| s.parse().expect("viewBox"))
                .collect();
            (num("markerWidth", 3.0) / b[2]).min(num("markerHeight", 3.0) / b[3])
        });
        // `strokeWidth` units scale by the edge's stroke, 1px in these
        // families.
        let units = 1.0;
        let (mut lo, mut hi, mut across) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
        for shape in marker.descendants().filter(|n| n.is_element()) {
            let style_width = shape.attribute("style").and_then(|s| {
                s.split(';').find_map(|d| {
                    let (k, v) = d.split_once(':')?;
                    (k.trim() == "stroke-width").then(|| v.trim().parse::<f64>().ok())?
                })
            });
            let stroke = style_width
                .or_else(|| shape.attribute("stroke-width").and_then(|v| v.parse().ok()))
                .unwrap_or(1.0);
            let f = |name: &str| shape.attribute(name).map_or(0.0, |v| v.parse().expect(name));
            let points: Vec<Pt> = match shape.tag_name().name() {
                "path" => stroke_extremes(&path_pieces(shape.attribute("d")?), stroke),
                "polygon" | "polyline" => {
                    let v: Vec<f64> = shape
                        .attribute("points")
                        .unwrap_or_default()
                        .split([' ', ','])
                        .filter(|s| !s.is_empty())
                        .map(|s| s.parse().expect("points"))
                        .collect();
                    let p: Vec<Pt> = v.chunks(2).map(|c| (c[0], c[1])).collect();
                    let mut pieces: Vec<Piece> = p.windows(2).map(|w| Piece::Line(w[0], w[1])).collect();
                    let closed = shape.has_tag_name("polygon");
                    if closed {
                        pieces.push(Piece::Line(p[p.len() - 1], p[0]));
                    }
                    stroke_extremes(&[(pieces, closed)], stroke)
                }
                "line" => stroke_extremes(&[(vec![Piece::Line((f("x1"), f("y1")), (f("x2"), f("y2")))], false)], stroke),
                "circle" => {
                    let (cx, cy, r) = (f("cx"), f("cy"), f("r") + stroke / 2.0);
                    vec![(cx - r, cy - r), (cx + r, cy + r)]
                }
                _ => continue,
            };
            for (x, y) in points {
                let lx = (x - ref_x) * scale * units;
                let ly = (y - ref_y) * scale * units;
                lo = lo.min(lx);
                hi = hi.max(lx);
                across = across.max(ly.abs());
            }
        }
        if !lo.is_finite() {
            return None;
        }
        // A start marker's x axis leaves the node, an end marker's enters it.
        let along = if start { offset + hi } else { offset - lo };
        Some((along, 2.0 * across))
    }

    /// Every envelope holds what the painter draws at its end, at both ends
    /// and in both looks (the neo look's `-margin` variants and marker
    /// files), strokes included.
    #[test]
    fn envelopes_hold_the_painted_markers() {
        use crate::diagrams::graph::paint::{chrome, marker_id, marker_offset};
        let neo: &[(&str, &str)] = &[
            ("er", include_str!("../../../../assets/mermaid-default/er-markers-neo.svg")),
            (
                "requirement",
                include_str!("../../../../assets/mermaid-default/requirement-markers-neo.svg"),
            ),
        ];
        let mut checked = 0;
        let mut failures = vec![];
        for family in ["flowchart-v2", "agentflow", "usecase", "er", "requirement", "classDiagram"] {
            let table = super::table(family).expect(family);
            let files: Vec<&str> = std::iter::once(chrome(family).expect(family).markers)
                .chain(neo.iter().filter(|(f, _)| *f == family).map(|(_, s)| *s))
                .collect();
            for &(name, envelope) in table.iter().flat_map(|part| part.iter()) {
                if envelope.length == 0.0 {
                    continue;
                }
                let offset = marker_offset(name).unwrap_or(0.0);
                for (start, margin, svg) in [true, false]
                    .into_iter()
                    .flat_map(|s| [(s, false), (s, true)])
                    .flat_map(|(s, m)| files.iter().map(move |f| (s, m, *f)))
                {
                    let Some((id, _)) = marker_id("MERMAID_NATIVE_ID", family, name, start, margin).unwrap() else {
                        continue;
                    };
                    let Some((along, across)) = painted(svg, &id, start, offset) else {
                        continue;
                    };
                    checked += 1;
                    if along > envelope.length + 1e-9 || across > envelope.width + 1e-9 {
                        failures.push(format!(
                            "{id}: painted {along:.2} x {across:.2}, envelope {} x {}",
                            envelope.length, envelope.width
                        ));
                    }
                }
            }
        }
        assert!(checked > 30, "{checked} markers checked");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
