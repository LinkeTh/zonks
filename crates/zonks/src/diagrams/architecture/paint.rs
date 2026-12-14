//! `svgDraw.ts` and `draw` of `architectureRenderer.ts`: services,
//! junctions, edges (paths, arrows, labels), groups, the positions and
//! `setupGraphViewbox` (the root's `getBBox()` plus the padding).
use super::db::{Db, Dir, Edge, Kind};
use super::{Conf, EdgePath, GroupBox, Placement, conf};
use crate::diagrams::graph::measure::{LabelBox, Measure};
use crate::output::dom::num as n;
use crate::svg::Bounds;
use crate::svg::common::{self as engine_svg};
use crate::svg::escape as e;
use anyhow::{Context, Result, bail, ensure};
use geometry::{Painted, Text, Turn, arrow_corners, arrow_dir, arrow_points, arrow_shift, icon_bounds};
use std::fmt::Write;

mod geometry;

/// `createText(el, text, {useHtmlLabels: false, width})`: the markup and
/// the measured lines.
fn text(measure: &Measure, label: &str, width: f64) -> Result<(String, LabelBox)> {
    let b = measure.create_text(label, true, false, width, 0.0)?;
    ensure!(b.svg, "architecture labels are SVG text");
    let markup = format!(
        "<g><rect class=\"background\" style=\"stroke: none\"></rect>{}</g>",
        crate::diagrams::graph::paint::svg_text_lines(&b, "")
    );
    Ok((markup, b))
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
}

/// Rendered service markup and its painted box relative to the icon origin.
pub(super) struct Service {
    pub(super) index: usize,
    pub(super) bounds: Bounds,
    markup: String,
}

