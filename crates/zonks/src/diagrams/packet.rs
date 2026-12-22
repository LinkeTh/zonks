//! Mermaid's packet diagram: the packet grammar and row splitting
//! (`parser.rs`) and the fixed-coordinate drawing of `renderer.ts`. An
//! unset `bitWidth` grows so that every field label fits
//! ([`crate::config::zonks_defaults::packet_bit_width`]).
mod paint;
mod parser;

use crate::config::zonks_defaults::{PACKET_LABEL_PAD, packet_bit_width};
use crate::diagrams::label::{self, LabelText};
use crate::output::Rendered;
use crate::output::dom::Dom;
use crate::svg::common::number;
use anyhow::{Context, Result};
use serde_json::Value;

/// A length setting as Mermaid 13 reads it (D342): a number, or a
/// numeric string as its number; a value that is not finite, below
/// `minimum` or (with `whole`) not an integer falls back to `default` with
/// an `invalid-setting` warning. zonks also caps lengths at 10000 (and
/// `bitsPerRow` at 4096) and falls back above that, with an
/// `out-of-range-setting` warning.
fn setting(config: &Value, key: &str, default: f64, minimum: f64, whole: bool) -> f64 {
    use crate::engine::{WarningKind, warn};
    let Some(value) = config.get(key) else {
        return default;
    };
    let n = match value {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if !s.trim().is_empty() => crate::config::js::number_text(s),
        _ => f64::NAN,
    };
    let wants = match (minimum, whole) {
        (_, true) => "a whole number of 1 or more",
        (m, false) if m > 0.0 => "a number of 1 or more",
        _ => "a number of 0 or more",
    };
    if !(n.is_finite() && n >= minimum && (!whole || n.fract() == 0.0)) {
        warn(
            WarningKind::InvalidSetting,
            format!("packet.{key} is {value}, not {wants}; using the default {default}."),
        );
        return default;
    }
    let cap = if key == "bitsPerRow" { 4096.0 } else { 10000.0 };
    if n > cap {
        warn(
            WarningKind::OutOfRangeSetting,
            format!("packet.{key} is {value}, above the {cap} zonks draws; using the default {default}."),
        );
        return default;
    }
    n
}

/// `packet.bitsPerRow`: a whole number from 1 to 4096 (default 32).
pub(crate) fn bits_per_row(packet: &Value) -> u64 {
    setting(packet, "bitsPerRow", 32.0, 1.0, true) as u64
}

