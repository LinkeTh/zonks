use crate::engine::WarningKind;
use serde_json::json;

/// The task bar's and label's classes and paint of `source`'s first task.
fn first_task(source: &str) -> (String, String) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    s.set_embed_fonts(false);
    s.render_svg(source, "g")
        .map(|svg| {
            assert!(!svg.contains("<style") && !svg.contains(" id=\"g-"), "{svg}");
            let bar = svg[svg.find("<rect data-id=\"a\"").unwrap()..].split('>').next().unwrap().to_owned();
            let text = svg[svg.find("<text data-id=\"a-text\"").unwrap()..].split('>').next().unwrap().to_owned();
            (bar, text)
        })
        .unwrap()
}

#[test]
fn bars_and_labels_take_their_state_paint() {
    let head = "gantt\n  dateFormat YYYY-MM-DD\n  section S\n";
    let (bar, text) = first_task(&format!(
        "{head}    Long label outside the bar :done, crit, a, 2014-01-01, 1d\n    b :b, 2014-01-01, 30d\n"
    ));
    // `.doneCrit0{stroke:${critBorderColor};fill:${doneTaskBkgColor};…}`.
    assert!(bar.contains(r##"fill="lightgrey" stroke="#ff8888" stroke-width="2""##), "{bar}");
    assert!(bar.contains("shape-rendering=\"crispEdges\""), "{bar}");
    // `.doneCritText0.taskTextOutsideRight{fill:${taskTextOutsideColor}!important}`
    // over `.doneCritText0{fill:${taskTextDarkColor}!important}`.
    assert!(text.contains(r#"fill="black""#) && text.contains(r#"text-anchor="start""#), "{text}");
    let (bar, text) = first_task(&format!("{head}    m :milestone, a, 2014-01-01, 0d\n"));
    assert!(bar.contains("style=\"transform: rotate(45deg) scale(0.8,0.8)\""), "{bar}");
    assert!(text.contains("font-style=\"italic\""), "{text}");
}

/// `source` (after the header and `dateFormat`) under `gantt` settings: the
/// SVG and the warnings' kinds and messages.
fn chart(gantt: serde_json::Value, source: &str) -> (String, Vec<(WarningKind, String)>) {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    s.set_embed_fonts(false);
    s.set_clock(Some(1_704_067_200_000)).unwrap();
    s.initialize(Some(&json!({"gantt": gantt})));
    let svg = s.render_svg(&format!("gantt\n  dateFormat YYYY-MM-DD\n{source}\n"), "g").unwrap();
    let warnings = s.warnings().iter().map(|w| (w.kind, w.message.clone())).collect();
    (svg, warnings)
}

const TASK: &str = "  A :a, 2024-01-03, 30d\n";

#[test]
fn the_weekday_setting_starts_the_weeks_unless_stated() {
    let first = |gantt: serde_json::Value, statement: &str| {
        let (svg, warnings) = chart(gantt, &format!("  tickInterval 1week\n{statement}{TASK}"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let at = svg.find(">2024-01-").unwrap();
        svg[at + 1..at + 11].to_owned()
    };
    assert_eq!(first(json!({}), ""), "2024-01-07");
    assert_eq!(first(json!({"weekday": "monday"}), ""), "2024-01-08");
    assert_eq!(first(json!({"weekday": "monday"}), "  weekday friday\n"), "2024-01-05");
    assert_eq!(first(json!({"weekday": "monday"}), "  weekday sunday\n"), "2024-01-07");
}

#[test]
fn fallbacks_warn_as_mermaid_13() {
    use WarningKind::*;
    let refs = "  B :b, after zz a, until yy\n  C :c, after a, 3 days\n  click nope href \"https://x.example\"\n";
    for (source, expected) in [
        (
            format!("{TASK}{refs}"),
            vec![
                (UnknownTarget, "\"zz\" named by `after`"),
                (UnknownTarget, "\"yy\" named by `until`"),
                (UnknownTarget, "before the `click` has the id \"nope\""),
                (InvalidValue, "task end \"3 days\""),
            ],
        ),
        (
            format!("  tickInterval 1second\n{TASK}"),
            vec![(OutOfRangeSetting, "tickInterval 1second is not used")],
        ),
        (
            "  excludes weekends\n  A :a, 2024-01-03, 2500d\n".to_owned(),
            vec![(IgnoredStatement, "excluded days are not drawn")],
        ),
        (format!("  excludes weekends\n  tickInterval 1day\n{TASK}"), vec![]),
    ] {
        let (svg, warnings) = chart(json!({}), &source);
        assert!(!svg.contains("NaN"), "{svg}");
        assert_eq!(warnings.len(), expected.len(), "{warnings:?}");
        for ((kind, message), (want, part)) in warnings.iter().zip(expected) {
            assert!(*kind == want && message.contains(part), "{warnings:?}");
        }
    }
}

#[test]
fn settings_out_of_range_are_their_defaults() {
    let (plain, _) = chart(json!({}), TASK);
    for (gantt, kind) in [
        (json!({"barHeight": -5}), WarningKind::OutOfRangeSetting),
        (json!({"topPadding": -1}), WarningKind::OutOfRangeSetting),
        (json!({"useWidth": -100}), WarningKind::OutOfRangeSetting),
        (json!({"numberSectionStyles": 0}), WarningKind::OutOfRangeSetting),
        (json!({"fontSize": 0}), WarningKind::InvalidSetting),
        (json!({"sectionFontSize": "big"}), WarningKind::InvalidSetting),
    ] {
        let (svg, warnings) = chart(gantt.clone(), TASK);
        assert_eq!(svg, plain, "{gantt}");
        assert!(matches!(&warnings[..], [(k, _)] if *k == kind), "{gantt}: {warnings:?}");
    }
    // Font sizes take CSS lengths.
    let (svg, warnings) = chart(json!({"fontSize": "1.5em"}), TASK);
    assert!(warnings.is_empty() && svg.contains("font-size=\"24\""), "{warnings:?} {svg}");
}
