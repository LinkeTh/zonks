//! The sequence renderer's `conf`: `config.sequence` with the whole
//! configuration assigned over it (`setConf(getConfig())`) and the
//! top-level font settings copied to the actor, note and message fonts.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

/// A font as `conf` holds it: family, size (`parseFontSize` input) and
/// weight.
#[derive(Clone, Debug)]
pub(crate) struct FontConf {
    pub(crate) family: String,
    pub(crate) size: Value,
    pub(crate) weight: Value,
}

impl FontConf {
    /// `parseFontSize(size)`: the number and its CSS spelling.
    pub(crate) fn size(&self) -> Result<(f64, String)> {
        parse_font_size(&self.size)
    }
    /// The weight's CSS spelling (`style('font-weight', w)`).
    pub(crate) fn weight_css(&self) -> String {
        match &self.weight {
            Value::Number(n) => crate::svg::common::number(n.as_f64().unwrap_or(400.0)),
            Value::String(s) => s.clone(),
            _ => "400".into(),
        }
    }
    /// The numeric weight text is measured with.
    pub(crate) fn weight(&self) -> Result<u16> {
        weight_number(&self.weight)
    }
}

fn weight_number(v: &Value) -> Result<u16> {
    Ok(match v {
        Value::Null => 400,
        Value::Number(n) => n.as_u64().filter(|w| (1..=1000).contains(w)).context("font weight")? as u16,
        Value::String(s) => match s.as_str() {
            "normal" => 400,
            "bold" => 700,
            other => other
                .parse::<u16>()
                .ok()
                .filter(|w| (1..=1000).contains(w))
                .with_context(|| format!("font weight {other:?} is not implemented"))?,
        },
        other => bail!("font weight {other} is not implemented"),
    })
}

/// `parseFontSize(fontSize)` for the pixel sizes text is measured in.
pub(crate) fn parse_font_size(v: &Value) -> Result<(f64, String)> {
    match v {
        Value::Number(n) => {
            let n = n.as_f64().context("font size")?;
            Ok((n, format!("{}px", crate::svg::common::number(n))))
        }
        Value::String(s) => {
            // `parseInt(s, 10)`, then the spelling.
            let n = crate::parse::parse_int(s, Some(10));
            ensure!(n.is_finite(), "font size {s:?} is not implemented");
            if *s == crate::svg::common::number(n) {
                return Ok((n, format!("{s}px")));
            }
            // Otherwise only an integer followed by `px`.
            let integer = s
                .trim_start_matches(crate::parse::js_space)
                .strip_suffix("px")
                .map(|b| b.strip_prefix(['+', '-']).unwrap_or(b));
            ensure!(
                integer.is_some_and(|d| d.bytes().all(|c| c.is_ascii_digit())),
                "font size {s:?} is not implemented"
            );
            Ok((n, s.clone()))
        }
        other => bail!("font size {other} is not implemented"),
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Conf {
    pub(crate) look: String,
    pub(crate) theme: String,
    pub(crate) theme_variables: Value,
    pub(crate) width: f64,
    /// The configured actor height (the renderer tracks the drawn one).
    pub(crate) height: f64,
    pub(crate) actor_margin: f64,
    pub(crate) box_margin: f64,
    pub(crate) box_text_margin: f64,
    pub(crate) note_margin: f64,
    pub(crate) activation_width: f64,
    pub(crate) diagram_margin_x: f64,
    pub(crate) diagram_margin_y: f64,
    pub(crate) label_box_width: f64,
    pub(crate) label_box_height: f64,
    pub(crate) wrap_padding: f64,
    pub(crate) bottom_margin_adj: f64,
    pub(crate) mirror_actors: bool,
    pub(crate) right_angles: bool,
    pub(crate) show_sequence_numbers: bool,
    pub(crate) force_menus: bool,
    pub(crate) hide_unused_participants: bool,
    pub(crate) use_max_width: bool,
    pub(crate) text_placement: String,
    pub(crate) actor_font: FontConf,
    pub(crate) note_font: FontConf,
    pub(crate) message_font: FontConf,
    pub(crate) message_align: String,
    pub(crate) note_align: String,
    /// `conf.sequence.labelBoxHeight` (the nested section `setConf` copied).
    pub(crate) sequence_label_box_height: Option<f64>,
}

impl Conf {
    pub(crate) fn new(config: &Value) -> Result<Self> {
        let seq = config.get("sequence").cloned().unwrap_or(Value::Null);
        // `assignWithDepth(conf, config)`: top-level keys over the section.
        let get = |key: &str| -> Value {
            match config.get(key) {
                Some(v) if key != "sequence" => v.clone(),
                _ => seq.get(key).cloned().unwrap_or(Value::Null),
            }
        };
        let num = |key: &str| -> Result<f64> {
            match get(key) {
                Value::Number(n) => n.as_f64().with_context(|| format!("sequence.{key}")),
                other => bail!("sequence.{key} {other} is not implemented"),
            }
        };
        let flag = |key: &str| -> Result<bool> {
            match get(key) {
                Value::Bool(b) => Ok(b),
                Value::Null => Ok(false),
                other => bail!("sequence.{key} {other} is not implemented"),
            }
        };
        let text = |key: &str| -> String {
            match get(key) {
                Value::String(s) => s,
                _ => String::new(),
            }
        };
        let truthy = |v: &Value| crate::config::js::truthy(v);
        let font = |prefix: &str| -> FontConf {
            let pick = |own: &str, top: &str| {
                let top = config.get(top).cloned().unwrap_or(Value::Null);
                if truthy(&top) {
                    top
                } else {
                    seq.get(own).cloned().unwrap_or(Value::Null)
                }
            };
            FontConf {
                family: match pick(&format!("{prefix}FontFamily"), "fontFamily") {
                    Value::String(s) => s,
                    _ => String::new(),
                },
                size: pick(&format!("{prefix}FontSize"), "fontSize"),
                weight: pick(&format!("{prefix}FontWeight"), "fontWeight"),
            }
        };
        let label_box_height = seq.get("labelBoxHeight").and_then(Value::as_f64);
        Ok(Self {
            look: text("look"),
            theme: text("theme"),
            theme_variables: config.get("themeVariables").cloned().unwrap_or(Value::Null),
            width: num("width")?,
            height: num("height")?,
            actor_margin: num("actorMargin")?,
            box_margin: num("boxMargin")?,
            box_text_margin: num("boxTextMargin")?,
            note_margin: num("noteMargin")?,
            activation_width: num("activationWidth")?,
            diagram_margin_x: num("diagramMarginX")?,
            diagram_margin_y: num("diagramMarginY")?,
            label_box_width: num("labelBoxWidth")?,
            label_box_height: num("labelBoxHeight")?,
            wrap_padding: num("wrapPadding")?,
            bottom_margin_adj: num("bottomMarginAdj")?,
            mirror_actors: flag("mirrorActors")?,
            right_angles: flag("rightAngles")?,
            show_sequence_numbers: flag("showSequenceNumbers")?,
            force_menus: flag("forceMenus")?,
            hide_unused_participants: get("hideUnusedParticipants") == Value::Bool(true),
            // `if (useMaxWidth)` (`?? true` when absent).
            use_max_width: match get("useMaxWidth") {
                Value::Null => true,
                v => truthy(&v),
            },
            text_placement: text("textPlacement"),
            actor_font: font("actor"),
            note_font: font("note"),
            message_font: font("message"),
            message_align: text("messageAlign"),
            note_align: text("noteAlign"),
            sequence_label_box_height: label_box_height,
        })
    }
}