impl Painter<'_> {
    /// `getIconSVG(name, {fallbackPrefix: 'mermaid-architecture'})`, `size`
    /// pixels square: the built-in icons (zonks' own drawings; registering
    /// them replaces a pack of their name), a registered pack's icon, else
    /// the unknown icon.
    fn icon(&self, name: &str, size: f64) -> Result<String> {
        let mut f = crate::output::dom::Fragment::new();
        let g = f.append(crate::output::dom::Fragment::ROOT, "g");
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
                crate::diagrams::graph::measure::append_icon_svg(&mut f, g, &size_attr, registered);
            }
            None => crate::diagrams::graph::measure::append_icon_svg(&mut f, g, &size_attr, None),
        }
        Ok(f.markup())
    }

    /// A service's `iconText`: its sanitized HTML in the `size` square
    /// `.node-icon-text` flex box, as SVG text. The flex item (1px margins)
    /// is as wide as its widest unwrapped line, at most the box, centred
    /// upright and clamped to `(size - 2) / fontSize` lines. A word wider
    /// than the item starts at its left edge and is clipped there
    /// (`overflow: hidden`); `clip` names that clip path.
    fn icon_text(&self, html: &str, size: f64, clip: &str) -> Result<String> {
        use crate::text::measure::{TextStyle, boxed_label, clamped_boxed_label, inline_html_lines};
        let html = crate::text::sanitize::sanitize_text(html, self.measure.config).map_err(anyhow::Error::new)?;
        let lines = inline_html_lines(&html)?;
        let family = self.measure.config["themeVariables"]["fontFamily"]
            .as_str()
            .context("themeVariables.fontFamily")?;
        let (book, font_size) = (self.tb.book, self.tb.font.size);
        let fonts = |s: TextStyle| book.font_or_standard(family, s.weight(), s.italic, font_size);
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
        let text = crate::output::svg_text::label_fragment(&label, &look)?;
        if !overflows {
            return Ok(format!("<g transform=\"translate(1, 0)\">{}</g>", text.markup()));
        }
        Ok(format!(
            "<g transform=\"translate(1, 0)\"><clipPath id=\"{clip}\"><rect width=\"{}\" height=\"{}\"></rect></clipPath><g clip-path=\"url(#{clip})\">{}</g></g>",
            n(width),
            n(size),
            text.markup()
        ))
    }

    /// `drawServices`, before the layout: each service's markup and boxes.
    pub(super) fn draw_services(&self) -> Result<Vec<Service>> {
        let (id, size) = (self.id, self.conf.icon_size);
        let mut services = vec![];
        for (i, s) in self.db.nodes.iter().enumerate().filter(|(_, s)| s.kind == Kind::Service) {
            let mut inner = String::new();
            let mut bounds = icon_bounds(size);
            if let Some(t) = &s.title {
                let (markup, b) = text(&self.measure, t, size * 1.5)?;
                write!(
                    inner,
                    "<g dy=\"1em\" alignment-baseline=\"middle\" dominant-baseline=\"middle\" text-anchor=\"middle\" transform=\"translate({}, {})\">{markup}</g>",
                    n(size / 2.0),
                    n(size)
                )?;
                bounds.union(self.tb.bbox(&b, true, "middle")?.translated(size / 2.0, size));
            }
            if let Some(name) = &s.icon {
                write!(inner, "<g>{}</g>", self.icon(name, size)?)?;
            } else if let Some(html) = &s.icon_text {
                write!(
                    inner,
                    "<g>{}{}</g>",
                    self.icon("blank", size)?,
                    self.icon_text(html, size, &format!("{id}-icon-text-clip-{i}"))?
                )?;
            } else {
                write!(
                    inner,
                    "<g><path class=\"node-bkg\" id=\"{id}-node-{}\" d=\"M0,{} V5 Q0,0 5,0 H{} Q{},0 {},5 V{} Z\"></path></g>",
                    e(&s.id),
                    n(size),
                    n(size - 5.0),
                    n(size),
                    n(size),
                    n(size)
                )?;
            }
            services.push(Service {
                index: i,
                bounds,
                markup: inner,
            });
        }
        Ok(services)
    }

    /// `drawEdges`: the paths, arrows and labels, and the box they paint.
    fn draw_edges(&self, paths: &[EdgePath]) -> Result<(String, Painted)> {
        let mut edges_svg = String::new();
        let mut edges_box = Painted::default();
        for (edge, path) in self.db.edges.iter().zip(paths) {
            edges_box.add_all(self.draw_edge(&mut edges_svg, edge, path)?);
        }
        Ok((edges_svg, edges_box))
    }

    /// One edge: its path, its arrows and its label.
    fn draw_edge(&self, edges_svg: &mut String, edge: &Edge, path: &EdgePath) -> Result<Painted> {
        let (id, size) = (self.id, self.conf.icon_size);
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
        write!(
            edges_svg,
            "<g><path d=\"{}\" class=\"edge\" id=\"{id}-{}\"></path>",
            e(&d),
            e(&edge.dom_id)
        )?;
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
            write!(
                *edges_svg,
                "<polygon points=\"{points}\" transform=\"translate({},{})\" class=\"arrow\"></polygon>",
                n(xs),
                n(ys)
            )?;
        }
        if let Some(label) = edge.title.as_deref().filter(|t| !t.is_empty()) {
            self.edge_label(edges_svg, &mut painted, edge, label, path.label)?;
        }
        edges_svg.push_str("</g>");
        Ok(painted)
    }

    /// An edge label's markup, its box around the origin as turned, its
    /// turn, wrapped at [`Conf::label_width`], and the offset from the edge's
    /// midpoint (a mixed-side edge's corner) to the centre of the box where
    /// `drawEdges` draws it.
    pub(super) fn label_box(&self, edge: &Edge, label: &str) -> Result<(String, Bounds, Turn, (f64, f64))> {
        let (markup, b) = text(&self.measure, label, self.conf.label_width(edge))?;
        let turn = Turn::of(edge);
        let local = self.tb.bbox(&b, true, turn.baseline())?;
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
        Ok((markup, turned, turn, (dx, dy)))
    }

    /// An edge label centered on `center` (its laid-out box), turned as
    /// `drawEdges` turns it.
    fn edge_label(&self, edges_svg: &mut String, painted: &mut Painted, edge: &Edge, label: &str, (cx, cy): (f64, f64)) -> Result<()> {
        let (markup, turned, turn, _) = self.label_box(edge, label)?;
        let (tx, ty) = (cx - turned.x - turned.w / 2.0, cy - turned.y - turned.h / 2.0);
        painted.add(turned.translated(tx, ty));
        let rotate = if turn.degrees == 0 {
            String::new()
        } else {
            format!(" rotate({})", turn.degrees)
        };
        write!(
            edges_svg,
            "<g data-id=\"{}\" dy=\"1em\" alignment-baseline=\"middle\" dominant-baseline=\"{}\" text-anchor=\"middle\" transform=\"translate({}, {}){rotate}\">{markup}</g>",
            e(&edge.dom_id),
            turn.baseline(),
            n(tx),
            n(ty)
        )?;
        Ok(())
    }

    /// The services and junctions, positioned (`positionNodes`): each at
    /// its box's top-left corner.
    fn position_nodes(&self, services: &[Service], placement: &Placement) -> Result<(String, Painted)> {
        let id = self.id;
        let mut services_svg = String::new();
        let mut services_box = Painted::default();
        for service in services {
            let s = &self.db.nodes[service.index];
            let placed = placement.nodes[service.index];
            services_box.add(placed);
            let x = placed.x - service.bounds.x;
            let y = placed.y - service.bounds.y;
            let inner = &service.markup;
            write!(
                services_svg,
                "<g id=\"{id}-service-{}\" class=\"architecture-service\" transform=\"translate({},{})\">{inner}</g>",
                e(&s.id),
                n(x),
                n(y)
            )?;
        }
        for (i, j) in self.db.nodes.iter().enumerate().filter(|(_, n)| n.kind == Kind::Junction) {
            let b = placement.nodes[i];
            services_box.add(b);
            write!(
                services_svg,
                "<g class=\"architecture-junction\" transform=\"translate({},{})\"><g><rect id=\"{id}-node-{}\" fill-opacity=\"0\" width=\"{}\" height=\"{}\"></rect></g></g>",
                n(b.x),
                n(b.y),
                e(&j.id),
                n(b.w),
                n(b.h)
            )?;
        }
        Ok((services_svg, services_box))
    }

    /// A group's icon and title drawn from `(x, y)` (Mermaid's group corner
    /// shifted by half an icon), the title wrapped at `width`: the markup
    /// and its box.
    pub(super) fn group_title(&self, g: &super::db::Group, (x, y): (f64, f64), width: f64) -> Result<(String, Option<Bounds>)> {
        let group_icon = self.conf.padding * 0.75;
        let mut markup = String::new();
        let (mut sx1, mut sy1) = (x, y);
        let mut container = Painted::default();
        if let Some(name) = &g.icon {
            let (tx, ty) = (sx1 + 1.0, sy1 + 1.0);
            container.add(icon_bounds(group_icon).translated(tx, ty));
            write!(
                markup,
                "<g transform=\"translate({}, {})\">{}</g>",
                n(tx),
                n(ty),
                self.icon(name, group_icon)?
            )?;
            sx1 += group_icon;
            sy1 += self.conf.font_size / 2.0 - 1.0 - 2.0;
        }
        if let Some(t) = g.title.as_deref().filter(|t| !t.is_empty()) {
            let (text_markup, lb) = text(&self.measure, t, width)?;
            let (tx, ty) = (sx1 + 4.0, sy1 + 2.0);
            // `dominant-baseline: start` is not a value: alphabetic.
            container.add(self.tb.bbox(&lb, false, "auto")?.translated(tx, ty));
            write!(
                markup,
                "<g dy=\"1em\" alignment-baseline=\"middle\" dominant-baseline=\"start\" text-anchor=\"start\" transform=\"translate({}, {})\">{text_markup}</g>",
                n(tx),
                n(ty)
            )?;
        }
        Ok((markup, container.0))
    }

    /// `drawGroups`: the group boxes with their icons and titles.
    fn draw_groups(&self, groups: &[GroupBox]) -> Result<(String, Painted)> {
        let id = self.id;
        let mut groups_svg = String::new();
        let mut groups_box = Painted::default();
        for (g, b) in self.db.groups.iter().zip(groups) {
            let r = b.rect;
            groups_box.add(r);
            write!(
                groups_svg,
                "<rect id=\"{id}-group-{}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" class=\"node-bkg\"></rect><g>",
                e(&g.id),
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            )?;
            let (markup, container) = self.group_title(g, b.title, b.title_width)?;
            groups_svg.push_str(&markup);
            groups_svg.push_str("</g>");
            groups_box.add_all(Painted(container));
        }
        Ok((groups_svg, groups_box))
    }
}

