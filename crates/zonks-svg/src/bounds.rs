//! An SVG box, as `getBBox()` reports it.
/// A box: origin `x`, `y`, extent `w`, `h`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Bounds {
    /// Grows to cover `b` too.
    pub fn union(&mut self, b: Self) {
        let x = self.x.min(b.x);
        let y = self.y.min(b.y);
        let right = (self.x + self.w).max(b.x + b.w);
        let bottom = (self.y + self.h).max(b.y + b.h);
        *self = Self {
            x,
            y,
            w: right - x,
            h: bottom - y,
        };
    }
    /// Moved by `transform="translate(x, y)"`.
    pub fn translated(self, x: f64, y: f64) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            ..self
        }
    }
}
