//! Mermaid's `xychartDb.ts`: the axes, the plots and their data.
use crate::text::sanitize::sanitize_text;
use anyhow::{Result, bail};
use serde_json::Value;
use zonks_num::math::{max as js_max, min as js_min};

/// A grammar `text` (`{text, type}`).
#[derive(Clone, Debug)]
pub(crate) struct Text {
    pub(crate) text: String,
}

#[derive(Clone, Debug)]
pub(crate) enum Axis {
    Band { title: String, categories: Vec<String> },
    Linear { title: String, min: f64, max: f64 },
}

impl Axis {
    fn title(&self) -> String {
        match self {
            Axis::Band { title, .. } | Axis::Linear { title, .. } => title.clone(),
        }
    }
    fn title_mut(&mut self) -> &mut String {
        match self {
            Axis::Band { title, .. } | Axis::Linear { title, .. } => title,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum PlotKind {
    Line {
        stroke_fill: String,
        stroke_width: f64,
        point_labels: Option<Vec<String>>,
    },
    Bar {
        fill: String,
    },
}

/// A plot: its title and `[x, y]` data (`x` a category or a number's
/// `String`).
#[derive(Clone, Debug)]
pub(crate) struct Plot {
    pub(crate) title: String,
    pub(crate) data: Vec<(String, f64)>,
    pub(crate) kind: PlotKind,
}

#[derive(Debug)]
pub(crate) struct XyDb<'c> {
    config: &'c Value,
    pub(crate) horizontal: bool,
    pub(crate) x_axis: Axis,
    pub(crate) y_axis: Axis,
    pub(crate) plots: Vec<Plot>,
    pub(crate) title: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
    palette: Vec<String>,
    has_set_x_axis: bool,
    has_set_y_axis: bool,
}

impl<'c> XyDb<'c> {
    /// `clear()` with the configuration's orientation and palette.
    pub(crate) fn new(config: &'c Value, horizontal: bool, palette: &str) -> Self {
        Self {
            config,
            horizontal,
            x_axis: Axis::Band {
                title: String::new(),
                categories: vec![],
            },
            y_axis: Axis::Linear {
                title: String::new(),
                min: f64::INFINITY,
                max: f64::NEG_INFINITY,
            },
            plots: vec![],
            title: String::new(),
            acc_title: String::new(),
            acc_description: String::new(),
            palette: palette.split(',').map(|c| c.trim_matches(crate::parse::js_space).to_owned()).collect(),
            has_set_x_axis: false,
            has_set_y_axis: false,
        }
    }

    fn sanitize(&self, text: &str) -> Result<String, String> {
        sanitize_text(text, self.config).map_err(String::from)
    }

    /// `textSanitizer(text)`: trimmed, then sanitized.
    fn text(&self, text: &str) -> Result<String, String> {
        self.sanitize(text.trim_matches(crate::parse::js_space))
    }

    pub(super) fn set_orientation(&mut self, orientation: &str) {
        self.horizontal = orientation == "horizontal";
    }

    pub(super) fn set_diagram_title(&mut self, text: &str) -> Result<(), String> {
        self.title = self.sanitize(text)?;
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, text: &str) -> Result<(), String> {
        self.acc_title = crate::text::sanitize::text_value(self.sanitize(text)?.trim_start_matches(crate::parse::js_space));
        Ok(())
    }

    pub(super) fn set_acc_description(&mut self, text: &str) -> Result<(), String> {
        // `sanitizeText(txt).replace(/\n\s+/g, '\n')`.
        let text = crate::text::sanitize::text_value(&self.sanitize(text)?);
        let mut out = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            out.push(c);
            if c == '\n' {
                while chars.peek().is_some_and(|c| crate::parse::js_space(*c)) {
                    chars.next();
                }
            }
        }
        self.acc_description = out;
        Ok(())
    }

    pub(super) fn set_x_axis_title(&mut self, title: &Text) -> Result<(), String> {
        *self.x_axis.title_mut() = self.text(&title.text)?;
        Ok(())
    }

    pub(super) fn set_x_axis_range(&mut self, min: f64, max: f64) {
        self.x_axis = Axis::Linear {
            title: self.x_axis.title(),
            min,
            max,
        };
        self.has_set_x_axis = true;
    }

    pub(super) fn set_x_axis_band(&mut self, categories: &[Text]) -> Result<(), String> {
        let categories = categories.iter().map(|c| self.text(&c.text)).collect::<Result<Vec<_>, _>>()?;
        self.x_axis = Axis::Band {
            title: self.x_axis.title(),
            categories,
        };
        self.has_set_x_axis = true;
        Ok(())
    }

    pub(super) fn set_y_axis_title(&mut self, title: &Text) -> Result<(), String> {
        *self.y_axis.title_mut() = self.text(&title.text)?;
        Ok(())
    }

    pub(super) fn set_y_axis_range(&mut self, min: f64, max: f64) {
        self.y_axis = Axis::Linear {
            title: self.y_axis.title(),
            min,
            max,
        };
        self.has_set_y_axis = true;
    }

    fn set_y_axis_range_from_plot_data(&mut self, data: &[f64]) {
        let min = zonks_num::math::min_of(data.iter().copied());
        let max = zonks_num::math::max_of(data.iter().copied());
        let (prev_min, prev_max) = match self.y_axis {
            Axis::Linear { min, max, .. } => (min, max),
            Axis::Band { .. } => (f64::INFINITY, f64::NEG_INFINITY),
        };
        self.y_axis = Axis::Linear {
            title: self.y_axis.title(),
            min: js_min(prev_min, min),
            max: js_max(prev_max, max),
        };
    }

    /// `transformDataWithoutCategory(data)`.
    fn transform(&mut self, data: &[f64]) -> Result<Vec<(String, f64)>, String> {
        if data.is_empty() {
            return Ok(vec![]);
        }
        if !self.has_set_x_axis {
            let (prev_min, prev_max) = match self.x_axis {
                Axis::Linear { min, max, .. } => (min, max),
                Axis::Band { .. } => (f64::INFINITY, f64::NEG_INFINITY),
            };
            self.set_x_axis_range(js_min(prev_min, 1.0), js_max(prev_max, data.len() as f64));
        }
        let mut data = data.to_vec();
        if let Axis::Band { categories, .. } = &self.x_axis
            && data.len() > categories.len()
        {
            data.truncate(categories.len());
        }
        if !self.has_set_y_axis {
            self.set_y_axis_range_from_plot_data(&data);
        }
        Ok(match &self.x_axis {
            // `categories.map((c, i) => [c, data[i]])`: a category without a value scales to NaN, which the browser does
            // not draw (an invalid bar, a path cut at its first NaN), so a short plot keeps only its given values.
            Axis::Band { categories, .. } => categories.iter().cloned().zip(data.iter().copied()).collect(),
            &Axis::Linear { min, max, .. } => {
                if data.len() == 1 {
                    vec![(crate::output::dom::num(min), data[0])]
                } else {
                    let step = (max - min) / (data.len() - 1) as f64;
                    data.iter()
                        .enumerate()
                        .map(|(i, d)| (crate::output::dom::num(min + i as f64 * step), *d))
                        .collect()
                }
            }
        })
    }

    /// `getPlotColorFromPalette(plotIndex)`.
    fn color(&self) -> String {
        self.palette[self.plots.len() % self.palette.len()].clone()
    }

    pub(super) fn set_line_data(&mut self, title: &Text, data: &[(f64, String)]) -> Result<(), String> {
        let values: Vec<f64> = data.iter().map(|d| d.0).collect();
        let labels = data
            .iter()
            .map(|d| if d.1.is_empty() { Ok(String::new()) } else { self.text(&d.1) })
            .collect::<Result<Vec<_>, _>>()?;
        let plot_data = self.transform(&values)?;
        let has_label = labels.iter().any(|l| !l.is_empty());
        let plot = Plot {
            title: self.text(&title.text)?,
            data: plot_data,
            kind: PlotKind::Line {
                stroke_fill: self.color(),
                stroke_width: 2.0,
                point_labels: has_label.then_some(labels),
            },
        };
        self.plots.push(plot);
        Ok(())
    }

    pub(super) fn set_bar_data(&mut self, title: &Text, data: &[(f64, String)]) -> Result<(), String> {
        let values: Vec<f64> = data.iter().map(|d| d.0).collect();
        let plot_data = self.transform(&values)?;
        let plot = Plot {
            title: self.text(&title.text)?,
            data: plot_data,
            kind: PlotKind::Bar { fill: self.color() },
        };
        self.plots.push(plot);
        Ok(())
    }

    /// `getDrawableElem`'s check.
    pub(crate) fn check(&self) -> Result<()> {
        if self.plots.is_empty() {
            bail!("No Plot to render, please provide a plot with some data");
        }
        Ok(())
    }
}
