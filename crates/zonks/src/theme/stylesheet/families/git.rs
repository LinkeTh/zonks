//! The values `diagrams/git/styles.js` fills into its rules, as the paint
//! of each element kind the git graph's painter writes
//! (`diagrams::git::paint`): per-branch colours, from the git colour
//! variables or, under the redux and neo themes, from the node border and
//! the colour themes' palette. Every rule selects one class; the indexed
//! rules (`commit${i}` …) all come before the fixed ones (`.commit-merge`
//! …), so an element with one of each takes the indexed rule's paint under
//! the fixed one's.
use crate::output::paint::Paint;
use crate::theme::stylesheet::{Options, Shared, filled as value};
use crate::theme::vars::Key;
use crate::theme::vars::Res;
use crate::theme::vars::key as K;
use crate::theme::vars::{V, index, length, nullish, number, to_string, upto};

const REDUX_GEOMETRY: [&str; 4] = ["redux", "redux-dark", "redux-color", "redux-dark-color"];
const COLOR_THEMES: [&str; 2] = ["redux-color", "redux-dark-color"];
const NEO: [&str; 2] = ["neo", "neo-dark"];
const DARK: [&str; 4] = ["dark", "redux-dark", "redux-dark-color", "neo-dark"];

/// The rules of one colour index `i`.
#[derive(Debug, Default, Clone)]
pub(crate) struct Slot {
    /// `.branch-label${i}`.
    pub(crate) branch_label: Paint,
    /// `.commit${i}`.
    pub(crate) commit: Paint,
    /// `.commit-highlight${i}`.
    pub(crate) highlight: Paint,
    /// `.label${i}` (a branch label's background).
    pub(crate) label: Paint,
    /// `.arrow${i}`.
    pub(crate) arrow: Paint,
}

/// The git graph's theme values for one render, by element kind.
#[derive(Debug, Default)]
pub(crate) struct Theme {
    /// `&{font-size:16px}`: the root's size when `fontSize` is not one the
    /// renderer measures with.
    pub(crate) root_font_size: Option<String>,
    /// The indexed rules, by colour index (none past the theme's limit).
    pub(crate) slots: Vec<Slot>,
    /// `.commit-bullets`.
    pub(crate) bullets: Paint,
    /// `.branch`.
    pub(crate) branch: Paint,
    /// `.commit-label`.
    pub(crate) commit_label: Paint,
    /// `.commit-label-bkg`.
    pub(crate) commit_label_bkg: Paint,
    /// `.tag-label`.
    pub(crate) tag_label: Paint,
    /// `.tag-label-bkg`.
    pub(crate) tag_label_bkg: Paint,
    /// `.tag-hole`.
    pub(crate) tag_hole: Paint,
    /// `.commit-merge`.
    pub(crate) commit_merge: Paint,
    /// `.commit-reverse`.
    pub(crate) commit_reverse: Paint,
    /// `.commit-highlight-inner`.
    pub(crate) highlight_inner: Paint,
    /// `.arrow`.
    pub(crate) arrow: Paint,
    /// `.gitTitleText`.
    pub(crate) title: Paint,
}

/// The element kind a rule selects.
#[derive(Clone, Copy)]
enum Target {
    /// A class no element of the drawing has (`.commit-id`,
    /// `.commit-cherry-pick${i}`): checked, not kept.
    None,
    Bullets,
    Branch,
    CommitLabel,
    CommitLabelBkg,
    TagLabel,
    TagLabelBkg,
    TagHole,
    CommitMerge,
    CommitReverse,
    HighlightInner,
    Arrow,
    Title,
    BranchLabelOf(usize),
    CommitOf(usize),
    HighlightOf(usize),
    LabelOf(usize),
    ArrowOf(usize),
}

/// The theme being filled: values checked and minified as the stylesheet
/// wrote them ([`value`]), each rule layered over the earlier ones of its
/// class.
struct Sheet(Theme);

