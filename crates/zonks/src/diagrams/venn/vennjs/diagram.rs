//! venn.js `diagram.js`: label centres and the area paths.

use super::circleintersection::{distance, intersection_area, pt};
use super::fmin::nelder_mead;
use super::{Area, Circle};
use super::{Circles, Pt};
use anyhow::{Result, bail};

/// `circleMargin(current, interior, exterior)`.
fn circle_margin(current: Pt, interior: &[Circle], exterior: &[Circle]) -> f64 {
    let mut margin = interior[0].radius - distance(pt(&interior[0]), current);
    for c in &interior[1..] {
        let m = c.radius - distance(pt(c), current);
        if m <= margin {
            margin = m;
        }
    }
    for c in exterior {
        let m = distance(pt(c), current) - c.radius;
        if m <= margin {
            margin = m;
        }
    }
    margin
}

/// `computeTextCentre(interior, exterior)`: `None` for `disjoint`.
fn text_centre(interior: &[Circle], exterior: &[Circle]) -> Result<(Pt, bool)> {
    let mut points = vec![];
    for c in interior {
        points.push(Pt { x: c.x, y: c.y });
        points.push(Pt {
            x: c.x + c.radius / 2.0,
            y: c.y,
        });
        points.push(Pt {
            x: c.x - c.radius / 2.0,
            y: c.y,
        });
        points.push(Pt {
            x: c.x,
            y: c.y + c.radius / 2.0,
        });
        points.push(Pt {
            x: c.x,
            y: c.y - c.radius / 2.0,
        });
    }
    let mut initial = points[0];
    let mut margin = circle_margin(points[0], interior, exterior);
    for p in &points[1..] {
        let m = circle_margin(*p, interior, exterior);
        if m >= margin {
            initial = *p;
            margin = m;
        }
    }
    let mut f = |p: &[f64]| -> Result<f64> {
        // `-1 * circleMargin(…)`.
        Ok(-circle_margin(Pt { x: p[0], y: p[1] }, interior, exterior))
    };
    let (_, solution) = nelder_mead(&mut f, &[initial.x, initial.y], 500, Some(1e-10))?;
    let ret = Pt {
        x: solution[0],
        y: solution[1],
    };
    let valid = interior.iter().all(|i| distance(ret, pt(i)) <= i.radius) && exterior.iter().all(|e| distance(ret, pt(e)) >= e.radius);
    if valid {
        return Ok((ret, false));
    }
    if interior.len() == 1 {
        return Ok((pt(&interior[0]), false));
    }
    let (_, arcs) = intersection_area(interior);
    if arcs.is_empty() {
        return Ok((Pt { x: 0.0, y: -1000.0 }, true));
    }
    if arcs.len() == 1 {
        return Ok((pt(&arcs[0].circle), false));
    }
    if !exterior.is_empty() {
        return text_centre(interior, &[]);
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for a in &arcs {
        cx += a.p1.x;
        cy += a.p1.y;
    }
    Ok((
        Pt {
            x: cx / arcs.len() as f64,
            y: cy / arcs.len() as f64,
        },
        false,
    ))
}

/// `computeTextCentres(circles, areas)`: keyed by `String(area.sets)`.
pub(crate) fn text_centres(circles: &Circles, areas: &[Area]) -> Result<Vec<(String, Pt)>> {
    let ordered = circles.ordered();
    // `getOverlappingCircles`.
    let mut overlapped: Vec<(String, Vec<String>)> = ordered.iter().map(|c| (c.0.clone(), vec![])).collect();
    for i in 0..ordered.len() {
        for j in i + 1..ordered.len() {
            let (a, b) = (&ordered[i], &ordered[j]);
            let d = distance(pt(&a.1), pt(&b.1));
            if d + b.1.radius <= a.1.radius + 1e-10 {
                overlapped[j].1.push(a.0.clone());
            } else if d + a.1.radius <= b.1.radius + 1e-10 {
                overlapped[i].1.push(b.0.clone());
            }
        }
    }
    let mut out: Vec<(String, Pt)> = vec![];
    for area in areas {
        let mut exclude: Vec<String> = vec![];
        for s in &area.sets {
            match overlapped.iter().find(|o| o.0 == *s) {
                Some(o) => exclude.extend(o.1.iter().cloned()),
                None => bail!("Cannot read properties of undefined (reading 'length')"),
            }
        }
        let mut interior = vec![];
        let mut exterior = vec![];
        for (id, c) in &ordered {
            // `setid in areaids`: a circle named like an `Object.prototype`
            // member is inside every area.
            if area.sets.contains(id) || crate::diagrams::venn::inherited(id) {
                interior.push(*c);
            } else if !exclude.contains(id) {
                exterior.push(*c);
            }
        }
        let (centre, _) = text_centre(&interior, &exterior)?;
        let key = area.sets.join(",");
        match out.iter_mut().find(|o| o.0 == key) {
            Some(o) => o.1 = centre,
            None => out.push((key, centre)),
        }
    }
    Ok(out)
}

/// `intersectionAreaPath(circles)` (no rounding): `arcsToPath`.
pub(crate) fn area_path(circles: &[Circle]) -> String {
    use crate::output::dom::num;
    if circles.is_empty() {
        return "M 0 0".into();
    }
    let (_, arcs) = intersection_area(circles);
    if arcs.is_empty() {
        return "M 0 0".into();
    }
    if arcs.len() == 1 {
        // `circlePath(x, y, r)`.
        let c = arcs[0].circle;
        return [
            format!("\nM {} {}", num(c.x), num(c.y)),
            format!("\nm {} 0", num(-c.radius)),
            format!("\na {} {} 0 1 0 {} 0", num(c.radius), num(c.radius), num(c.radius * 2.0)),
            format!("\na {} {} 0 1 0 {} 0", num(c.radius), num(c.radius), num(-c.radius * 2.0)),
        ]
        .join(" ");
    }
    let mut parts = vec![format!("\nM {} {}", num(arcs[0].p2.x), num(arcs[0].p2.y))];
    for a in &arcs {
        let r = a.circle.radius;
        parts.push(format!(
            "\nA {} {} 0 {} {} {} {}",
            num(r),
            num(r),
            u8::from(a.large),
            u8::from(a.sweep),
            num(a.p1.x),
            num(a.p1.y)
        ));
    }
    parts.join(" ")
}

/// The circles of `area` (`circleLookup` / `sets.map(set => circles[set])`).
pub(crate) fn area_circles(circles: &Circles, area: &Area) -> Result<Vec<Circle>> {
    area.sets.iter().map(|s| circles.lookup(s)).collect()
}
