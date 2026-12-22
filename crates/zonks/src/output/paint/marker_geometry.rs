//! How a `<marker>` maps its content onto an end of a path, read from a
//! marker definition the painters build in memory ([`marker_spec`]): its
//! orientation, units, viewport and reference point, whether its content
//! may leave the viewport (a copy then clips it), the ends of a path or
//! line as markers stand there ([`path_ends`], [`line_ends`]), and the
//! inherited properties a copy drawn in place states ([`INHERITED`]).
use crate::output::embed::css::Element;
use roxmltree::Node;

/// The inherited properties a copy drawn in place states where they
/// differ from its place.
pub(in crate::output) const INHERITED: &[(&str, Option<&str>)] = &[
    ("clip-rule", Some("nonzero")),
    ("color", None),
    ("color-interpolation", Some("sRGB")),
    ("color-interpolation-filters", Some("linearRGB")),
    ("cursor", Some("auto")),
    ("direction", Some("ltr")),
    ("dominant-baseline", Some("auto")),
    ("fill", Some("black")),
    ("fill-opacity", Some("1")),
    ("fill-rule", Some("nonzero")),
    ("font-family", None),
    ("font-size", Some("medium")),
    ("font-stretch", Some("normal")),
    ("font-style", Some("normal")),
    ("font-variant", Some("normal")),
    ("font-weight", Some("normal")),
    ("image-rendering", Some("auto")),
    ("letter-spacing", Some("normal")),
    ("marker-end", Some("none")),
    ("marker-mid", Some("none")),
    ("marker-start", Some("none")),
    ("paint-order", Some("normal")),
    ("pointer-events", Some("visiblePainted")),
    ("shape-rendering", Some("auto")),
    ("stroke", Some("none")),
    ("stroke-dasharray", Some("none")),
    ("stroke-dashoffset", Some("0")),
    ("stroke-linecap", Some("butt")),
    ("stroke-linejoin", Some("miter")),
    ("stroke-miterlimit", Some("4")),
    ("stroke-opacity", Some("1")),
    ("stroke-width", Some("1")),
    ("text-anchor", Some("start")),
    ("text-rendering", Some("auto")),
    ("visibility", Some("visible")),
    ("word-spacing", Some("normal")),
    ("writing-mode", Some("horizontal-tb")),
];

/// The value of an inherited property at `node`: its nearest statement on
/// it or an ancestor (`style` before the attribute; `inherit` defers to
/// the parent).
fn computed<E: Element>(node: E, name: &str) -> Option<String> {
    let mut at = Some(node);
    while let Some(n) = at {
        at = n.parent_element();
        let from_style = n.attribute("style").and_then(|style| {
            style.split(';').rev().find_map(|d| {
                let (k, v) = d.split_once(':')?;
                (k.trim() == name).then(|| v.trim().trim_end_matches("!important").trim().to_owned())
            })
        });
        let value = from_style.or_else(|| n.attribute(name).map(|v| v.trim().to_owned()));
        if let Some(v) = value
            && v != "inherit"
        {
            return Some(v);
        }
    }
    None
}
/// A number of a length in user units (`px` or none); NaN otherwise.
fn number(value: &str) -> f64 {
    let v = value.trim();
    v.strip_suffix("px").unwrap_or(v).trim().parse().unwrap_or(f64::NAN)
}

/// A number as a copy's transform writes it.
pub(in crate::output) fn num(v: f64) -> String {
    let mut out = String::new();
    push_display(&mut out, rounded(v));
    out
}

/// The value [`num`] spells.
fn rounded(v: f64) -> f64 {
    let v = (v * 1e9).round() / 1e9;
    if v == 0.0 { 0.0 } else { v }
}

#[derive(Clone, Copy, Debug)]
enum Orient {
    Auto,
    AutoStartReverse,
    Fixed(f64),
}

