//! `svgDraw.ts` and `draw` of `architectureRenderer.ts`: services,
//! junctions, edges (paths, arrows, labels), groups, the positions and
//! `setupGraphViewbox` (the root's `getBBox()` plus the padding).
use super::db::{Db, Dir, Edge, Kind};
use super::{Conf, EdgePath, GroupBox, Placement, conf};
use crate::diagrams::graph::measure::{LabelBox, Measure};
use crate::output::Rendered;
use crate::output::dom::{Dom, NodeId, num as n};
use crate::svg::Bounds;
use crate::svg::common::{self as engine_svg};
use anyhow::{Context, Result, bail, ensure};
use geometry::{Painted, Text, Turn, arrow_corners, arrow_dir, arrow_points, arrow_shift, icon_bounds};
use std::fmt::Write;

mod attributes;
mod geometry;

/// The configuration section of architecture diagrams.
const SECTION: &str = "architecture";

/// `createText(el, text, {useHtmlLabels: false, width})`: the measured
/// lines ([`append_text`] draws them).
fn text(measure: &Measure, label: &str, width: f64) -> Result<LabelBox> {
    let b = measure.create_text(label, crate::config::markdown_always_on(measure.config, SECTION), false, width, 0.0)?;
    ensure!(b.svg, "architecture labels are SVG text");
    Ok(b)
}

/// A [`text`] appended to `parent`: its background and its lines.
fn append_text(dom: &mut Dom, parent: NodeId, label: &LabelBox) {
    let g = dom.append(parent, "g");
    dom.append_with(g, "rect", &[("class", "background"), ("style", "stroke: none")]);
    crate::diagrams::graph::paint::append_svg_text_lines(dom, g, label, Some(""));
}

/// An edge label's text: SVG text lines, or a label with inline boxes.
pub(super) enum Caption {
    Svg(LabelBox),
    /// A label laid out with its markup, and the middle of its box.
    Inline(crate::output::svg_text::TextLabel, f64),
}

/// Iconify's `stringToIcon(name, true, true)`: the prefix (the fallback
/// `mermaid-architecture` for a simple name) and the icon name.
fn icon_name(value: &str) -> Option<(&str, &str)> {
    let mut parts: Vec<&str> = value.split(':').collect();
    if value.starts_with('@') {
        if parts.len() < 2 || parts.len() > 3 {
            return None;
        }
        parts.remove(0);
    }
    if parts.len() > 3 || parts.is_empty() {
        return None;
    }
    let (prefix, name) = if parts.len() > 1 {
        (parts[parts.len() - 2], parts[parts.len() - 1])
    } else if let Some((prefix, name)) = parts[0].split_once('-') {
        (prefix, name)
    } else {
        ("", parts[0])
    };
    if name.is_empty() || (prefix.is_empty() && parts.len() > 1) {
        return None;
    }
    // A simple name needs `allowSimpleName` and no provider.
    let simple = prefix.is_empty() && parts.len() == 1 && !parts[0].contains('-') && !value.starts_with('@');
    if prefix.is_empty() && !simple {
        return None;
    }
    Some((if prefix.is_empty() { "mermaid-architecture" } else { prefix }, name))
}

/// What drawing the services, edges and groups reads.
pub(super) struct Painter<'a> {
    id: &'a str,
    db: &'a Db,
    conf: &'a Conf,
    measure: Measure<'a>,
    tb: Text<'a>,
    /// The registered icon packs.
    icons: &'a crate::engine::IconPacks,
    /// The theme's values the painters write.
    theme: &'a crate::theme::stylesheet::families::architecture::Theme,
    /// Icon bodies with their styles as attributes, by body.
    raw_painted: std::cell::RefCell<rustc_hash::FxHashMap<String, String>>,
}

/// A drawn service and its painted box relative to the icon origin.
pub(super) struct Service {
    pub(super) index: usize,
    pub(super) bounds: Bounds,
    /// The service's group, detached until it is positioned.
    node: NodeId,
}

