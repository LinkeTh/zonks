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
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap();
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
    let strip = |svg: &str| for_usvg(svg, &Document::parse(svg).unwrap()).unwrap();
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
    let rgba = |style: &str| background(style).unwrap().map(|c| (c.red(), c.green(), c.blue(), c.alpha()));
    assert_eq!(rgba("background-color: red"), Some((1.0, 0.0, 0.0, 1.0)));
    assert_eq!(rgba("background: red; background-color: #00f !important"), Some((0.0, 0.0, 1.0, 1.0)));
    assert_eq!(rgba("background: red url(x.png)"), None);
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4" data-x="a>b" style='background-color: rgb(255, 0, 0)'></svg>"#;
    let png = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap();
    let pixmap = tiny_skia::Pixmap::decode_png(&png).unwrap();
    assert_eq!(pixmap.pixel(0, 0).unwrap().red(), 255);
}

#[test]
fn css_color_4_backgrounds_paint_as_in_browsers() {
    let rgba = |value: &str| {
        let c = background(&format!("background-color: {value}")).unwrap().unwrap().to_color_u8();
        (c.red(), c.green(), c.blue(), c.alpha())
    };
    assert_eq!(rgba("rgb(10 20 30 / 50%)"), (10, 20, 30, 128));
    assert_eq!(rgba("rgb(10 20% 30)"), (10, 51, 30, 255));
    assert_eq!(rgba("hsl(120 50 50)"), (64, 191, 64, 255));
    assert_eq!(rgba("hsl(120deg 50% 50% / .5)"), (64, 191, 64, 128));
    assert_eq!(rgba("hsla(120, 50%, 50%, 50%)"), (64, 191, 64, 128));
    assert_eq!(rgba("rgba(100%, 0%, 0%, 0.5)"), (255, 0, 0, 128));
    assert_eq!(rgba("RebeccaPurple"), (102, 51, 153, 255));
    // Colours browsers drop fail instead of painting something else.
    for value in [
        "hsl(120, 50, 50)",
        "rgb(10, 20%, 30)",
        "lab(1 2 3)",
        "hwb(1 2% 3%)",
        "rgb(none 2 3)",
        "rgb(from red r g b)",
        "color-mix(in srgb, red, blue)",
    ] {
        assert!(background(&format!("background-color: {value}")).is_err(), "{value}");
    }
    // The raster gets the colour once (usvg would paint the root's
    // `background-color` again, as white for this one).
    for (value, pixel) in [("hsl(120 50 50)", [64, 191, 64, 255]), ("rgba(255, 0, 0, 0.5)", [128, 0, 0, 128])] {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4" style="background-color: {value}"></svg>"#);
        let png = rasterize(&svg, &zonks::fonts::default(), 1.0).unwrap();
        let p = tiny_skia::Pixmap::decode_png(&png).unwrap().pixel(0, 0).unwrap();
        assert_eq!([p.red(), p.green(), p.blue(), p.alpha()], pixel, "{value}");
    }
}

#[test]
fn paints_are_read_as_browsers_read_them_or_fail() {
    let pixel = |paint: &str| {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" {paint}/></svg>"#);
        rasterize(&svg, &zonks::fonts::default(), 1.0).map(|png| {
            let p = tiny_skia::Pixmap::decode_png(&png).unwrap().pixel(1, 1).unwrap();
            [p.red(), p.green(), p.blue(), p.alpha()]
        })
    };
    assert_eq!(pixel(r#"style="fill: rgb(10 20% 30)""#).unwrap(), [10, 51, 30, 255]);
    assert_eq!(pixel(r#"style="fill: hsl(120 50 50) !important""#).unwrap(), [64, 191, 64, 255]);
    assert_eq!(pixel(r#"fill="RebeccaPurple""#).unwrap(), [102, 51, 153, 255]);
    assert_eq!(pixel(r#"fill="rgb(255, 0, 0)""#).unwrap(), [255, 0, 0, 255]);
    for paint in [
        r#"style="fill: oklch(0.6 0.1 120)""#,
        r#"style="stroke: color-mix(in srgb, red, blue); fill: red""#,
        r#"fill="rgb(from red r g b)""#,
        r#"style="fill: rgb(none 0 0)""#,
    ] {
        let e = pixel(paint).unwrap_err();
        assert!(e.to_string().contains("cannot paint the colour"), "{paint}: {e}");
    }
}

#[test]
fn a_linked_image_fails() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image xlink:href="a.svg" width="4" height="4"/></svg>"#;
    let e = rasterize(svg, &zonks::fonts::default(), 1.0).unwrap_err();
    assert!(e.to_string().contains("\"a.svg\""), "{e}");
}

#[test]
fn an_embedded_image_is_drawn() {
    // A 1×1 red PNG.
    let data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVQI12P4z8AAAAMBAQAY3Y2wAAAAAElFTkSuQmCC";
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="data:image/png;base64,{data}" width="4" height="4"/></svg>"#
    );
    let png = rasterize(&svg, &zonks::fonts::default(), 1.0).unwrap();
    let p = tiny_skia::Pixmap::decode_png(&png).unwrap().pixel(2, 2).unwrap();
    assert_eq!([p.red(), p.green(), p.blue(), p.alpha()], [255, 0, 0, 255]);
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