pub(crate) fn svg(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<String> {
    let cfg = &config.resolved.config;
    engine_svg::id_attributes(id)?;
    let (common, db) = super::parse_db_with(&*config.code_for(source)?, cfg)?;
    let conf: Conf = conf(&cfg["architecture"])?;
    let book = fonts.book()?;
    let measure = Measure {
        config: cfg,
        fonts: book,
        icons,
        merged_svg: false,
        stylesheet: None,
        overrides: Default::default(),
    };
    // The labels' font, as `createText` measures it.
    let root_font = measure.label_font()?;
    let tb = Text { book, font: root_font };
    let painter = Painter {
        id,
        db: &db,
        conf: &conf,
        measure,
        tb,
        icons,
    };
    let services = painter.draw_services()?;
    super::check_edges(&db)?;
    let placement = super::flow::layout(&db, &conf, &painter, &services)?;
    let (edges_svg, edges_box) = painter.draw_edges(&placement.edges)?;
    let (services_svg, services_box) = painter.position_nodes(&services, &placement)?;
    let (groups_svg, groups_box) = painter.draw_groups(&placement.groups)?;

    // `setupGraphViewbox(undefined, svg, padding, useMaxWidth)`.
    let mut root = Painted::default();
    root.add_all(edges_box);
    root.add_all(services_box);
    root.add_all(groups_box);
    let p = root.0.unwrap_or_default();
    let (bx, by, bw, bh) = (p.x, p.y, p.w, p.h);
    let pad = conf.padding;
    let (width, height) = (bw + pad * 2.0, bh + pad * 2.0);
    let size_attrs = if conf.use_max_width {
        format!(" width=\"100%\" style=\"max-width: {}px;\"", n(width))
    } else {
        format!(" width=\"{}\" height=\"{}\"", n(width), n(height))
    };
    let css = config.stylesheet(id)?;
    let mut a11y = String::new();
    let mut a11y_attrs = String::new();
    if !common.acc_title.is_empty() {
        write!(a11y_attrs, " aria-labelledby=\"chart-title-{id}\"")?;
    }
    if !common.acc_description.is_empty() {
        write!(a11y_attrs, " aria-describedby=\"chart-desc-{id}\"")?;
    }
    if !common.acc_title.is_empty() {
        write!(a11y, "<title id=\"chart-title-{id}\">{}</title>", e(&common.acc_title))?;
    }
    if !common.acc_description.is_empty() {
        write!(a11y, "<desc id=\"chart-desc-{id}\">{}</desc>", e(&common.acc_description))?;
    }
    let (open_w, rest) = if conf.use_max_width {
        (" width=\"100%\"".to_owned(), size_attrs.replacen(" width=\"100%\"", "", 1))
    } else {
        (String::new(), size_attrs)
    };
    Ok(format!(
        "<svg id=\"{id}\"{open_w} xmlns=\"http://www.w3.org/2000/svg\"{rest} viewBox=\"{} {} {} {}\" role=\"graphics-document document\" aria-roledescription=\"architecture\"{a11y_attrs}>{a11y}<style>{}</style><g></g><g class=\"architecture-edges\">{edges_svg}</g><g class=\"architecture-services\">{services_svg}</g><g class=\"architecture-groups\">{groups_svg}</g></svg>",
        n(bx - pad),
        n(by - pad),
        n(bw + 2.0 * pad),
        n(bh + 2.0 * pad),
        e(css.trim_end())
    ))
}

#[cfg(test)]
mod tests;