/// How a marker maps its content onto a vertex.
struct MarkerGeometry {
    orient: Orient,
    /// The viewport's size.
    width: f64,
    height: f64,
    /// The viewport in content coordinates (x0, y0, x1, y1), when it clips.
    clip: Option<(f64, f64, f64, f64)>,
}

impl MarkerGeometry {
    fn read<E: Element>(marker: E) -> Option<Self> {
        let length = |name: &str, default: f64| -> Option<f64> {
            match marker.attribute(name) {
                None => Some(default),
                Some(v) => Some(number(v)).filter(|n| n.is_finite()),
            }
        };
        let orient = match marker.attribute("orient").map(str::trim) {
            None => Orient::Fixed(0.0),
            Some("auto") => Orient::Auto,
            Some("auto-start-reverse") => Orient::AutoStartReverse,
            Some(v) => Orient::Fixed(v.strip_suffix("deg").unwrap_or(v).trim().parse().ok()?),
        };
        if !matches!(
            marker.attribute("markerUnits").map(str::trim),
            None | Some("userSpaceOnUse" | "strokeWidth")
        ) {
            return None;
        }
        let (width, height) = (length("markerWidth", 3.0)?, length("markerHeight", 3.0)?);
        // A reference point that is no number is not read either.
        length("refX", 0.0)?;
        length("refY", 0.0)?;
        let view_box = match marker.attribute("viewBox") {
            None => Matrix::IDENTITY,
            Some(v) => {
                let n: Vec<f64> = v
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.parse().ok())
                    .collect::<Option<_>>()?;
                let [x, y, w, h] = n[..] else { return None };
                if w <= 0.0 || h <= 0.0 {
                    return None;
                }
                view_box_matrix((x, y, w, h), width, height, marker.attribute("preserveAspectRatio"))?
            }
        };
        let clips = !matches!(marker.attribute("overflow").map(str::trim), Some("visible" | "auto"));
        let clip = clips.then(|| {
            let inverse = view_box.inverse();
            let (x0, y0) = inverse.apply(0.0, 0.0);
            let (x1, y1) = inverse.apply(width, height);
            (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
        });
        Some(Self { orient, width, height, clip })
    }

    /// Whether the marker's clip may cut its content (unknown content
    /// counts as cut).
    fn clips(&self, marker: Node) -> bool {
        let Some((x0, y0, x1, y1)) = self.clip else {
            return false;
        };
        match content_bounds(marker) {
            Some((a0, b0, a1, b1)) => a0 < x0 - 1e-9 || b0 < y0 - 1e-9 || a1 > x1 + 1e-9 || b1 > y1 + 1e-9,
            None => true,
        }
    }
}

/// The placement of the marker `markup` (a `<marker>` element with its
/// content, written with the attributes it has where it stands, inside a
/// `<g>` holding what it inherits there): its
/// [`crate::output::paint::MarkerSpec`], and whether its content may leave
/// its viewport (a copy then clips it). `None` for a marker this does not
/// read (lengths that are no numbers, an unknown `markerUnits`, a
/// `preserveAspectRatio`).
pub(in crate::output) fn marker_spec(markup: &str) -> Option<(crate::output::paint::MarkerSpec, bool)> {
    let doc = roxmltree::Document::parse(markup).ok()?;
    let marker = doc.descendants().find(|n| n.has_tag_name("marker"))?;
    let geometry = MarkerGeometry::read(marker)?;
    let clips = geometry.clips(marker);
    let number_or = |name: &str, default: f64| marker.attribute(name).map_or(default, number);
    let view_box = marker.attribute("viewBox").and_then(|v| {
        let n: Vec<f64> = v
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().ok())
            .collect::<Option<_>>()?;
        let [x, y, w, h] = n[..] else { return None };
        Some((x, y, w, h))
    });
    let spec = crate::output::paint::MarkerSpec {
        view_box,
        reference: (number_or("refX", 0.0), number_or("refY", 0.0)),
        size: (geometry.width, geometry.height),
        stroke_units: !matches!(marker.attribute("markerUnits").map(str::trim), Some("userSpaceOnUse")),
        orient: match geometry.orient {
            Orient::Auto => crate::output::paint::Orient::Auto,
            Orient::AutoStartReverse => crate::output::paint::Orient::AutoStartReverse,
            Orient::Fixed(a) => crate::output::paint::Orient::Fixed(a),
        },
        aspect: None,
        bounds: None,
    };
    (marker.attribute("preserveAspectRatio").is_none()).then_some((spec, clips))
}

