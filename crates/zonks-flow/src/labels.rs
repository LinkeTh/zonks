//! Label reservations are owned by one semantic edge in its LCA scope.
use crate::{geometry::*, model::*};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelReservation {
    pub edge: EdgeId,
    pub scope: ScopeId,
    pub envelope: Rect,
    pub carrier_start: Point,
    pub carrier_end: Point,
    pub own_edge_under_background: bool,
}
impl LabelReservation {
    pub(crate) fn new(edge: EdgeId, scope: ScopeId, envelope: Rect, clearance: f64) -> Self {
        let y = envelope.center().y;
        Self {
            edge,
            scope,
            envelope,
            carrier_start: Point::new(envelope.x - clearance, y),
            carrier_end: Point::new(envelope.right() + clearance, y),
            own_edge_under_background: true,
        }
    }
    pub(crate) fn directed(mut self, direction: Direction, clearance: f64) -> Self {
        let center = self.envelope.center();
        let (a, b) = if direction.horizontal() {
            (
                Point::new(self.envelope.x - clearance, center.y),
                Point::new(self.envelope.right() + clearance, center.y),
            )
        } else {
            (
                Point::new(center.x, self.envelope.y - clearance),
                Point::new(center.x, self.envelope.bottom() + clearance),
            )
        };
        (self.carrier_start, self.carrier_end) = if matches!(direction, Direction::Left | Direction::Up) {
            (b, a)
        } else {
            (a, b)
        };
        self
    }
    pub(crate) fn translated(&self, p: Point) -> Self {
        Self {
            edge: self.edge,
            scope: self.scope,
            envelope: self.envelope.translated(p),
            carrier_start: self.carrier_start.translated(p),
            carrier_end: self.carrier_end.translated(p),
            own_edge_under_background: self.own_edge_under_background,
        }
    }
}
