//! venn.js `layout.js`: the greedy and constrained-MDS initial layouts, the
//! loss, and the normalisation and scaling of a solution.

use super::circleintersection::{circle_circle_intersection, circle_overlap, distance, intersection_area, pt};
use super::fmin::{Point, bisect, by_fx, conjugate_gradient, nelder_mead, norm2};
use super::{Area, Circle};
use super::{Circles, Pt, SMALL, atan2, cos, key_order, sin};
use anyhow::{Result, bail};
use std::f64::consts::PI;
use zonks_num::math::{max as js_max, min as js_min};

/// `distanceFromIntersectArea(r1, r2, overlap)`.
fn distance_from_intersect_area(r1: f64, r2: f64, overlap: f64) -> Result<f64> {
    if js_min(r1, r2) * js_min(r1, r2) * PI <= overlap + SMALL {
        return Ok((r1 - r2).abs());
    }
    bisect(&|d| circle_overlap(r1, r2, d) - overlap, 0.0, r1 + r2)
}

/// `addMissingAreas(areas)` (not distinct).
fn add_missing_areas(areas: &[Area]) -> Vec<Area> {
    let mut r = areas.to_vec();
    let key = |a: &[String]| a.join(";");
    let mut ids: Vec<String> = vec![];
    let mut pairs = std::collections::HashSet::new();
    for area in &r {
        if area.sets.len() == 1 {
            ids.push(area.sets[0].clone());
        } else if area.sets.len() == 2 {
            pairs.insert(key(&area.sets));
            pairs.insert(key(&[area.sets[1].clone(), area.sets[0].clone()]));
        }
    }
    crate::parse::js_sort(&mut ids);
    for i in 0..ids.len() {
        for j in i + 1..ids.len() {
            if !pairs.contains(&key(&[ids[i].clone(), ids[j].clone()])) {
                r.push(Area {
                    sets: vec![ids[i].clone(), ids[j].clone()],
                    size: 0.0,
                    weight: None,
                });
            }
        }
    }
    r
}

/// `lossFunction(circles, overlaps)`.
fn loss(circles: &Circles, overlaps: &[Area]) -> Result<f64> {
    let mut output = 0.0;
    for area in overlaps {
        if area.sets.len() == 1 {
            continue;
        }
        let overlap = if area.sets.len() == 2 {
            let (l, r) = (circles.lookup(&area.sets[0])?, circles.lookup(&area.sets[1])?);
            circle_overlap(l.radius, r.radius, distance(pt(&l), pt(&r)))
        } else {
            let cs = area.sets.iter().map(|s| circles.lookup(s)).collect::<Result<Vec<_>>>()?;
            intersection_area(&cs).0
        };
        let weight = area.weight.unwrap_or(1.0);
        output += weight * (overlap - area.size) * (overlap - area.size);
    }
    Ok(output)
}

