//! Mermaid's packet diagram: the packet grammar and row splitting
//! (`parser.rs`) and the fixed-coordinate drawing of `renderer.ts`.
mod parser;

use crate::{
    svg::common::{self as engine_svg, number},
    svg::escape,
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::fmt::Write;

fn plain(text: &str) -> Result<&str> {
    ensure!(
        text.len() <= 4096 && !text.chars().any(char::is_control) && !text.contains(['<', '>', '&', '#', '\\']),
        "packet rich/entity/escaped labels are not implemented"
    );
    Ok(text)
}
fn setting(config: &Value, key: &str, default: f64, minimum: f64) -> Result<f64> {
    let value = config
        .get(key)
        .map_or(Ok(default), |v| v.as_f64().context("numeric packet setting required"))?;
    ensure!(
        value.is_finite() && (minimum..=10000.0).contains(&value),
        "packet {key} outside supported range"
    );
    Ok(value)
}

/// `packet.bitsPerRow`: an integer from 1 to 4096 (default 32).
pub(crate) fn bits_per_row(packet: &Value) -> Result<u64> {
    let bits = setting(packet, "bitsPerRow", 32.0, 1.0)?;
    ensure!(bits.fract() == 0.0 && bits <= 4096.0, "packet bitsPerRow must be an integer up to 4096");
    Ok(bits as u64)
}

pub(crate) fn svg(source: &str, id: &str, config: &crate::config::RenderConfig) -> Result<String> {
    let attrs = engine_svg::id_attributes(id)?;
    let cfg = config.get("packet").cloned().unwrap_or_else(|| serde_json::json!({}));
    ensure!(
        cfg.as_object().is_some_and(|o| o.keys().all(|k| [
            "rowHeight",
            "bitWidth",
            "bitsPerRow",
            "showBits",
            "bitOrder",
            "paddingX",
            "paddingY",
            "useMaxWidth"
        ]
        .contains(&k.as_str()))),
        "unsupported packet configuration"
    );
    let row_height = setting(&cfg, "rowHeight", 32.0, 1.0)?;
    let bit_width = setting(&cfg, "bitWidth", 32.0, 1.0)?;
    let bits_per_row = bits_per_row(&cfg)?;
    let padding_x = setting(&cfg, "paddingX", 5.0, 0.0)?;
    let mut padding_y = setting(&cfg, "paddingY", 5.0, 0.0)?;
    let boolean = |key, default| -> Result<bool> {
        cfg.get(key)
            .map_or(Ok(default), |v| v.as_bool().context("boolean packet setting required"))
    };
    let show_bits = boolean("showBits", true)?;
    let max_width = boolean("useMaxWidth", true)?;
    if show_bits {
        padding_y += 10.0;
    }
    let order = cfg
        .get("bitOrder")
        .map_or(Ok("ascending"), |v| v.as_str().context("packet bitOrder must be a string"))?;
    ensure!(["ascending", "descending"].contains(&order), "invalid packet bitOrder");
    let db = parser::parse_db_with(&*config.code_for(source)?, &config.resolved.config, bits_per_row)?;
    let rows = db.words;
    for field in rows.iter().flatten() {
        plain(&field.label)?;
    }
    let title = db.common.title.as_str();
    let total_row_height = row_height + padding_y;
    let height = total_row_height * (rows.len() + 1) as f64 - if title.is_empty() { row_height } else { 0.0 };
    let width = bit_width * bits_per_row as f64 + 2.0;
    let w = number(width);
    let h = number(height);
    let sizing = if max_width {
        format!("width=\"100%\" style=\"max-width: {w}px;\"")
    } else {
        format!("height=\"{h}\" width=\"{w}\"")
    };
    let css = config.stylesheet(id)?;
    // `addSVGa11yTitleDescription`.
    let (acc_title, acc_description) = (&db.common.acc_title, &db.common.acc_description);
    let mut a11y_attrs = String::new();
    let mut a11y = String::new();
    if !acc_title.is_empty() {
        write!(a11y_attrs, " aria-labelledby=\"chart-title-{id}\"")?;
        write!(a11y, "<title id=\"chart-title-{id}\">{}</title>", escape(acc_title))?;
    }
    if !acc_description.is_empty() {
        write!(a11y_attrs, " aria-describedby=\"chart-desc-{id}\"")?;
        write!(a11y, "<desc id=\"chart-desc-{id}\">{}</desc>", escape(acc_description))?;
    }
    let mut svg = format!(
        "<svg{attrs} {sizing} xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" role=\"graphics-document document\" aria-roledescription=\"packet\"{a11y_attrs}>{a11y}<style>{}</style><g></g>",
        escape(&css)
    );
    for (row, fields) in rows.iter().enumerate() {
        svg.push_str("<g>");
        let y = row as f64 * total_row_height + padding_y;
        for field in fields {
            let bits = field.end - field.start + 1;
            let column = field.start % bits_per_row;
            let column = if order == "descending" { bits_per_row - column - bits } else { column };
            let x = column as f64 * bit_width + 1.0;
            let width = bits as f64 * bit_width - padding_x;
            write!(svg,"<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" class=\"packetBlock\"></rect><text x=\"{}\" y=\"{}\" class=\"packetLabel\" dominant-baseline=\"middle\" text-anchor=\"middle\">{}</text>",number(x),number(y),number(width),number(row_height),number(x+width/2.0),number(y+row_height/2.0),escape(&crate::text::sanitize::text_value(&field.label))).unwrap();
            if show_bits {
                let single = bits == 1;
                let (leading, trailing) = if order == "descending" {
                    (field.end, field.start)
                } else {
                    (field.start, field.end)
                };
                write!(
                    svg,
                    "<text x=\"{}\" y=\"{}\" class=\"packetByte start\" dominant-baseline=\"auto\" text-anchor=\"{}\">{leading}</text>",
                    number(x + if single { width / 2.0 } else { 0.0 }),
                    number(y - 2.0),
                    if single { "middle" } else { "start" }
                )
                .unwrap();
                if !single {
                    write!(
                        svg,
                        "<text x=\"{}\" y=\"{}\" class=\"packetByte end\" dominant-baseline=\"auto\" text-anchor=\"end\">{trailing}</text>",
                        number(x + width),
                        number(y - 2.0)
                    )
                    .unwrap();
                }
            }
        }
        svg.push_str("</g>");
    }
    write!(
        svg,
        "<text x=\"{}\" y=\"{}\" dominant-baseline=\"middle\" text-anchor=\"middle\" class=\"packetTitle\">{}</text></svg>",
        number(width / 2.0),
        number(height - total_row_height / 2.0),
        escape(title)
    )
    .unwrap();
    Ok(svg)
}
