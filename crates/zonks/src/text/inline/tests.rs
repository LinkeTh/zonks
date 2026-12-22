use super::*;
use crate::engine::{IconData, IconPackData};

fn book() -> FontBook<'static> {
    static SET: std::sync::LazyLock<crate::fonts::FontSet> = std::sync::LazyLock::new(crate::fonts::default);
    SET.book().unwrap()
}

/// A made-up `fa7-solid` pack with a square `car`.
fn packs() -> IconPacks {
    let icons = [(
        "car".to_owned(),
        IconData {
            body: "<path fill=\"currentColor\" d=\"M0 0h10v10H0z\"/>".to_owned(),
            width: None,
            height: None,
            left: None,
            top: None,
        },
    )]
    .into_iter()
    .collect();
    let map: crate::engine::PackMap = [(
        "fa7-solid".to_owned(),
        IconPackData {
            prefix: "fa7-solid".to_owned(),
            width: 10,
            height: 10,
            left: None,
            top: None,
            icons,
        },
    )]
    .into_iter()
    .collect();
    IconPacks::new(map.into())
}

const FONT: LabelFont<'static> = LabelFont {
    family: "sans-serif",
    size: 16.0,
    weight: 400,
    italic: false,
};

#[test]
fn finds_formulas_and_icon_references() {
    assert!(has_boxes("a $$x^2$$ b"));
    assert!(has_boxes("fa:fa-car"));
    assert!(has_boxes("go fab:fa-github-alt!"));
    for plain in ["$$ alone", "fa:car", "fax:fa-car", "price $5", "fa:fa-"] {
        assert!(!has_boxes(plain), "{plain}");
    }
    let spans = icon_spans("x fas:fa-car fa:fa-bus-2.");
    assert_eq!(spans, vec![(2, 12, "fas", "car"), (13, 24, "fa", "bus-2")]);
}

#[test]
fn plain_labels_are_left_to_the_family() {
    let book = book();
    assert!(label(&book, &packs(), FONT, &["Dogs", "Cats"], Lines::default()).unwrap().is_none());
}

#[test]
fn formulas_and_icons_are_inline_boxes() {
    let book = book();
    let packs = packs();
    let (laid, warnings) = crate::engine::collect_warnings(|| label(&book, &packs, FONT, &["Area $$x^2$$ fa:fa-car"], Lines::default()));
    assert!(warnings.is_empty(), "{warnings:?}");
    let laid = laid.unwrap().expect("a label with boxes");
    let line = &laid.lines[0];
    let images: Vec<_> = line.runs.iter().filter_map(|r| r.paint.image.as_ref()).collect();
    assert_eq!(images.len(), 2);
    assert!(matches!(images[0].source, ImageSource::Formula(_)));
    assert!(matches!(images[1].source, ImageSource::Icon(_)));
    // The icon's box is 1.25em wide (the Font Awesome fallback pack).
    assert_eq!(images[1].width, 20.0);
    let plain = crate::text::measure::advance(&book, book.font("sans-serif", 400, false, 16.0).unwrap(), "Area").unwrap();
    assert!(laid.width > plain + images[0].width + 20.0, "{} {plain}", laid.width);
}

#[test]
fn what_does_not_draw_stays_text_with_a_warning() {
    let book = book();
    let none = IconPacks::new(Default::default());
    let (laid, warnings) = crate::engine::collect_warnings(|| label(&book, &none, FONT, &["fa:fa-car $$\\notacommand$$"], Lines::default()));
    assert!(laid.unwrap().is_none());
    let kinds: Vec<_> = warnings.iter().map(|w| w.kind).collect();
    assert!(kinds.contains(&crate::engine::WarningKind::MissingIcon), "{warnings:?}");
    assert!(kinds.contains(&crate::engine::WarningKind::UnrenderedMath), "{warnings:?}");
}

#[test]
fn placed_labels_take_the_texts_anchor() {
    let book = book();
    let laid = label(&book, &packs(), FONT, &["$$x$$"], Lines::default()).unwrap().unwrap();
    let middle = Placed {
        x: 100.0,
        y: 50.0,
        anchor: Anchor::Middle,
        baseline: Baseline::Middle,
        ..Placed::default()
    };
    let b = middle.bounds(&laid);
    assert!((b.x + b.w / 2.0 - 100.0).abs() < 1e-9 && (b.y + b.h / 2.0 - 50.0).abs() < 1e-9);
    let end = Placed {
        anchor: Anchor::End,
        ..middle
    };
    assert!((end.bounds(&laid).x + laid.width - 100.0).abs() < 1e-9);
    let mut dom = Dom::new("svg");
    let root = Dom::ROOT;
    append(
        &mut dom,
        root,
        &laid,
        &Placed {
            class: "pieTitleText",
            color: Some("red"),
            ..middle
        },
    )
    .unwrap();
    let svg = dom.markup(root);
    assert!(
        svg.contains("class=\"pieTitleText\"") && svg.contains("role=\"math\"") && svg.contains("fill: red"),
        "{svg}"
    );
}
