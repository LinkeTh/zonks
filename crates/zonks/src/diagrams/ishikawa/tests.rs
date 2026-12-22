use super::*;
use crate::config::{ConfigState, RenderConfig};

fn label_boxes(source: &str) -> Vec<Rect> {
    let init = serde_json::json!({});
    let mut state = ConfigState::new();
    state.initialize(&init).unwrap();
    let resolved = crate::config::Resolved::render(&state, source).unwrap();
    let config = RenderConfig { user: init, resolved };
    draw(
        source,
        "id",
        &config,
        &crate::fonts::RenderFonts::new(&crate::fonts::default(), None),
        &crate::engine::IconPacks::new(Default::default()),
    )
    .unwrap()
    .1
}

#[test]
fn labels_do_not_overlap() {
    // Sibling causes (one level: they alternate above and below the spine)
    // and Mermaid's very deep e2e case.
    let flat = "ishikawa-beta\n  Problem\n  Cause A\n  Subcause A1\n  Subcause A2\n  Cause B\n  Subcause B1\n  Cause C\n";
    let nested = "ishikawa-beta\n  Problem\n  Cause A\n    Subcause A1\n    Subcause A2\n  Cause B\n    Subcause B1\n  Cause C\n";
    let deep = include_str!("../../../fixtures/ishikawa-very-deep.mmd");
    for source in [flat, nested, deep] {
        let boxes = label_boxes(source);
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{a:?} overlaps {b:?} in\n{source}");
            }
        }
    }
}

#[test]
fn empty_labels_do_not_move_pairs() {
    // An empty cause's box sits at the origin; it must not push its pair
    // left of the upper cause it shares rows with (unshifted: -191.7).
    let source = "ishikawa-beta\n  P\n  Alpha\n    a1\n  B\n  <br>\n    x1\n  D\n";
    let left = label_boxes(source).iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
    assert!(left > -200.0, "leftmost label at {left}");
}