/// The viewBox to viewport transform (`preserveAspectRatio`, default
/// `xMidYMid meet`).
pub(in crate::output) fn view_box_matrix((x, y, w, h): (f64, f64, f64, f64), width: f64, height: f64, aspect: Option<&str>) -> Option<Matrix> {
    let mut words = aspect.unwrap_or("xMidYMid meet").split_ascii_whitespace();
    let align = words.next().unwrap_or("xMidYMid");
    let slice = match words.next() {
        None | Some("meet") => false,
        Some("slice") => true,
        Some(_) => return None,
    };
    let (sx, sy) = (width / w, height / h);
    if align == "none" {
        return Some(Matrix::scale(sx, sy).then(&Matrix::translate(-x, -y)));
    }
    let s = if slice { sx.max(sy) } else { sx.min(sy) };
    let factor = |part: &str| match part {
        "Min" => Some(0.0),
        "Mid" => Some(0.5),
        "Max" => Some(1.0),
        _ => None,
    };
    let rest = align.strip_prefix('x')?;
    let (fx, rest) = (factor(rest.get(..3)?)?, rest.get(3..)?);
    let fy = factor(rest.strip_prefix('Y')?)?;
    let tx = (width - w * s) * fx;
    let ty = (height - h * s) * fy;
    Some(Matrix::translate(tx, ty).then(&Matrix::scale(s, s)).then(&Matrix::translate(-x, -y)))
}

/// Conservative bounds of a marker's content, strokes included; `None`
/// for content this does not bound (text, references, transforms).
fn content_bounds(marker: Node) -> Option<(f64, f64, f64, f64)> {
    let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut add = |x: f64, y: f64, r: f64| {
        b = (b.0.min(x - r), b.1.min(y - r), b.2.max(x + r), b.3.max(y + r));
    };
    for n in marker.descendants().skip(1).filter(Node::is_element) {
        if n.attribute("transform").is_some() {
            return None;
        }
        let stroke = computed(n, "stroke").is_some_and(|s| s != "none");
        let half = if stroke {
            let w = number(&computed(n, "stroke-width").unwrap_or_else(|| "1".into()));
            let join = computed(n, "stroke-linejoin").unwrap_or_else(|| "miter".into());
            let miter = if join.starts_with("miter") {
                number(&computed(n, "stroke-miterlimit").unwrap_or_else(|| "4".into()))
            } else {
                1.0
            };
            let cap = if computed(n, "stroke-linecap").is_some_and(|c| c == "square") {
                std::f64::consts::SQRT_2
            } else {
                1.0
            };
            w / 2.0 * miter.max(cap).max(1.0)
        } else {
            0.0
        };
        if !half.is_finite() {
            return None;
        }
        let attr = |name: &str| n.attribute(name).map_or(Some(0.0), |v| Some(number(v)).filter(|v| v.is_finite()));
        match n.tag_name().name() {
            "g" => {}
            "path" => {
                for segment in svgtypes::SimplifyingPathParser::from(n.attribute("d").unwrap_or_default()) {
                    use svgtypes::SimplePathSegment as S;
                    match segment.ok()? {
                        S::MoveTo { x, y } | S::LineTo { x, y } => add(x, y, half),
                        S::CurveTo { x1, y1, x2, y2, x, y } => {
                            add(x1, y1, half);
                            add(x2, y2, half);
                            add(x, y, half);
                        }
                        S::Quadratic { x1, y1, x, y } => {
                            add(x1, y1, half);
                            add(x, y, half);
                        }
                        S::ClosePath => {}
                    }
                }
            }
            "circle" => {
                let r = attr("r")?;
                add(attr("cx")?, attr("cy")?, r + half);
            }
            "ellipse" => {
                let (cx, cy, rx, ry) = (attr("cx")?, attr("cy")?, attr("rx")?, attr("ry")?);
                add(cx - rx, cy - ry, half);
                add(cx + rx, cy + ry, half);
            }
            "rect" => {
                let (x, y, w, h) = (attr("x")?, attr("y")?, attr("width")?, attr("height")?);
                add(x, y, half);
                add(x + w, y + h, half);
            }
            "line" => {
                add(attr("x1")?, attr("y1")?, half);
                add(attr("x2")?, attr("y2")?, half);
            }
            "polyline" | "polygon" => {
                for (x, y) in points(n.attribute("points").unwrap_or_default())? {
                    add(x, y, half);
                }
            }
            _ => return None,
        }
    }
    Some(b)
}

