//! The `chartBuilder` orchestrator: the space of title, axes, plot and
//! legend, and the drawable elements of each.

use super::axis::Axis;
use super::config::{ChartConfig, Theme};
use super::db::{Plot, PlotKind, XyDb};
use super::{Dimension, Drawable, Measure, PathElem, Position, Rect, RectElem, Shapes, TextElem};
use crate::output::dom::num;
use anyhow::Result;
use zonks_num::math::{max as js_max, min as js_min};

/// d3-shape `line()` with d3-path's three-digit rounding.
fn line_path(points: &[(f64, f64)]) -> Option<String> {
    if points.is_empty() {
        return None;
    }
    let round = |v: f64| num(zonks_num::math::round(v * 1000.0) / 1000.0);
    let mut out = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        out.push(if i == 0 { 'M' } else { 'L' });
        out.push_str(&round(*x));
        out.push(',');
        out.push_str(&round(*y));
    }
    // `curveLinear.lineEnd()`: a line of one point closes.
    if points.len() == 1 {
        out.push('Z');
    }
    Some(out)
}

pub(super) struct Layout {
    title_rect: Rect,
    show_title: bool,
    legend: Rect,
    legend_plots: Vec<usize>,
}

/// `ChartLegend.calculateSpace`.
fn legend_space(config: &ChartConfig, plots: &[Plot], available: Dimension, m: &Measure) -> Result<(Dimension, Vec<usize>)> {
    let visible: Vec<usize> = if config.show_legend {
        (0..plots.len()).filter(|&i| !plots[i].title.is_empty()).collect()
    } else {
        vec![]
    };
    if visible.is_empty() {
        return Ok((Dimension::default(), vec![]));
    }
    let fs = config.legend_font_size;
    let (marker, spacing, item) = (fs * 0.75, fs * 0.35, fs * 0.5);
    let titles: Vec<String> = visible.iter().map(|&i| plots[i].title.clone()).collect();
    let text = m.max_dimension(&titles, fs)?;
    let width = config.legend_padding * 2.0 + marker + spacing + text.width;
    let n = visible.len() as f64;
    let height = config.legend_padding * 2.0 + n * fs + (n - 1.0) * item;
    if width <= available.width && height <= available.height {
        Ok((Dimension { width, height }, visible))
    } else {
        Ok((Dimension::default(), vec![]))
    }
}

