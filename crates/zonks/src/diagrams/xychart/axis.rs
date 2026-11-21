//! `BaseAxis` with its band and linear scales (d3's `scaleBand`,
//! `scaleLinear` and `ticks`).

use super::config::{AxisConfig, AxisTheme};
use super::db::Axis as AxisData;
use super::{Dimension, Drawable, Measure, PathElem, Position, Rect, Shapes, TextElem};
use crate::output::dom::num;
use anyhow::{Context, Result, bail, ensure};
use zonks_num::math as jsmath;
use zonks_num::math::{max as js_max, min as js_min};

/// d3's `scaleLinear()` over two values: `normalize` then
/// `interpolateNumber`.
fn linear(domain: [f64; 2], range: [f64; 2], x: f64) -> f64 {
    let (d0, d1, r0, r1) = if domain[1] < domain[0] {
        (domain[1], domain[0], range[1], range[0])
    } else {
        (domain[0], domain[1], range[0], range[1])
    };
    let b = d1 - d0;
    let t = if b != 0.0 && !b.is_nan() {
        (x - d0) / b
    } else if b.is_nan() {
        f64::NAN
    } else {
        0.5
    };
    r0 * (1.0 - t) + r1 * t
}

/// d3-array's `tickSpec(start, stop, count)`: `[i1, i2, inc]`.
pub(crate) fn tick_spec(start: f64, stop: f64, count: f64) -> (f64, f64, f64) {
    let (e10, e5, e2) = (50f64.sqrt(), 10f64.sqrt(), 2f64.sqrt());
    let step = (stop - start) / js_max(0.0, count);
    let power = jsmath::log10(step).floor();
    let error = step / jsmath::pow(10.0, power);
    let factor = if error >= e10 {
        10.0
    } else if error >= e5 {
        5.0
    } else if error >= e2 {
        2.0
    } else {
        1.0
    };
    let (mut i1, mut i2, inc);
    if power < 0.0 {
        let k = jsmath::pow(10.0, -power) / factor;
        i1 = zonks_num::math::round(start * k);
        i2 = zonks_num::math::round(stop * k);
        if i1 / k < start {
            i1 += 1.0;
        }
        if i2 / k > stop {
            i2 -= 1.0;
        }
        inc = -k;
    } else {
        let k = jsmath::pow(10.0, power) * factor;
        i1 = zonks_num::math::round(start / k);
        i2 = zonks_num::math::round(stop / k);
        if i1 * k < start {
            i1 += 1.0;
        }
        if i2 * k > stop {
            i2 -= 1.0;
        }
        inc = k;
    }
    if i2 < i1 && (0.5..2.0).contains(&count) {
        return tick_spec(start, stop, count * 2.0);
    }
    (i1, i2, inc)
}

/// d3-array's `ticks(start, stop, count)`.
fn ticks(start: f64, stop: f64, count: f64) -> Result<Vec<f64>> {
    let spec = tick_spec;
    if count.is_nan() || count <= 0.0 {
        return Ok(vec![]);
    }
    if start == stop {
        return Ok(vec![start]);
    }
    let reverse = stop < start;
    let (i1, i2, inc) = if reverse { spec(stop, start, count) } else { spec(start, stop, count) };
    if i1.is_nan() || i2.is_nan() || i2 < i1 {
        return Ok(vec![]);
    }
    // `new Array(n)`: a length beyond 2^32 - 1 (or infinite) throws.
    let n = i2 - i1 + 1.0;
    ensure!(n.is_finite() && n <= 1e6, "RangeError: Invalid array length");
    let n = n as usize;
    Ok((0..n)
        .map(|i| {
            let i = i as f64;
            match (reverse, inc < 0.0) {
                (true, true) => (i2 - i) / -inc,
                (true, false) => (i2 - i) * inc,
                (false, true) => (i1 + i) / -inc,
                (false, false) => (i1 + i) * inc,
            }
        })
        .collect())
}

