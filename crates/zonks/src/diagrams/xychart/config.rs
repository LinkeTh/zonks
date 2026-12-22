//! The chart options (`xyChartConfig`) and theme (`themeVariables.xyChart`).

use anyhow::{Context, Result, ensure};
use serde_json::Value;

/// `chartConfig.xAxis`/`yAxis`.
#[derive(Clone, Debug)]
pub(super) struct AxisConfig {
    pub(super) show_label: bool,
    pub(super) label_font_size: f64,
    pub(super) label_padding: f64,
    pub(super) show_title: bool,
    pub(super) title_font_size: f64,
    pub(super) title_padding: f64,
    pub(super) show_tick: bool,
    pub(super) tick_length: f64,
    pub(super) tick_width: f64,
    pub(super) show_axis_line: bool,
    pub(super) axis_line_width: f64,
    pub(super) label_rotation: f64,
}

/// `xyChartConfig`.
pub(super) struct ChartConfig {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) title_font_size: f64,
    pub(super) title_padding: f64,
    pub(super) show_data_label: bool,
    pub(super) show_data_label_outside_bar: bool,
    pub(super) show_title: bool,
    pub(super) show_legend: bool,
    pub(super) legend_font_size: f64,
    pub(super) legend_padding: f64,
    pub(super) x_axis: AxisConfig,
    pub(super) y_axis: AxisConfig,
    pub(super) plot_reserved_space_percent: f64,
}

/// `chartThemeConfig` (`themeVariables.xyChart`).
pub(super) struct Theme {
    pub(super) background_color: String,
    pub(super) title_color: String,
    pub(super) x_axis: AxisTheme,
    pub(super) y_axis: AxisTheme,
    pub(super) legend_text_color: String,
    pub(super) data_label_color: String,
    /// The shared rule on nested `<svg>`s (label icons; xychart has no
    /// rules of its own).
    pub(super) svg: crate::output::paint::Paint,
}

#[derive(Clone)]
pub(super) struct AxisTheme {
    pub(super) title_color: String,
    pub(super) label_color: String,
    pub(super) tick_color: String,
    pub(super) axis_line_color: String,
}

pub(super) fn number(v: &Value, key: &str) -> Result<f64> {
    // A number or numeric string; otherwise the default (the axes share
    // theirs). A finite number needs no default.
    if let Some(n) = v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite()) {
        ensure!(n.abs() <= 1e6, "xyChart.{key} outside the supported range");
        return Ok(n);
    }
    let default = crate::config::default_value(&format!("xyChart.{key}"))
        .or_else(|| crate::config::default_value(&format!("xyChart.xAxis.{key}")))
        .map_or(f64::NAN, crate::config::js::number);
    let n = crate::config::number_or(v.get(key), default);
    ensure!(n.is_finite() && n.abs() <= 1e6, "xyChart.{key} outside the supported range");
    Ok(n)
}

fn boolean(v: &Value, key: &str) -> Result<bool> {
    v.get(key).and_then(Value::as_bool).with_context(|| format!("boolean xyChart.{key}"))
}

pub(super) fn string(v: &Value, key: &str) -> Result<String> {
    Ok(v.get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("themeVariables.xyChart.{key}"))?
        .to_owned())
}

/// `plotColorPalette`: colours with commas between them, or a list of colours
/// (one without any is the default palette).
pub(super) fn palette(v: &Value) -> Result<Vec<String>> {
    if let Some(Value::Array(colors)) = v.get("plotColorPalette") {
        let colors: Vec<String> = colors.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        if !colors.is_empty() {
            return Ok(colors);
        }
        crate::engine::warn(
            crate::engine::WarningKind::InvalidSetting,
            "themeVariables.xyChart.plotColorPalette names no colour; the default palette is used",
        );
        let default = crate::config::default_value("themeVariables.xyChart").context("the default xyChart theme")?;
        return palette(default);
    }
    let text = string(v, "plotColorPalette")?;
    Ok(text.split(',').map(|c| c.trim_matches(crate::parse::js_space).to_owned()).collect())
}

impl AxisConfig {
    fn from(v: &Value) -> Result<Self> {
        Ok(Self {
            show_label: boolean(v, "showLabel")?,
            label_font_size: number(v, "labelFontSize")?,
            label_padding: number(v, "labelPadding")?,
            show_title: boolean(v, "showTitle")?,
            title_font_size: number(v, "titleFontSize")?,
            title_padding: number(v, "titlePadding")?,
            show_tick: boolean(v, "showTick")?,
            tick_length: number(v, "tickLength")?,
            tick_width: number(v, "tickWidth")?,
            show_axis_line: boolean(v, "showAxisLine")?,
            axis_line_width: number(v, "axisLineWidth")?,
            label_rotation: number(v, "labelRotation")?,
        })
    }
}

impl ChartConfig {
    /// `xyChart` of the configuration.
    pub(super) fn from_config(xc: &Value) -> Result<Self> {
        Ok(Self {
            width: number(xc, "width")?,
            height: number(xc, "height")?,
            title_font_size: number(xc, "titleFontSize")?,
            title_padding: number(xc, "titlePadding")?,
            show_data_label: boolean(xc, "showDataLabel")?,
            show_data_label_outside_bar: boolean(xc, "showDataLabelOutsideBar")?,
            show_title: boolean(xc, "showTitle")?,
            show_legend: boolean(xc, "showLegend")?,
            legend_font_size: number(xc, "legendFontSize")?,
            legend_padding: number(xc, "legendPadding")?,
            x_axis: AxisConfig::from(&xc["xAxis"])?,
            y_axis: AxisConfig::from(&xc["yAxis"])?,
            plot_reserved_space_percent: number(xc, "plotReservedSpacePercent")?,
        })
    }
}

impl Theme {
    /// `themeVariables.xyChart`, and the shared rule's paint from the
    /// render configuration `cfg`.
    pub(super) fn from_config(cfg: &Value) -> Result<Self> {
        let tc = &cfg["themeVariables"]["xyChart"];
        let axis_theme = |prefix: &str| -> Result<AxisTheme> {
            Ok(AxisTheme {
                title_color: string(tc, &format!("{prefix}AxisTitleColor"))?,
                label_color: string(tc, &format!("{prefix}AxisLabelColor"))?,
                tick_color: string(tc, &format!("{prefix}AxisTickColor"))?,
                axis_line_color: string(tc, &format!("{prefix}AxisLineColor"))?,
            })
        };
        Ok(Self {
            background_color: string(tc, "backgroundColor")?,
            title_color: string(tc, "titleColor")?,
            x_axis: axis_theme("x")?,
            y_axis: axis_theme("y")?,
            legend_text_color: string(tc, "legendTextColor")?,
            data_label_color: string(tc, "dataLabelColor")?,
            svg: crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?,
        })
    }
}
