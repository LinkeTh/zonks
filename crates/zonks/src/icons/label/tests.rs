use super::*;
use crate::engine::{IconData, IconPackData};

/// A test icon: its name, body and own width.
type TestIcon<'a> = (&'a str, &'a str, Option<u32>);

/// Made-up packs (not Font Awesome's outlines).
fn packs(entries: &[(&str, u32, u32, &[TestIcon])]) -> IconPacks {
    let map: crate::engine::PackMap = entries
        .iter()
        .map(|(name, width, height, icons)| {
            let icons = icons
                .iter()
                .map(|(icon, body, w)| {
                    (
                        (*icon).to_owned(),
                        IconData {
                            body: (*body).to_owned(),
                            width: *w,
                            height: None,
                            left: None,
                            top: None,
                        },
                    )
                })
                .collect();
            (
                (*name).to_owned(),
                IconPackData {
                    prefix: (*name).to_owned(),
                    width: *width,
                    height: *height,
                    left: None,
                    top: None,
                    icons,
                },
            )
        })
        .collect();
    IconPacks::new(map.into())
}

const SQUARE: &str = "<path fill=\"currentColor\" d=\"M10 10h20v20H10z\"/>";

#[test]
fn references_follow_replace_icon_substring_classes() {
    assert_eq!(reference("fa fa-car"), Some(("fa", "car")));
    assert_eq!(reference(" fab  fa-git-x "), Some(("fab", "git-x")));
    for class in ["fa", "fa fa-", "fax fa-car", "fa car", "fa fa-car x", "fa fa-c<r"] {
        assert_eq!(reference(class), None, "{class}");
    }
}

#[test]
fn registered_prefix_packs_come_first_then_font_awesome_free() {
    let packs = packs(&[
        ("fa", 30, 20, &[("wide", SQUARE, None)]),
        ("fa7-solid", 40, 40, &[("car", SQUARE, None), ("wide", SQUARE, None)]),
        ("fa7-brands", 40, 40, &[("git", SQUARE, Some(30))]),
        ("fa7-regular", 40, 40, &[("bell", SQUARE, None)]),
    ]);
    // `fa:wide` is in the pack named `fa`: Mermaid's inlined SVG, as wide
    // as its aspect (1.5em).
    let wide = lookup(&packs, "fa", "wide").unwrap();
    assert_eq!((wide.view_box, wide.box_em), ((0, 0, 30, 20), 1.5));
    // `fa:car` is not: the stylesheet's fixed 1.25em box from fa7-solid.
    let car = lookup(&packs, "fa", "car").unwrap();
    assert_eq!((car.view_box.2, car.box_em, car.glyph_em()), (40, 1.25, 1.0));
    assert_eq!(lookup(&packs, "fas", "car").unwrap(), car);
    // An icon's own width overrides the pack's; the aspect rounds up.
    let git = lookup(&packs, "fab", "git").unwrap();
    assert_eq!((git.view_box.2, git.glyph_em()), (30, 0.75));
    assert_eq!(lookup(&packs, "far", "bell").unwrap().box_em, 1.25);
    assert_eq!(glyph_em(4, 3), 1.34);
    assert_eq!(
        car.paths.nodes.markup(),
        "<path d=\"M10 10h20v20H10z\" style=\"fill: currentColor; stroke: none;\"></path>"
    );
}

#[test]
fn icons_are_validated_once_per_render_within_a_budget() {
    // A valid icon of about 90 KB, referenced until the budget is spent.
    let d = format!("M0 0{}z", "h123456.125".repeat(8_000));
    let body = format!("<path d=\"{d}\"/>");
    let packs = packs(&[("fa7-solid", 40, 40, &[("big", &body, None)])]);
    let first = lookup(&packs, "fa", "big").unwrap();
    let again = lookup(&packs, "fa", "big").unwrap();
    // One validated copy, shared.
    assert!(std::sync::Arc::ptr_eq(&first.paths, &again.paths));
    // Lookups (measurement passes) are free; each drawn occurrence counts.
    for _ in 0..100 {
        lookup(&packs, "fa", "big").unwrap();
    }
    let fits = RENDER_BUDGET / first.paths.len;
    for _ in 0..fits {
        again.charge().unwrap();
    }
    let e = format!("{:#}", first.charge().unwrap_err());
    assert!(e.contains("budget"), "{e}");
    // A fresh render starts again.
    let fresh = IconPacks::new(std::sync::Arc::new((*packs).clone()));
    assert!(lookup(&fresh, "fa", "big").unwrap().charge().is_ok());
}

