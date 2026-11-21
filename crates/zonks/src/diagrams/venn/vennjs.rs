//! A port of `@upsetjs/venn.js` 2.0.0 (`build/venn.esm.js`): circle
//! intersection areas, the greedy and constrained-MDS initial layouts, the
//! Nelder–Mead and conjugate-gradient optimizers, normalisation, scaling,
//! label centres and arc paths. JavaScript objects keyed by set ids keep
//! their key order ([`key_order`]: array-index keys first, ascending).
// The index loops mirror venn.js's (and their floating point order).
#![expect(clippy::needless_range_loop, clippy::type_complexity)]
use anyhow::{Result, bail};

mod circleintersection;
mod diagram;
mod fmin;
mod layout;

use diagram::text_centres;
pub(crate) use diagram::{area_circles, area_path};
use layout::{normalize, scale, venn};

const SMALL: f64 = 1e-10;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Circle {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) radius: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pt {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Area {
    pub(crate) sets: Vec<String>,
    pub(crate) size: f64,
    pub(crate) weight: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Arc {
    pub(crate) circle: Circle,
    pub(crate) width: f64,
    pub(crate) p1: Pt,
    pub(crate) p2: Pt,
    pub(crate) large: bool,
    pub(crate) sweep: bool,
}

fn atan2(y: f64, x: f64) -> f64 {
    zonks_num::math::atan2(y, x)
}

fn acos(v: f64) -> f64 {
    zonks_num::math::acos(v)
}

fn sin(v: f64) -> f64 {
    zonks_num::math::sin(v)
}

fn cos(v: f64) -> f64 {
    zonks_num::math::cos(v)
}

/// The order of a JavaScript object's string keys: canonical array indices
/// ascending, then the others in insertion order.
pub(crate) fn key_order(keys: &[String]) -> Vec<usize> {
    let index = |k: &str| -> Option<u64> {
        let canonical = k == "0" || (!k.starts_with('0') && !k.is_empty());
        if !canonical || !k.bytes().all(|b| b.is_ascii_digit()) || k.len() > 10 {
            return None;
        }
        k.parse::<u64>().ok().filter(|&v| v < 4_294_967_295)
    };
    let mut ints: Vec<(u64, usize)> = vec![];
    let mut rest = vec![];
    for (i, k) in keys.iter().enumerate() {
        match index(k) {
            Some(v) => ints.push((v, i)),
            None => rest.push(i),
        }
    }
    ints.sort();
    ints.into_iter().map(|(_, i)| i).chain(rest).collect()
}

/// A JavaScript object of circles keyed by set id.
#[derive(Clone, Debug, Default)]
pub(crate) struct Circles {
    entries: Vec<(String, Circle)>,
}

impl Circles {
    pub(crate) fn get(&self, id: &str) -> Option<&Circle> {
        self.entries.iter().find(|e| e.0 == id).map(|e| &e.1)
    }
    fn get_mut(&mut self, id: &str) -> Option<&mut Circle> {
        self.entries.iter_mut().find(|e| e.0 == id).map(|e| &mut e.1)
    }
    pub(crate) fn set(&mut self, id: &str, c: Circle) {
        match self.get_mut(id) {
            Some(e) => *e = c,
            None => self.entries.push((id.to_owned(), c)),
        }
    }
    /// `Object.keys(…)` with the circles.
    pub(crate) fn ordered(&self) -> Vec<(String, Circle)> {
        let keys: Vec<String> = self.entries.iter().map(|e| e.0.clone()).collect();
        key_order(&keys).into_iter().map(|i| self.entries[i].clone()).collect()
    }
    fn lookup(&self, id: &str) -> Result<Circle> {
        match self.get(id) {
            Some(c) => Ok(*c),
            None => bail!("Cannot read properties of undefined (venn set {id:?})"),
        }
    }
}

/// Positions under `width × height` with `padding`, and the text centres.
pub(crate) fn solve(data: &[Area], width: f64, height: f64, padding: f64, random: &mut dyn FnMut() -> f64) -> Result<(Circles, Vec<(String, Pt)>)> {
    let solution = venn(data, random)?;
    let solution = normalize(&solution)?;
    let circles = scale(&solution, width, height, padding);
    let centres = text_centres(&circles, data)?;
    Ok((circles, centres))
}

#[cfg(test)]
mod tests;