/// A band (`scaleBand`, padding inner 1, outer 0, align 0.5) or linear axis.
enum Scale {
    Band {
        categories: Vec<String>,
        /// The domain (each category once, in first order): its index.
        index: std::collections::HashMap<String, usize>,
    },
    Linear {
        domain: [f64; 2],
    },
}

/// `BaseAxis` with its `BandAxis`/`LinearAxis` scale.
pub(super) struct Axis {
    config: AxisConfig,
    theme: AxisTheme,
    title: String,
    scale: Scale,
    pub(super) rect: Rect,
    position: Position,
    range: [f64; 2],
    show_title: bool,
    show_label: bool,
    show_tick: bool,
    show_axis_line: bool,
    pub(super) outer_padding: f64,
    title_text_height: f64,
    rotation: f64,
}

impl Axis {
    pub(super) fn new(data: &AxisData, config: &AxisConfig, theme: AxisTheme) -> Self {
        let (title, scale) = match data {
            AxisData::Band { title, categories } => {
                let mut index = std::collections::HashMap::new();
                for c in categories {
                    let next = index.len();
                    index.entry(c.clone()).or_insert(next);
                }
                (
                    title.clone(),
                    Scale::Band {
                        categories: categories.clone(),
                        index,
                    },
                )
            }
            AxisData::Linear { title, min, max } => (title.clone(), Scale::Linear { domain: [*min, *max] }),
        };
        let r = config.label_rotation;
        Self {
            config: config.clone(),
            theme,
            title,
            scale,
            rect: Rect::default(),
            position: Position::Left,
            range: [0.0, 10.0],
            show_title: false,
            show_label: false,
            show_tick: false,
            show_axis_line: false,
            outer_padding: 0.0,
            title_text_height: 0.0,
            rotation: if (-90.0..=90.0).contains(&r) {
                (r * std::f64::consts::PI) / 180.0
            } else {
                0.0
            },
        }
    }

    pub(super) fn set_range(&mut self, range: [f64; 2]) {
        self.range = range;
        if self.position == Position::Left {
            self.rect.height = range[1] - range[0];
        } else {
            self.rect.width = range[1] - range[0];
        }
    }

    fn get_range(&self) -> [f64; 2] {
        [self.range[0] + self.outer_padding, self.range[1] - self.outer_padding]
    }

    pub(super) fn set_position(&mut self, p: Position) {
        self.position = p;
        self.set_range(self.range);
    }

    /// `getTickValues()` as strings (`tick.toString()`) and positions.
    fn ticks(&self) -> Result<Vec<String>> {
        match &self.scale {
            Scale::Band { categories, .. } => Ok(categories.clone()),
            Scale::Linear { domain } => {
                let d = self.domain(*domain);
                Ok(ticks(d[0], d[1], 10.0)?.into_iter().map(num).collect())
            }
        }
    }

    fn domain(&self, domain: [f64; 2]) -> [f64; 2] {
        if self.position == Position::Left {
            [domain[1], domain[0]]
        } else {
            domain
        }
    }

    /// `getScaleValue(value)`.
    pub(super) fn scale_value(&self, value: &str) -> Result<f64> {
        let range = self.get_range();
        Ok(match &self.scale {
            Scale::Band { index, .. } => {
                let n = index.len() as f64;
                let reverse = range[1] < range[0];
                let (start, stop) = if reverse { (range[1], range[0]) } else { (range[0], range[1]) };
                let step = (stop - start) / js_max(1.0, n - 1.0);
                let start = start + (stop - start - step * (n - 1.0)) * 0.5;
                match index.get(value) {
                    // The values `start + step * i`, reversed for a reversed
                    // range.
                    Some(&i) => {
                        let at = if reverse { index.len() - 1 - i } else { i };
                        start + step * at as f64
                    }
                    // `scale(value) ?? this.getRange()[0]`.
                    None => range[0],
                }
            }
            Scale::Linear { domain } => {
                let x: f64 = value.parse().with_context(|| format!("XY chart value {value:?}"))?;
                linear(self.domain(*domain), range, x)
            }
        })
    }