impl Painter<'_> {
    /// `text` laid out with its markup, formulas and icons, wrapped at
    /// `width`; `None` for text the SVG text draws, which reads Markdown
    /// emphasis itself.
    fn inline(&self, text: &str, width: f64) -> Result<Option<crate::output::svg_text::TextLabel>> {
        use crate::text::inline;
        let markdown = crate::config::markdown_always_on(self.measure.config, SECTION);
        if markdown && !text.contains('<') && crate::diagrams::label::quoted_markdown(text).is_none() && !inline::has_boxes(text) {
            return Ok(None);
        }
        self.laid(text, width)
    }

    /// `text` laid out with its markup, formulas and icons, wrapped at
    /// `width`; `None` without any.
    fn laid(&self, text: &str, width: f64) -> Result<Option<crate::output::svg_text::TextLabel>> {
        use crate::text::inline;
        let family = self.measure.font_family()?;
        let size = self.tb.font.size;
        let how = inline::Lines {
            height: Some(1.1 * size),
            wrap: width,
        };
        let labels = crate::diagrams::label::Reader::new(self.measure.config, SECTION);
        labels.lines(self.tb.book, self.icons, inline::LabelFont::new(family, size), text, how)
    }

    /// The colour of the labels' SVG text (the root's `textColor` fill).
    fn text_color(&self) -> Option<&str> {
        self.measure.config["themeVariables"]["textColor"].as_str()
    }

    /// `getIconSVG(name, {fallbackPrefix: 'mermaid-architecture'})`, `size`
    /// pixels square: the built-in icons (zonks' own drawings; registering
    /// them replaces a pack of their name), a registered pack's icon, else
    /// the unknown icon; appended to `parent` in its own group.
    fn append_icon(&self, f: &mut Dom, parent: NodeId, name: &str, size: f64) {
        let g = f.append(parent, "g");
        let size_attr = n(size);
        match icon_name(name) {
            Some(("mermaid-architecture", local)) => {
                let svg = f.append_with(
                    g,
                    "svg",
                    &[
                        ("xmlns", "http://www.w3.org/2000/svg"),
                        ("width", &size_attr),
                        ("height", &size_attr),
                        ("viewBox", "0 0 80 80"),
                    ],
                );
                f.append_raw(svg, crate::icons::builtin::builtin_icon(local));
            }
            Some((prefix, local)) => {
                let registered = self.icons.registered(prefix, local, size).map(|(svg, _)| svg);
                crate::diagrams::graph::measure::append_icon_svg(f, g, &size_attr, registered);
            }
            None => crate::diagrams::graph::measure::append_icon_svg(f, g, &size_attr, None),
        }
        // The icon body's own styles and nested `<svg>`s as attributes.
        for node in f.descendants(g) {
            for child in f.children(node).to_vec() {
                if let Some(raw) = f.raw(child) {
                    let painted = self
                        .raw_painted
                        .borrow_mut()
                        .entry(raw.to_owned())
                        .or_insert_with(|| crate::output::paint::raw_with_attributes(raw, |tag| attributes::nested(tag, self.theme)))
                        .clone();
                    f.set_raw(child, painted);
                }
            }
        }
    }

    /// A service's `iconText`: its sanitized HTML in the `size` square
    /// `.node-icon-text` flex box, as SVG text. The flex item (1px margins)
    /// is as wide as its widest unwrapped line, at most the box, centred
    /// upright and clamped to `(size - 2) / fontSize` lines. A word wider
    /// than the item starts at its left edge and is clipped there
    /// (`overflow: hidden`); `clip` names that clip path. Appended to
    /// `parent`.
    fn append_icon_text(&self, dom: &mut Dom, parent: NodeId, html: &str, size: f64, clip: &str) -> Result<()> {
        use crate::text::measure::{TextStyle, boxed_label, clamped_boxed_label, inline_html_lines};
        let html = crate::text::sanitize::sanitize_text(html, self.measure.config).map_err(anyhow::Error::new)?;
        // Text without tags with Markdown, formulas or icons: laid out with
        // them, centred in the icon (no line clamp).
        if !html.contains(['<', '&'])
            && let Some(laid) = self.laid(&html, size - 2.0)?
        {
            let at = crate::text::inline::Placed {
                x: size / 2.0,
                y: size / 2.0,
                anchor: crate::text::inline::Anchor::Middle,
                baseline: crate::text::inline::Baseline::Middle,
                class: "node-icon-text",
                color: Some("#fff"),
                ..Default::default()
            };
            crate::text::inline::append(dom, parent, &laid, &at)?;
            return Ok(());
        }
        let lines = inline_html_lines(&html)?;
        let family = self.measure.config["themeVariables"]["fontFamily"]
            .as_str()
            .context("themeVariables.fontFamily")?;
        let (book, font_size) = (self.tb.book, self.tb.font.size);
        let fonts = |s: TextStyle| book.font_or_standard(family, s.weight, s.italic, font_size);
        let unwrapped = boxed_label(book, &fonts, family, &lines, (f64::INFINITY, size))?;
        let width = unwrapped.lines.iter().map(|l| l.width).fold(0.0, f64::max).min(size - 2.0);
        // `parseInt` of the computed font size with its non-digits removed;
        // a clamp below one line is not a valid `-webkit-line-clamp`.
        let digits: String = n(font_size).chars().filter(char::is_ascii_digit).collect();
        let clamp = digits
            .parse::<f64>()
            .map(|fs| ((size - 2.0) / fs).floor())
            .ok()
            .filter(|c| *c >= 1.0)
            .map_or(usize::MAX, |c| c as usize);
        let mut label = clamped_boxed_label(book, &fonts, family, &lines, (width, size), clamp)?;
        label.align = crate::output::svg_text::Align::CenterOrStart;
        let overflows = label.lines.iter().any(|l| l.width > width);
        let look = crate::output::svg_text::Look {
            class: "node-icon-text",
            style: "color: #fff",
            ..Default::default()
        };
        let g = dom.append_with(parent, "g", &[("transform", "translate(1, 0)")]);
        let inner = if overflows {
            let clip_path = dom.append_with(g, "clipPath", &[("id", clip)]);
            dom.append_with(clip_path, "rect", &[("width", &n(width)), ("height", &n(size))]);
            dom.append_with(g, "g", &[("clip-path", &format!("url(#{clip})"))])
        } else {
            g
        };
        crate::output::svg_text::append_label(dom, inner, &label, &look)
    }

    /// `drawServices`, before the layout: each service's drawing (in
    /// `dom`, detached) and boxes.
    pub(super) fn draw_services(&self, dom: &mut Dom) -> Result<Vec<Service>> {
        let (id, size) = (self.id, self.conf.icon_size);
        let mut services = vec![];
        for (i, s) in self.db.nodes.iter().enumerate().filter(|(_, s)| s.kind == Kind::Service) {
            let node = dom.detached("g");
            let mut bounds = icon_bounds(size);
            let boxed = match &s.title {
                Some(t) => self.inline(t, self.conf.caption_width)?,
                None => None,
            };
            if let Some(laid) = &boxed {
                // Below the icon, centred, its top where the SVG text's
                // first line starts.
                let at = crate::text::inline::Placed {
                    x: size / 2.0,
                    y: size + 0.5 * self.tb.font.size,
                    anchor: crate::text::inline::Anchor::Middle,
                    baseline: crate::text::inline::Baseline::Top,
                    color: self.text_color(),
                    ..Default::default()
                };
                crate::text::inline::append(dom, node, laid, &at)?;
                bounds.union(at.bounds(laid));
            } else if let Some(t) = &s.title {
                let b = text(&self.measure, t, self.conf.caption_width)?;
                let g = dom.append_with(
                    node,
                    "g",
                    &[
                        ("dy", "1em"),
                        ("alignment-baseline", "middle"),
                        ("dominant-baseline", "middle"),
                        ("text-anchor", "middle"),
                        ("transform", &format!("translate({}, {})", n(size / 2.0), n(size))),
                    ],
                );
                append_text(dom, g, &b);
                bounds.union(self.tb.bbox(&b, true, "middle")?.translated(size / 2.0, size));
            }
            let g = dom.append(node, "g");
            if let Some(name) = &s.icon {
                self.append_icon(dom, g, name, size);
            } else if let Some(html) = &s.icon_text {
                self.append_icon(dom, g, "blank", size);
                self.append_icon_text(dom, g, html, size, &format!("{id}-icon-text-clip-{i}"))?;
            } else {
                let bkg = dom.append_with(
                    g,
                    "path",
                    &[
                        ("class", "node-bkg"),
                        ("data-id", &format!("node-{}", s.id)),
                        (
                            "d",
                            &format!(
                                "M0,{} V5 Q0,0 5,0 H{} Q{},0 {},5 V{} Z",
                                n(size),
                                n(size - 5.0),
                                n(size),
                                n(size),
                                n(size)
                            ),
                        ),
                    ],
                );
                attributes::put(dom, bkg, &self.theme.node_bkg);
            }
            attributes::drawn(dom, node, self.theme);
            services.push(Service { index: i, bounds, node });
        }
        Ok(services)
    }

    /// `drawEdges`: the paths, arrows and labels appended to `parent`, and
    /// the box they paint.
    fn draw_edges(&self, dom: &mut Dom, parent: NodeId, paths: &[EdgePath]) -> Result<Painted> {
        let mut edges_box = Painted::default();
        for (edge, path) in self.db.edges.iter().zip(paths) {
            edges_box.add_all(self.draw_edge(dom, parent, edge, path)?);
        }
        Ok(edges_box)
    }

    /// One edge: its path, its arrows and its label.
    fn draw_edge(&self, dom: &mut Dom, parent: NodeId, edge: &Edge, path: &EdgePath) -> Result<Painted> {
        let size = self.conf.icon_size;
        let arrow = size / 6.0;
        let half_arrow = arrow / 2.0;
        let (Some(&(sx, sy)), Some(&(ex, ey))) = (path.points.first(), path.points.last()) else {
            bail!("architecture edge {}--{} has no path", edge.lhs, edge.rhs);
        };
        // `M x,y L x,y Lx,y`, as Mermaid writes its three points.
        let mut d = String::new();
        for (i, &(x, y)) in path.points.iter().enumerate() {
            let op = match i {
                0 => "M ",
                _ if i + 1 == path.points.len() => " L",
                _ => " L ",
            };
            write!(d, "{op}{},{}", n(x), n(y))?;
        }
        let mut painted = Painted::default();
        painted.add(crate::svg::path::path(&d)?);
        let g = dom.append(parent, "g");
        let line = dom.append_with(g, "path", &[("d", &d), ("class", "edge"), ("data-id", &edge.dom_id)]);
        attributes::put(dom, line, &self.theme.edge);
        for (into, first, x, y) in [(edge.lhs_into, true, sx, sy), (edge.rhs_into, false, ex, ey)] {
            if !into {
                continue;
            }
            // A loop's segments run diagonally: its arrows keep the declared sides.
            let dir = match (edge.lhs == edge.rhs, first) {
                (true, true) => edge.lhs_dir,
                (true, false) => edge.rhs_dir,
                (false, _) => arrow_dir(&path.points, first).context("architecture arrow has no segment")?,
            };
            let xs = if dir.x() { arrow_shift(dir, x, arrow) } else { x - half_arrow };
            let ys = if dir.y() { arrow_shift(dir, y, arrow) } else { y - half_arrow };
            let points = arrow_points(dir, arrow);
            painted.add(crate::output::dom::bbox::bounds_of_points(arrow_corners(dir, arrow)).translated(xs, ys));
            let head = dom.append_with(
                g,
                "polygon",
                &[
                    ("points", &points),
                    ("transform", &format!("translate({},{})", n(xs), n(ys))),
                    ("class", "arrow"),
                ],
            );
            attributes::put(dom, head, &self.theme.arrow);
        }
        if let Some(label) = edge.title.as_deref().filter(|t| !t.is_empty()) {
            self.edge_label(dom, g, &mut painted, edge, label, path.label)?;
        }
        Ok(painted)
    }

    /// An edge label's measured lines, its box around the origin as turned, its
    /// turn, wrapped at [`Conf::label_width`], and the offset from the edge's
    /// midpoint (a mixed-side edge's corner) to the centre of the box where
    /// `drawEdges` draws it.
    pub(super) fn label_box(&self, edge: &Edge, label: &str) -> Result<(Caption, Bounds, Turn, (f64, f64))> {
        let turn = Turn::of(edge);
        let (b, local) = match self.inline(label, self.conf.label_width(edge))? {
            // Centred on the label's origin, its top where a plain label's is.
            Some(laid) => {
                let plain = text(&self.measure, "x", f64::INFINITY)?;
                let local = Bounds {
                    x: -laid.width / 2.0,
                    y: self.tb.bbox(&plain, true, turn.baseline())?.y,
                    w: laid.width,
                    h: laid.height,
                };
                (Caption::Inline(laid, local.y + local.h / 2.0), local)
            }
            None => {
                let b = text(&self.measure, label, self.conf.label_width(edge))?;
                let local = self.tb.bbox(&b, true, turn.baseline())?;
                (Caption::Svg(b), local)
            }
        };
        let (c, s) = (turn.cos, turn.sin);
        let (x1, y1) = (local.x + local.w, local.y + local.h);
        let corners = [(local.x, local.y), (x1, local.y), (x1, y1), (local.x, y1)];
        let turned = crate::output::dom::bbox::bounds_of_points(corners.map(|(x, y)| (x * c - y * s, x * s + y * c)));
        let (mut dx, mut dy) = (turned.x + turned.w / 2.0, turned.y + turned.h / 2.0);
        if edge.lhs_dir.x() != edge.rhs_dir.x() {
            // `translate(mid.x, mid.y - h / 2) translate(x * w' / 2, y * h' / 2)
            // rotate(-x * y * 45, 0, h / 2)` with the unturned height h, the
            // turned box w' x h', x = 1 for an L side and y = 1 for a T side.
            let has = |d| edge.lhs_dir == d || edge.rhs_dir == d;
            let f = |yes: bool| if yes { 1.0 } else { -1.0 };
            dx += f(has(Dir::L)) * turned.w / 2.0 + s * local.h / 2.0;
            dy += f(has(Dir::T)) * turned.h / 2.0 - c * local.h / 2.0;
        }
        Ok((b, turned, turn, (dx, dy)))
    }

    /// An edge label centered on `center` (its laid-out box), turned as
    /// `drawEdges` turns it, appended to `parent`.
    fn edge_label(&self, dom: &mut Dom, parent: NodeId, painted: &mut Painted, edge: &Edge, label: &str, (cx, cy): (f64, f64)) -> Result<()> {
        let (b, turned, turn, _) = self.label_box(edge, label)?;
        let (tx, ty) = (cx - turned.x - turned.w / 2.0, cy - turned.y - turned.h / 2.0);
        painted.add(turned.translated(tx, ty));
        let rotate = if turn.degrees == 0 {
            String::new()
        } else {
            format!(" rotate({})", turn.degrees)
        };
        let g = dom.append_with(
            parent,
            "g",
            &[
                ("data-id", &edge.dom_id),
                ("dy", "1em"),
                ("alignment-baseline", "middle"),
                ("dominant-baseline", turn.baseline()),
                ("text-anchor", "middle"),
                ("transform", &format!("translate({}, {}){rotate}", n(tx), n(ty))),
            ],
        );
        match &b {
            Caption::Svg(b) => append_text(dom, g, b),
            Caption::Inline(laid, middle) => {
                let at = crate::text::inline::Placed {
                    anchor: crate::text::inline::Anchor::Middle,
                    baseline: crate::text::inline::Baseline::Middle,
                    y: *middle,
                    color: self.text_color(),
                    ..Default::default()
                };
                crate::text::inline::append(dom, g, laid, &at)?;
            }
        }
        attributes::drawn(dom, g, self.theme);
        Ok(())
    }

    /// The services and junctions, positioned (`positionNodes`): each at
    /// its box's top-left corner, moved (services) or appended to `parent`.
    fn position_nodes(&self, dom: &mut Dom, parent: NodeId, services: &[Service], placement: &Placement) -> Painted {
        let mut services_box = Painted::default();
        for service in services {
            let s = &self.db.nodes[service.index];
            let placed = placement.nodes[service.index];
            services_box.add(placed);
            let x = placed.x - service.bounds.x;
            let y = placed.y - service.bounds.y;
            dom.attrs(
                service.node,
                &[
                    ("data-id", &format!("service-{}", s.id)),
                    ("class", "architecture-service"),
                    ("transform", &format!("translate({},{})", n(x), n(y))),
                ],
            );
            dom.adopt(parent, service.node);
        }
        for (i, j) in self.db.nodes.iter().enumerate().filter(|(_, n)| n.kind == Kind::Junction) {
            let b = placement.nodes[i];
            services_box.add(b);
            let junction = dom.append_with(
                parent,
                "g",
                &[
                    ("class", "architecture-junction"),
                    ("transform", &format!("translate({},{})", n(b.x), n(b.y))),
                ],
            );
            let g = dom.append(junction, "g");
            dom.append_with(
                g,
                "rect",
                &[
                    ("data-id", &format!("node-{}", j.id)),
                    ("fill-opacity", "0"),
                    ("width", &n(b.w)),
                    ("height", &n(b.h)),
                ],
            );
        }
        services_box
    }

    /// A group's icon and title drawn from `(x, y)` (Mermaid's group corner
    /// shifted by half an icon), the title wrapped at `width`, appended to
    /// `parent`: their box.
    pub(super) fn group_title(&self, dom: &mut Dom, parent: NodeId, g: &super::db::Group, (x, y): (f64, f64), width: f64) -> Result<Option<Bounds>> {
        let group_icon = self.conf.padding * 0.75;
        let (mut sx1, mut sy1) = (x, y);
        let mut container = Painted::default();
        if let Some(name) = &g.icon {
            let (tx, ty) = (sx1 + 1.0, sy1 + 1.0);
            container.add(icon_bounds(group_icon).translated(tx, ty));
            let icon = dom.append_with(parent, "g", &[("transform", &format!("translate({}, {})", n(tx), n(ty)))]);
            self.append_icon(dom, icon, name, group_icon);
            sx1 += group_icon;
            sy1 += self.conf.font_size / 2.0 - 1.0 - 2.0;
        }
        let title = g.title.as_deref().filter(|t| !t.is_empty());
        if let Some(laid) = title.map(|t| self.inline(t, width)).transpose()?.flatten() {
            // The first baseline where the SVG text's (`dy: 1em`).
            let at = crate::text::inline::Placed {
                x: sx1 + 4.0,
                y: sy1 + 2.0 + self.tb.font.size,
                color: self.text_color(),
                ..Default::default()
            };
            container.add(at.bounds(&laid));
            crate::text::inline::append(dom, parent, &laid, &at)?;
        } else if let Some(t) = title {
            let lb = text(&self.measure, t, width)?;
            let (tx, ty) = (sx1 + 4.0, sy1 + 2.0);
            // `dominant-baseline: start` is not a value: alphabetic.
            container.add(self.tb.bbox(&lb, false, "auto")?.translated(tx, ty));
            let title = dom.append_with(
                parent,
                "g",
                &[
                    ("dy", "1em"),
                    ("alignment-baseline", "middle"),
                    ("dominant-baseline", "start"),
                    ("text-anchor", "start"),
                    ("transform", &format!("translate({}, {})", n(tx), n(ty))),
                ],
            );
            append_text(dom, title, &lb);
        }
        Ok(container.0)
    }

    /// `drawGroups`: the group boxes with their icons and titles, appended
    /// to `parent`.
    fn draw_groups(&self, dom: &mut Dom, parent: NodeId, groups: &[GroupBox]) -> Result<Painted> {
        let mut groups_box = Painted::default();
        for (g, b) in self.db.groups.iter().zip(groups) {
            let r = b.rect;
            groups_box.add(r);
            let frame = dom.append_with(
                parent,
                "rect",
                &[
                    ("data-id", &format!("group-{}", g.id)),
                    ("x", &n(r.x)),
                    ("y", &n(r.y)),
                    ("width", &n(r.w)),
                    ("height", &n(r.h)),
                    ("class", "node-bkg"),
                ],
            );
            attributes::put(dom, frame, &self.theme.node_bkg);
            let title = dom.append(parent, "g");
            let container = self.group_title(dom, title, g, b.title, b.title_width)?;
            attributes::drawn(dom, title, self.theme);
            groups_box.add_all(Painted(container));
        }
        Ok(groups_box)
    }
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<Rendered> {
    let cfg = &config.resolved.config;
    engine_svg::id_attributes(id)?;
    let (common, db) = super::parse_db_with(&*config.code_for(source)?, cfg)?;
    let conf: Conf = conf(&cfg["architecture"], config.explicit().contains("architecture.iconSize"))?;
    let book = fonts.book()?;
    let measure = Measure {
        config: cfg,
        fonts: book,
        icons,
        merged_svg: false,
        mentions: None,
        overrides: Default::default(),
    };
    // The labels' font, as `createText` measures it.
    let root_font = measure.label_font()?;
    let tb = Text { book, font: root_font };
    let options = crate::theme::stylesheet::Options::of(cfg, id);
    let theme = crate::theme::stylesheet::families::architecture::theme(&options).map_err(anyhow::Error::msg)?;
    let painter = Painter {
        theme: &theme,
        raw_painted: Default::default(),
        id,
        db: &db,
        conf: &conf,
        measure,
        tb,
        icons,
    };
    let mut dom = Dom::new("svg");
    let root = Dom::ROOT;
    let services = painter.draw_services(&mut dom)?;
    let placement = super::flow::layout(&db, &conf, &painter, &services)?;
    // The root's children: an empty group (the a11y title and description
    // go first, `mermaid13_root`), then the edges, services and groups.
    dom.append(root, "g");
    let edges = dom.append_with(root, "g", &[("class", "architecture-edges")]);
    let edges_box = painter.draw_edges(&mut dom, edges, &placement.edges)?;
    let services_g = dom.append_with(root, "g", &[("class", "architecture-services")]);
    let services_box = painter.position_nodes(&mut dom, services_g, &services, &placement);
    let groups = dom.append_with(root, "g", &[("class", "architecture-groups")]);
    let groups_box = painter.draw_groups(&mut dom, groups, &placement.groups)?;

    // `setupGraphViewbox(undefined, svg, padding, useMaxWidth)`.
    let mut painted = Painted::default();
    painted.add_all(edges_box);
    painted.add_all(services_box);
    painted.add_all(groups_box);
    let p = painted.0.unwrap_or_default();
    let (bx, by, bw, bh) = (p.x, p.y, p.w, p.h);
    let pad = conf.padding;
    let (width, height) = (bw + pad * 2.0, bh + pad * 2.0);
    dom.attr(root, "id", id);
    if conf.use_max_width {
        dom.attrs(
            root,
            &[
                ("width", "100%"),
                ("xmlns", "http://www.w3.org/2000/svg"),
                ("style", &format!("max-width: {}px;", n(width))),
            ],
        );
    } else {
        dom.attrs(
            root,
            &[("xmlns", "http://www.w3.org/2000/svg"), ("width", &n(width)), ("height", &n(height))],
        );
    }
    dom.attrs(
        root,
        &[(
            "viewBox",
            &format!("{} {} {} {}", n(bx - pad), n(by - pad), n(bw + 2.0 * pad), n(bh + 2.0 * pad)),
        )],
    );
    let names = (id, "mermaid mermaid-architecture", "architecture");
    let none = crate::output::paint::Paint::default();
    crate::diagrams::document::mermaid13_root(&mut dom, root, cfg, names, &common.acc_title, &common.acc_description, Some(&none))?;
    Ok(dom.document(root, false))
}

#[cfg(test)]
mod tests;