/// `greedyLayout(areas)`.
fn greedy_layout(areas: &[Area]) -> Result<Circles> {
    let mut circles = Circles::default();
    let mut sizes: Vec<(String, f64)> = vec![];
    // `setOverlaps`: `{set, size, weight}` per set.
    let mut overlaps: Vec<(String, Vec<(String, f64, f64)>)> = vec![];
    for area in areas.iter().filter(|a| a.sets.len() == 1) {
        let set = &area.sets[0];
        circles.set(
            set,
            Circle {
                x: 1e10,
                y: 1e10,
                radius: (area.size / PI).sqrt(),
            },
        );
        match sizes.iter_mut().find(|s| s.0 == *set) {
            Some(s) => s.1 = area.size,
            None => sizes.push((set.clone(), area.size)),
        }
        match overlaps.iter_mut().find(|o| o.0 == *set) {
            Some(o) => o.1.clear(),
            None => overlaps.push((set.clone(), vec![])),
        }
    }
    let pairs: Vec<Area> = areas.iter().filter(|a| a.sets.len() == 2).cloned().collect();
    let size_of = |s: &str| -> Result<f64> {
        sizes
            .iter()
            .find(|x| x.0 == s)
            .map(|x| x.1)
            .ok_or_else(|| anyhow::anyhow!("Cannot read properties of undefined (venn set {s:?})"))
    };
    for current in &pairs {
        let mut weight = current.weight.unwrap_or(1.0);
        let (left, right) = (&current.sets[0], &current.sets[1]);
        if current.size + SMALL >= js_min(size_of(left)?, size_of(right)?) {
            weight = 0.0;
        }
        let push = |overlaps: &mut Vec<(String, Vec<(String, f64, f64)>)>, a: &str, b: &str| {
            if let Some(o) = overlaps.iter_mut().find(|o| o.0 == a) {
                o.1.push((b.to_owned(), current.size, weight));
            }
        };
        push(&mut overlaps, left, right);
        push(&mut overlaps, right, left);
    }
    let keys: Vec<String> = overlaps.iter().map(|o| o.0.clone()).collect();
    let mut most: Vec<(String, f64)> = key_order(&keys)
        .into_iter()
        .map(|i| {
            let mut size = 0.0;
            for o in &overlaps[i].1 {
                size += o.1 * o.2;
            }
            (overlaps[i].0.clone(), size)
        })
        .collect();
    most.sort_by(|a, b| by_fx(b.1, a.1));
    let mut positioned: Vec<String> = vec![];
    let first = most.first().map(|m| m.0.clone()).unwrap_or_default();
    if let Some(c) = circles.get_mut(&first) {
        c.x = 0.0;
        c.y = 0.0;
    }
    positioned.push(first);
    for m in most.iter().skip(1) {
        let index = &m.0;
        let mut overlap: Vec<(String, f64, f64)> = overlaps
            .iter()
            .find(|o| o.0 == *index)
            .map(|o| o.1.clone())
            .unwrap_or_default()
            .into_iter()
            // `element.set in positioned`: inherited names count as
            // positioned before they are.
            .filter(|o| positioned.contains(&o.0) || crate::diagrams::venn::inherited(&o.0))
            .collect();
        let set = circles.lookup(index)?;
        overlap.sort_by(|a, b| by_fx(b.1, a.1));
        if overlap.is_empty() {
            bail!("ERROR: missing pairwise overlap information");
        }
        let mut points: Vec<Pt> = vec![];
        for j in 0..overlap.len() {
            let p1 = circles.lookup(&overlap[j].0)?;
            let d1 = distance_from_intersect_area(set.radius, p1.radius, overlap[j].1)?;
            points.push(Pt { x: p1.x + d1, y: p1.y });
            points.push(Pt { x: p1.x - d1, y: p1.y });
            points.push(Pt { x: p1.x, y: p1.y + d1 });
            points.push(Pt { x: p1.x, y: p1.y - d1 });
            for k in j + 1..overlap.len() {
                let p2 = circles.lookup(&overlap[k].0)?;
                let d2 = distance_from_intersect_area(set.radius, p2.radius, overlap[k].1)?;
                points.extend(circle_circle_intersection(
                    &Circle {
                        x: p1.x,
                        y: p1.y,
                        radius: d1,
                    },
                    &Circle {
                        x: p2.x,
                        y: p2.y,
                        radius: d2,
                    },
                ));
            }
        }
        let mut best_loss = 1e50;
        let mut best = points[0];
        for p in &points {
            if let Some(c) = circles.get_mut(index) {
                c.x = p.x;
                c.y = p.y;
            }
            let l = loss(&circles, &pairs)?;
            if l < best_loss {
                best_loss = l;
                best = *p;
            }
        }
        if let Some(c) = circles.get_mut(index) {
            c.x = best.x;
            c.y = best.y;
        }
        positioned.push(index.clone());
    }
    Ok(circles)
}

