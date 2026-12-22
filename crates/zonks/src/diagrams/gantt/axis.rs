//! The time axes: `tickInterval`, the weekday intervals and d3-axis.
use super::calendar;
use super::ticks::{self, Interval, TickArg, TimeScale, Unit};
use crate::output::dom::{Dom, NodeId, num};
use anyhow::Result;

/// The custom tick interval of `tickInterval` (`every` + unit), or `None`.
pub(super) fn custom_ticks(text: Option<&str>, weekday: &str, domain: (f64, f64)) -> Result<Option<Option<Interval>>> {
    // `/^([1-9]\d*)(millisecond|second|minute|hour|day|week|month)$/`.
    let Some(text) = text else {
        return Ok(None);
    };
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || text.starts_with('0') {
        return Ok(None);
    }
    let unit = &text[digits..];
    let unit = match unit {
        "millisecond" => Unit::Millisecond,
        "second" => Unit::Second,
        "minute" => Unit::Minute,
        "hour" => Unit::Hour,
        "day" => Unit::Day,
        "week" => ticks::weekday_unit(weekday),
        "month" => Unit::Month,
        _ => return Ok(None),
    };
    // Digits only: the parse fails only beyond f64's range (infinite).
    let every: f64 = text[..digits].parse().unwrap_or(f64::INFINITY);
    // `getEstimatedTickCount`: more than 10,000 ticks fall back to the
    // default ticks.
    let (min, max) = domain;
    let estimate = if min > max {
        f64::INFINITY
    } else {
        let ms = calendar::duration_ms(&text[digits..], every)?;
        ((max - min) / ms).ceil()
    };
    if estimate > 1e4 {
        let why = if min > max {
            "the chart starts after it ends".to_owned()
        } else {
            format!("it would draw about {} ticks, over 10000", num(estimate))
        };
        crate::engine::warn(
            crate::engine::WarningKind::OutOfRangeSetting,
            format!("gantt tickInterval {text} is not used: {why}; automatic ticks are drawn"),
        );
        return Ok(None);
    }
    Ok(Some(Interval::every(unit, every)))
}

/// `axisBottom` / `axisTop(timeScale).tickSize(size).tickFormat(…)` drawn
/// into `g`; `ticks` as `axis.ticks(…)` received them.
#[expect(clippy::too_many_arguments)]
pub(super) fn draw_axis(
    dom: &mut Dom,
    g: NodeId,
    top: bool,
    scale: &TimeScale,
    size: f64,
    format: &str,
    ticks: &TickArg,
    offset: f64,
) -> Result<Vec<NodeId>> {
    let k = if top { -1.0 } else { 1.0 };
    let values = ticks::ticks(scale.d0, scale.d1, ticks)?;
    let spacing = size.max(0.0) + 3.0;
    let (range0, range1) = (scale.r0 + offset, scale.r1 + offset);
    let path = dom.append(g, "path");
    dom.attr(path, "class", "domain");
    dom.attr(path, "stroke", "currentColor");
    let d = if size != 0.0 {
        format!("M{},{}V{}H{}V{}", num(range0), num(k * size), num(offset), num(range1), num(k * size))
    } else {
        format!("M{},{}H{}", num(range0), num(offset), num(range1))
    };
    dom.attr(path, "d", d);
    let mut texts = vec![];
    for v in values {
        let tick = dom.append(g, "g");
        dom.attr(tick, "class", "tick");
        dom.attr(tick, "opacity", "1");
        dom.attr(tick, "transform", format!("translate({},0)", num(scale.scale(v) + offset)));
        let line = dom.append(tick, "line");
        dom.attr(line, "stroke", "currentColor");
        dom.attr_num(line, "y2", k * size);
        let text = dom.append(tick, "text");
        dom.attr(text, "fill", "currentColor");
        dom.attr_num(text, "y", k * spacing);
        dom.attr(text, "dy", if top { "0em" } else { "0.71em" });
        dom.text(text, &ticks::format_axis(format, v)?);
        texts.push(text);
    }
    dom.attr(g, "fill", "none");
    dom.attr(g, "font-size", "10");
    dom.attr(g, "font-family", "sans-serif");
    dom.attr(g, "text-anchor", "middle");
    Ok(texts)
}
