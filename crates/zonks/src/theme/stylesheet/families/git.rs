//! `diagrams/git/styles.js`: per-branch colours, from the git colour
//! variables or, under the redux and neo themes, from the node border and the
//! colour themes' palette.
use super::{Options, Res, Sheet};
use crate::theme::vars::Key;
use crate::theme::vars::key as K;
use crate::theme::vars::{V, index, length, nullish, number, to_string, upto};

const REDUX_GEOMETRY: [&str; 4] = ["redux", "redux-dark", "redux-color", "redux-dark-color"];
const COLOR_THEMES: [&str; 2] = ["redux-color", "redux-dark-color"];
const NEO: [&str; 2] = ["neo", "neo-dark"];
const DARK: [&str; 4] = ["dark", "redux-dark", "redux-dark-color", "neo-dark"];

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = o.config.get("theme").and_then(|t| t.as_str()).unwrap_or("");
    let neo_colors = REDUX_GEOMETRY.contains(&theme) || NEO.contains(&theme);
    s.template(
        r#".commit-id,.commit-msg,.branch-label{fill:lightgrey;color:lightgrey;font-family:'trebuchet ms',verdana,arial,sans-serif;font-family:var(--mermaid-font-family);}"#,
        o,
        &[],
    )?;
    if neo_colors {
        colors(s, o, theme)?;
    } else {
        named_colors(s, o)?;
    }
    let pick = |neo: &str, normal: &str| {
        if neo_colors { neo.to_owned() } else { normal.to_owned() }
    };
    let weight = if neo_colors {
        format!("font-weight:{};", o.text(K::NOTE_FONT_WEIGHT))
    } else {
        String::new()
    };
    let shadow = if neo_colors {
        format!("filter:{}", o.text(K::DROP_SHADOW))
    } else {
        String::new()
    };
    let arrow = if REDUX_GEOMETRY.contains(&theme) {
        o.text(K::STROKE_WIDTH)
    } else {
        "8".into()
    };
    let merge = pick(&o.text(K::MAIN_BKG), &o.text(K::PRIMARY_COLOR));
    // The label sizes the renderer measures with (invalid ones are the
    // defaults); an invalid root size is replaced by the 16px it measures.
    let px = |key: Key, default: f64| crate::diagrams::px_size_css(o.get(key).as_ref(), default);
    let (commit_size, tag_size) = (px(K::COMMIT_LABEL_FONT_SIZE, 10.0), px(K::TAG_LABEL_FONT_SIZE, 10.0));
    if crate::diagrams::px_size(o.get(K::FONT_SIZE).as_ref()).is_none() {
        s.template("&{font-size:16px;}", o, &[])?;
    }
    s.template(
        r#"
.branch{stroke-width:${strokeWidth};stroke:${branch};stroke-dasharray:${dash};}
.commit-label{font-size:${commitLabelFontSize};fill:${labelFill};${weight}}
.commit-label-bkg{font-size:${commitLabelFontSize};fill:${labelBkg};opacity:${opacity};}
.tag-label{font-size:${tagLabelFontSize};fill:${tagLabelColor};}
.tag-label-bkg{fill:${tagBkg};stroke:${tagBorder};${shadow}}
.tag-hole{fill:${textColor};}
.commit-merge{stroke:${merge};fill:${merge};}
.commit-reverse{stroke:${merge};fill:${merge};stroke-width:${reverseWidth};}
.commit-highlight-inner{stroke:${merge};fill:${merge};}
.arrow{stroke-width:${arrow};stroke-linecap:round;fill:none;}
.gitTitleText{text-anchor:middle;font-size:18px;fill:${textColor};}
"#,
        o,
        &[
            ("branch", &to_string(&nullish(o.get(K::COMMIT_LINE_COLOR), o.get(K::LINE_COLOR)))),
            ("dash", &pick("4 2", "2")),
            ("labelFill", &pick(&o.text(K::NODE_BORDER), &o.text(K::COMMIT_LABEL_COLOR))),
            ("weight", &weight),
            ("labelBkg", &pick("transparent", &o.text(K::COMMIT_LABEL_BACKGROUND))),
            ("opacity", &pick("", "0.5")),
            ("tagBkg", &pick(&o.text(K::MAIN_BKG), &o.text(K::TAG_LABEL_BACKGROUND))),
            ("tagBorder", &pick(&o.text(K::NODE_BORDER), &o.text(K::TAG_LABEL_BORDER))),
            ("shadow", &shadow),
            ("merge", &merge),
            ("reverseWidth", &pick(&o.text(K::STROKE_WIDTH), "3")),
            ("arrow", &arrow),
            ("commitLabelFontSize", &commit_size),
            ("tagLabelFontSize", &tag_size),
        ],
    )
}

/// The loop bound `i < options.THEME_COLOR_LIMIT`.
fn limit(o: &Options) -> std::ops::Range<usize> {
    upto(number(&o.get(K::THEME_COLOR_LIMIT)))
}