    pub(super) fn scale_number(&self, value: f64) -> Result<f64> {
        match &self.scale {
            Scale::Linear { domain } => Ok(linear(self.domain(*domain), self.get_range(), value)),
            Scale::Band { .. } => bail!("XY chart values on a band axis are not implemented"),
        }
    }

    pub(super) fn tick_distance(&self) -> Result<f64> {
        let r = self.get_range();
        Ok((r[0] - r[1]).abs() / self.ticks()?.len() as f64)
    }

    fn label_dimension(&self, m: &Measure) -> Result<Dimension> {
        m.max_dimension(&self.ticks()?, self.config.label_font_size)
    }

    pub(super) fn recalculate_outer_padding_to_draw_bar(&mut self) -> Result<()> {
        let d = self.tick_distance()?;
        if 0.7 * d > self.outer_padding * 2.0 {
            self.outer_padding = (0.7 * d / 2.0).floor();
        }
        Ok(())
    }

    pub(super) fn calculate_space(&mut self, available: Dimension, m: &Measure) -> Result<Dimension> {
        let c = self.config.clone();
        if self.position == Position::Left {
            let mut width = available.width;
            if c.show_axis_line && width > c.axis_line_width {
                width -= c.axis_line_width;
                self.show_axis_line = true;
            }
            if c.show_label {
                let space = self.label_dimension(m)?;
                let max_padding = 0.2 * available.height;
                self.outer_padding = js_min(space.height / 2.0, max_padding);
                let required = space.width + c.label_padding * 2.0;
                if required <= width {
                    width -= required;
                    self.show_label = true;
                }
            }
            if c.show_tick && width >= c.tick_length {
                self.show_tick = true;
                width -= c.tick_length;
            }
            if c.show_title && !self.title.is_empty() {
                let space = m.max_dimension(std::slice::from_ref(&self.title), c.title_font_size)?;
                let required = space.height + c.title_padding * 2.0;
                self.title_text_height = space.height;
                if required <= width {
                    width -= required;
                    self.show_title = true;
                }
            }
            self.rect.width = available.width - width;
            self.rect.height = available.height;
        } else {
            let mut height = available.height;
            if c.show_axis_line && height > c.axis_line_width {
                height -= c.axis_line_width;
                self.show_axis_line = true;
            }
            if c.show_label {
                let space = self.label_dimension(m)?;
                let max_padding = 0.2 * available.width;
                self.outer_padding = js_min(space.width / 2.0, max_padding);
                let mut required = space.height;
                if self.position == Position::Bottom && self.rotation != 0.0 {
                    required = js_max(
                        required,
                        (jsmath::sin(self.rotation) * space.width).abs() + (jsmath::cos(self.rotation) * space.height).abs(),
                    );
                }
                required += c.label_padding * 2.0;
                if required <= height {
                    height -= required;
                    self.show_label = true;
                }
            }
            if c.show_tick && height >= c.tick_length {
                self.show_tick = true;
                height -= c.tick_length;
            }
            if c.show_title && !self.title.is_empty() {
                let space = m.max_dimension(std::slice::from_ref(&self.title), c.title_font_size)?;
                let required = space.height + c.title_padding * 2.0;
                self.title_text_height = space.height;
                if required <= height {
                    height -= required;
                    self.show_title = true;
                }
            }
            self.rect.width = available.width;
            self.rect.height = available.height - height;
        }
        Ok(Dimension {
            width: self.rect.width,
            height: self.rect.height,
        })
    }

    /// `calculateOffsetByRotation(reference)`.
    fn rotation_offset(&self, m: &Measure, width: bool) -> Result<f64> {
        if self.rotation == 0.0 {
            return Ok(0.0);
        }
        let d = self.label_dimension(m)?;
        Ok(jsmath::sin(self.rotation) * if width { d.width } else { d.height } / 2.0)
    }

