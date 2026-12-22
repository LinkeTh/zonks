//! Gantt's paint, written by the painter (Mermaid 13's SVG): each rule of
//! v12's `diagrams/gantt/styles.js` as the paint of the element kind it
//! styled, from the theme values it filled in ([`Theme`]). Where several
//! rules reach one element kind (a task bar, a task label), its function
//! layers them as the cascade ordered them: important over plain, then by
//! specificity, then by their order in the stylesheet.
use crate::output::dom::{Dom, NodeId};
use crate::output::paint::Paint;
use serde_json::Value;

/// A task's state, as its classes name it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct State {
    pub(super) active: bool,
    pub(super) done: bool,
    pub(super) crit: bool,
    pub(super) milestone: bool,
    pub(super) vert: bool,
    /// `click`: the `clickable` class.
    pub(super) clickable: bool,
}

/// Where a task's label sits: its base class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// `taskText`.
    Inside,
    /// `taskTextOutsideLeft`.
    Left,
    /// `taskTextOutsideRight`.
    Right,
}

/// The theme values gantt's stylesheet filled in, read once per render by
/// measurement and painting.
pub(super) struct Theme {
    /// `themeVariables.fontFamily`, the font labels are measured in.
    pub(super) family: String,
    var: Box<dyn Fn(&str) -> String + Send + Sync>,
    exclude: Paint,
    section: Paint,
    section_fill: [Paint; 4],
    section_title: Paint,
    section_title_fill: Paint,
    tick: Paint,
    tick_text: Paint,
    domain: Paint,
    today: Paint,
    title: Paint,
    nested_svg: Paint,
}

impl Theme {
    /// The values of the configuration's theme variables.
    pub(super) fn new(cfg: &Value) -> anyhow::Result<Self> {
        let vars = &cfg["themeVariables"];
        let nested_svg = crate::theme::stylesheet::nested_svg_paint(cfg).map_err(anyhow::Error::msg)?;
        let owned = vars.clone();
        let var = move |key: &str| crate::config::js::string_opt(owned.get(key));
        let alt = Paint::theme(&[("fill", &var("altSectionBkgColor")), ("opacity", "0.2")]);
        Ok(Self {
            family: vars["fontFamily"].as_str().unwrap_or_default().to_owned(),
            // `.exclude-range{fill:${excludeBkgColor};}`
            exclude: Paint::theme(&[("fill", &var("excludeBkgColor"))]),
            // `.section{stroke:none;opacity:0.2;}`
            section: Paint::theme(&[("stroke", "none"), ("opacity", "0.2")]),
            // `.section0{fill:${sectionBkgColor};}`, `.section2{fill:${sectionBkgColor2};}`,
            // `.section1,.section3{fill:${altSectionBkgColor};opacity:0.2;}`
            section_fill: [
                Paint::theme(&[("fill", &var("sectionBkgColor"))]),
                alt.clone(),
                Paint::theme(&[("fill", &var("sectionBkgColor2"))]),
                alt,
            ],
            // `.sectionTitle{text-anchor:start;font-family:${fontFamily};}`
            section_title: Paint::theme(&[("text-anchor", "start"), ("font-family", &var("fontFamily"))]),
            // `.sectionTitle0{fill:${titleColor};}` … `.sectionTitle3{…}`
            section_title_fill: Paint::theme(&[("fill", &var("titleColor"))]),
            // `.grid .tick{stroke:${gridColor};opacity:0.8;shape-rendering:crispEdges;}`
            tick: Paint::theme(&[("stroke", &var("gridColor")), ("opacity", "0.8"), ("shape-rendering", "crispEdges")]),
            // `.grid .tick text{font-family:${fontFamily};fill:${textColor};}`
            tick_text: Paint::theme(&[("font-family", &var("fontFamily")), ("fill", &var("textColor"))]),
            // `.grid path{stroke-width:0;}`
            domain: Paint::theme(&[("stroke-width", "0")]),
            // `.today{fill:none;stroke:${todayLineColor};stroke-width:2px;}`
            today: Paint::theme(&[("fill", "none"), ("stroke", &var("todayLineColor")), ("stroke-width", "2px")]),
            // `.titleText{text-anchor:middle;font-size:18px;fill:${titleColor};font-family:${fontFamily};}`
            title: Paint::theme(&[
                ("text-anchor", "middle"),
                ("font-size", "18px"),
                ("fill", &var("titleColor")),
                ("font-family", &var("fontFamily")),
            ]),
            nested_svg,
            var: Box::new(var),
        })
    }

