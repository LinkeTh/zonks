//! `diagrams/timeline/styles.js`: one colour section per scale colour, or the
//! redux themes' node-border sections (palette colours under the colour
//! themes).
use super::palette::{color_slot_count, is_color_theme, palette};
use super::{Options, Res, Sheet};
use crate::theme::vars::Key;
use crate::theme::vars::key as K;
use crate::theme::vars::{V, darken, is_dark, lighten, nullish, s as text, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = o.config.get("theme").and_then(|t| t.as_str()).unwrap_or("");
    let svg_id = o.text(K::SVG_ID);
    let raw_id = svg_id.strip_prefix('#').unwrap_or(&svg_id).to_owned();
    s.template(".edge{stroke-width:3;}", o, &[])?;
    let slots = color_slot_count(&o.get(K::THEME_COLOR_LIMIT), &None);
    if theme.contains("redux") {
        redux_sections(s, o, theme, &raw_id, slots)?;
    } else {
        sections(s, o, slots)?;
    }
    if o.truthy(K::USE_GRADIENT) && !raw_id.is_empty() && o.truthy(K::THEME_COLOR_LIMIT) && theme != "neutral" {
        for i in 0..slots {
            s.template(
                r#"
.section-${n}[data-look="neo"] rect,.section-${n}[data-look="neo"] path,.section-${n}[data-look="neo"] circle{fill:${mainBkg};stroke:url(#${id}-gradient);stroke-width:2;}
.section-${n}[data-look="neo"] line{stroke:url(#${id}-gradient);stroke-width:2;}
"#,
                o,
                &[("n", &(i as i64 - 1).to_string()), ("id", &raw_id)],
            )?;
        }
    }
    s.template(
        r#"
.section-root rect,.section-root path,.section-root circle{fill:${git0};}
.section-root text{fill:${gitBranchLabel0};}
.icon-container{height:100%;display:flex;justify-content:center;align-items:center;}
.edge{fill:none;}
.eventWrapper{filter:brightness(120%);}
"#,
        o,
        &[],
    )
}

/// `options.tertiaryColor ?? 'lightgray'` and `options.clusterBorder ?? '#efefef'`.
fn disabled(o: &Options) -> (String, String) {
    (
        to_string(&nullish(o.get(K::TERTIARY_COLOR), text("lightgray"))),
        to_string(&nullish(o.get(K::CLUSTER_BORDER), text("#efefef"))),
    )
}

/// `genReduxSections(options)`.
fn redux_sections(s: &mut Sheet, o: &Options, theme: &str, raw_id: &str, slots: usize) -> Res<()> {
    let dark = theme.contains("dark");
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let colors = match is_color_theme(&o.config.get("theme").cloned(), &border) {
        true => palette(&border)?,
        false => None,
    };
    let shadow = if raw_id.is_empty() {
        to_string(&nullish(o.get(K::DROP_SHADOW), text("none")))
    } else {
        format!("url(#{raw_id}-drop-shadow)")
    };
    let (disabled, disabled_text) = disabled(o);
    for i in 0..slots {
        let slot = colors.as_ref().map(|c| c[i % c.len()].clone());
        let fill = match &slot {
            Some(_) if dark => o.text(K::MAIN_BKG),
            Some(color) => color.clone(),
            None => o.text(K::MAIN_BKG),
        };
        let stroke = slot.unwrap_or_else(|| o.text(K::NODE_BORDER));
        s.template(
            r#"
.section-${n} rect,.section-${n} path,.section-${n} circle{fill:${fill};stroke:${stroke};stroke-width:${strokeWidth};filter:${shadow};}
.section-${n} text{fill:${nodeBorder};font-weight:${fontWeight};}
.node-icon-${n}{font-size:40px;color:${label};}
.section-edge-${n}{stroke:${scale};}
.edge-depth-${n}{stroke-width:${width};}
.section-${n} line{stroke:${inv};stroke-width:3;}
.lineWrapper line{stroke:${nodeBorder};stroke-width:${strokeWidth};}
.disabled,.disabled circle,.disabled text{fill:${disabled};}
.disabled text{fill:${disabledText};}
"#,
            o,
            &[
                ("n", &(i as i64 - 1).to_string()),
                ("fill", &fill),
                ("stroke", &stroke),
                ("shadow", &shadow),
                ("label", &o.text(Key::name(&format!("cScaleLabel{i}")))),
                ("scale", &o.text(Key::name(&format!("cScale{i}")))),
                ("inv", &o.text(Key::name(&format!("cScaleInv{i}")))),
                ("width", &(17 - 3 * i as i64).to_string()),
                ("disabled", &disabled),
                ("disabledText", &disabled_text),
            ],
        )?;
    }
    Ok(())
}

/// `genSections(options)`.
fn sections(s: &mut Sheet, o: &Options, slots: usize) -> Res<()> {
    // The section line colours are derived (and must be colours) but not used.
    for i in 0..slots {
        let line: V = nullish(o.get(Key::name(&format!("lineColor{i}"))), o.get(Key::name(&format!("cScaleInv{i}"))));
        if is_dark(&line)? {
            lighten(&line, 20.0)?;
        } else {
            darken(&line, 20.0)?;
        }
    }
    let (disabled, disabled_text) = disabled(o);
    for i in 0..slots {
        s.template(
            r#"
.section-${n} rect,.section-${n} path,.section-${n} circle,.section-${n} path{fill:${scale};}
.section-${n} text{fill:${label};}
.node-icon-${n}{font-size:40px;color:${label};}
.section-edge-${n}{stroke:${scale};}
.edge-depth-${n}{stroke-width:${width};}
.section-${n} line{stroke:${inv};stroke-width:3;}
.lineWrapper line{stroke:${label};}
.disabled,.disabled circle,.disabled text{fill:${disabled};}
.disabled text{fill:${disabledText};}
"#,
            o,
            &[
                ("n", &(i as i64 - 1).to_string()),
                ("label", &o.text(Key::name(&format!("cScaleLabel{i}")))),
                ("scale", &o.text(Key::name(&format!("cScale{i}")))),
                ("inv", &o.text(Key::name(&format!("cScaleInv{i}")))),
                ("width", &(17 - 3 * i as i64).to_string()),
                ("disabled", &disabled),
                ("disabledText", &disabled_text),
            ],
        )?;
    }
    Ok(())
}