/// `constrainedMDSLayout(areas, params)` (`restarts` 10, the seeded
/// `Math.random`).
fn constrained_mds_layout(areas: &[Area], max_iterations: usize, random: &mut dyn FnMut() -> f64) -> Result<Circles> {
    let sets: Vec<&Area> = areas.iter().filter(|a| a.sets.len() == 1).collect();
    // `setids[set] = row` (the last row for a repeated set).
    let row = |id: &str| -> Option<usize> { sets.iter().rposition(|s| s.sets[0] == id) };
    let n = sets.len();
    let mut distances = vec![vec![0.0; n]; n];
    let mut constraints = vec![vec![0.0; n]; n];
    for current in areas.iter().filter(|a| a.sets.len() == 2) {
        let (Some(left), Some(right)) = (row(&current.sets[0]), row(&current.sets[1])) else {
            bail!("Cannot read properties of undefined (venn MDS set)");
        };
        let r1 = (sets[left].size / PI).sqrt();
        let r2 = (sets[right].size / PI).sqrt();
        let d = distance_from_intersect_area(r1, r2, current.size)?;
        distances[left][right] = d;
        distances[right][left] = d;
        let mut c = 0.0;
        if current.size + 1e-10 >= js_min(sets[left].size, sets[right].size) {
            c = 1.0;
        } else if current.size <= 1e-10 {
            c = -1.0;
        }
        constraints[left][right] = c;
        constraints[right][left] = c;
    }
    let rows: Vec<f64> = distances.iter().map(|r| norm2(r)).collect();
    let norm = norm2(&rows) / n as f64;
    let distances: Vec<Vec<f64>> = distances.iter().map(|r| r.iter().map(|v| v / norm).collect()).collect();
    let mut obj = |x: &[f64], g: &mut [f64]| -> f64 {
        for v in g.iter_mut() {
            *v = 0.0;
        }
        let mut loss = 0.0;
        for i in 0..n {
            let (xi, yi) = (x[2 * i], x[2 * i + 1]);
            for j in i + 1..n {
                let (xj, yj) = (x[2 * j], x[2 * j + 1]);
                let dij = distances[i][j];
                let constraint = constraints[i][j];
                let squared = (xj - xi) * (xj - xi) + (yj - yi) * (yj - yi);
                let dist = squared.sqrt();
                let delta = squared - dij * dij;
                if (constraint > 0.0 && dist <= dij) || (constraint < 0.0 && dist >= dij) {
                    continue;
                }
                loss += 2.0 * delta * delta;
                g[2 * i] += 4.0 * delta * (xi - xj);
                g[2 * i + 1] += 4.0 * delta * (yi - yj);
                g[2 * j] += 4.0 * delta * (xj - xi);
                g[2 * j + 1] += 4.0 * delta * (yj - yi);
            }
        }
        loss
    };
    let mut best: Option<Point> = None;
    for _ in 0..10 {
        let initial: Vec<f64> = (0..n * 2).map(|_| random()).collect();
        let current = conjugate_gradient(&mut obj, &initial, max_iterations);
        if best.as_ref().is_none_or(|b| current.fx < b.fx) {
            best = Some(current);
        }
    }
    let positions = best.map(|b| b.x).unwrap_or_default();
    let mut circles = Circles::default();
    for (i, set) in sets.iter().enumerate() {
        circles.set(
            &set.sets[0],
            Circle {
                x: positions[2 * i] * norm,
                y: positions[2 * i + 1] * norm,
                radius: (set.size / PI).sqrt(),
            },
        );
    }
    Ok(circles)
}

/// `venn(sets, {maxIterations: 500})`: the optimised circles.
pub(crate) fn venn(sets: &[Area], random: &mut dyn FnMut() -> f64) -> Result<Circles> {
    let max_iterations = 500;
    let areas = add_missing_areas(sets);
    // `bestInitialLayout`.
    let mut circles = greedy_layout(&areas)?;
    if areas.len() >= 8 {
        let constrained = constrained_mds_layout(&areas, max_iterations, random)?;
        let constrained_loss = loss(&constrained, &areas)?;
        let greedy_loss = loss(&circles, &areas)?;
        if constrained_loss + 1e-8 < greedy_loss {
            circles = constrained;
        }
    }
    let ordered = circles.ordered();
    let mut initial = vec![];
    for (_, c) in &ordered {
        initial.push(c.x);
        initial.push(c.y);
    }
    let mut objective = |values: &[f64]| -> Result<f64> {
        let mut current = Circles::default();
        for (i, (id, c)) in ordered.iter().enumerate() {
            current.set(
                id,
                Circle {
                    x: values[2 * i],
                    y: values[2 * i + 1],
                    radius: c.radius,
                },
            );
        }
        loss(&current, &areas)
    };
    let (_, positions) = nelder_mead(&mut objective, &initial, max_iterations, None)?;
    for (i, (id, _)) in ordered.iter().enumerate() {
        if let Some(c) = circles.get_mut(id) {
            c.x = positions[2 * i];
            c.y = positions[2 * i + 1];
        }
    }
    Ok(circles)
}

