//! Replayed layer orders (`OrderTrace`).
use super::*;

/// A scope's final layer orders (working-vertex indices), to rebuild the
/// same layering with this order (`Layered::replay`) or a changed one.
#[derive(Clone, Debug)]
pub(crate) struct OrderTrace {
    pub layers: IxVec<LayerIx, Vec<VertexIx>>,
    /// The layering before port placement, for the tests to inspect.
    #[cfg(test)]
    pub graph: Option<Box<Layered>>,
    /// The root of the hierarchy whose sweep took these orders, if one did
    /// (`ScopeGeometry::swept_root`; replays keep it).
    pub swept_root: Option<ScopeId>,
}
impl Layered {
    pub fn trace(&self) -> OrderTrace {
        OrderTrace {
            layers: self.layers.clone(),
            #[cfg(test)]
            graph: Some(Box::new(self.clone())),
            swept_root: None,
        }
    }
    /// Take the layer orders of `trace` instead of reducing crossings. False
    /// (and the layers unchanged) when the trace does not hold exactly this
    /// layering's vertices per layer, or breaks a hard precedence, a
    /// cluster's contiguity or the common order of sibling clusters.
    pub fn replay(&mut self, trace: &OrderTrace) -> bool {
        if trace.layers.len() != self.layers.len() {
            return false;
        }
        for (now, then) in self.layers.iter().zip(&trace.layers) {
            let mut a = now.clone();
            let mut b = then.clone();
            a.sort_unstable();
            b.sort_unstable();
            if a != b {
                return false;
            }
        }
        let saved = std::mem::replace(&mut self.layers, trace.layers.clone());
        let pos = self.positions();
        let layer_of = self.layer_index();
        let valid = self.precedence.iter().all(|&(a, b)| layer_of[a] != layer_of[b] || pos[a] < pos[b])
            && (self.clusters.is_empty() || (self.layers.iter().all(|l| self.contiguous(l)) && sibling_orders_agree(self)));
        if !valid {
            self.layers = saved;
        }
        valid
    }
}

pub(super) fn sync(g: &Layered, pos: &mut IxVec<VertexIx, usize>, li: LayerIx) {
    for (i, &v) in g.layers[li].iter().enumerate() {
        pos[v] = i;
    }
}
