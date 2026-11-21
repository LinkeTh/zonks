//! Mermaid's venn diagram (`diagrams/venn`): its grammar (`parser.rs`) into
//! `vennDB`, laid out and drawn by venn.js's `VennDiagram` ([`vennjs`]) and
//! restyled as `vennRenderer.ts` does.
mod draw;
mod parser;
pub(crate) mod vennjs;

use crate::output::dom::{Dom, num};
use anyhow::{Context, Result, bail, ensure};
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
pub(super) struct Db {
    config: Value,
    title: String,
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

/// `Array.prototype.sort()` (UTF-16 code units).
fn js_sort(v: &mut [String]) {
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
}

impl Db {
    fn sanitize(&self, t: &str) -> Result<String, String> {
        crate::text::sanitize::sanitize_text(t, &self.config).map(|t| crate::text::sanitize::text_value(&t))
    }

    /// `normalizeIdentifierList`. venn.js keys plain objects by set id, so
    /// the names of `Object.prototype` members behave differently there
    /// (`__proto__` replaces the prototype; the others are inherited
    /// members); they fail explicitly.
    fn ids(list: &[String]) -> Result<Vec<String>, String> {
        list.iter()
            .map(|i| {
                let id = normalize_text(i);
                if OBJECT_PROTOTYPE_MEMBERS.contains(&id.as_str()) {
                    Err(format!("the venn set identifier {id:?} (an Object.prototype member) is not implemented"))
                } else {
                    Ok(id)
                }
            })
            .collect()
    }

    fn add_subset(&mut self, list: Vec<String>, label: Option<String>, size: Option<f64>) -> Result<(), String> {
        let mut sets = Self::ids(&list)?;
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
            label: label
                .filter(|l| !l.is_empty())
                .map(|l| crate::text::sanitize::text_value(&normalize_text(&l))),
        });
        Ok(())
    }

    fn add_text(&mut self, list: Vec<String>, id: &str, label: Option<String>) -> Result<(), String> {
        let mut sets = Self::ids(&list)?;
        js_sort(&mut sets);
        self.texts
            .push((sets, normalize_text(id), label.filter(|l| !l.is_empty()).map(|l| normalize_text(&l))));
        Ok(())
    }

    fn add_style(&mut self, list: Vec<String>, data: Vec<(String, String)>) -> Result<(), String> {
        let mut targets = Self::ids(&list)?;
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
        let unknown: Vec<String> = Self::ids(list)?.into_iter().filter(|i| !self.known.contains(i)).collect();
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
pub(super) fn parse_db_with(code: &crate::config::Preprocessed, cfg: &Value) -> Result<Db> {
    let mut db = Db {
        config: cfg.clone(),
        title: String::new(),
        subsets: vec![],
        texts: vec![],
        styles: vec![],
        known: vec![],
        current_sets: None,
    };
    if let Some(t) = &code.title {
        db.title = db.sanitize(t).map_err(anyhow::Error::msg)?;
    }
    crate::parse::langium_input_with(code, cfg, |input| parser::parse(input, &mut db))?;
    Ok(db)
}

pub(crate) fn render(source: &str, id: &str, config: &crate::config::RenderConfig, fonts: &crate::fonts::RenderFonts) -> Result<String> {
    let cfg = &config.resolved.config;
    let hand_drawn = cfg.get("look").and_then(Value::as_str) == Some("handDrawn");
    let db = parse_db_with(&*config.code_for(source)?, cfg)?;
    let tv = &cfg["themeVariables"];
    let palette: Vec<String> = (1..=8).filter_map(|i| theme(tv, &format!("venn{i}"))).collect();
    let render_sets = ensure_pairwise(&db.subsets);
    // `buildStyleByKey`.
    let styles = StyleMap::new(&db.styles);
    let style_of = |key: &str, prop: &str| styles.get(key, prop);
    let vc = &cfg["venn"];
    let n = |key: &str, default: f64| -> Result<f64> {
        match vc.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::Number(v)) => v.as_f64().context("number"),
            Some(other) => bail!("non-numeric venn.{key} {other} is not implemented"),
        }
    };
    let svg_width = n("width", 800.0)?;
    let svg_height = n("height", 450.0)?;
    let layout_padding = n("padding", 15.0)?;
    let use_max_width = match vc.get("useMaxWidth") {
        None | Some(Value::Null) => true,
        Some(v) => crate::config::js::truthy(v),
    };
    ensure!(
        !vc.get("useDebugLayout").is_some_and(crate::config::js::truthy),
        "venn useDebugLayout is not implemented"
    );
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
    // `venn.layout(renderSets, {width, height, padding})` for the text
    // nodes and the handDrawn circles (the full data, laid out again).
    let all_areas: Vec<Area> = render_sets.iter().map(as_area).collect();
    let layout = if db.texts.is_empty() && !hand_drawn {
        None
    } else {
        let mut random_fn = &mut next_random;
        Some(vennjs::solve(&all_areas, svg_width, height, layout_padding, &mut random_fn)?)
    };

    let mut dom = crate::diagrams::document::svg_root(id, &config.stylesheet(id)?)?;
    let svg = Dom::ROOT;
    dom.attr(svg, "viewBox", format!("0 0 {} {}", num(svg_width), num(svg_height)));
    if !title.is_empty() {
        let t = dom.append(svg, "text");
        dom.text(t, &title);
        dom.attr(t, "class", "venn-title");
        dom.attr(t, "font-size", format!("{}px", num(32.0 * scale)));
        dom.attr(t, "text-anchor", "middle");
        dom.attr(t, "dominant-baseline", "middle");
        dom.attr(t, "x", "50%");
        dom.attr(t, "y", num(32.0 * scale));
        let fill = theme(tv, "vennTitleTextColor").or_else(|| theme(tv, "titleColor"));
        dom.style(t, "fill", fill.as_deref())?;
    }
    let group = dom.append(svg, "g");
    dom.attr(group, "transform", format!("translate(0, {})", num(title_height)));

    // The chart's areas.
    let groups = draw_areas(&mut dom, group, &data, &circles, &centres)?;
    // `renderTextNodes`.
    if let Some((lc, lt)) = layout.as_ref().filter(|_| !db.texts.is_empty()) {
        let family = tv["fontFamily"].as_str().context("themeVariables.fontFamily")?;
        render_text_nodes(&mut dom, group, &db, &render_sets, lc, lt, scale, &style_of, fonts.book()?, family)?;
    }
    // Restyle the circles and the intersections.
    restyle(
        &mut dom,
        &data,
        &groups,
        tv,
        &palette,
        &style_of,
        scale,
        default_text.as_ref(),
        match &layout {
            // `seed: handDrawnSeed` (zonks draws an unseeded drawing
            // with seed 1, see `drawing_seed`).
            Some((circles, _)) if hand_drawn => Some((circles, crate::diagrams::graph::measure::drawing_seed(cfg)?)),
            _ => None,
        },
    )?;
    crate::diagrams::document::configure_size(&mut dom, svg, use_max_width, svg_width, svg_height);

    dom.attr(svg, "role", "graphics-document document");
    dom.attr(svg, "aria-roledescription", "venn");
    Ok(crate::diagrams::document::finish(&dom, svg))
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