impl Sheet {
    fn rule(&mut self, target: Target, declarations: &[(&str, &str)]) -> Res<()> {
        let mut values = vec![];
        for (name, v) in declarations {
            values.push((*name, value(v)?));
        }
        let pairs: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let paint = Paint::checked::<&str>(&pairs);
        let t = &mut self.0;
        if let Target::BranchLabelOf(i) | Target::CommitOf(i) | Target::HighlightOf(i) | Target::LabelOf(i) | Target::ArrowOf(i) = target
            && t.slots.len() <= i
        {
            t.slots.resize_with(i + 1, Slot::default);
        }
        let into: &mut Paint = match target {
            Target::None => return Ok(()),
            Target::BranchLabelOf(i) => &mut t.slots[i].branch_label,
            Target::CommitOf(i) => &mut t.slots[i].commit,
            Target::HighlightOf(i) => &mut t.slots[i].highlight,
            Target::LabelOf(i) => &mut t.slots[i].label,
            Target::ArrowOf(i) => &mut t.slots[i].arrow,
            Target::Bullets => &mut t.bullets,
            Target::Branch => &mut t.branch,
            Target::CommitLabel => &mut t.commit_label,
            Target::CommitLabelBkg => &mut t.commit_label_bkg,
            Target::TagLabel => &mut t.tag_label,
            Target::TagLabelBkg => &mut t.tag_label_bkg,
            Target::TagHole => &mut t.tag_hole,
            Target::CommitMerge => &mut t.commit_merge,
            Target::CommitReverse => &mut t.commit_reverse,
            Target::HighlightInner => &mut t.highlight_inner,
            Target::Arrow => &mut t.arrow,
            Target::Title => &mut t.title,
        };
        into.layer(&paint);
        Ok(())
    }
}

