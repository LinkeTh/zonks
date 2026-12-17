//! Mermaid's packet diagram: the packet grammar and row splitting
//! (`parser.rs`) and the fixed-coordinate drawing of `renderer.ts`. An
//! unset `bitWidth` grows so that every field label fits
//! ([`crate::config::zonks_defaults::packet_bit_width`]).
mod parser;

use crate::config::zonks_defaults::{PACKET_LABEL_PAD, packet_bit_width};
use crate::output::Rendered;
use crate::output::dom::Dom;
use crate::svg::common::number;
use anyhow::{Context, Result, ensure};
use serde_json::Value;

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

/// The bit width at which every field's label fits its box: the measured
/// label (`.packetLabel`, the theme's font) plus [`PACKET_LABEL_PAD`] on
/// each side and the `padding_x` gap, shared by the field's bits.
fn fitting_bit_width(
    fields: &[&parser::Field],
    padding_x: f64,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
) -> Result<f64> {
    if fields.is_empty() {
        return Ok(0.0);
    }
    let theme = &config.resolved.config["themeVariables"];
    let family = theme["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let size = crate::config::js::parse_font_size(&theme["packet"]["labelFontSize"]).unwrap_or(12.0);
    let book = fonts.book()?;
    let font = book.font_or_standard(family, 400, false, size)?;
    fields.iter().try_fold(0.0_f64, |widest, field| {
        let text = crate::text::sanitize::text_value(&field.label);
        let width = crate::text::measure::svg_line_edges(book, font, &text, 0.0)?.map_or(0.0, |e| e.width);
        let bits = (field.end - field.start + 1) as f64;
        Ok(widest.max((width + 2.0 * PACKET_LABEL_PAD + padding_x) / bits))
    })
}

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<Rendered> {
    let mut dom = crate::diagrams::document::svg_root_without_default_id(id)?;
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
    let mut bit_width = setting(&cfg, "bitWidth", 32.0, 1.0)?;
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
    if !config.explicit().contains("packet.bitWidth") {
        let fields: Vec<&parser::Field> = rows.iter().flatten().collect();
        bit_width = packet_bit_width(fitting_bit_width(&fields, padding_x, config, fonts)?);
    }
    let title = db.common.title.as_str();
    let total_row_height = row_height + padding_y;
    let height = total_row_height * (rows.len() + 1) as f64 - if title.is_empty() { row_height } else { 0.0 };
    let width = bit_width * bits_per_row as f64 + 2.0;
    let root = Dom::ROOT;
    let (w, h) = (number(width), number(height));
    if max_width {
        dom.attrs(root, &[("width", "100%"), ("style", &format!("max-width: {w}px;"))]);
    } else {
        dom.attrs(root, &[("height", &h), ("width", &w)]);
    }
    let css = config.stylesheet(id)?;
    dom.attrs(
        root,
        &[
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("viewBox", &format!("0 0 {w} {h}")),
            ("role", "graphics-document document"),
            ("aria-roledescription", "packet"),
        ],
    );
    // `addSVGa11yTitleDescription`.
    let (acc_title, acc_description) = (&db.common.acc_title, &db.common.acc_description);
    if !acc_title.is_empty() {
        dom.attr(root, "aria-labelledby", format!("chart-title-{id}"));
    }
    if !acc_description.is_empty() {
        dom.attr(root, "aria-describedby", format!("chart-desc-{id}"));
    }
    if !acc_title.is_empty() {
        let t = dom.append_with(root, "title", &[("id", &format!("chart-title-{id}"))]);
        dom.text(t, acc_title);
    }
    if !acc_description.is_empty() {
        let d = dom.append_with(root, "desc", &[("id", &format!("chart-desc-{id}"))]);
        dom.text(d, acc_description);
    }
    let style = dom.append(root, "style");
    dom.text(style, &css);
    dom.append(root, "g");
    for (row, fields) in rows.iter().enumerate() {
        let g = dom.append(root, "g");
        let y = row as f64 * total_row_height + padding_y;
        for field in fields {
            let bits = field.end - field.start + 1;
            let column = field.start % bits_per_row;
            let column = if order == "descending" { bits_per_row - column - bits } else { column };
            let x = column as f64 * bit_width + 1.0;
            let width = bits as f64 * bit_width - padding_x;
            dom.append_with(
                g,
                "rect",
                &[
                    ("x", &number(x)),
                    ("y", &number(y)),
                    ("width", &number(width)),
                    ("height", &number(row_height)),
                    ("class", "packetBlock"),
                ],
            );
            let label = dom.append_with(
                g,
                "text",
                &[
                    ("x", &number(x + width / 2.0)),
                    ("y", &number(y + row_height / 2.0)),
                    ("class", "packetLabel"),
                    ("dominant-baseline", "middle"),
                    ("text-anchor", "middle"),
                ],
            );
            dom.text(label, &crate::text::sanitize::text_value(&field.label));
            if show_bits {
                let single = bits == 1;
                let (leading, trailing) = if order == "descending" {
                    (field.end, field.start)
                } else {
                    (field.start, field.end)
                };
                let start = dom.append_with(
                    g,
                    "text",
                    &[
                        ("x", &number(x + if single { width / 2.0 } else { 0.0 })),
                        ("y", &number(y - 2.0)),
                        ("class", "packetByte start"),
                        ("dominant-baseline", "auto"),
                        ("text-anchor", if single { "middle" } else { "start" }),
                    ],
                );
                dom.text(start, &leading.to_string());
                if !single {
                    let end = dom.append_with(
                        g,
                        "text",
                        &[
                            ("x", &number(x + width)),
                            ("y", &number(y - 2.0)),
                            ("class", "packetByte end"),
                            ("dominant-baseline", "auto"),
                            ("text-anchor", "end"),
                        ],
                    );
                    dom.text(end, &trailing.to_string());
                }
            }
        }
    }
    let t = dom.append_with(
        root,
        "text",
        &[
            ("x", &number(width / 2.0)),
            ("y", &number(height - total_row_height / 2.0)),
            ("dominant-baseline", "middle"),
            ("text-anchor", "middle"),
            ("class", "packetTitle"),
        ],
    );
    dom.text(t, title);
    Ok(dom.document(root, false))
}
