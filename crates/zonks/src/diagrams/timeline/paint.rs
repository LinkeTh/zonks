//! The timeline's paint (Mermaid 13's SVG, jdi #697): each rule of
//! `diagrams/timeline/styles.js` and the shared `styles.ts` rules that
//! reach a timeline element, as the attributes its painter writes
//! ([`crate::theme::stylesheet::families::timeline`] holds the values).
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::{EdgeEnd, MarkerSpec, Orient, Paint, arrowhead};
use crate::theme::stylesheet::families::timeline::{Section, Theme};

/// The colour section `n` (`section-{n}`), when a rule names it (slots
/// `-1 ..= slots - 2`).
fn section(t: &Theme, n: i64) -> Option<&Section> {
    usize::try_from(n + 1).ok().and_then(|i| t.sections.get(i))
}

/// `.section-${n} rect,.section-${n} path,.section-${n} circle{fill:${scale}}`
/// (`genSections`), or `{fill;stroke;stroke-width:${strokeWidth};filter:${shadow}}`
/// (`genReduxSections`), then the gradient's
/// `.section-${n}[data-look] rect,… {fill:${mainBkg};stroke:url(#…-gradient);stroke-width:2}`.
pub(super) fn shape(t: &Theme, n: i64) -> Paint {
    let Some(s) = section(t, n) else { return Paint::default() };
    let mut paint = if t.redux {
        Paint::checked::<&str>(&[
            ("fill", &s.fill),
            ("stroke", &s.stroke),
            ("stroke-width", &t.stroke_width),
            ("filter", &t.shadow),
        ])
    } else {
        Paint::checked::<&str>(&[("fill", &s.fill)])
    };
    if let Some((bkg, url)) = &t.gradient {
        paint = paint.over(&Paint::checked::<&str>(&[("fill", bkg), ("stroke", url), ("stroke-width", "2")]));
    }
    paint
}

/// `.section-${n} line{stroke:${inv};stroke-width:3}`, then the gradient's
/// `.section-${n}[data-look] line{stroke:url(#…-gradient);stroke-width:2}`.
pub(super) fn line(t: &Theme, n: i64) -> Paint {
    let Some(s) = section(t, n) else { return Paint::default() };
    let paint = Paint::checked::<&str>(&[("stroke", &s.inv), ("stroke-width", "3")]);
    match &t.gradient {
        Some((_, url)) => paint.over(&Paint::checked::<&str>(&[("stroke", url), ("stroke-width", "2")])),
        None => paint,
    }
}

/// `.section-${n} text{fill:${label}}`, or the redux
/// `{fill:${nodeBorder};font-weight:${fontWeight}}`.
pub(super) fn text(t: &Theme, n: i64) -> Paint {
    let Some(s) = section(t, n) else { return Paint::default() };
    if t.redux {
        Paint::checked::<&str>(&[("fill", &s.label), ("font-weight", &t.font_weight)])
    } else {
        Paint::checked::<&str>(&[("fill", &s.label)])
    }
}

/// `.lineWrapper line{stroke:${label}}` (the last slot's rule wins), or the
/// redux `{stroke:${nodeBorder};stroke-width:${strokeWidth}}`.
pub(super) fn wrapper_line(t: &Theme) -> Paint {
    let Some(last) = t.sections.last() else { return Paint::default() };
    if t.redux {
        Paint::checked::<&str>(&[("stroke", &t.node_border), ("stroke-width", &t.stroke_width)])
    } else {
        Paint::checked::<&str>(&[("stroke", &last.label)])
    }
}

/// `.eventWrapper{filter:brightness(120%)}`.
pub(super) fn event_wrapper() -> Paint {
    Paint::checked::<&str>(&[("filter", "brightness(120%)")])
}

/// The paint the rules give an element of section `n`'s node text (its
/// `<text>`, or an inline label's elements) by its tag; `None`: none
/// reaches it. Its own `style` goes over it
/// ([`crate::output::paint::inline_styles`]).
pub(super) fn section_element(dom: &Dom, node: NodeId, t: &Theme, n: i64) -> Option<Paint> {
    match dom.tag(node) {
        Some("rect" | "path" | "circle") => Some(shape(t, n)),
        Some("line") => Some(line(t, n)),
        Some("text") => Some(text(t, n)),
        Some("svg") => Some(t.shared.svg.clone()),
        _ => None,
    }
}

/// The arrowhead `initGraphics` defines (`refX` 5, `refY` 2, 6 × 4, in
/// stroke widths, `orient="auto"`), drawn at the end of `line`.
pub(super) fn arrowhead_at_end(dom: &mut Dom, line: NodeId) {
    const SPEC: MarkerSpec = MarkerSpec {
        view_box: None,
        reference: (5.0, 2.0),
        size: (6.0, 4.0),
        stroke_units: true,
        orient: Orient::Auto,
        aspect: None,
        bounds: Some((0.0, 0.0, 6.0, 4.0)),
    };
    let number = |name: &str| {
        dom.get_attr(line, name)
            .map(|v| v.trim().strip_suffix("px").unwrap_or(v.trim()).trim().parse::<f64>().unwrap_or(f64::NAN))
    };
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (number("x1"), number("y1"), number("x2"), number("y2")) else {
        return;
    };
    let width = number("stroke-width").unwrap_or(1.0);
    if !width.is_finite() {
        return;
    }
    let end = EdgeEnd {
        x: x2,
        y: y2,
        angle: zonks_num::math::atan2(y2 - y1, x2 - x1).to_degrees(),
        start: false,
    };
    let content = arrowhead(dom, line, "marker", &SPEC, end, width);
    let path = dom.append(content, "path");
    dom.attr(path, "d", "M 0,0 V 4 L6,2 Z");
}