/// The git graph's values for the options `o` (the stylesheet's checks
/// included).
pub(crate) fn theme(o: &Options) -> Res<Theme> {
    Shared::of(o)?;
    let theme = o.config.get("theme").and_then(|t| t.as_str()).unwrap_or("");
    let neo_colors = REDUX_GEOMETRY.contains(&theme) || NEO.contains(&theme);
    let s = &mut Sheet(Theme::default());
    // `.commit-id,.commit-msg,.branch-label{…}` (no element has these
    // classes; `font-family:var(--mermaid-font-family)` names no property
    // this SVG defines).
    s.rule(
        Target::None,
        &[
            ("fill", "lightgrey"),
            ("color", "lightgrey"),
            ("font-family", "'trebuchet ms',verdana,arial,sans-serif"),
        ],
    )?;
    if neo_colors {
        colors(s, o, theme)?;
    } else {
        named_colors(s, o)?;
    }
    let pick = |neo: &str, normal: &str| {
        if neo_colors { neo.to_owned() } else { normal.to_owned() }
    };
    let weight = if neo_colors { Some(o.text(K::NOTE_FONT_WEIGHT)) } else { None };
    // The redux themes' `url(#drop-shadow)` is this SVG's filter.
    let own_shadow = format!("url({}-drop-shadow)", o.text(K::SVG_ID));
    let shadow = neo_colors.then(|| o.text(K::DROP_SHADOW).replacen("url(#drop-shadow)", &own_shadow, 1));
    let arrow = if REDUX_GEOMETRY.contains(&theme) {
        o.text(K::STROKE_WIDTH)
    } else {
        "8".into()
    };
    let merge = pick(&o.text(K::MAIN_BKG), &o.text(K::PRIMARY_COLOR));
    // The label sizes the renderer measures with (invalid ones are the
    // defaults); an invalid root size is replaced by the 16px it measures.
    let px = |key: Key, default: f64| crate::diagrams::px_size_css(o.lookup(&key), default);
    let (commit_size, tag_size) = (px(K::COMMIT_LABEL_FONT_SIZE, 10.0), px(K::TAG_LABEL_FONT_SIZE, 10.0));
    let root_font_size = crate::diagrams::px_size(o.lookup(&K::FONT_SIZE)).is_none().then(|| "16px".to_owned());
    let stroke_width = o.text(K::STROKE_WIDTH);
    let text_color = o.text(K::TEXT_COLOR);
    // `.branch{stroke-width:${strokeWidth};stroke:${branch};stroke-dasharray:${dash}}`
    s.rule(
        Target::Branch,
        &[
            ("stroke-width", &stroke_width),
            ("stroke", &to_string(&nullish(o.get(K::COMMIT_LINE_COLOR), o.get(K::LINE_COLOR)))),
            ("stroke-dasharray", &pick("4 2", "2")),
        ],
    )?;
    // `.commit-label{font-size:${commitLabelFontSize};fill:${labelFill};${weight}}`
    let label_fill = pick(&o.text(K::NODE_BORDER), &o.text(K::COMMIT_LABEL_COLOR));
    let mut label = vec![("font-size", commit_size.as_str()), ("fill", label_fill.as_str())];
    if let Some(w) = &weight {
        label.push(("font-weight", w));
    }
    s.rule(Target::CommitLabel, &label)?;
    // `.commit-label-bkg{font-size;fill:${labelBkg};opacity:${opacity}}`
    s.rule(
        Target::CommitLabelBkg,
        &[
            ("font-size", &commit_size),
            ("fill", &pick("transparent", &o.text(K::COMMIT_LABEL_BACKGROUND))),
            ("opacity", &pick("", "0.5")),
        ],
    )?;
    // `.tag-label{font-size:${tagLabelFontSize};fill:${tagLabelColor}}`
    s.rule(Target::TagLabel, &[("font-size", &tag_size), ("fill", &o.text(K::TAG_LABEL_COLOR))])?;
    // `.tag-label-bkg{fill:${tagBkg};stroke:${tagBorder};${shadow}}`
    let tag_bkg = pick(&o.text(K::MAIN_BKG), &o.text(K::TAG_LABEL_BACKGROUND));
    let tag_border = pick(&o.text(K::NODE_BORDER), &o.text(K::TAG_LABEL_BORDER));
    let mut bkg = vec![("fill", tag_bkg.as_str()), ("stroke", tag_border.as_str())];
    if let Some(shadow) = &shadow {
        bkg.push(("filter", shadow));
    }
    s.rule(Target::TagLabelBkg, &bkg)?;
    // `.tag-hole{fill:${textColor}}`
    s.rule(Target::TagHole, &[("fill", &text_color)])?;
    // `.commit-merge{stroke:${merge};fill:${merge}}`
    s.rule(Target::CommitMerge, &[("stroke", &merge), ("fill", &merge)])?;
    // `.commit-reverse{stroke:${merge};fill:${merge};stroke-width:${reverseWidth}}`
    s.rule(
        Target::CommitReverse,
        &[("stroke", &merge), ("fill", &merge), ("stroke-width", &pick(&stroke_width, "3"))],
    )?;
    // `.commit-highlight-inner{stroke:${merge};fill:${merge}}`
    s.rule(Target::HighlightInner, &[("stroke", &merge), ("fill", &merge)])?;
    // `.arrow{stroke-width:${arrow};stroke-linecap:round;fill:none}`
    s.rule(Target::Arrow, &[("stroke-width", &arrow), ("stroke-linecap", "round"), ("fill", "none")])?;
    // `.gitTitleText{text-anchor:middle;font-size:18px;fill:${textColor}}`
    s.rule(Target::Title, &[("text-anchor", "middle"), ("font-size", "18px"), ("fill", &text_color)])?;
    let mut theme = std::mem::take(&mut s.0);
    theme.root_font_size = root_font_size;
    Ok(theme)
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

/// The named git colours of branch `i`: `.branch-label${i}{fill:${label}}`,
/// `.commit${i}{stroke:${git};fill:${git}}`,
/// `.commit-highlight${i}{stroke:${inv};fill:${inv}}`, `.label${i}{fill:${git}}`,
/// `.arrow${i}{stroke:${git}}`.
fn branch(s: &mut Sheet, o: &Options, i: usize) -> Res<()> {
    let ci = i % 8;
    let label = o.text(Key::name(&format!("gitBranchLabel{ci}")));
    let git = o.text(Key::name(&format!("git{ci}")));
    let inv = o.text(Key::name(&format!("gitInv{ci}")));
    s.rule(Target::BranchLabelOf(i), &[("fill", &label)])?;
    s.rule(Target::CommitOf(i), &[("stroke", &git), ("fill", &git)])?;
    s.rule(Target::HighlightOf(i), &[("stroke", &inv), ("fill", &inv)])?;
    s.rule(Target::LabelOf(i), &[("fill", &git)])?;
    s.rule(Target::ArrowOf(i), &[("stroke", &git)])
}

/// `genColor(options)` of the redux and neo themes.
fn colors(s: &mut Sheet, o: &Options, theme: &str) -> Res<()> {
    let geometry = REDUX_GEOMETRY.contains(&theme);
    let weight = geometry.then(|| o.text(K::NOTE_FONT_WEIGHT));
    let with_weight = |mut d: Vec<(&'static str, String)>| {
        if let Some(w) = &weight {
            d.push(("font-weight", w.clone()));
        }
        d
    };
    let node_border = o.text(K::NODE_BORDER);
    let main_bkg = o.text(K::MAIN_BKG);
    let stroke_width = o.text(K::STROKE_WIDTH);
    let rule = |s: &mut Sheet, target: Target, d: Vec<(&'static str, String)>| {
        let pairs: Vec<(&str, &str)> = d.iter().map(|(n, v)| (*n, v.as_str())).collect();
        s.rule(target, &pairs)
    };
    let nb = || node_border.clone();
    if NEO.contains(&theme) {
        for i in limit(o) {
            if i == 0 {
                rule(s, Target::BranchLabelOf(i), vec![("fill", nb())])?;
                rule(s, Target::CommitOf(i), vec![("stroke", nb())])?;
                rule(s, Target::HighlightOf(i), vec![("stroke", nb()), ("fill", nb())])?;
                rule(s, Target::ArrowOf(i), vec![("stroke", nb())])?;
                rule(s, Target::Bullets, vec![("fill", nb())])?;
                rule(s, Target::None, vec![("stroke", nb())])?;
                if o.truthy(K::USE_GRADIENT) {
                    let url = format!("url({}-gradient)", o.text(K::SVG_ID));
                    for j in limit(o) {
                        rule(
                            s,
                            Target::LabelOf(j),
                            vec![
                                ("fill", main_bkg.clone()),
                                ("stroke", url.clone()),
                                ("stroke-width", stroke_width.clone()),
                            ],
                        )?;
                    }
                }
            } else {
                branch_neo(s, o, i)?;
            }
        }
    } else if !COLOR_THEMES.contains(&theme) {
        for i in limit(o) {
            rule(s, Target::BranchLabelOf(i), with_weight(vec![("fill", nb())]))?;
            rule(s, Target::CommitOf(i), vec![("stroke", nb())])?;
            rule(s, Target::HighlightOf(i), vec![("stroke", nb()), ("fill", nb())])?;
            rule(
                s,
                Target::LabelOf(i),
                with_weight(vec![("fill", main_bkg.clone()), ("stroke", nb()), ("stroke-width", stroke_width.clone())]),
            )?;
            rule(s, Target::ArrowOf(i), vec![("stroke", nb())])?;
            rule(s, Target::Bullets, vec![("fill", nb())])?;
            rule(s, Target::None, vec![("stroke", nb())])?;
        }
    } else {
        let palette: V = o.config.pointer("/themeVariables/borderColorArray").cloned();
        for i in limit(o) {
            if i == 0 {
                rule(s, Target::BranchLabelOf(i), with_weight(vec![("fill", nb())]))?;
                rule(s, Target::CommitOf(i), vec![("stroke", nb())])?;
                rule(s, Target::HighlightOf(i), vec![("stroke", nb()), ("fill", main_bkg.clone())])?;
                rule(
                    s,
                    Target::LabelOf(i),
                    with_weight(vec![("fill", main_bkg.clone()), ("stroke", nb()), ("stroke-width", stroke_width.clone())]),
                )?;
                rule(s, Target::ArrowOf(i), vec![("stroke", nb())])?;
                rule(s, Target::Bullets, vec![("fill", nb())])?;
            } else {
                if matches!(palette, None | Some(serde_json::Value::Null)) {
                    return Err("TypeError: Cannot read properties of undefined (reading 'length')".into());
                }
                let color = to_string(&index(&palette, i as f64 % length(&palette)));
                let label = if DARK.contains(&theme) { main_bkg.clone() } else { color.clone() };
                rule(s, Target::BranchLabelOf(i), with_weight(vec![("fill", nb())]))?;
                rule(s, Target::CommitOf(i), vec![("stroke", color.clone()), ("fill", color.clone())])?;
                rule(s, Target::HighlightOf(i), vec![("stroke", color.clone()), ("fill", color.clone())])?;
                rule(
                    s,
                    Target::LabelOf(i),
                    vec![("fill", label), ("stroke", color.clone()), ("stroke-width", stroke_width.clone())],
                )?;
                rule(s, Target::ArrowOf(i), vec![("stroke", color)])?;
            }
        }
    }
    Ok(())
}

/// The neo themes' branch `i > 0`: the named git colours without
/// `.label${i}`.
fn branch_neo(s: &mut Sheet, o: &Options, i: usize) -> Res<()> {
    let ci = i % 8;
    let label = o.text(Key::name(&format!("gitBranchLabel{ci}")));
    let git = o.text(Key::name(&format!("git{ci}")));
    let inv = o.text(Key::name(&format!("gitInv{ci}")));
    s.rule(Target::BranchLabelOf(i), &[("fill", &label)])?;
    s.rule(Target::CommitOf(i), &[("stroke", &git), ("fill", &git)])?;
    s.rule(Target::HighlightOf(i), &[("stroke", &inv), ("fill", &inv)])?;
    s.rule(Target::ArrowOf(i), &[("stroke", &git)])
}
