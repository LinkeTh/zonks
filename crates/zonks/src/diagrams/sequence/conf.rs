//! The sequence renderer's `conf`: `config.sequence` with the whole
//! configuration assigned over it (`setConf(getConfig())`) and the
//! top-level font settings copied to the actor, note and message fonts.
use anyhow::{Context, Result};
use serde_json::Value;

/// A font as `conf` holds it: family, size (`parseFontSize` input) and
/// weight, parsed once (text is measured and styled with them many times).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FontConf {
    pub(crate) family: String,
    /// `parseFontSize(size)`: the number and its CSS spelling.
    size: Option<(f64, String)>,
    /// The numeric weight text is measured with.
    weight: Option<u16>,
    /// The weight's CSS spelling (`style('font-weight', w)`).
    weight_css: String,
}

impl FontConf {
    fn new(family: String, size: &Value, weight: &Value) -> Self {
        let weight_css = match weight {
            Value::Number(n) => crate::svg::common::number(n.as_f64().unwrap_or(400.0)),
            Value::String(s) => s.clone(),
            _ => "400".into(),
        };
        Self {
            family,
            size: parse_font_size(size),
            weight: weight_number(weight),
            weight_css,
        }
    }
    /// `parseFontSize(size)`: the number and its CSS spelling.
    pub(crate) fn size(&self) -> Result<(f64, &str)> {
        let (n, css) = self.size.as_ref().context("sequence font size")?;
        Ok((*n, css))
    }
    /// The weight's CSS spelling (`style('font-weight', w)`).
    pub(crate) fn weight_css(&self) -> &str {
        &self.weight_css
    }
    /// The numeric weight text is measured with.
    pub(crate) fn weight(&self) -> Result<u16> {
        self.weight.context("sequence font weight")
    }
}

fn weight_number(v: &Value) -> Option<u16> {
    match v {
        Value::Null => Some(400),
        Value::Number(n) => n.as_u64().filter(|w| (1..=1000).contains(w)).map(|w| w as u16),
        Value::String(s) => match s.as_str() {
            "normal" => Some(400),
            "bold" => Some(700),
            other => other.parse::<u16>().ok().filter(|w| (1..=1000).contains(w)),
        },
        _ => None,
    }
}

/// `parseFontSize(fontSize)` for the pixel sizes text is measured in: a
/// finite, non-negative number, or a string that spells one or an integer
/// followed by `px`; `None` otherwise.
pub(crate) fn parse_font_size(v: &Value) -> Option<(f64, String)> {
    match v {
        Value::Number(n) => n
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|n| (n, format!("{}px", crate::svg::common::number(n)))),
        Value::String(s) => {
            // `parseInt(s, 10)`, then the spelling.
            let n = crate::parse::parse_int(s, Some(10));
            if !n.is_finite() || n < 0.0 {
                return None;
            }
            if *s == crate::svg::common::number(n) {
                return Some((n, format!("{s}px")));
            }
            // Otherwise only an integer followed by `px`.
            let integer = s
                .trim_start_matches(crate::parse::js_space)
                .strip_suffix("px")
                .map(|b| b.strip_prefix(['+', '-']).unwrap_or(b));
            integer.is_some_and(|d| d.bytes().all(|c| c.is_ascii_digit())).then(|| (n, s.clone()))
        }
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Conf<'c> {
    pub(crate) theme: String,
    pub(crate) theme_variables: &'c Value,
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
    /// Whether a block's label tab grows with its label
    /// ([`crate::config::zonks_defaults::sequence_label_box_width`]): the
    /// user did not set `sequence.labelBoxWidth`.
    pub(crate) label_box_grows: bool,
    pub(crate) label_box_height: f64,
    pub(crate) wrap_padding: f64,
    pub(crate) bottom_margin_adj: f64,
    pub(crate) mirror_actors: bool,
    pub(crate) right_angles: bool,
    pub(crate) show_sequence_numbers: bool,
    pub(crate) force_menus: bool,
    pub(crate) hide_unused_participants: bool,
    pub(crate) use_max_width: bool,
    pub(crate) actor_font: FontConf,
    pub(crate) note_font: FontConf,
    pub(crate) message_font: FontConf,
    /// The diagram title's font: the root's (`themeVariables.fontFamily` up
    /// to its `;`, `themeVariables.fontSize`), read by the label path.
    pub(crate) title_font: FontConf,
    pub(crate) message_align: String,
    pub(crate) note_align: String,
    /// `conf.sequence.labelBoxHeight` (the nested section `setConf` copied).
    pub(crate) sequence_label_box_height: Option<f64>,
}

