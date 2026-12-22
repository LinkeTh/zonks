//! Mermaid's venn diagram (`diagrams/venn`): its grammar (`parser.rs`) into
//! `vennDB`, laid out and drawn by venn.js's `VennDiagram` ([`vennjs`]) and
//! restyled as `vennRenderer.ts` does.
mod cssom;
mod draw;
mod paint;
mod parser;
pub(crate) mod vennjs;

use crate::diagrams::label::{self, LabelText, Reader};
use crate::output::dom::{Dom, num};
use crate::parse::js_sort;
use anyhow::{Context, Result, bail};
use draw::{StyleMap, draw_areas, render_text_nodes, restyle};
use serde_json::Value;
use vennjs::Area;

/// A text node: `(sets, id, label)`.
type TextNode = (Vec<String>, String, Option<String>);
/// A style entry: `(targets, [key, value])`.
type StyleEntry = (Vec<String>, Vec<(String, String)>);

/// One subset (`VennData`).
#[derive(Clone, Debug)]
struct Subset {
    sets: Vec<String>,
    size: f64,
    label: Option<String>,
}

#[derive(Debug)]
pub(super) struct Db<'c> {
    config: &'c Value,
    title: LabelText,
    subsets: Vec<Subset>,
    texts: Vec<TextNode>,
    styles: Vec<StyleEntry>,
    known: Vec<String>,
    current_sets: Option<Vec<String>>,
}

/// `normalizeText`: trimmed, outer double quotes dropped.
fn normalize_text(t: &str) -> String {
    let trimmed = t.trim_matches(crate::parse::js_space);
    if trimmed.encode_utf16().count() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_owned()
    } else {
        trimmed.to_owned()
    }
}

impl Db<'_> {
    fn set_title(&mut self, t: &str) -> Result<(), String> {
        self.title = Reader::new(self.config, "venn").label(t).map_err(|e| format!("{e:#}"))?;
        Ok(())
    }

    /// `normalizeIdentifierList`.
    fn ids(list: &[String]) -> Vec<String> {
        list.iter().map(|i| normalize_text(i)).collect()
    }

    /// Subset ids named like `Object.prototype` members are kept: venn.js
    /// finds them through the prototype chain ([`inherited`]), which the
    /// layout, the colours and the labels follow.
    fn add_subset(&mut self, list: Vec<String>, label: Option<String>, size: Option<f64>) -> Result<(), String> {
        let mut sets = Self::ids(&list);
        js_sort(&mut sets);
        // `size ?? 10 / Math.pow(identifierList.length, 2)`.
        let size = size.unwrap_or(10.0 / (list.len() as f64 * list.len() as f64));
        self.current_sets = Some(sets.clone());
        if sets.len() == 1 && !self.known.contains(&sets[0]) {
            self.known.push(sets[0].clone());
        }
        self.subsets.push(Subset {
            sets,
            size,
            label: label.filter(|l| !l.is_empty()).map(|l| normalize_text(&l)),
        });
        Ok(())
    }

    fn add_text(&mut self, list: Vec<String>, id: &str, label: Option<String>) -> Result<(), String> {
        let mut sets = Self::ids(&list);
        js_sort(&mut sets);
        self.texts
            .push((sets, normalize_text(id), label.filter(|l| !l.is_empty()).map(|l| normalize_text(&l))));
        Ok(())
    }

    fn add_style(&mut self, list: Vec<String>, data: Vec<(String, String)>) -> Result<(), String> {
        let mut targets = Self::ids(&list);
        js_sort(&mut targets);
        // `styles[key] = …`: a repeated property keeps its first position
        // and takes the last value.
        let mut styles: Vec<(String, String)> = vec![];
        for (k, v) in data {
            let n = if v.is_empty() { v } else { normalize_text(&v) };
            match styles.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1 = n,
                None => styles.push((k, n)),
            }
        }
        self.styles.push((targets, styles));
        Ok(())
    }

    fn validate_union(&self, list: &[String]) -> Result<(), String> {
        let unknown: Vec<String> = Self::ids(list).into_iter().filter(|i| !self.known.contains(i)).collect();
        if unknown.is_empty() {
            Ok(())
        } else {
            Err(format!("unknown set identifier: {}", unknown.join(", ")))
        }
    }
}