/// `Orchestrator.calculateSpace` and the components' `setBoundingBoxXY`:
/// the title and legend layout and the plot area; sizes and places the axes.
pub(super) fn calculate_space(db: &XyDb, chart: &ChartConfig, m: &Measure, x_axis: &mut Axis, y_axis: &mut Axis) -> Result<(Layout, Rect)> {
    // `ChartTitle.calculateSpace`.
    let title_space = |available: Dimension| -> Result<(Dimension, bool, f64)> {
        let d = m.max_dimension(std::slice::from_ref(&db.title), chart.title_font_size)?;
        let width = js_max(d.width, available.width);
        let height = d.height + 2.0 * chart.title_padding;
        if height <= available.height && chart.show_title && !db.title.is_empty() {
            Ok((Dimension { width, height }, true, d.width))
        } else {
            Ok((Dimension::default(), false, 0.0))
        }
    };
    // `Orchestrator.calculateVerticalSpace`/`calculateHorizontalSpace`.
    let mut available = Dimension {
        width: chart.width,
        height: chart.height,
    };
    let mut chart_width = (available.width * chart.plot_reserved_space_percent / 100.0).floor();
    let mut chart_height = (available.height * chart.plot_reserved_space_percent / 100.0).floor();
    available.width -= chart_width;
    available.height -= chart_height;
    let (title_used, show_title, title_width) = title_space(Dimension {
        width: chart.width,
        height: available.height,
    })?;
    let (plot_x, plot_y, legend_used, legend_plots);
    if !db.horizontal {
        let py = title_used.height;
        available.height -= title_used.height;
        x_axis.set_position(Position::Bottom);
        let used = x_axis.calculate_space(available, m)?;
        available.height -= used.height;
        y_axis.set_position(Position::Left);
        let used = y_axis.calculate_space(available, m)?;
        plot_x = used.width;
        available.width -= used.width;
        (legend_used, legend_plots) = legend_space(
            chart,
            &db.plots,
            Dimension {
                width: available.width,
                height: chart_height,
            },
            m,
        )?;
        available.width -= legend_used.width;
        plot_y = py;
    } else {
        let title_y_end = title_used.height;
        available.height -= title_used.height;
        x_axis.set_position(Position::Left);
        let used = x_axis.calculate_space(available, m)?;
        available.width -= used.width;
        plot_x = used.width;
        y_axis.set_position(Position::Top);
        let used = y_axis.calculate_space(available, m)?;
        available.height -= used.height;
        plot_y = title_y_end + used.height;
        (legend_used, legend_plots) = legend_space(
            chart,
            &db.plots,
            Dimension {
                width: available.width,
                height: chart_height,
            },
            m,
        )?;
        available.width -= legend_used.width;
    }
    if available.width > 0.0 {
        chart_width += available.width;
    }
    if available.height > 0.0 {
        chart_height += available.height;
    }
    let plot = Rect {
        x: plot_x,
        y: plot_y,
        width: chart_width,
        height: chart_height,
    };
    // `ChartTitle.alignTo(plotX, plotX + chartWidth)`.
    let half = js_min(title_width, chart.width) / 2.0;
    let center = js_min(js_max((plot_x + (plot_x + chart_width)) / 2.0, half), chart.width - half);
    let layout = Layout {
        title_rect: Rect {
            x: center - half,
            y: 0.0,
            width: half * 2.0,
            height: title_used.height,
        },
        show_title,
        legend: Rect {
            x: plot_x + chart_width,
            y: plot_y + js_max((chart_height - legend_used.height) / 2.0, 0.0),
            width: legend_used.width,
            height: legend_used.height,
        },
        legend_plots,
    };
    if !db.horizontal {
        x_axis.set_range([plot_x, plot_x + chart_width]);
        x_axis.rect.x = plot_x;
        x_axis.rect.y = plot_y + chart_height;
        y_axis.set_range([plot_y, plot_y + chart_height]);
        y_axis.rect.x = 0.0;
        y_axis.rect.y = plot_y;
    } else {
        y_axis.set_range([plot_x, plot_x + chart_width]);
        y_axis.rect.x = plot_x;
        y_axis.rect.y = title_used.height;
        x_axis.set_range([plot_y, plot_y + chart_height]);
        x_axis.rect.x = 0.0;
        x_axis.rect.y = plot_y;
    }
    if db.plots.iter().any(|p| matches!(p.kind, PlotKind::Bar { .. })) {
        x_axis.recalculate_outer_padding_to_draw_bar()?;
    }
    Ok((layout, plot))
}

/// `Orchestrator.getDrawableElement`: title, plots, legend, x axis, y axis.
#[expect(clippy::too_many_arguments)]
pub(super) fn drawables(
    db: &XyDb,
    chart: &ChartConfig,
    theme: &Theme,
    m: &Measure,
    layout: &Layout,
    plot: Rect,
    x_axis: &Axis,
    y_axis: &Axis,
) -> Result<Vec<Drawable>> {
    let mut drawables = vec![];
    if layout.show_title {
        let r = layout.title_rect;
        drawables.push(Drawable::new(
            &["chart-title"],
            Shapes::Text(vec![TextElem {
                text: db.title.clone(),
                x: r.x + r.width / 2.0,
                y: r.y + r.height / 2.0,
                fill: theme.title_color.clone(),
                font_size: chart.title_font_size,
                rotation: 0.0,
                top: false,
                anchor: "middle",
            }]),
        ));
    }
    drawables.extend(plot_drawables(db, plot, x_axis, y_axis)?);
    if !layout.legend_plots.is_empty() {
        drawables.extend(legend_drawables(db, chart, theme, layout));
    }
    drawables.extend(x_axis.drawables(m)?);
    drawables.extend(y_axis.drawables(m)?);
    Ok(drawables)
}