#[derive(Clone, Copy)]
struct Bounds {
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
}

fn bounding_box(circles: &[(String, Circle)]) -> Bounds {
    let mut b = Bounds {
        x_min: f64::INFINITY,
        x_max: f64::NEG_INFINITY,
        y_min: f64::INFINITY,
        y_max: f64::NEG_INFINITY,
    };
    for (_, c) in circles {
        b.x_max = js_max(b.x_max, c.x + c.radius);
        b.x_min = js_min(b.x_min, c.x - c.radius);
    }
    for (_, c) in circles {
        b.y_max = js_max(b.y_max, c.y + c.radius);
        b.y_min = js_min(b.y_min, c.y - c.radius);
    }
    b
}

/// `orientateCircles(circles, orientation)` (no `orientationOrder`).
fn orientate(circles: &mut [(String, Circle)], orientation: f64) {
    circles.sort_by(|a, b| by_fx(b.1.radius, a.1.radius));
    if let Some(first) = circles.first().map(|c| c.1) {
        for c in circles.iter_mut() {
            c.1.x -= first.x;
            c.1.y -= first.y;
        }
    }
    if circles.len() == 2 {
        let d = distance(pt(&circles[0].1), pt(&circles[1].1));
        if d < (circles[1].1.radius - circles[0].1.radius).abs() {
            circles[1].1.x = circles[0].1.x + circles[0].1.radius - circles[1].1.radius - 1e-10;
            circles[1].1.y = circles[0].1.y;
        }
    }
    if circles.len() > 1 {
        let rotation = atan2(circles[1].1.x, circles[1].1.y) - orientation;
        let (c, s) = (cos(rotation), sin(rotation));
        for circle in circles.iter_mut() {
            let (x, y) = (circle.1.x, circle.1.y);
            circle.1.x = c * x - s * y;
            circle.1.y = s * x + c * y;
        }
    }
    if circles.len() > 2 {
        let mut angle = atan2(circles[2].1.x, circles[2].1.y) - orientation;
        while angle < 0.0 {
            angle += 2.0 * PI;
        }
        while angle > 2.0 * PI {
            angle -= 2.0 * PI;
        }
        if angle > PI {
            let slope = circles[1].1.y / (1e-10 + circles[1].1.x);
            for circle in circles.iter_mut() {
                let d = (circle.1.x + slope * circle.1.y) / (1.0 + slope * slope);
                circle.1.x = 2.0 * d - circle.1.x;
                circle.1.y = 2.0 * d * slope - circle.1.y;
            }
        }
    }
}

/// `disjointCluster(circles)`.
fn disjoint_clusters(circles: &[(String, Circle)]) -> Vec<Vec<(String, Circle)>> {
    let mut parent: Vec<usize> = (0..circles.len()).collect();
    fn find(parent: &mut [usize], i: usize) -> usize {
        if parent[i] != i {
            let root = find(parent, parent[i]);
            parent[i] = root;
        }
        parent[i]
    }
    for i in 0..circles.len() {
        for j in i + 1..circles.len() {
            let max = circles[i].1.radius + circles[j].1.radius;
            if distance(pt(&circles[i].1), pt(&circles[j].1)) + 1e-10 < max {
                let x = find(&mut parent, j);
                let y = find(&mut parent, i);
                parent[x] = y;
            }
        }
    }
    let mut clusters: Vec<(usize, Vec<(String, Circle)>)> = vec![];
    for i in 0..circles.len() {
        let root = find(&mut parent, i);
        // `find(circle).parent.setid`: the root's own parent (itself).
        let key = parent[root];
        match clusters.iter_mut().find(|c| circles[c.0].0 == circles[key].0) {
            Some(c) => c.1.push(circles[i].clone()),
            None => clusters.push((key, vec![circles[i].clone()])),
        }
    }
    clusters.into_iter().map(|c| c.1).collect()
}

