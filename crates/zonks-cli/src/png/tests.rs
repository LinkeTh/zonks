use super::*;

fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let be = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (be(16), be(20))
}

#[test]
fn a_rendered_diagram_rasterizes_at_its_size_and_scale() {
    let fonts = zonks::fonts::default();
    let svg = zonks::Options::default().render("flowchart LR\n  A[Start] --> B[End]").unwrap();
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
    let (w, h) = (tree.size().width(), tree.size().height());
    let one = rasterize(&svg, &fonts, 1.0).unwrap();
    assert_eq!(png_size(&one), (w.ceil() as u32, h.ceil() as u32));
    let two = rasterize(&svg, &fonts, 2.0).unwrap();
    assert_eq!(png_size(&two), ((w * 2.0).ceil() as u32, (h * 2.0).ceil() as u32));
}

#[test]
fn the_labels_are_drawn_from_the_render_fonts() {
    // The same SVG with the render's fonts and with none: only the first
    // draws the label's glyphs (no system font stands in).
    let svg = zonks::Options::default().render("flowchart LR\n  A[\"WWWWWWWWWWWW\"]").unwrap();
    let raster = |fonts: &FontSet| {
        let png = rasterize(&svg, fonts, 1.0).unwrap();
        tiny_skia::Pixmap::decode_png(&png).unwrap()
    };
    let (drawn, none) = (raster(&zonks::fonts::default()), raster(&FontSet::new(vec![])));
    let differ = (drawn.pixels().iter().zip(none.pixels())).filter(|(a, b)| a != b).count();
    assert!(differ > 100, "{differ} pixels differ");
}

#[test]
fn the_root_background_fills_the_raster() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4" style="max-width: 4px; background-color: rgb(255, 0, 0);"></svg>"#;
    let png = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap();
    let pixmap = tiny_skia::Pixmap::decode_png(&png).unwrap();
    let p = pixmap.pixel(0, 0).unwrap();
    assert_eq!((p.red(), p.green(), p.blue(), p.alpha()), (255, 0, 0, 255));
    // Without one the raster stays transparent.
    let bare = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"></svg>"#;
    let png = rasterize(bare, &zonks::fonts::default(), 1.0).unwrap();
    let pixmap = tiny_skia::Pixmap::decode_png(&png).unwrap();
    assert_eq!(pixmap.pixel(0, 0).unwrap().alpha(), 0);
}

#[test]
fn a_raster_above_the_pixel_limit_fails() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10000" height="10000"></svg>"#;
    let e = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap_err();
    assert!(e.to_string().contains("lower --scale"), "{e}");
}

#[test]
fn a_filter_referencing_no_element_is_dropped() {
    let strip = |svg: &str| without_missing_filters(svg, &Document::parse(svg).unwrap());
    let svg = r#"<svg><filter id="real"/><g style="filter: url(#gone); fill: red"/><g style="filter: url(#real)"/><g filter="url(#gone)"/></svg>"#;
    assert_eq!(
        strip(svg),
        r#"<svg><filter id="real"/><g style="filter: none; fill: red"/><g style="filter: url(#real)"/><g filter="none"/></svg>"#
    );
    // Any spelling of the declaration; an id on a non-filter element does
    // not count; text content and other attributes stay.
    let svg = r##"<svg><g data-id="gone" style='filter:url( "#gone" );font-family:"a&amp;b"'/><text id="t">filter: url(#t)</text></svg>"##;
    assert_eq!(
        strip(svg),
        r#"<svg><g data-id="gone" style='filter: none;font-family:&quot;a&amp;b&quot;'/><text id="t">filter: url(#t)</text></svg>"#
    );
}

#[test]
fn the_background_is_the_root_styles_last_colour() {
    let rgba = |style: &str| background(style).map(|c| (c.red(), c.green(), c.blue(), c.alpha()));
    assert_eq!(rgba("background-color: red"), Some((1.0, 0.0, 0.0, 1.0)));
    assert_eq!(rgba("background: red; background-color: #00f !important"), Some((0.0, 0.0, 1.0, 1.0)));
    assert_eq!(rgba("background: red url(x.png)"), None);
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4" data-x="a>b" style='background-color: rgb(255, 0, 0)'></svg>"#;
    let png = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap();
    let pixmap = tiny_skia::Pixmap::decode_png(&png).unwrap();
    assert_eq!(pixmap.pixel(0, 0).unwrap().red(), 255);
}

#[test]
fn a_linked_image_fails() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image xlink:href="a.svg" width="4" height="4"/></svg>"#;
    let e = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap_err();
    assert!(e.to_string().contains("\"a.svg\""), "{e}");
}

#[test]
fn rules_with_selectors_resvg_lacks_still_style_the_raster() {
    // A `:not()` rule colours the rect; resvg alone would leave it black.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><style>.c:not(.x) rect{fill:#00ff00}</style><g class="c"><rect width="4" height="4"/></g></svg>"#;
    let png = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap();
    let pixmap = tiny_skia::Pixmap::decode_png(&png).unwrap();
    let p = pixmap.pixel(1, 1).unwrap();
    assert_eq!((p.red(), p.green(), p.blue()), (0, 255, 0));
}