    /// `getDrawableElements`: the axis line, labels, ticks and title.
    pub(super) fn drawables(&self, m: &Measure) -> Result<Vec<Drawable>> {
        let ticks = self.ticks()?;
        match self.position {
            Position::Left => self.left_axis_drawables(&ticks),
            Position::Bottom => self.bottom_axis_drawables(&ticks, m),
            Position::Top => self.top_axis_drawables(&ticks),
        }
    }

    /// The space the axis line and the ticks take: `(line, tick)`.
    fn line_and_tick(&self) -> (f64, f64) {
        let c = &self.config;
        let line = if self.show_axis_line { c.axis_line_width } else { 0.0 };
        let tick = if self.show_tick { c.tick_length } else { 0.0 };
        (line, tick)
    }

    /// `getDrawableElementsForLeftAxis`.
    fn left_axis_drawables(&self, ticks: &[String]) -> Result<Vec<Drawable>> {
        let c = &self.config;
        let t = &self.theme;
        let r = self.rect;
        let mut out = vec![];
        let (line, tick) = self.line_and_tick();
        if self.show_axis_line {
            let x = r.x + r.width - c.axis_line_width / 2.0;
            out.push(Drawable::new(
                &["left-axis", "axisl-line"],
                Shapes::Path(vec![path_elem(
                    format!("M {},{} L {},{} ", num(x), num(r.y), num(x), num(r.y + r.height)),
                    &t.axis_line_color,
                    c.axis_line_width,
                )]),
            ));
        }
        if self.show_label {
            let x = r.x + r.width - c.label_padding - tick - line;
            let texts = ticks
                .iter()
                .map(|tk| {
                    Ok(TextElem {
                        text: tk.clone(),
                        x,
                        y: self.scale_value(tk)?,
                        fill: t.label_color.clone(),
                        font_size: c.label_font_size,
                        rotation: 0.0,
                        top: false,
                        anchor: "end",
                    })
                })
                .collect::<Result<_>>()?;
            out.push(Drawable::new(&["left-axis", "label"], Shapes::Text(texts)));
        }
        if self.show_tick {
            let x = r.x + r.width - line;
            let paths = ticks
                .iter()
                .map(|tk| {
                    let y = num(self.scale_value(tk)?);
                    Ok(path_elem(
                        format!("M {},{y} L {},{y}", num(x), num(x - c.tick_length)),
                        &t.tick_color,
                        c.tick_width,
                    ))
                })
                .collect::<Result<_>>()?;
            out.push(Drawable::new(&["left-axis", "ticks"], Shapes::Path(paths)));
        }
        if self.show_title {
            out.push(Drawable::new(
                &["left-axis", "title"],
                Shapes::Text(vec![TextElem {
                    text: self.title.clone(),
                    x: r.x + c.title_padding,
                    y: r.y + r.height / 2.0,
                    fill: t.title_color.clone(),
                    font_size: c.title_font_size,
                    rotation: 270.0,
                    top: true,
                    anchor: "middle",
                }]),
            ));
        }
        Ok(out)
    }

