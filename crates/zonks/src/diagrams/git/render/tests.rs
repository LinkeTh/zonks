use super::*;
use serde_json::json;

/// Renders `source` under `theme` with the theme variables `missing` removed,
/// as a theme lacking them would leave them.
fn render_without(theme: &str, missing: &[&str]) -> String {
    let mut state = crate::config::ConfigState::new();
    state.initialize(&json!({ "theme": theme })).unwrap();
    let mut cfg = state.effective();
    let vars = cfg["themeVariables"].as_object_mut().unwrap();
    for key in missing {
        vars.remove(*key);
    }
    vars.insert("useGradient".into(), json!(true));
    let code = crate::config::preprocess_diagram("gitGraph\n  commit\n  branch dev\n  commit\n").unwrap();
    let db = super::super::parse_db_with(&code, &cfg).unwrap();
    let set = crate::fonts::default();
    let book = set.book().unwrap();
    let theme = crate::theme::stylesheet::families::git::theme(&crate::theme::stylesheet::Options::of(&cfg, "g")).unwrap();
    Renderer::render(&db, "g", &cfg, &theme, &book).unwrap().into_string()
}

/// A colour the theme leaves unset falls back to the `default` theme's, where
/// Mermaid writes `undefined` into the attribute (jdi #279).
#[test]
fn missing_theme_colours_fall_back_to_the_default_theme() {
    let default = crate::theme::variables("default", None).unwrap().unwrap();
    let missing = ["gradientStart", "gradientStop", "filterColor", "dropShadow"];
    // The redux themes draw the drop-shadow filter; the default theme has no
    // `filterColor`, so `flood-color` is left out (SVG's black).
    let redux = render_without("redux", &missing);
    assert!(!redux.contains("undefined"), "{redux}");
    for key in ["gradientStart", "gradientStop"] {
        let color = default[key].as_str().unwrap();
        assert!(redux.contains(&format!("stop-color=\"{color}\"")), "{key}: {redux}");
    }
    assert!(redux.contains("<feDropShadow") && !redux.contains("flood-color"), "{redux}");
    // The other themes style the branch labels with the `dropShadow` filter.
    let neutral = render_without("neutral", &missing);
    assert!(!neutral.contains("undefined"), "{neutral}");
    let shadow = default["dropShadow"].as_str().unwrap();
    assert!(neutral.contains(&format!("filter=\"{shadow}\"")), "{neutral}");
    // Set variables are written as they are.
    let set = render_without("redux", &[]);
    assert!(set.contains("flood-color=\"#000000\""), "{set}");
    assert!(set.contains("stop-color=\"#0042eb\"") && set.contains("stop-color=\"#eb0042\""), "{set}");
}

/// The numeric attribute `name` of every `<tag … class="{class}…">` in
/// `svg`, in document order.
fn attrs(svg: &str, tag: &str, class: &str, name: &str) -> Vec<f64> {
    svg.split(&format!("<{tag} "))
        .skip(1)
        .map(|e| format!(" {}", &e[..e.find('>').unwrap()]))
        .filter(|e| e.contains(&format!("class=\"{class}")))
        .map(|e| {
            let at = e.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
            e[at..at + e[at..].find('"').unwrap()].parse().unwrap()
        })
        .collect()
}

fn svg(source: &str) -> String {
    let mut s = crate::engine::EngineSession::new(crate::fonts::default());
    s.render_svg(source, "m").unwrap()
}

/// The pitch between the first two commits of a left to right graph.
fn commit_pitch(source: &str) -> f64 {
    let xs = attrs(&svg(source), "circle", "commit ", "cx");
    xs[1] - xs[0]
}