/// `ensurePairwiseSubsets(subsets)`.
fn ensure_pairwise(subsets: &[Subset]) -> Vec<Subset> {
    let key = |s: &[String]| {
        let mut v = s.to_vec();
        js_sort(&mut v);
        v.join("|")
    };
    let mut existing: Vec<String> = subsets.iter().map(|s| key(&s.sets)).collect();
    let single = |id: &str| {
        // `new Map(… .map(s => [s.sets[0], s.size]))`: the last wins.
        subsets.iter().rev().find(|s| s.sets.len() == 1 && s.sets[0] == id).map(|s| s.size)
    };
    let mut synthetic = vec![];
    for s in subsets.iter().filter(|s| s.sets.len() >= 3) {
        let mut members = s.sets.clone();
        js_sort(&mut members);
        for i in 0..members.len() - 1 {
            for j in i + 1..members.len() {
                let pair = vec![members[i].clone(), members[j].clone()];
                let k = pair.join("|");
                if !existing.contains(&k) {
                    existing.push(k);
                    let size = match (single(&pair[0]), single(&pair[1])) {
                        (Some(a), Some(b)) => zonks_num::math::min(a, b) / 4.0,
                        _ => 2.5,
                    };
                    synthetic.push(Subset {
                        sets: pair,
                        size,
                        label: None,
                    });
                }
            }
        }
    }
    let mut out = subsets.to_vec();
    out.extend(synthetic);
    out
}

/// Whether venn.js's `id in {}` holds: `id` names an `Object.prototype`
/// member, so a plain object keyed by set ids "has" it before it is set.
pub(crate) fn inherited(id: &str) -> bool {
    OBJECT_PROTOTYPE_MEMBERS.contains(&id)
}

