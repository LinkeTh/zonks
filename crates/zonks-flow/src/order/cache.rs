//! Memoized window counts and layer terms of a sweep (`ScoreCache`).
use super::*;

/// Memoized window crossings and layer terms of a sweep. A window depends
/// only on the layers whose `affected` range holds it, so a changed layer
/// forgets exactly those windows and its own term.
pub(super) struct ScoreCache {
    /// Each window's crossings.
    pub(super) windows: Vec<Option<usize>>,
    pub(super) layers: IxVec<LayerIx, Option<f64>>,
}
impl ScoreCache {
    pub(super) fn new(scorer: &Scorer, g: &Layered) -> Self {
        Self {
            windows: vec![None; scorer.windows()],
            layers: IxVec::filled(g.layers.len(), None),
        }
    }
    pub(super) fn invalidate(&mut self, scorer: &Scorer, li: LayerIx) {
        self.layers[li] = None;
        for w in scorer.affected[li].clone() {
            self.windows[w] = None;
        }
    }
    pub(super) fn window(&mut self, scorer: &Scorer, pos: &IxVec<VertexIx, usize>, w: usize) -> usize {
        *self.windows[w].get_or_insert_with(|| scorer.window(pos, w))
    }
    pub(super) fn layer(&mut self, scorer: &Scorer, g: &Layered, pos: &IxVec<VertexIx, usize>, li: LayerIx) -> f64 {
        *self.layers[li].get_or_insert_with(|| scorer.layer(g, pos, li))
    }
    /// `Scorer::total` from the cache.
    pub(super) fn total(&mut self, scorer: &Scorer, g: &Layered, pos: &IxVec<VertexIx, usize>) -> f64 {
        let crossings: usize = (0..scorer.windows()).map(|w| self.window(scorer, pos, w)).sum();
        crossings as f64 + g.layers.indices().map(|li| self.layer(scorer, g, pos, li)).sum::<f64>()
    }
}