/// The pitches between the branch lines (their `y1`, or `x1` top to
/// bottom).
fn lane_pitches(source: &str, axis: &str) -> Vec<f64> {
    let at = attrs(&svg(source), "line", "branch ", axis);
    at.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn neighbouring_tags_widen_the_commit_pitch() {
    // Short tags and ids keep Mermaid's 50 px.
    assert_eq!(
        commit_pitch("gitGraph\n  commit id: \"a\" tag: \"v1\"\n  commit id: \"b\" tag: \"v2\"\n"),
        50.0
    );
    // Two neighbouring tags wider than the pitch push the commits apart,
    // to whole pixels.
    let pitch = commit_pitch("gitGraph\n  commit id: \"a\" tag: \"release-1\"\n  commit id: \"b\" tag: \"release-2\"\n");
    assert!(pitch > 50.0 && pitch < 75.0, "{pitch}");
    assert_eq!(pitch, pitch.round());
    // Tags on different branches lie at different heights; a commit
    // without tag between two tagged ones doubles their room.
    let apart = "gitGraph\n  commit id: \"a\" tag: \"release-1\"\n  branch dev\n  commit id: \"b\" tag: \"release-2\"\n";
    assert_eq!(commit_pitch(apart), 50.0);
    let gap = "gitGraph\n  commit id: \"a\" tag: \"release-1\"\n  commit id: \"b\"\n  commit id: \"c\" tag: \"release-2\"\n";
    assert_eq!(commit_pitch(gap), 50.0);
}

#[test]
fn a_pair_unresolved_at_the_cap_keeps_mermaids_pitch() {
    // Tags that overlap even 75 px apart do not spread the graph.
    let long = "gitGraph\n  commit id: \"a\" tag: \"cherry-pick:abcdef|parent:123456\"\n  commit id: \"b\" tag: \"release-candidate-2\"\n";
    assert_eq!(commit_pitch(long), 50.0);
    // A resolvable pair elsewhere still sets the pitch, within the cap.
    let both = format!("{long}  commit id: \"c\" tag: \"release-1\"\n  commit id: \"d\" tag: \"release-2\"\n");
    let pitch = commit_pitch(&both);
    assert!(pitch > 50.0 && pitch <= 75.0, "{pitch}");
    assert_eq!(
        pitch,
        commit_pitch("gitGraph\n  commit id: \"c\" tag: \"release-1\"\n  commit id: \"d\" tag: \"release-2\"\n")
    );
}

#[test]
fn unrotated_labels_widen_the_commit_pitch() {
    let flat = "---\nconfig:\n  gitGraph:\n    rotateCommitLabel: false\n---\n";
    let ids = "gitGraph\n  commit id: \"Read files\"\n  commit id: \"Add picker\"\n";
    // Rotated labels lie parallel: Mermaid's pitch.
    assert_eq!(commit_pitch(ids), 50.0);
    let pitch = commit_pitch(&format!("{flat}{ids}"));
    assert!(pitch > 50.0 && pitch <= 75.0, "{pitch}");
    assert_eq!(commit_pitch(&format!("{flat}gitGraph\n  commit id: \"a\"\n  commit id: \"b\"\n")), 50.0);
}

#[test]
fn a_hanging_rotated_label_widens_its_lane() {
    let graph = |id: &str| format!("gitGraph\n  commit id: \"{id}\"\n  branch dev\n  commit id: \"b\"\n");
    assert_eq!(lane_pitches(&graph("a"), "y1"), [90.0]);
    let pitch = lane_pitches(&graph("Release baseline candidate"), "y1")[0];
    assert!(pitch > 90.0 && pitch < 135.0, "{pitch}");
    assert_eq!(pitch, pitch.round());
    // A label too long for the cap keeps Mermaid's pitch.
    assert_eq!(lane_pitches(&graph(&"word ".repeat(20)), "y1"), [90.0]);
}

#[test]
fn top_to_bottom_branch_labels_do_not_overlap() {
    let graph = |name: &str| format!("gitGraph TB:\n  commit\n  branch {name}\n  commit\n");
    // A short next label fits Mermaid's 90 + half of "main".
    let short = lane_pitches(&graph("dev"), "x1")[0];
    let long = lane_pitches(&graph("a-rather-long-branch-name"), "x1")[0];
    assert!(long > short && long <= 1.5 * short, "{short} {long}");
}
