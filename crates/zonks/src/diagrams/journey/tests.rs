fn db(source: &str) -> anyhow::Result<super::Db<'static>> {
    crate::parse::from_source(super::parse_db_with, source, Box::leak(Box::new(serde_json::json!({}))))
}

#[test]
fn statements() {
    let d =
        db("journey\ntitle  My day\nsection Go to work\n  Make tea: 5: Me, Cat\n  Work:1\naccTitle: t\naccDescr {\n a\n}\naccDescr {}\n").unwrap();
    assert_eq!(d.title, " My day");
    assert_eq!(d.sections, ["Go to work"]);
    assert_eq!(d.tasks[0].task, "Make tea");
    assert_eq!(d.tasks[0].people, ["Me", "Cat"]);
    assert_eq!(d.tasks[1].score, 1.0);
    assert_eq!((d.acc_title.as_str(), d.acc_description.as_str()), ("t", "a"));
    // Keywords are case-insensitive; `title` needs a space.
    assert_eq!(db("JOURNEY\nTitle x\n").unwrap().title, "x");
    assert_eq!(db("journey\ntitles: 3\n").unwrap().tasks[0].task, "titles");
}

#[test]
fn errors_have_positions() {
    for (source, line, column) in [
        ("journey\n  Task without score\n", 2, 21),
        ("journey\n  a: 1; b\n", 2, 7),
        ("journeys\n", 1, 1),
    ] {
        let e = db(source).unwrap_err();
        let failure = e
            .downcast_ref::<crate::diagnostics::ParseFailure>()
            .unwrap_or_else(|| panic!("{source:?}: {e:#}"));
        assert_eq!(failure.position, Some((line, column)), "{source:?}: {e}");
    }
}

