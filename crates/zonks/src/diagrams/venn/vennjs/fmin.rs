//! venn.js's `fmin` (`bisect`, `nelderMead`, `conjugateGradient` with its
//! Wolfe line search and the BLAS helpers).

use anyhow::{Result, bail};
use zonks_num::math::max as js_max;

/// `bisect(f, a, b)` with the default parameters.
pub(super) fn bisect(f: &dyn Fn(f64) -> f64, mut a: f64, b: f64) -> Result<f64> {
    let (fa, fb) = (f(a), f(b));
    let mut delta = b - a;
    if fa * fb > 0.0 {
        bail!("Initial bisect points must have opposite signs");
    }
    if fa == 0.0 {
        return Ok(a);
    }
    if fb == 0.0 {
        return Ok(b);
    }
    for _ in 0..100 {
        delta /= 2.0;
        let mid = a + delta;
        let fmid = f(mid);
        if fmid * fa >= 0.0 {
            a = mid;
        }
        if delta.abs() < 1e-10 || fmid == 0.0 {
            return Ok(mid);
        }
    }
    Ok(a + delta)
}

fn weighted_sum(ret: &mut [f64], w1: f64, v1: &[f64], w2: f64, v2: &[f64]) {
    for j in 0..ret.len() {
        ret[j] = w1 * v1[j] + w2 * v2[j];
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut r = 0.0;
    for i in 0..a.len() {
        r += a[i] * b[i];
    }
    r
}

pub(super) fn norm2(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// `fx` order (`a.fx - b.fx`; NaN last).
pub(super) fn by_fx(a: f64, b: f64) -> std::cmp::Ordering {
    zonks_num::order::num(a, b)
}

/// `nelderMead(f, x0, {maxIterations, minErrorDelta})`: the best point.
pub(super) fn nelder_mead(
    f: &mut dyn FnMut(&[f64]) -> Result<f64>,
    x0: &[f64],
    max_iterations: usize,
    min_error_delta: Option<f64>,
) -> Result<(f64, Vec<f64>)> {
    let min_error = min_error_delta.unwrap_or(1e-6);
    // `parameters.minErrorDelta || 1e-5` (upstream reads minErrorDelta).
    let min_tolerance = min_error_delta.unwrap_or(1e-5);
    let (rho, chi, psi, sigma) = (1.0, 2.0, -0.5, 0.5);
    let n = x0.len();
    let mut simplex: Vec<(Vec<f64>, f64)> = Vec::with_capacity(n + 1);
    let fx0 = f(x0)?;
    simplex.push((x0.to_vec(), fx0));
    for i in 0..n {
        let mut p = x0.to_vec();
        p[i] = if p[i] != 0.0 && !p[i].is_nan() { p[i] * 1.05 } else { 0.001 };
        let fx = f(&p)?;
        simplex.push((p, fx));
    }
    let mut centroid = x0.to_vec();
    let mut reflected = x0.to_vec();
    let mut contracted = x0.to_vec();
    let mut expanded = x0.to_vec();
    for _ in 0..max_iterations {
        simplex.sort_by(|a, b| by_fx(a.1, b.1));
        let mut max_diff = 0.0_f64;
        for i in 0..n {
            max_diff = js_max(max_diff, (simplex[0].0[i] - simplex[1].0[i]).abs());
        }
        if (simplex[0].1 - simplex[n].1).abs() < min_error && max_diff < min_tolerance {
            break;
        }
        for i in 0..n {
            centroid[i] = 0.0;
            for j in 0..n {
                centroid[i] += simplex[j].0[i];
            }
            centroid[i] /= n as f64;
        }
        let worst = simplex[n].clone();
        weighted_sum(&mut reflected, 1.0 + rho, &centroid, -rho, &worst.0);
        let reflected_fx = f(&reflected)?;
        if reflected_fx < simplex[0].1 {
            weighted_sum(&mut expanded, 1.0 + chi, &centroid, -chi, &worst.0);
            let expanded_fx = f(&expanded)?;
            simplex[n] = if expanded_fx < reflected_fx {
                (expanded.clone(), expanded_fx)
            } else {
                (reflected.clone(), reflected_fx)
            };
        } else if reflected_fx >= simplex[n - 1].1 {
            let mut reduce = false;
            if reflected_fx > worst.1 {
                weighted_sum(&mut contracted, 1.0 + psi, &centroid, -psi, &worst.0);
                let fx = f(&contracted)?;
                if fx < worst.1 {
                    simplex[n] = (contracted.clone(), fx);
                } else {
                    reduce = true;
                }
            } else {
                weighted_sum(&mut contracted, 1.0 - psi * rho, &centroid, psi * rho, &worst.0);
                let fx = f(&contracted)?;
                if fx < reflected_fx {
                    simplex[n] = (contracted.clone(), fx);
                } else {
                    reduce = true;
                }
            }
            if reduce {
                let best = simplex[0].0.clone();
                for i in 1..simplex.len() {
                    let current = simplex[i].0.clone();
                    weighted_sum(&mut simplex[i].0, 1.0 - sigma, &best, sigma, &current);
                    simplex[i].1 = f(&simplex[i].0)?;
                }
            }
        } else {
            simplex[n] = (reflected.clone(), reflected_fx);
        }
    }
    simplex.sort_by(|a, b| by_fx(a.1, b.1));
    let (x, fx) = simplex.swap_remove(0);
    Ok((fx, x))
}

/// The objective of the conjugate gradient: loss, writing the gradient.
type Gradient<'a> = dyn FnMut(&[f64], &mut [f64]) -> f64 + 'a;

pub(super) struct Point {
    pub(super) x: Vec<f64>,
    pub(super) fx: f64,
    fxprime: Vec<f64>,
}

/// One line-search step: `next.x = current.x + a pk`, its loss and slope.
fn line_step(f: &mut Gradient, pk: &[f64], current: &Point, next: &mut Point, a: f64) -> (f64, f64) {
    let mut x = vec![0.0; next.x.len()];
    weighted_sum(&mut x, 1.0, &current.x, a, pk);
    next.x = x;
    let mut g = vec![0.0; next.fxprime.len()];
    let phi = f(&next.x, &mut g);
    next.fxprime = g;
    next.fx = phi;
    (phi, dot(&next.fxprime, pk))
}

/// `wolfeLineSearch(f, pk, current, next, a)`.
fn wolfe_line_search(f: &mut Gradient, pk: &[f64], current: &Point, next: &mut Point, a: f64) -> f64 {
    let phi0 = current.fx;
    let phi_prime0 = dot(&current.fxprime, pk);
    let mut phi_old = phi0;
    let mut a0 = 0.0;
    let mut a = if a != 0.0 && !a.is_nan() { a } else { 1.0 };
    let (c1, c2) = (1e-6, 0.1);
    #[expect(clippy::too_many_arguments)]
    fn zoom(
        f: &mut Gradient,
        pk: &[f64],
        current: &Point,
        next: &mut Point,
        (phi0, phi_prime0, c1, c2): (f64, f64, f64, f64),
        mut a_lo: f64,
        mut a_high: f64,
        mut phi_lo: f64,
    ) -> f64 {
        for _ in 0..16 {
            let a = (a_lo + a_high) / 2.0;
            let (phi, phi_prime) = line_step(f, pk, current, next, a);
            if phi > phi0 + c1 * a * phi_prime0 || phi >= phi_lo {
                a_high = a;
            } else {
                if phi_prime.abs() <= -c2 * phi_prime0 {
                    return a;
                }
                if phi_prime * (a_high - a_lo) >= 0.0 {
                    a_high = a_lo;
                }
                a_lo = a;
                phi_lo = phi;
            }
        }
        0.0
    }
    let k = (phi0, phi_prime0, c1, c2);
    for iteration in 0..10 {
        let (phi, phi_prime) = line_step(f, pk, current, next, a);
        if phi > phi0 + c1 * a * phi_prime0 || (iteration > 0 && phi >= phi_old) {
            return zoom(f, pk, current, next, k, a0, a, phi_old);
        }
        if phi_prime.abs() <= -c2 * phi_prime0 {
            return a;
        }
        if phi_prime >= 0.0 {
            return zoom(f, pk, current, next, k, a, a0, phi);
        }
        phi_old = phi;
        a0 = a;
        a *= 2.0;
    }
    a
}

/// `conjugateGradient(f, initial, {maxIterations})`: the final point.
pub(super) fn conjugate_gradient(f: &mut Gradient, initial: &[f64], max_iterations: usize) -> Point {
    let n = initial.len();
    let mut current = Point {
        x: initial.to_vec(),
        fx: 0.0,
        fxprime: initial.to_vec(),
    };
    let mut next = Point {
        x: initial.to_vec(),
        fx: 0.0,
        fxprime: initial.to_vec(),
    };
    let mut yk = initial.to_vec();
    let mut a = 1.0;
    let mut g = vec![0.0; n];
    current.fx = f(&current.x, &mut g);
    current.fxprime = g;
    let mut pk: Vec<f64> = current.fxprime.iter().map(|v| v * -1.0).collect();
    for _ in 0..max_iterations {
        a = wolfe_line_search(f, &pk, &current, &mut next, a);
        if a == 0.0 || a.is_nan() {
            pk = current.fxprime.iter().map(|v| v * -1.0).collect();
        } else {
            weighted_sum(&mut yk, 1.0, &next.fxprime, -1.0, &current.fxprime);
            let delta_k = dot(&current.fxprime, &current.fxprime);
            let beta_k = js_max(0.0, dot(&yk, &next.fxprime) / delta_k);
            let previous = pk.clone();
            weighted_sum(&mut pk, beta_k, &previous, -1.0, &next.fxprime);
            std::mem::swap(&mut current, &mut next);
        }
        if norm2(&current.fxprime) <= 1e-5 {
            break;
        }
    }
    current
}