/// `normalTheme(options)`: branch `i` takes the git colour variables `i % 8`.
fn named_colors(s: &mut Sheet, o: &Options) -> Res<()> {
    // `Array.from({ length: THEME_COLOR_LIMIT })`.
    let n = number(&o.get(K::THEME_COLOR_LIMIT));
    let count = if n.is_nan() || n <= 0.0 { 0 } else { n as usize };
    for i in 0..count {
        branch(s, o, i)?;
    }
    Ok(())
}

/// The named git colours of branch `i`.
fn branch(s: &mut Sheet, o: &Options, i: usize) -> Res<()> {
    let ci = i % 8;
    s.template(
        r#"
.branch-label${i}{fill:${label};}
.commit${i}{stroke:${git};fill:${git};}
.commit-highlight${i}{stroke:${inv};fill:${inv};}
.label${i}{fill:${git};}
.arrow${i}{stroke:${git};}
"#,
        o,
        &[
            ("i", &i.to_string()),
            ("label", &o.text(Key::name(&format!("gitBranchLabel{ci}")))),
            ("git", &o.text(Key::name(&format!("git{ci}")))),
            ("inv", &o.text(Key::name(&format!("gitInv{ci}")))),
        ],
    )
}

/// `genColor(options)` of the redux and neo themes.
fn colors(s: &mut Sheet, o: &Options, theme: &str) -> Res<()> {
    let geometry = REDUX_GEOMETRY.contains(&theme);
    let weight = if geometry {
        format!("font-weight:{}", o.text(K::NOTE_FONT_WEIGHT))
    } else {
        String::new()
    };
    let i_text = |i: usize| i.to_string();
    if NEO.contains(&theme) {
        for i in limit(o) {
            if i == 0 {
                s.template(
                    r#"
.branch-label${i}{fill:${nodeBorder};}
.commit${i}{stroke:${nodeBorder};}
.commit-highlight${i}{stroke:${nodeBorder};fill:${nodeBorder};}
.arrow${i}{stroke:${nodeBorder};}
.commit-bullets{fill:${nodeBorder};}
.commit-cherry-pick${i}{stroke:${nodeBorder};}
"#,
                    o,
                    &[("i", &i_text(i))],
                )?;
                if o.truthy(K::USE_GRADIENT) {
                    for j in limit(o) {
                        s.template(
                            ".label${j}{fill:${mainBkg};stroke:url(${svgId}-gradient);stroke-width:${strokeWidth};}",
                            o,
                            &[("j", &i_text(j))],
                        )?;
                    }
                }
            } else {
                let ci = i % 8;
                s.template(
                    r#"
.branch-label${i}{fill:${label};}
.commit${i}{stroke:${git};fill:${git};}
.commit-highlight${i}{stroke:${inv};fill:${inv};}
.arrow${i}{stroke:${git};}
"#,
                    o,
                    &[
                        ("i", &i_text(i)),
                        ("label", &o.text(Key::name(&format!("gitBranchLabel{ci}")))),
                        ("git", &o.text(Key::name(&format!("git{ci}")))),
                        ("inv", &o.text(Key::name(&format!("gitInv{ci}")))),
                    ],
                )?;
            }
        }
    } else if !COLOR_THEMES.contains(&theme) {
        for i in limit(o) {
            s.template(
                r#"
.branch-label${i}{fill:${nodeBorder};${weight}}
.commit${i}{stroke:${nodeBorder};}
.commit-highlight${i}{stroke:${nodeBorder};fill:${nodeBorder};}
.label${i}{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth};${weight}}
.arrow${i}{stroke:${nodeBorder};}
.commit-bullets{fill:${nodeBorder};}
.commit-cherry-pick${i}{stroke:${nodeBorder};}
"#,
                o,
                &[("i", &i_text(i)), ("weight", &weight)],
            )?;
        }
    } else {
        let palette: V = o.config.pointer("/themeVariables/borderColorArray").cloned();
        for i in limit(o) {
            if i == 0 {
                s.template(
                    r#"
.branch-label${i}{fill:${nodeBorder};${weight}}
.commit${i}{stroke:${nodeBorder};}
.commit-highlight${i}{stroke:${nodeBorder};fill:${mainBkg};}
.label${i}{fill:${mainBkg};stroke:${nodeBorder};stroke-width:${strokeWidth};${weight}}
.arrow${i}{stroke:${nodeBorder};}
.commit-bullets{fill:${nodeBorder};}
"#,
                    o,
                    &[("i", &i_text(i)), ("weight", &weight)],
                )?;
            } else {
                if matches!(palette, None | Some(serde_json::Value::Null)) {
                    return Err("TypeError: Cannot read properties of undefined (reading 'length')".into());
                }
                let color = to_string(&index(&palette, i as f64 % length(&palette)));
                let label = if DARK.contains(&theme) { o.text(K::MAIN_BKG) } else { color.clone() };
                s.template(
                    r#"
.branch-label${i}{fill:${nodeBorder};${weight}}
.commit${i}{stroke:${color};fill:${color};}
.commit-highlight${i}{stroke:${color};fill:${color};}
.label${i}{fill:${label};stroke:${color};stroke-width:${strokeWidth};}
.arrow${i}{stroke:${color};}
"#,
                    o,
                    &[("i", &i_text(i)), ("weight", &weight), ("color", &color), ("label", &label)],
                )?;
            }
        }
    }
    Ok(())
}