#[test]
fn legend_line_breaks_take_javascript_whitespace() {
    // U+FEFF is `\s` in JavaScript, not in Rust's Unicode `\s`.
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("journey\nsection S\n  T: 3: a<br\u{feff}>b\n", "m").unwrap();
    assert!(svg.contains(r#"<tspan x="50">a b</tspan>"#), "{svg}");
}

#[test]
fn actor_names_follow_javascript_object_keys() {
    // `Object.keys(actors)`: array indices first, numerically; `__proto__`
    // sets the prototype and leaves the legend, but its task circle draws.
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg("journey\nsection S\n  T: 3: b, 10, 2, __proto__, 01, a\n", "m").unwrap();
    let legend: Vec<&str> = svg.split("<tspan x=\"50\">").skip(1).map(|t| &t[..t.find('<').unwrap()]).collect();
    assert_eq!(legend, ["2", "10", "01", "a", "b"], "{svg}");
    assert!(svg.contains("<title>__proto__</title>"), "{svg}");
}

#[test]
fn breaking_after_an_astral_character_leaves_a_replacement_character() {
    // `brokenWord.slice(0, -1)` keeps a lone surrogate, written as U+FFFD.
    let fonts = crate::fonts::FontSet::new(vec![
        include_bytes!("../../../assets/fonts/core/NotoSans-Regular.ttf").to_vec(),
        include_bytes!("../../../fixtures/fonts/NotoSansMath-Regular.ttf").to_vec(),
    ]);
    let mut s = crate::engine::EngineSession::new(fonts);
    let word = "\u{1d400}".repeat(80);
    let svg = s.render_svg(&format!("journey\nsection S\n  T: 3: {word}\n"), "m").unwrap();
    assert!(svg.contains("\u{1d400}\u{fffd}-</tspan>"), "{svg}");
}

/// The widths of the task boxes.
fn task_widths(source: &str) -> Vec<f64> {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    svg.split("<rect ")
        .skip(1)
        .filter(|r| r[..r.find('>').unwrap()].contains("class=\"task "))
        .map(|r| {
            let at = r.find(" width=\"").unwrap() + 8;
            r[at..at + r[at..].find('"').unwrap()].parse().unwrap()
        })
        .collect()
}

const TASKS: &str = "journey\nsection S\n  Browse Features today: 3: Me\n  Go: 4: Me\n";

#[test]
fn tasks_grow_alike_with_the_widest_name() {
    let widths = task_widths(TASKS);
    assert!(widths[0] > 150.0 && widths[0] < 225.0, "{widths:?}");
    assert_eq!(widths[0], widths[1]);
    assert_eq!(task_widths("journey\nsection S\n  Go: 4: Me\n"), [150.0]);
    let long = "word ".repeat(40);
    assert_eq!(task_widths(&format!("journey\nsection S\n  {long}: 4: Me\n")), [225.0]);
}

#[test]
fn an_explicit_width_keeps_mermaids_meaning() {
    for (value, expected) in [("150", 150.0), ("120", 120.0)] {
        let widths = task_widths(&format!("---\nconfig:\n  journey:\n    width: {value}\n---\n{TASKS}"));
        assert_eq!(widths, [expected, expected], "{value}");
    }
}

/// The `(y, height)` of the task boxes.
fn task_boxes(source: &str) -> Vec<(f64, f64)> {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    let attr = |r: &str, name: &str| -> f64 {
        let at = r.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
        r[at..at + r[at..].find('"').unwrap()].parse().unwrap()
    };
    svg.split("<rect")
        .skip(1)
        .map(|r| &r[..r.find('>').unwrap()])
        .filter(|r| r.contains("class=\"task "))
        .map(|r| (attr(r, "y"), attr(r, "height")))
        .collect()
}

/// A task name that wraps to three lines at the widest task width.
const THREE_LINES: &str = "Go upstairs and check every single unread message in the team inbox before standup";

#[test]
fn boxes_grow_with_the_most_wrapped_lines() {
    // Short names keep Mermaid's 50 px boxes and row.
    assert_eq!(task_boxes("journey\nsection S\n  Go: 4: Me\n"), [(110.0, 50.0)]);
    let boxes = task_boxes(&format!("journey\nsection S\n  {THREE_LINES}: 4: Me\n  Go: 3: Me\n"));
    let (y, h) = boxes[0];
    assert!(h > 50.0 && h < 75.0, "{boxes:?}");
    assert_eq!(h, h.round());
    // All boxes alike; the task row moves down by what the sections grew.
    assert_eq!(boxes[1], (y, h));
    assert_eq!(y, 110.0 + (h - 50.0));
    // Text beyond three lines stops at the cap.
    let long = "word ".repeat(80);
    assert_eq!(task_boxes(&format!("journey\nsection S\n  {long}: 4: Me\n"))[0].1, 75.0);
}

#[test]
fn an_explicit_height_keeps_mermaids_boxes() {
    for (value, expected) in [("50", (110.0, 50.0)), ("40", (90.0, 40.0))] {
        let boxes = task_boxes(&format!(
            "---\nconfig:\n  journey:\n    height: {value}\n---\njourney\nsection S\n  {THREE_LINES}: 4: Me\n"
        ));
        assert_eq!(boxes, [expected], "{value}");
    }
}

/// The `viewBox` of a rendered journey.
fn view_box(svg: &str) -> [f64; 4] {
    let at = svg.find(" viewBox=\"").unwrap() + 10;
    let v: Vec<f64> = svg[at..at + svg[at..].find('"').unwrap()]
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect();
    [v[0], v[1], v[2], v[3]]
}

/// The title's box (left, top, right, bottom) as `render` measures it.
fn title_box(title: &str, size: &str, family: &str, x: f64) -> [f64; 4] {
    let set = crate::fonts::default();
    let book = set.book().unwrap();
    let family_list = "\"trebuchet ms\", verdana, arial, sans-serif";
    let page = book.font_or_standard(family_list, 400, false, 16.0).unwrap();
    super::measure_title(&book, (page, family_list), title, size, family, x).unwrap().unwrap()
}

fn inside(view: [f64; 4], b: [f64; 4]) -> bool {
    b[0] >= view[0] && b[1] >= view[1] && b[2] <= view[0] + view[2] && b[3] <= view[1] + view[3]
}

#[test]
fn a_large_title_grows_the_view_box() {
    // Mermaid's view box starts at y = -25 and leaves out an 80 px title.
    let source = "---\nconfig:\n  journey:\n    titleFontFamily: 'Times New Roman'\n    titleFontSize: '5rem'\n---\n\
        journey\n  title User Journey Example\n  section S\n    Sign Up: 5: John\n";
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    let view = view_box(&svg);
    let b = title_box("User Journey Example", "5rem", "Times New Roman", 150.0);
    assert!(b[1] < -25.0, "{b:?}");
    assert!(inside(view, b), "{view:?} {b:?}");
    assert_eq!(view[1], view[1].round());
    // The drawing stays where Mermaid puts it.
    assert!(svg.contains(r#"<text x="150" font-size="5rem" font-weight="bold" y="25""#), "{svg}");
}

#[test]
fn a_wide_title_widens_the_view_box() {
    let title = "Adding journey diagram functionality to mermaid";
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s
        .render_svg(&format!("journey\n  title {title}\n  section Order from website\n"), "m")
        .unwrap();
    let view = view_box(&svg);
    let b = title_box(title, "4ex", "\"trebuchet ms\", verdana, arial, sans-serif", 150.0);
    assert!(b[2] > 400.0, "{b:?}");
    assert!(inside(view, b), "{view:?} {b:?}");
    assert!(svg.contains(&format!("max-width: {}px;\"", view[2])), "{svg}");
}

#[test]
fn a_title_that_fits_keeps_mermaids_view_box() {
    let source = "journey\n  title My working day\n  section Go to work\n    Make tea: 5: Me\n    Go upstairs: 3: Me\n    \
        Do work: 1: Me, Cat\n  section Go home\n    Go downstairs: 5: Me\n    Sit down: 5: Me\n";
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    let svg = s.render_svg(source, "m").unwrap();
    assert!(
        svg.contains(r#"style="max-width: 1300px;" viewBox="0 -25 1300 540" preserveAspectRatio="xMinYMin meet" height="565""#),
        "{svg}"
    );
}

#[test]
fn the_axis_arrow_is_inside_the_view_box() {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    // Without tasks the arrow is the lowest part, and below tall boxes; the
    // title's room (the last source) held it before.
    for (source, axis, bottom) in [
        ("journey\n  section A\n  section B\n", 200.0, 208.0),
        (
            "---\nconfig:\n  journey:\n    height: 120\n---\njourney\n  section S\n    T: 5: Me\n",
            480.0,
            488.0,
        ),
        ("journey\n  title T\n", 200.0, 267.0),
    ] {
        let svg = s.render_svg(source, "m").unwrap();
        assert!(svg.contains(&format!(r#" y2="{axis}" stroke-width="4""#)), "{svg}");
        let view = view_box(&svg);
        assert_eq!(view[1] + view[3], bottom, "{source}");
    }
}

#[test]
fn title_font_sizes_resolve_as_in_a_browser() {
    let set = crate::fonts::default();
    let book = set.book().unwrap();
    let page = book.font_or_standard("sans-serif", 400, false, 16.0).unwrap();
    let x = crate::text::measure::x_height(&book, page).unwrap();
    for (value, expected) in [
        ("5rem", 80.0),
        ("2em", 32.0),
        ("150%", 24.0),
        ("12pt", 16.0),
        ("40", 40.0),
        (" 30px", 30.0),
        ("4ex", 4.0 * x),
        ("-3px", 16.0),
        ("big", 16.0),
        ("3vw", 16.0),
    ] {
        assert_eq!(super::title_font_size(value, &book, page), expected, "{value}");
    }
}

#[test]
fn title_attributes_a_browser_ignores_keep_the_render() {
    // An invalid family inherits the page's; an absurd size keeps
    // Mermaid's view box.
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    for (key, value) in [("titleFontFamily", "'\"'"), ("titleFontFamily", "''"), ("titleFontSize", "'999999px'")] {
        let source = format!("---\nconfig:\n  journey:\n    {key}: {value}\n---\njourney\n title Hello\n section S\n  T: 3: Me\n");
        let svg = s.render_svg(&source, "m").unwrap_or_else(|e| panic!("{key}: {e:#}"));
        assert!(svg.contains("viewBox=\"0 -25 500 540\""), "{key} {value}: {svg}");
    }
}

/// Mermaid 13: an `actorColours` list replaces the defaults, cycling from
/// the first actor (Mermaid 12.4.1 appended it to the six defaults).
#[test]
fn actor_colours_replace_the_defaults() {
    let fills = |source: &str| -> Vec<String> {
        let mut s = crate::engine::EngineSession::new(crate::fonts::default());
        let svg = s.render_svg(source, "m").unwrap();
        // The legend's circles come first, one per actor.
        svg.split("<circle ")
            .skip(1)
            .take(3)
            .map(|c| {
                let at = c.find(" fill=\"").unwrap() + 7;
                c[at..at + c[at..].find('"').unwrap()].to_owned()
            })
            .collect()
    };
    let body = "journey\nsection S\n  T: 3: A, B, C\n";
    assert_eq!(fills(body), ["#8FBC8F", "#7CFC00", "#00FFFF"]);
    let set = format!("---\nconfig:\n  journey:\n    actorColours: ['#ff0000', '#00ff00']\n---\n{body}");
    assert_eq!(fills(&set), ["#ff0000", "#00ff00", "#ff0000"]);
}

#[test]
fn the_painter_writes_mermaid_13s_structure() {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    s.set_embed_fonts(false);
    let svg = s.render_svg("journey\n  section S\n    Tea: 5: Me\n", "m").unwrap();
    assert!(!svg.contains("<style") && !svg.contains("<marker") && !svg.contains("<defs"), "{svg}");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    assert_eq!(doc.root_element().attribute("class"), Some("mermaid mermaid-journey"));
    let class = |c: &str| doc.descendants().find(|n| n.attribute("class") == Some(c)).unwrap();
    // `line{stroke:${textColor}}` over the line's own stroke; the id as `data-id`.
    let line = class("task-line");
    assert_eq!((line.attribute("data-id"), line.attribute("stroke")), (Some("task0"), Some("#333")));
    assert_eq!(class("face").attribute("fill"), Some("#FFF8DC"));
    assert_eq!(class("task task-type-0").attribute("fill"), Some("#ECECFF"));
    // The axis arrowhead in place: a stroke-width-4 copy at the line's end.
    let marker = class("marker");
    assert!(marker.attribute("transform").unwrap().starts_with("matrix(4,0,0,4,"), "{svg}");
    assert_eq!(marker.prev_sibling_element().unwrap().tag_name().name(), "line");
}