impl<'c> Conf<'c> {
    /// `explicit`: the settings the user set (a set `labelBoxWidth` keeps
    /// Mermaid's fixed tab).
    pub(crate) fn new(config: &'c Value, explicit: &crate::config::Explicit) -> Result<Self> {
        static NULL: Value = Value::Null;
        let seq = config.get("sequence").unwrap_or(&NULL);
        // `assignWithDepth(conf, config)`: top-level keys over the section.
        let get = |key: &str| -> &'c Value {
            match config.get(key) {
                Some(v) if key != "sequence" => v,
                _ => seq.get(key).unwrap_or(&NULL),
            }
        };
        // A finite number needs no default (nor its path).
        let num = |key: &str| match get(key) {
            Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => n.as_f64().unwrap_or_default(),
            v => crate::config::number_or_default(Some(v), &format!("sequence.{key}")),
        };
        let flag = |key: &str| crate::config::js::truthy(get(key));
        let text = |key: &str| -> String {
            match get(key) {
                Value::String(s) => s.clone(),
                _ => String::new(),
            }
        };
        let truthy = |v: &Value| crate::config::js::truthy(v);
        // An unreadable font size or weight falls back to the section's default.
        let default = |key: &str| crate::config::default_value(&format!("sequence.{key}")).unwrap_or(&NULL);
        // A font from its family, size and weight settings: a per-key value
        // the user set wins (Mermaid 13, D132/D620), then the top-level
        // setting, then the section's. 12.4.1 let the top-level `fontSize`
        // and `fontFamily`, set by default, overwrite the per-key ones.
        // (Mermaid 13 falls back to the theme's size, 14 px under the
        // redux themes; zonks keeps the top-level default.)
        let font = |[family, size, weight]: [&str; 3]| -> FontConf {
            let pick = |own: &str, top: &str| match (explicit.get(&format!("sequence.{own}")), config.get(top)) {
                (Some(own), _) => own,
                (None, Some(top)) if truthy(top) => top,
                _ => seq.get(own).unwrap_or(&NULL),
            };
            let family = match pick(family, "fontFamily") {
                Value::String(s) => s.clone(),
                _ => String::new(),
            };
            let size = Some(pick(size, "fontSize"))
                .filter(|v| parse_font_size(v).is_some())
                .unwrap_or_else(|| default(size));
            let weight = Some(pick(weight, "fontWeight"))
                .filter(|v| weight_number(v).is_some())
                .unwrap_or_else(|| default(weight));
            FontConf::new(family, size, weight)
        };
        let label_box_height = seq.get("labelBoxHeight").and_then(Value::as_f64);
        Ok(Self {
            theme: text("theme"),
            theme_variables: config.get("themeVariables").unwrap_or(&Value::Null),
            width: num("width"),
            height: num("height"),
            actor_margin: num("actorMargin"),
            box_margin: num("boxMargin"),
            box_text_margin: num("boxTextMargin"),
            note_margin: num("noteMargin"),
            activation_width: num("activationWidth"),
            diagram_margin_x: num("diagramMarginX"),
            diagram_margin_y: num("diagramMarginY"),
            label_box_width: num("labelBoxWidth"),
            label_box_grows: !explicit.contains("sequence.labelBoxWidth"),
            label_box_height: num("labelBoxHeight"),
            wrap_padding: num("wrapPadding"),
            bottom_margin_adj: num("bottomMarginAdj"),
            mirror_actors: flag("mirrorActors"),
            right_angles: flag("rightAngles"),
            show_sequence_numbers: flag("showSequenceNumbers"),
            force_menus: flag("forceMenus"),
            hide_unused_participants: *get("hideUnusedParticipants") == Value::Bool(true),
            // `if (useMaxWidth)` (`?? true` when absent).
            use_max_width: match get("useMaxWidth") {
                Value::Null => true,
                v => truthy(v),
            },
            actor_font: font(["actorFontFamily", "actorFontSize", "actorFontWeight"]),
            note_font: font(["noteFontFamily", "noteFontSize", "noteFontWeight"]),
            message_font: font(["messageFontFamily", "messageFontSize", "messageFontWeight"]),
            title_font: {
                let tv = config.get("themeVariables").unwrap_or(&NULL);
                let family = tv.get("fontFamily").and_then(Value::as_str).unwrap_or_default();
                let family = family.split(';').next().unwrap_or(family).to_owned();
                FontConf::new(family, tv.get("fontSize").unwrap_or(&NULL), &NULL)
            },
            message_align: text("messageAlign"),
            note_align: text("noteAlign"),
            sequence_label_box_height: label_box_height,
        })
    }
}
