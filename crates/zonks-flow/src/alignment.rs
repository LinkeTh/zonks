//! Local attachment alignment before routing; no completed route is nudged.
use crate::{geometry::*, labels::LabelReservation, route::Dock};

/// Project preferred ordered port coordinates onto the separation constraints.
/// Subtracting i*gap reduces this to bounded isotonic least squares.
pub(crate) fn ports(preferred: &[f64], low: f64, high: f64, gap: f64) -> Option<Vec<f64>> {
    let upper = high - preferred.len().saturating_sub(1) as f64 * gap;
    if upper < low {
        return None;
    }
    let mut blocks: Vec<(f64, usize)> = Vec::new();
    for (i, &value) in preferred.iter().enumerate() {
        blocks.push((value - i as f64 * gap, 1));
        while blocks.len() > 1 {
            let (a, b) = (blocks[blocks.len() - 2], blocks[blocks.len() - 1]);
            if a.0 / a.1 as f64 <= b.0 / b.1 as f64 {
                break;
            }
            blocks.pop();
            blocks.pop();
            blocks.push((a.0 + b.0, a.1 + b.1));
        }
    }
    let mut result = Vec::new();
    for (sum, count) in blocks {
        let value = (sum / count as f64).clamp(low, upper);
        for _ in 0..count {
            result.push(value + result.len() as f64 * gap);
        }
    }
    Some(result)
}

/// Length and bend lower bound including endpoint and label-carrier directions.
/// Looking only at distances to node centers hides the two extra elbows a
/// misaligned carrier adds to an otherwise straight connector.
pub(crate) fn label_cost(label: &LabelReservation, a: Dock, b: Dock, clearance: f64) -> f64 {
    let mut best = f64::INFINITY;
    for first in [Point::new(label.carrier_start.x, a.stub.y), Point::new(a.stub.x, label.carrier_start.y)] {
        for last in [Point::new(b.stub.x, label.carrier_end.y), Point::new(label.carrier_end.x, b.stub.y)] {
            let mut path = vec![a.point, a.stub, first, label.carrier_start, label.carrier_end, last, b.stub, b.point];
            simplify(&mut path);
            let length = path.windows(2).map(|p| p[0].distance(p[1])).sum::<f64>();
            best = best.min(length + path.len().saturating_sub(2) as f64 * clearance * 3.0);
        }
    }
    best
}

#[cfg(test)]
mod tests;