/// The own properties of `Object.prototype`.
pub(crate) const OBJECT_PROTOTYPE_MEMBERS: [&str; 12] = [
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

fn theme(tv: &Value, key: &str) -> Option<String> {
    match &tv[key] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// The database of a venn source.
pub(super) fn parse_db_with<'c>(code: &crate::config::Preprocessed, cfg: &'c Value) -> Result<Db<'c>> {
    let mut db = Db {
        config: cfg,
        title: LabelText::default(),
        subsets: vec![],
        texts: vec![],
        styles: vec![],
        known: vec![],
        current_sets: None,
    };
    if let Some(t) = &code.title {
        db.set_title(t).map_err(anyhow::Error::msg)?;
    }
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

pub(crate) fn render(
    source: &str,
    id: &str,
    config: &crate::config::RenderConfig,
    fonts: &crate::fonts::RenderFonts,
    icons: &crate::engine::IconPacks,
) -> Result<crate::output::Rendered> {
    let cfg = &config.resolved.config;
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    // `circles.__proto__ = …` replaces the prototype instead of keying the
    // set, and `labels.__proto__` stays `Object.prototype` whatever its
    // label: venn.js throws for every such diagram (a missing circle, or
    // `label.split is not a function`).
    if db.subsets.iter().any(|s| s.sets.iter().any(|id| id == "__proto__")) {
        bail!("venn.js fails on the set identifier \"__proto__\" (Object.prototype's accessor): Mermaid throws a TypeError");
    }
    let tv = &cfg["themeVariables"];
    let palette: Vec<String> = (1..=8).filter_map(|i| theme(tv, &format!("venn{i}"))).collect();
    let render_sets = ensure_pairwise(&db.subsets);
    // `buildStyleByKey`.
    let styles = StyleMap::new(&db.styles);
    let style_of = |key: &str, prop: &str| styles.get(key, prop);
    let vc = &cfg["venn"];
    // A value that is not a number is the default.
    let n = |key: &str, default: f64| crate::config::number_or(vc.get(key), default);
    let svg_width = n("width", 800.0);
    let svg_height = n("height", 450.0);
    let layout_padding = n("padding", 15.0);
    let use_max_width = match vc.get("useMaxWidth") {
        None | Some(Value::Null) => true,
        Some(v) => crate::config::js::truthy(v),
    };
    let scale = svg_width / 1600.0;
    let title = db.title.clone();
    let title_height = if title.is_empty() { 0.0 } else { 48.0 * scale };
    let default_text = theme(tv, "primaryTextColor").or_else(|| theme(tv, "textColor"));
    // venn.js's initial positions: the render's fixed-seed stream.
    let random = crate::random::stream();
    let mut next_random = || crate::random::unit(&random);

    // `VennDiagram().width(w).height(h - titleHeight)`: the chart's data
    // without the empty sets, padding 15.
    let height = svg_height - title_height;
    let removed: Vec<&String> = render_sets
        .iter()
        .filter(|d| d.size == 0.0 && d.sets.len() == 1)
        .map(|d| &d.sets[0])
        .collect();
    let data: Vec<Subset> = render_sets
        .iter()
        .filter(|d| !d.sets.iter().any(|s| removed.contains(&s)))
        .cloned()
        .collect();
    let areas: Vec<Area> = data.iter().map(as_area).collect();
    let (circles, centres) = if data.is_empty() {
        (vennjs_empty(), vec![])
    } else {
        let mut random_fn = &mut next_random;
        vennjs::solve(&areas, svg_width, height, 15.0, &mut random_fn)?
    };
    let paints = paint::Paints::new(cfg)?;
    let mut dom = crate::diagrams::document::painted_root(id)?;
    let svg = Dom::ROOT;
    dom.attr(svg, "viewBox", format!("0 0 {} {}", num(svg_width), num(svg_height)));
    let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
    let inline_font = |size: f64| crate::text::inline::LabelFont::new(family, size);
    let title_label = label::label(fonts.book()?, icons, inline_font(32.0 * scale), &title, Default::default())?;
    if let Some(laid) = &title_label {
        let fill = theme(tv, "vennTitleTextColor").or_else(|| theme(tv, "titleColor"));
        let at = crate::text::inline::Placed {
            x: svg_width / 2.0,
            y: 32.0 * scale,
            anchor: crate::text::inline::Anchor::Middle,
            baseline: crate::text::inline::Baseline::Middle,
            class: "venn-title",
            color: fill.as_deref(),
            ..Default::default()
        };
        let g = crate::text::inline::append(&mut dom, svg, laid, &at)?;
        paints.title(&mut dom, g);
    } else if !title.is_empty() {
        let t = dom.append(svg, "text");
        dom.text(t, &title);
        dom.attr(t, "class", "venn-title");
        dom.attr(t, "font-size", format!("{}px", num(32.0 * scale)));
        dom.attr(t, "text-anchor", "middle");
        dom.attr(t, "dominant-baseline", "middle");
        dom.attr(t, "x", "50%");
        dom.attr_num(t, "y", 32.0 * scale);
        let fill = theme(tv, "vennTitleTextColor").or_else(|| theme(tv, "titleColor"));
        dom.style(t, "fill", fill.as_deref())?;
        paints.title(&mut dom, t);
    }
    let group = dom.append(svg, "g");
    dom.attr(group, "transform", format!("translate(0, {})", num(title_height)));

    // The chart's areas.
    let labels = Reader::new(cfg, "venn");
    let mut boxed = vec![];
    let groups = draw_areas(&mut dom, group, &data, &circles, &centres, labels, &mut boxed)?;
    // `venn.layout(renderSets, {width, height, padding})` for the text
    // nodes (the full data, laid out again), after the chart as in Mermaid:
    // the chart's label errors come first.
    let all_areas: Vec<Area> = render_sets.iter().map(as_area).collect();
    let layout = if db.texts.is_empty() {
        None
    } else {
        let mut random_fn = &mut next_random;
        Some(vennjs::solve(&all_areas, svg_width, height, layout_padding, &mut random_fn)?)
    };

    // `renderTextNodes`.
    if let Some((lc, lt)) = layout.as_ref().filter(|_| !db.texts.is_empty()) {
        let debug = vc.get("useDebugLayout").is_some_and(crate::config::js::truthy);
        let text_group = render_text_nodes(
            &mut dom,
            group,
            &db,
            &render_sets,
            lc,
            lt,
            scale,
            &style_of,
            fonts.book()?,
            icons,
            labels,
            family,
            debug,
        )?;
        paints.text_node(&mut dom, text_group);
    }
    // Restyle the circles and the intersections.
    let colours = restyle(&mut dom, &data, &groups, tv, &palette, &style_of, scale, default_text.as_ref())?;
    for ((boxed, &(_, _, t)), colour) in boxed.iter().zip(&groups).zip(&colours) {
        let Some((line, x, y)) = boxed else { continue };
        if let Some(laid) = label::label(fonts.book()?, icons, inline_font(48.0 * scale), line, Default::default())? {
            let at = crate::text::inline::Placed {
                x: *x,
                y: *y,
                anchor: crate::text::inline::Anchor::Middle,
                baseline: crate::text::inline::Baseline::Middle,
                color: colour.as_deref(),
                ..Default::default()
            };
            crate::text::inline::append(&mut dom, t, &laid, &at)?;
        } else {
            // Nothing drew as a box (a formula that does not typeset, a
            // missing icon): the label's text as Mermaid writes it.
            dom.set_tag(t, "text");
            dom.attr(t, "text-anchor", "middle");
            dom.attr(t, "dy", ".35em");
            dom.attr_num(t, "x", *x);
            dom.attr_num(t, "y", *y);
            let ts = dom.append(t, "tspan");
            dom.text(ts, line);
            dom.attr_num(ts, "x", *x);
            dom.attr_num(ts, "y", *y);
            dom.attr(ts, "dy", "0.35em");
        }
    }
    for (d, &(_, p, t)) in data.iter().zip(&groups) {
        paints.area(&mut dom, (p, t), d.sets.len() == 1);
    }
    crate::diagrams::document::configure_size(&mut dom, svg, use_max_width, svg_width, svg_height);
    crate::diagrams::document::mermaid13_root(
        &mut dom,
        svg,
        cfg,
        (id, "mermaid mermaid-venn", "venn"),
        // The grammar has no accessibility statements: the title names the
        // drawing (Mermaid 13).
        &title.one_line(),
        "",
        Some(&crate::output::paint::Paint::default()),
    )?;
    Ok(dom.document(svg, true))
}

/// A subset as venn.js's area.
fn as_area(s: &Subset) -> Area {
    Area {
        sets: s.sets.clone(),
        size: s.size,
        weight: None,
    }
}

fn vennjs_empty() -> vennjs::Circles {
    vennjs::Circles::default()
}