#[test]
fn path_data_white_space_is_canonical_before_caching() {
    let body = "<path d=\"M0&#10;0&#9;&#10;h1 &#13;v1\n z\"/>";
    let packs = packs(&[("fa7-solid", 40, 40, &[("ws", body, None)])]);
    let icon = lookup(&packs, "fa", "ws").unwrap();
    assert_eq!(
        icon.paths.nodes.markup(),
        "<path d=\"M0 0 h1 v1 z\" style=\"fill: currentColor; stroke: none;\"></path>"
    );
}

#[test]
fn missing_packs_and_icons_fail_naming_them() {
    let none = IconPacks::new(Default::default());
    let e = format!("{:#}", lookup(&none, "fa", "car").unwrap_err());
    assert!(e.contains("`fa:fa-car`") && e.contains("`fa7-solid`"), "{e}");
    let e = format!("{:#}", lookup(&none, "fal", "car").unwrap_err());
    assert!(e.contains("named `fal`"), "{e}");
    let solid = packs(&[("fa7-solid", 40, 40, &[("car", SQUARE, None)])]);
    let e = format!("{:#}", lookup(&solid, "fa", "bus").unwrap_err());
    assert!(e.contains("`bus`") && e.contains("pack `fa7-solid`"), "{e}");
    let e = format!("{:#}", lookup(&solid, "fab", "car").unwrap_err());
    assert!(e.contains("`fa7-brands`"), "{e}");
    // A pack named by the prefix without the icon and no Free pack.
    let own = packs(&[("fa", 40, 40, &[("car", SQUARE, None)])]);
    let e = format!("{:#}", lookup(&own, "fa", "bus").unwrap_err());
    assert!(e.contains("not in the registered icon pack `fa`"), "{e}");
}

#[test]
fn icon_bodies_are_rebuilt_to_the_drawable_shapes() {
    let ok = paths("<path d=\"M0 0A5 5 0 0 1 10 10z\"/>\n<path d=\"M1 1h2\" fill=\"#abc\"/>").unwrap();
    assert_eq!(
        ok.nodes.markup(),
        "<path d=\"M0 0A5 5 0 0 1 10 10z\" style=\"fill: currentColor; stroke: none;\"></path><path d=\"M1 1h2\" style=\"fill: #abc; stroke: none;\"></path>"
    );
    assert!(!ok.simplified);
    let rebuilt = |body: &str| {
        let p = paths(body).unwrap();
        (p.nodes.markup(), p.simplified)
    };
    // Shapes, groups and their paint (inherited, `style` winning) are kept;
    // transforms become one matrix; ids, classes and handlers draw nothing.
    assert_eq!(
        rebuilt("<g fill=\"none\" stroke=\"red\" transform=\"translate(2 3) scale(2)\" id=\"a\"><rect width=\"24\" height=\"24\" class=\"c\" onclick=\"x()\" style=\"stroke: #00f; stroke-width: 2\"/><circle cx=\"1\" cy=\"1\" r=\"1\"/></g>"),
        (
            "<g transform=\"matrix(2 0 0 2 2 3)\"><rect width=\"24\" height=\"24\" stroke-width=\"2\" style=\"fill: none; stroke: #00f;\"></rect><circle cx=\"1\" cy=\"1\" r=\"1\" style=\"fill: none; stroke: #ff0000;\"></circle></g>".to_owned(),
            false
        )
    );
    // Titles and descriptions draw nothing: dropped silently.
    assert_eq!(
        rebuilt("<path d=\"M0 0h1\"><title>x</title></path>"),
        ("<path d=\"M0 0h1\" style=\"fill: currentColor; stroke: none;\"></path>".to_owned(), false)
    );
    // What draws differently is dropped or repainted, and reported.
    for (body, markup) in [
        (
            "<path d=\"M0 0h1\" fill=\"url(#x)\"/>",
            "<path d=\"M0 0h1\" style=\"fill: currentColor; stroke: none;\"></path>",
        ),
        ("<defs><path id=\"p\" d=\"M0 0h1\"/></defs><use href=\"#p\"/>", ""),
        (
            "<image href=\"x.png\"/><circle r=\"2\"/>",
            "<circle r=\"2\" style=\"fill: currentColor; stroke: none;\"></circle>",
        ),
        ("<text x=\"1\">A</text>", ""),
        ("<path d=\"M1e2 0h1\"/>", ""),
        ("<circle r=\"-4\"/>", "<circle style=\"fill: currentColor; stroke: none;\"></circle>"),
        (
            "<rect width=\"4\" clip-path=\"url(#c)\"/>",
            "<rect width=\"4\" style=\"fill: currentColor; stroke: none;\"></rect>",
        ),
        ("<path d=\"M0 0\">", ""),
    ] {
        assert_eq!(rebuilt(body), (markup.to_owned(), true), "{body}");
    }
    // `display: none` draws nothing; an empty body draws an empty icon.
    assert_eq!(rebuilt("<circle r=\"2\" display=\"none\"/>"), (String::new(), false));
    assert_eq!(rebuilt(""), (String::new(), false));
    // Deep nesting is cut off.
    let deep = format!("{}<circle r=\"1\"/>{}", "<g>".repeat(40), "</g>".repeat(40));
    assert!(paths(&deep).unwrap().simplified);
}