/// `normalizeSolution(solution, Math.PI / 2)`.
pub(crate) fn normalize(solution: &Circles) -> Result<Circles> {
    let circles = solution.ordered();
    let orientation = PI / 2.0;
    let mut clusters: Vec<(Vec<(String, Circle)>, f64, Bounds)> = disjoint_clusters(&circles)
        .into_iter()
        .map(|mut cluster| {
            orientate(&mut cluster, orientation);
            let b = bounding_box(&cluster);
            let size = (b.x_max - b.x_min) * (b.y_max - b.y_min);
            (cluster, size, b)
        })
        .collect();
    clusters.sort_by(|a, b| by_fx(b.1, a.1));
    // `circles = clusters[0]; circles.bounds`: no circles throw.
    let Some(first) = clusters.first() else {
        anyhow::bail!("Cannot read properties of undefined (reading 'bounds')");
    };
    let mut out = first.0.clone();
    let mut bounds = first.2;
    let spacing = (bounds.x_max - bounds.x_min) / 50.0;
    let add = |out: &mut Vec<(String, Circle)>, bounds: Bounds, cluster: Option<&(Vec<(String, Circle)>, f64, Bounds)>, right: bool, bottom: bool| {
        let Some((cluster, _, b)) = cluster else {
            return;
        };
        let x_offset = if right {
            bounds.x_max - b.x_min + spacing
        } else {
            let mut o = bounds.x_max - b.x_max;
            let centring = (b.x_max - b.x_min) / 2.0 - (bounds.x_max - bounds.x_min) / 2.0;
            if centring < 0.0 {
                o += centring;
            }
            o
        };
        let y_offset = if bottom {
            bounds.y_max - b.y_min + spacing
        } else {
            let mut o = bounds.y_max - b.y_max;
            let centring = (b.y_max - b.y_min) / 2.0 - (bounds.y_max - bounds.y_min) / 2.0;
            if centring < 0.0 {
                o += centring;
            }
            o
        };
        for (id, c) in cluster {
            out.push((
                id.clone(),
                Circle {
                    x: c.x + x_offset,
                    y: c.y + y_offset,
                    radius: c.radius,
                },
            ));
        }
    };
    let mut index = 1;
    while index < clusters.len() {
        add(&mut out, bounds, clusters.get(index), true, false);
        add(&mut out, bounds, clusters.get(index + 1), false, true);
        add(&mut out, bounds, clusters.get(index + 2), true, true);
        index += 3;
        bounds = bounding_box(&out);
    }
    let mut r = Circles::default();
    for (id, c) in out {
        r.set(&id, c);
    }
    Ok(r)
}

/// `scaleSolution(solution, width, height, padding)`.
pub(crate) fn scale(solution: &Circles, width: f64, height: f64, padding: f64) -> Circles {
    let circles = solution.ordered();
    let (width, height) = (width - 2.0 * padding, height - 2.0 * padding);
    let b = bounding_box(&circles);
    if b.x_max == b.x_min || b.y_max == b.y_min {
        return solution.clone();
    }
    let x_scaling = width / (b.x_max - b.x_min);
    let y_scaling = height / (b.y_max - b.y_min);
    let scaling = js_min(y_scaling, x_scaling);
    let x_offset = (width - (b.x_max - b.x_min) * scaling) / 2.0;
    let y_offset = (height - (b.y_max - b.y_min) * scaling) / 2.0;
    let mut r = Circles::default();
    for (id, c) in circles {
        r.set(
            &id,
            Circle {
                radius: scaling * c.radius,
                x: padding + x_offset + (c.x - b.x_min) * scaling,
                y: padding + y_offset + (c.y - b.y_min) * scaling,
            },
        );
    }
    r
}