/// A `points` list.
fn points(text: &str) -> Option<Vec<(f64, f64)>> {
    let n: Vec<f64> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect::<Option<_>>()?;
    Some(n.as_chunks::<2>().0.iter().map(|[x, y]| (*x, *y)).collect())
}

/// A marker position: where it is and the directions of the path into and
/// out of it (zero vectors where there is none).
#[derive(Debug)]
struct Vertex {
    x: f64,
    y: f64,
    incoming: (f64, f64),
    outgoing: (f64, f64),
}

impl Vertex {
    /// The `auto` orientation in degrees: the outgoing direction at the
    /// start, the incoming one at the end, the bisector between; `reverse`
    /// turns a start marker around (`auto-start-reverse`).
    fn angle(&self, start: bool, reverse: bool) -> f64 {
        let deg = |(x, y): (f64, f64)| zonks_num::math::atan2(y, x).to_degrees();
        let zero = |(x, y): (f64, f64)| x == 0.0 && y == 0.0;
        let a = match (zero(self.incoming), zero(self.outgoing)) {
            (true, true) => 0.0,
            (true, false) => deg(self.outgoing),
            (false, true) => deg(self.incoming),
            (false, false) => {
                let (a, b) = (deg(self.incoming), deg(self.outgoing));
                let mut d = b - a;
                if d > 180.0 {
                    d -= 360.0;
                } else if d < -180.0 {
                    d += 360.0;
                }
                a + d / 2.0
            }
        };
        if start && reverse { a + 180.0 } else { a }
    }
}

/// The start and end of the path data `d` as markers stand there: each
/// point and the `auto` orientation (degrees) of a start and of an end
/// marker; `None` for data this does not read or an empty path.
pub(in crate::output) fn path_ends(d: &str) -> Option<[(f64, f64, f64); 2]> {
    if let Some(ends) = simple_ends(d) {
        return Some(ends);
    }
    let mut path = PathVertices::default();
    path_segments(d, &mut path)?;
    let (first, last) = (path.vertices.first()?, path.vertices.last()?);
    Some([(first.x, first.y, first.angle(true, false)), (last.x, last.y, last.angle(false, false))])
}

/// The segments of the path data `d` walked into `path`.
fn path_segments(d: &str, path: &mut PathVertices) -> Option<()> {
    if simple_segments(d, path).is_some() {
        return Some(());
    }
    for segment in svgtypes::SimplifyingPathParser::from(d) {
        use svgtypes::SimplePathSegment as S;
        match segment.ok()? {
            S::MoveTo { x, y } => path.move_to(x, y),
            S::LineTo { x, y } => path.segment((x, y), (x, y), (x, y)),
            S::CurveTo { x1, y1, x2, y2, x, y } => path.segment((x1, y1), (x2, y2), (x, y)),
            S::Quadratic { x1, y1, x, y } => path.segment((x1, y1), (x1, y1), (x, y)),
            S::ClosePath => path.close(),
        }
    }
    Some(())
}