/// The bit width at which every field's label fits its box: the measured
/// label (`.packetLabel`, the theme's font) plus [`PACKET_LABEL_PAD`] on
/// each side and the `padding_x` gap, shared by the field's bits.
fn fitting_bit_width(
    fields: &[&parser::Field],
    padding_x: f64,
    theme: &paint::Theme,
    fonts: &crate::fonts::RenderFonts,
    labels: &[Option<crate::output::svg_text::TextLabel>],
) -> Result<f64> {
    if fields.is_empty() {
        return Ok(0.0);
    }
    let book = fonts.book()?;
    let font = book.font_or_standard(&theme.family, 400, false, theme.label_size)?;
    fields.iter().zip(labels).try_fold(0.0_f64, |widest, (field, laid)| {
        let width = match laid {
            Some(laid) => laid.width,
            None => crate::text::measure::svg_line_edges(book, font, &field.label, 0.0)?.map_or(0.0, |e| e.width),
        };
        let bits = (field.end - field.start + 1) as f64;
        Ok(widest.max((width + 2.0 * PACKET_LABEL_PAD + padding_x) / bits))
    })
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<Rendered> {
    let mut dom = crate::diagrams::document::svg_root_without_default_id(id)?;
    let cfg = config.get("packet").cloned().unwrap_or_else(|| serde_json::json!({}));
    // The keys Mermaid 13 ignores (`useWidth`, `look`) and any other are
    // left out with a warning.
    if let Some(object) = cfg.as_object() {
        const KEYS: [&str; 8] = [
            "rowHeight",
            "bitWidth",
            "bitsPerRow",
            "showBits",
            "bitOrder",
            "paddingX",
            "paddingY",
            "useMaxWidth",
        ];
        for key in object.keys().filter(|k| !KEYS.contains(&k.as_str())) {
            crate::engine::warn(crate::engine::WarningKind::UnknownKey, format!("packet.{key} is not read"));
        }
    }
    let row_height = setting(&cfg, "rowHeight", 32.0, 1.0, false);
    let mut bit_width = setting(&cfg, "bitWidth", 32.0, 1.0, false);
    let bits_per_row = bits_per_row(&cfg);
    let padding_x = setting(&cfg, "paddingX", 5.0, 0.0, false);
    let mut padding_y = setting(&cfg, "paddingY", 5.0, 0.0, false);
    // `showBits` truthy and `bitOrder === 'descending'`, as Mermaid reads them.
    let show_bits = cfg.get("showBits").is_none_or(crate::config::js::truthy);
    let max_width = cfg.get("useMaxWidth").is_none_or(crate::config::js::truthy);
    if show_bits {
        padding_y += 10.0;
    }
    let order = if cfg.get("bitOrder").and_then(Value::as_str) == Some("descending") {
        "descending"
    } else {
        "ascending"
    };
    let db = parser::parse_db_with(&*config.code_for(source)?, &config.resolved.config, bits_per_row)?;
    let rows = db.words;
    use crate::text::inline;
    let vars = &config.resolved.config["themeVariables"];
    vars["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let theme = paint::Theme::new(
        &config.resolved.config,
        crate::diagrams::document::scoped_without_default_id(id, &config.resolved.config),
    )?;
    let book = fonts.book()?;
    let (label_size, title_size) = (theme.label_size, theme.title_size);
    let laid = |text: &LabelText, size: f64| label::label(book, icons, inline::LabelFont::new(&theme.family, size), text, Default::default());
    let field_labels = rows
        .iter()
        .flatten()
        .map(|field| laid(&field.label, label_size))
        .collect::<Result<Vec<_>>>()?;
    if !config.explicit().contains("packet.bitWidth") {
        let fields: Vec<&parser::Field> = rows.iter().flatten().collect();
        bit_width = packet_bit_width(fitting_bit_width(&fields, padding_x, &theme, fonts, &field_labels)?);
    }
    let mut field_labels = field_labels.into_iter();
    let title = &db.common.title;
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
    dom.attrs(
        root,
        &[
            ("xmlns", "http://www.w3.org/2000/svg"),
            ("viewBox", &format!("0 0 {w} {h}")),
            ("role", "img"),
            ("aria-roledescription", "packet"),
            ("class", "mermaid mermaid-packet"),
        ],
    );
    // The stylesheet's rules reached the root only where it was scoped.
    if theme.scoped {
        let declarations = crate::theme::stylesheet::root_declarations(&config.resolved.config).map_err(anyhow::Error::msg)?;
        crate::output::paint::Paint::checked(&declarations).write(&mut dom, root, None);
    }
    // `addSVGa11yTitleDescription`, with Mermaid 13's ids.
    let (acc_title, acc_description) = (&db.common.acc_title, &db.common.acc_description);
    if !acc_title.is_empty() {
        dom.attr(root, "aria-labelledby", format!("{id}-title"));
    }
    if !acc_description.is_empty() {
        dom.attr(root, "aria-describedby", format!("{id}-desc"));
    }
    if !acc_title.is_empty() {
        let t = dom.append_with(root, "title", &[("id", &format!("{id}-title"))]);
        dom.text(t, acc_title);
    }
    if !acc_description.is_empty() {
        let d = dom.append_with(root, "desc", &[("id", &format!("{id}-desc"))]);
        dom.text(d, acc_description);
    }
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
            let block = dom.append_with(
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
            theme.block().write(&mut dom, block, None);
            if let Some(laid) = field_labels.next().flatten() {
                let label = inline::append(
                    &mut dom,
                    g,
                    &laid,
                    &inline::Placed {
                        x: x + width / 2.0,
                        y: y + row_height / 2.0,
                        anchor: inline::Anchor::Middle,
                        baseline: inline::Baseline::Middle,
                        class: "packetLabel",
                        color: Some(&theme.label_color),
                        ..Default::default()
                    },
                )?;
                theme.label().write(&mut dom, label, None);
                crate::output::paint::inline_styles(&mut dom, label, &|d, n| (n != label).then(|| theme.label_rules(d, n)).flatten());
            } else {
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
                dom.text(label, &field.label);
                theme.label().write(&mut dom, label, None);
            }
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
                theme.byte(true).write(&mut dom, start, None);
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
                    theme.byte(false).write(&mut dom, end, None);
                }
            }
        }
    }
    if let Some(laid) = laid(title, title_size)? {
        let label = inline::append(
            &mut dom,
            root,
            &laid,
            &inline::Placed {
                x: width / 2.0,
                y: height - total_row_height / 2.0,
                anchor: inline::Anchor::Middle,
                baseline: inline::Baseline::Middle,
                class: "packetTitle",
                color: Some(&theme.title_color),
                ..Default::default()
            },
        )?;
        theme.title().write(&mut dom, label, None);
        crate::output::paint::inline_styles(&mut dom, label, &|d, n| (n != label).then(|| theme.label_rules(d, n)).flatten());
    } else {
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
        theme.title().write(&mut dom, t, None);
    }
    Ok(dom.document(root, false))
}

#[cfg(test)]
mod tests;