    /// A theme value as the stylesheet wrote `name: ${key}`.
    fn value(&self, name: &str, key: &str) -> Paint {
        Paint::theme(&[(name, &(self.var)(key))])
    }

    /// An excluded days' rectangle (`rect.exclude-range`).
    pub(super) fn exclude(&self) -> &Paint {
        &self.exclude
    }

    /// A section's background row (`rect.section.section{n}`).
    pub(super) fn section(&self, n: Option<usize>) -> Paint {
        match n.and_then(|n| self.section_fill.get(n)) {
            Some(fill) => self.section.clone().over(fill),
            None => self.section.clone(),
        }
    }

    /// A section title (`text.sectionTitle.sectionTitle{n}`).
    pub(super) fn section_title(&self, n: Option<usize>) -> Paint {
        if n.is_some_and(|n| n < 4) {
            self.section_title.clone().over(&self.section_title_fill)
        } else {
            self.section_title.clone()
        }
    }

    /// An axis tick's group (`.grid .tick`).
    pub(super) fn tick(&self) -> &Paint {
        &self.tick
    }

    /// An axis tick's text (`.grid .tick text`).
    pub(super) fn tick_text(&self) -> &Paint {
        &self.tick_text
    }

    /// An axis' domain path (`.grid path`).
    pub(super) fn domain(&self) -> &Paint {
        &self.domain
    }

    /// The today marker's group and line (`.today`).
    pub(super) fn today(&self) -> &Paint {
        &self.today
    }

    /// The title (`.titleText`, its text or an inline label's group).
    pub(super) fn title(&self) -> &Paint {
        &self.title
    }

    /// A task's bar (`rect.task`, its state class `{state}{n}`,
    /// `milestone`, `vert`, `clickable`); `n` the section style number
    /// (rules exist for 0 to 3).
    pub(super) fn task(&self, s: State, n: Option<usize>) -> Paint {
        let n = n.filter(|n| *n < 4);
        let v = |name: &str, key: &str| self.value(name, key);
        // `.task{stroke-width:2;}`
        let mut paint = Paint::theme(&[("stroke-width", "2")]);
        if n.is_some() {
            paint = paint.over(&match (s.active, s.done, s.crit) {
                // `.active0…{fill:${activeTaskBkgColor};stroke:${activeTaskBorderColor};}`,
                // `.activeCrit0…{stroke:${critBorderColor};fill:${activeTaskBkgColor};stroke-width:2;}`
                (true, _, false) => v("fill", "activeTaskBkgColor").over(&v("stroke", "activeTaskBorderColor")),
                (true, _, true) => v("stroke", "critBorderColor")
                    .over(&v("fill", "activeTaskBkgColor"))
                    .over(&Paint::theme(&[("stroke-width", "2")])),
                // `.done0…{stroke:${doneTaskBorderColor};fill:${doneTaskBkgColor};stroke-width:2;}`,
                // `.doneCrit0…{stroke:${critBorderColor};fill:${doneTaskBkgColor};stroke-width:2;cursor:pointer;shape-rendering:crispEdges;}`
                (false, true, false) => v("stroke", "doneTaskBorderColor")
                    .over(&v("fill", "doneTaskBkgColor"))
                    .over(&Paint::theme(&[("stroke-width", "2")])),
                (false, true, true) => v("stroke", "critBorderColor").over(&v("fill", "doneTaskBkgColor")).over(&Paint::theme(&[
                    ("stroke-width", "2"),
                    ("cursor", "pointer"),
                    ("shape-rendering", "crispEdges"),
                ])),
                // `.crit0…{stroke:${critBorderColor};fill:${critBkgColor};stroke-width:2;}`
                (false, false, true) => v("stroke", "critBorderColor")
                    .over(&v("fill", "critBkgColor"))
                    .over(&Paint::theme(&[("stroke-width", "2")])),
                // `.task0,.task1,.task2,.task3{fill:${taskBkgColor};stroke:${taskBorderColor};}`
                (false, false, false) => v("fill", "taskBkgColor").over(&v("stroke", "taskBorderColor")),
            });
        }
        if s.milestone {
            // `.milestone{transform:rotate(45deg) scale(0.8,0.8);}`
            paint = paint.over(&Paint::theme(&[("transform", "rotate(45deg) scale(0.8,0.8)")]));
        }
        if s.vert {
            // `.vert{stroke:${vertLineColor};}`
            paint = paint.over(&v("stroke", "vertLineColor"));
        }
        if s.clickable {
            // `.task.clickable{cursor:pointer;}` (more specific than `.doneCrit0`'s).
            paint = paint.over(&Paint::theme(&[("cursor", "pointer")]));
        }
        paint
    }