#[test]
fn fa_falls_back_from_solid_to_regular_and_brands() {
    const WIDE: &str = "<path d=\"M0 0h40v20H0z\"/>";
    let free = packs(&[
        ("fa7-solid", 40, 40, &[("car", SQUARE, None)]),
        ("fa7-regular", 40, 40, &[("bell", WIDE, None), ("car", WIDE, None)]),
        ("fa7-brands", 40, 40, &[("creative-commons", WIDE, None)]),
    ]);
    // The solid pack first, as Font Awesome 7's `fa` style.
    assert_eq!(
        lookup(&free, "fa", "car").unwrap().paths.nodes.markup(),
        lookup(&free, "fas", "car").unwrap().paths.nodes.markup()
    );
    assert!(lookup(&free, "fa", "car").unwrap().paths.nodes.markup().contains("M10 10"));
    // What solid lacks, from the first pack after it that has it (the v4 names).
    for (prefix, name) in [("fa", "bell"), ("fas", "creative-commons")] {
        let icon = lookup(&free, prefix, name).unwrap();
        assert!(icon.paths.nodes.markup().contains("M0 0"), "{prefix}:{name}");
        assert_eq!(icon.box_em, FONT_BOX_EM);
    }
    // `far` and `fab` keep their own pack.
    let e = format!("{:#}", lookup(&free, "fab", "bell").unwrap_err());
    assert!(e.contains("not in the registered icon pack `fa7-brands`"), "{e}");
    // None has it: every registered pack is named.
    let e = format!("{:#}", lookup(&free, "fa", "bus").unwrap_err());
    assert!(
        e.contains("none of the registered icon packs `fa7-solid`, `fa7-regular`, `fa7-brands`"),
        "{e}"
    );
    // Only a later pack registered: it is used.
    let brands = packs(&[("fa7-brands", 40, 40, &[("creative-commons", WIDE, None)])]);
    assert!(lookup(&brands, "fa", "creative-commons").is_ok());
    let e = format!("{:#}", lookup(&brands, "fa", "bus").unwrap_err());
    assert!(e.contains("not in the registered icon pack `fa7-brands`"), "{e}");
    // A pack named by the prefix is searched first and named too.
    let own = packs(&[
        ("fa", 40, 40, &[("car", SQUARE, None)]),
        ("fa7-solid", 40, 40, &[("car", SQUARE, None)]),
        ("fa7-brands", 40, 40, &[("creative-commons", WIDE, None)]),
    ]);
    let e = format!("{:#}", lookup(&own, "fa", "bus").unwrap_err());
    assert!(e.contains("none of the registered icon packs `fa`, `fa7-solid`, `fa7-brands`"), "{e}");
    // No pack at all: the Free packs are named.
    let none = IconPacks::new(Default::default());
    let e = format!("{:#}", lookup(&none, "fa", "bus").unwrap_err());
    assert!(e.contains("`fa7-solid` or `fa7-regular` or `fa7-brands`"), "{e}");
}