/// A command of the path data the painters write ([`simple_commands`]):
/// its letter and the text spans of its numbers (the first `count`).
#[derive(Clone, Copy)]
struct Command {
    letter: u8,
    numbers: [(usize, usize); 6],
    count: usize,
}

/// The path data the painters write: one `M`, then absolute `L`, `Q` and
/// `C` commands each with its numbers, and an optional closing `Z`, read
/// as `svgtypes` reads it: `on` sees each command (the `M` first); the
/// result says whether the path closes. `None` for other data (and for
/// numbers `f64::from_str` might not read as finite: an exponent, a long
/// run of digits), which `svgtypes` reads; `on` may have seen part of it.
fn simple_commands(d: &str, mut on: impl FnMut(&Command)) -> Option<bool> {
    let bytes = d.as_bytes();
    let len = bytes.len();
    let mut at = 0;
    skip_space(bytes, &mut at);
    if bytes.get(at) != Some(&b'M') {
        return None;
    }
    at += 1;
    on(&Command::read(bytes, b'M', &mut at)?);
    loop {
        skip_space(bytes, &mut at);
        if at == len {
            return Some(false);
        }
        let letter = bytes[at];
        at += 1;
        if matches!(letter, b'Z' | b'z') {
            skip_space(bytes, &mut at);
            return (at == len).then_some(true);
        }
        if letter == b'M' {
            return None;
        }
        on(&Command::read(bytes, letter, &mut at)?);
    }
}

/// Past white space.
fn skip_space(bytes: &[u8], at: &mut usize) {
    while *at < bytes.len() && matches!(bytes[*at], b' ' | b'\t' | b'\n' | b'\r') {
        *at += 1;
    }
}

/// The span of a number as `svgtypes` takes it, then past the list
/// separator: white space and one comma.
fn number_span(bytes: &[u8], at: &mut usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    skip_space(bytes, at);
    let start = *at;
    if *at < len && matches!(bytes[*at], b'+' | b'-') {
        *at += 1;
    }
    let digits_from = *at;
    while *at < len && bytes[*at].is_ascii_digit() {
        *at += 1;
    }
    let whole = *at > digits_from;
    let mut fraction = false;
    if *at < len && bytes[*at] == b'.' {
        *at += 1;
        let from = *at;
        while *at < len && bytes[*at].is_ascii_digit() {
            *at += 1;
        }
        fraction = *at > from;
    }
    if !whole && !fraction || (*at < len && matches!(bytes[*at], b'e' | b'E')) || *at - start > 300 {
        return None;
    }
    let span = (start, *at);
    skip_space(bytes, at);
    if *at < len && bytes[*at] == b',' {
        *at += 1;
    }
    Some(span)
}

impl Command {
    /// The command `letter` whose numbers start at `at`.
    fn read(bytes: &[u8], letter: u8, at: &mut usize) -> Option<Self> {
        let count = match letter {
            b'M' | b'L' => 2,
            b'Q' => 4,
            b'C' => 6,
            _ => return None,
        };
        let mut numbers = [(0, 0); 6];
        for slot in &mut numbers[..count] {
            *slot = number_span(bytes, at)?;
        }
        Some(Self { letter, numbers, count })
    }

    fn point(&self, d: &str, i: usize) -> (f64, f64) {
        let number = |(start, end): (usize, usize)| -> f64 { d[start..end].parse().expect("a scanned number") };
        (number(self.numbers[i]), number(self.numbers[i + 1]))
    }

    /// Where the command ends.
    fn end(&self, d: &str) -> (f64, f64) {
        self.point(d, self.count - 2)
    }