    /// A task's label (`text.taskText…`): its place, state and section
    /// style number `n`.
    pub(super) fn task_text(&self, s: State, place: Place, n: Option<usize>) -> Paint {
        let n = n.filter(|n| *n < 4);
        let v = |name: &str, key: &str| self.value(name, key);
        let family = || v("font-family", "fontFamily");
        // The plain declarations, in the stylesheet's order (the
        // `.clickable` rules' plain ones conflict with none).
        let mut paint = match place {
            // `.taskText{text-anchor:middle;font-family:${fontFamily};}`
            Place::Inside => Paint::theme(&[("text-anchor", "middle")]).over(&family()),
            // `.taskTextOutsideRight{fill:${taskTextDarkColor};text-anchor:start;font-family:${fontFamily};}`
            Place::Right => v("fill", "taskTextDarkColor")
                .over(&Paint::theme(&[("text-anchor", "start")]))
                .over(&family()),
            // `.taskTextOutsideLeft{fill:${taskTextDarkColor};text-anchor:end;}`
            Place::Left => v("fill", "taskTextDarkColor").over(&Paint::theme(&[("text-anchor", "end")])),
        };
        if s.clickable {
            // `.taskText.clickable{cursor:pointer;…;font-weight:bold;}` (and the outside ones).
            paint = paint.over(&Paint::theme(&[("cursor", "pointer"), ("font-weight", "bold")]));
        }
        if n.is_some() {
            paint = paint.over(&match place {
                // `.taskText0,…{fill:${taskTextColor};}`
                Place::Inside => v("fill", "taskTextColor"),
                // `.taskTextOutside0,…{fill:${taskTextOutsideColor};}`
                Place::Left | Place::Right => v("fill", "taskTextOutsideColor"),
            });
        }
        if s.milestone {
            // `.milestoneText{font-style:italic;}`
            paint = paint.over(&Paint::theme(&[("font-style", "italic")]));
        }
        if s.vert {
            // `.vertText{font-size:15px;text-anchor:middle;…}`
            paint = paint.over(&Paint::theme(&[("font-size", "15px"), ("text-anchor", "middle")]));
        }
        // The important fills, each with its rule's specificity (classes)
        // and place in the stylesheet; the last of the highest wins.
        let outside = place != Place::Inside;
        let dark = || v("fill", "taskTextDarkColor");
        let mut important: Vec<(u8, u8, Paint)> = vec![];
        if s.clickable {
            // `.taskText.clickable{…fill:${taskTextClickableColor}!important;…}`
            important.push((2, 4, v("fill", "taskTextClickableColor")));
        }
        if n.is_some() {
            if s.active && !s.crit {
                // `.activeText0…{fill:${taskTextDarkColor}!important;}`
                important.push((1, 12, dark()));
            }
            if s.active && s.crit {
                // `.activeCritText0…{fill:${taskTextDarkColor}!important;}`
                important.push((1, 25, dark()));
            }
            if s.done && !s.crit {
                // `.doneText0…{fill:${taskTextDarkColor}!important;}`
                important.push((1, 14, dark()));
                if outside {
                    // `.doneText0.taskTextOutsideLeft,…{fill:${taskTextOutsideColor}!important;}`
                    important.push((2, 15, v("fill", "taskTextOutsideColor")));
                }
            }
            if s.done && s.crit {
                // `.doneCritText0…{fill:${taskTextDarkColor}!important;}`
                important.push((1, 21, dark()));
                if outside {
                    // `.doneCritText0.taskTextOutsideLeft,…{fill:${taskTextOutsideColor}!important;}`
                    important.push((2, 22, v("fill", "taskTextOutsideColor")));
                }
            }
        }
        if s.vert {
            // `.vertText{…fill:${vertLineColor}!important;}`
            important.push((1, 24, v("fill", "vertLineColor")));
        }
        important.sort_by_key(|(specificity, order, _)| (*specificity, *order));
        for (_, _, p) in important {
            paint = paint.over(&p.important());
        }
        paint
    }

    /// The rules that reach an element of an inline label (drawn by
    /// `output::svg_text`): `text` the paint of the family's `<text>`
    /// (on the label's text, by its classes), and the nested icon `<svg>`'s
    /// `svg{…}`.
    pub(super) fn label_rules(&self, dom: &Dom, node: NodeId, text: Option<&Paint>) -> Option<Paint> {
        match dom.tag(node) {
            Some("svg") => Some(self.nested_svg.clone()),
            Some("text") if dom.get_attr(node, "class").is_some_and(|c| !c.is_empty()) => text.cloned(),
            _ => None,
        }
    }
}