/// The line and bar plots (`LinePlot`, `BarPlot`).
fn plot_drawables(db: &XyDb, plot: Rect, x_axis: &Axis, y_axis: &Axis) -> Result<Vec<Drawable>> {
    let mut drawables = vec![];
    for (i, p) in db.plots.iter().enumerate() {
        let points = p
            .data
            .iter()
            .map(|(x, y)| Ok((x_axis.scale_value(x)?, y_axis.scale_number(*y)?)))
            .collect::<Result<Vec<_>>>()?;
        match &p.kind {
            PlotKind::Line {
                stroke_fill,
                stroke_width,
                point_labels,
            } => {
                let swapped: Vec<(f64, f64)> = points.iter().map(|&(a, b)| if db.horizontal { (b, a) } else { (a, b) }).collect();
                let Some(path) = line_path(&swapped) else {
                    continue;
                };
                let group = format!("line-plot-{i}");
                drawables.push(Drawable::new(
                    &["plot", &group],
                    Shapes::Path(vec![PathElem {
                        path,
                        stroke_fill: stroke_fill.clone(),
                        stroke_width: *stroke_width,
                    }]),
                ));
                if let Some(labels) = point_labels.as_ref().filter(|l| !l.is_empty()) {
                    let mut texts = vec![];
                    for (k, &(px, py)) in points.iter().enumerate() {
                        let Some(label) = labels.get(k).filter(|l| !l.is_empty()) else {
                            continue;
                        };
                        texts.push(if db.horizontal {
                            TextElem {
                                text: label.clone(),
                                x: py + 10.0,
                                y: px,
                                fill: stroke_fill.clone(),
                                font_size: 12.0,
                                rotation: 0.0,
                                top: false,
                                anchor: "start",
                            }
                        } else {
                            TextElem {
                                text: label.clone(),
                                x: px,
                                y: py - 10.0,
                                fill: stroke_fill.clone(),
                                font_size: 12.0,
                                rotation: 0.0,
                                top: false,
                                anchor: "middle",
                            }
                        });
                    }
                    if !texts.is_empty() {
                        drawables.push(Drawable::new(&["plot", &group, "labels"], Shapes::Text(texts)));
                    }
                }
            }
            PlotKind::Bar { fill } => {
                let width = js_min(x_axis.outer_padding * 2.0, x_axis.tick_distance()?) * (1.0 - 0.05);
                let half = width / 2.0;
                let rects = points
                    .iter()
                    .map(|&(a, b)| {
                        if db.horizontal {
                            RectElem {
                                x: plot.x,
                                y: a - half,
                                height: width,
                                width: b - plot.x,
                                fill: fill.clone(),
                                stroke_width: 0.0,
                                stroke_fill: fill.clone(),
                            }
                        } else {
                            RectElem {
                                x: a - half,
                                y: b,
                                width,
                                height: plot.y + plot.height - b,
                                fill: fill.clone(),
                                stroke_width: 0.0,
                                stroke_fill: fill.clone(),
                            }
                        }
                    })
                    .collect();
                let mut bars = Drawable::new(&["plot", &format!("bar-plot-{i}")], Shapes::Rect(rects));
                bars.labels = Some(p.data.iter().map(|d| d.1).collect());
                drawables.push(bars);
            }
        }
    }
    Ok(drawables)
}

/// `ChartLegend.getDrawableElements`: a marker and a label per plot.
fn legend_drawables(db: &XyDb, chart: &ChartConfig, theme: &Theme, layout: &Layout) -> Vec<Drawable> {
    let fs = chart.legend_font_size;
    let (marker, spacing, item) = (fs * 0.75, fs * 0.35, fs * 0.5);
    let row = fs + item;
    let start_x = layout.legend.x + chart.legend_padding;
    let start_y = layout.legend.y + chart.legend_padding;
    let mut bars = vec![];
    let mut lines = vec![];
    let mut labels = vec![];
    for (index, &i) in layout.legend_plots.iter().enumerate() {
        let p = &db.plots[i];
        let y = start_y + index as f64 * row;
        match &p.kind {
            PlotKind::Bar { fill } => bars.push(RectElem {
                x: start_x,
                y,
                width: marker,
                height: marker,
                fill: fill.clone(),
                stroke_fill: fill.clone(),
                stroke_width: 0.0,
            }),
            PlotKind::Line {
                stroke_fill, stroke_width, ..
            } => {
                let my = num(y + marker / 2.0);
                lines.push(PathElem {
                    path: format!("M {},{my} L {},{my}", num(start_x), num(start_x + marker)),
                    stroke_fill: stroke_fill.clone(),
                    stroke_width: *stroke_width,
                });
            }
        }
        labels.push(TextElem {
            text: p.title.clone(),
            x: start_x + marker + spacing,
            y: y + marker / 2.0,
            fill: theme.legend_text_color.clone(),
            font_size: fs,
            rotation: 0.0,
            top: false,
            anchor: "start",
        });
    }
    vec![
        Drawable::new(&["legend", "markers"], Shapes::Rect(bars)),
        Drawable::new(&["legend", "markers"], Shapes::Path(lines)),
        Drawable::new(&["legend", "label"], Shapes::Text(labels)),
    ]
}