    /// The command (not the `M`) walked into `path`.
    fn walk(&self, d: &str, path: &mut PathVertices) {
        match self.letter {
            b'L' => {
                let end = self.point(d, 0);
                path.segment(end, end, end);
            }
            b'Q' => {
                let c = self.point(d, 0);
                path.segment(c, c, self.point(d, 2));
            }
            _ => path.segment(self.point(d, 0), self.point(d, 2), self.point(d, 4)),
        }
    }
}

/// [`path_segments`] of the path data the painters write
/// ([`simple_commands`]), read as `svgtypes` reads it; `None` for any other
/// data, which `svgtypes` reads (`path` then cleared).
fn simple_segments(d: &str, path: &mut PathVertices) -> Option<()> {
    let walked = simple_commands(d, |command| {
        if command.letter == b'M' {
            let (x, y) = command.point(d, 0);
            path.move_to(x, y);
        } else {
            command.walk(d, path);
        }
    });
    match walked {
        Some(closed) => {
            if closed {
                path.close();
            }
            Some(())
        }
        None => {
            *path = PathVertices::default();
            None
        }
    }
}

/// The bytes of the path data [`simple_ends`] reads, after its `M`.
const WRITTEN: [bool; 256] = {
    let mut table = [false; 256];
    let bytes = b"0123456789.,- LQC";
    let mut i = 0;
    while i < bytes.len() {
        table[bytes[i] as usize] = true;
        i += 1;
    }
    table
};

/// [`path_ends`] of an open path the painters write: only the first and
/// the last segment decide them (a start's direction is its first
/// segment's, an end's its last segment's, which starts where the one
/// before ends), so the numbers between are not read; `None` for other
/// data.
fn simple_ends(d: &str) -> Option<[(f64, f64, f64); 2]> {
    let bytes = d.as_bytes();
    let letter = |b: &u8| matches!(b, b'L' | b'Q' | b'C');
    if bytes.first() != Some(&b'M') || !bytes[1..].iter().fold(true, |ok, &b| ok & WRITTEN[usize::from(b)]) {
        return None;
    }
    // The command whose letter is at `at`, up to the next one or the end.
    let read = |at: usize| {
        let mut end = at + 1;
        let command = Command::read(bytes, bytes[at], &mut end)?;
        (end == bytes.len() || letter(&bytes[end])).then_some(command)
    };
    let start = read(0)?;
    let mut path = PathVertices::default();
    let (x, y) = start.point(d, 0);
    path.move_to(x, y);
    if let Some(first) = bytes.iter().position(letter) {
        read(first)?.walk(d, &mut path);
        let last = bytes.iter().rposition(letter)?;
        if last > first {
            let before = bytes[..last].iter().rposition(letter)?;
            path.current = read(before)?.end(d);
            read(last)?.walk(d, &mut path);
        }
    }
    let (first, last) = (path.vertices.first()?, path.vertices.last()?);
    Some([(first.x, first.y, first.angle(true, false)), (last.x, last.y, last.angle(false, false))])
}

/// [`path_ends`] of a line from `a` to `b`.
pub(in crate::output) fn line_ends(a: (f64, f64), b: (f64, f64)) -> Option<[(f64, f64, f64); 2]> {
    let mut path = PathVertices::default();
    path.move_to(a.0, a.1);
    path.segment(b, b, b);
    let (first, last) = (path.vertices.first()?, path.vertices.last()?);
    Some([(first.x, first.y, first.angle(true, false)), (last.x, last.y, last.angle(false, false))])
}

/// Collects vertices while a path is walked.
#[derive(Default)]
struct PathVertices {
    vertices: Vec<Vertex>,
    current: (f64, f64),
    subpath_start: Option<usize>,
}

impl PathVertices {
    fn move_to(&mut self, x: f64, y: f64) {
        self.current = (x, y);
        self.subpath_start = Some(self.vertices.len());
        self.vertices.push(Vertex {
            x,
            y,
            incoming: (0.0, 0.0),
            outgoing: (0.0, 0.0),
        });
    }