    /// `getDrawableElementsForBottomAxis`.
    fn bottom_axis_drawables(&self, ticks: &[String], m: &Measure) -> Result<Vec<Drawable>> {
        let c = &self.config;
        let t = &self.theme;
        let r = self.rect;
        let mut out = vec![];
        let (line, tick) = self.line_and_tick();
        if self.show_axis_line {
            let y = num(r.y + c.axis_line_width / 2.0);
            out.push(Drawable::new(
                &["bottom-axis", "axis-line"],
                Shapes::Path(vec![path_elem(
                    format!("M {},{y} L {},{y}", num(r.x), num(r.x + r.width)),
                    &t.axis_line_color,
                    c.axis_line_width,
                )]),
            ));
        }
        if self.show_label {
            let dx = self.rotation_offset(m, false)?;
            let y = r.y + c.label_padding + tick + line + self.rotation_offset(m, true)?.abs();
            let rotation = (self.rotation * 180.0) / std::f64::consts::PI;
            let texts = ticks
                .iter()
                .map(|tk| {
                    Ok(TextElem {
                        text: tk.clone(),
                        x: self.scale_value(tk)? + dx,
                        y,
                        fill: t.label_color.clone(),
                        font_size: c.label_font_size,
                        rotation,
                        top: true,
                        anchor: "middle",
                    })
                })
                .collect::<Result<_>>()?;
            out.push(Drawable::new(&["bottom-axis", "label"], Shapes::Text(texts)));
        }
        if self.show_tick {
            let y = r.y + line;
            let paths = ticks
                .iter()
                .map(|tk| {
                    let x = num(self.scale_value(tk)?);
                    Ok(path_elem(
                        format!("M {x},{} L {x},{}", num(y), num(y + c.tick_length)),
                        &t.tick_color,
                        c.tick_width,
                    ))
                })
                .collect::<Result<_>>()?;
            out.push(Drawable::new(&["bottom-axis", "ticks"], Shapes::Path(paths)));
        }
        if self.show_title {
            out.push(Drawable::new(
                &["bottom-axis", "title"],
                Shapes::Text(vec![TextElem {
                    text: self.title.clone(),
                    x: self.range[0] + (self.range[1] - self.range[0]) / 2.0,
                    y: r.y + r.height - c.title_padding - self.title_text_height,
                    fill: t.title_color.clone(),
                    font_size: c.title_font_size,
                    rotation: 0.0,
                    top: true,
                    anchor: "middle",
                }]),
            ));
        }
        Ok(out)
    }

    /// `getDrawableElementsForTopAxis`.
    fn top_axis_drawables(&self, ticks: &[String]) -> Result<Vec<Drawable>> {
        let c = &self.config;
        let t = &self.theme;
        let r = self.rect;
        let mut out = vec![];
        let (line, _) = self.line_and_tick();
        if self.show_axis_line {
            let y = num(r.y + r.height - c.axis_line_width / 2.0);
            out.push(Drawable::new(
                &["top-axis", "axis-line"],
                Shapes::Path(vec![path_elem(
                    format!("M {},{y} L {},{y}", num(r.x), num(r.x + r.width)),
                    &t.axis_line_color,
                    c.axis_line_width,
                )]),
            ));
        }
        if self.show_label {
            let y =
                r.y + if self.show_title {
                    self.title_text_height + c.title_padding * 2.0
                } else {
                    0.0
                } + c.label_padding;
            let texts = ticks
                .iter()
                .map(|tk| {
                    Ok(TextElem {
                        text: tk.clone(),
                        x: self.scale_value(tk)?,
                        y,
                        fill: t.label_color.clone(),
                        font_size: c.label_font_size,
                        rotation: 0.0,
                        top: true,
                        anchor: "middle",
                    })
                })
                .collect::<Result<_>>()?;
            out.push(Drawable::new(&["top-axis", "label"], Shapes::Text(texts)));
        }
        if self.show_tick {
            let y = r.y;
            let paths = ticks
                .iter()
                .map(|tk| {
                    let x = num(self.scale_value(tk)?);
                    Ok(path_elem(
                        format!("M {x},{} L {x},{}", num(y + r.height - line), num(y + r.height - c.tick_length - line)),
                        &t.tick_color,
                        c.tick_width,
                    ))
                })
                .collect::<Result<_>>()?;
            out.push(Drawable::new(&["top-axis", "ticks"], Shapes::Path(paths)));
        }
        if self.show_title {
            out.push(Drawable::new(
                &["top-axis", "title"],
                Shapes::Text(vec![TextElem {
                    text: self.title.clone(),
                    x: r.x + r.width / 2.0,
                    y: r.y + c.title_padding,
                    fill: t.title_color.clone(),
                    font_size: c.title_font_size,
                    rotation: 0.0,
                    top: true,
                    anchor: "middle",
                }]),
            ));
        }
        Ok(out)
    }
}

/// A drawable path of the axis.
fn path_elem(path: String, fill: &str, width: f64) -> PathElem {
    PathElem {
        path,
        stroke_fill: fill.to_owned(),
        stroke_width: width,
    }
}