    /// A segment from the current point through controls `c1`, `c2` to
    /// `end` (a line repeats `end`).
    fn segment(&mut self, c1: (f64, f64), c2: (f64, f64), end: (f64, f64)) {
        let p0 = self.current;
        let diff = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0, b.1 - a.1);
        let nonzero = |v: &(f64, f64)| v.0 != 0.0 || v.1 != 0.0;
        let out = [diff(p0, c1), diff(p0, c2), diff(p0, end)]
            .into_iter()
            .find(nonzero)
            .unwrap_or((0.0, 0.0));
        let into = [diff(c2, end), diff(c1, end), diff(p0, end)]
            .into_iter()
            .find(nonzero)
            .unwrap_or((0.0, 0.0));
        if let Some(last) = self.vertices.last_mut()
            && (last.outgoing == (0.0, 0.0))
        {
            last.outgoing = out;
        }
        self.vertices.push(Vertex {
            x: end.0,
            y: end.1,
            incoming: into,
            outgoing: (0.0, 0.0),
        });
        self.current = end;
    }

    fn close(&mut self) {
        let Some(start) = self.subpath_start else { return };
        let (x, y) = (self.vertices[start].x, self.vertices[start].y);
        if (x, y) != self.current {
            self.segment((x, y), (x, y), (x, y));
        }
        // A closed subpath's end vertex leaves along its first segment.
        let out = self.vertices[start].outgoing;
        if let Some(last) = self.vertices.last_mut() {
            last.outgoing = out;
        }
        self.current = (x, y);
    }
}

/// A 2D affine transform `[a c e; b d f]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::output) struct Matrix([f64; 6]);

impl Matrix {
    pub(in crate::output) const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub(in crate::output) fn translate(x: f64, y: f64) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub(in crate::output) fn scale(x: f64, y: f64) -> Self {
        Self([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    pub(in crate::output) fn rotate(degrees: f64) -> Self {
        let r = degrees.to_radians();
        let (s, c) = (zonks_num::math::sin(r), zonks_num::math::cos(r));
        Self([c, s, -s, c, 0.0, 0.0])
    }

    /// `self` applied after `inner` (`self × inner`).
    pub(in crate::output) fn then(&self, inner: &Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = inner.0;
        Self([
            a * a2 + c * b2,
            b * a2 + d * b2,
            a * c2 + c * d2,
            b * c2 + d * d2,
            a * e2 + c * f2 + e,
            b * e2 + d * f2 + f,
        ])
    }

    pub(in crate::output) fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    pub(in crate::output) fn inverse(&self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        Self([d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det])
    }
}

impl std::fmt::Display for Matrix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = String::with_capacity(64);
        self.push(&mut out);
        f.write_str(&out)
    }
}

impl Matrix {
    /// The transform as a copy writes it, appended to `out`: each number
    /// as [`num`] spells it (the same value spells the same).
    pub(in crate::output) fn push(&self, out: &mut String) {
        let [a, b, c, d, e, g] = self.0.map(rounded);
        let numbers: &[f64] = if (a, b, c, d) == (1.0, 0.0, 0.0, 1.0) {
            out.push_str("translate(");
            &[e, g]
        } else {
            out.push_str("matrix(");
            &[a, b, c, d, e, g]
        };
        for (i, &n) in numbers.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_display(out, n);
        }
        out.push(')');
    }
}

/// `n` as `Display` writes it, appended to `out`: in this range the
/// shorter way writes the same digits.
fn push_display(out: &mut String, n: f64) {
    use std::fmt::Write;
    if (1e-5..1e15).contains(&n.abs()) {
        zonks_num::number::push_finite(out, n);
    } else {
        write!(out, "{n}").expect("writing to a String");
    }
}

#[cfg(test)]
mod tests;
