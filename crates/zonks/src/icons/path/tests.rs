use super::*;
#[test]
fn unsupported_icon_resources_and_markup_remain_explicit() {
    for body in [
        "<image href=\"https://example.invalid/icon.svg\"/>",
        "<path d=\"M0 0 L10 10\" onclick=\"foreign()\"/>",
        "<path d=\"M1e2 0 L0 10\"/>",
        "<path d=\"M0 0\">",
        "<script>foreign()</script>",
        "<g><use href=\"#a\"/></g>",
        "<text x=\"1\">A</text>",
        "<circle r=\"4\" fill=\"url(https://example.invalid/#p)\"/>",
        "<circle r=\"4\" style=\"fill:red\"/>",
        "<circle r=\"4\" id=\"a\"/>",
        "<g transform=\"rotate(45)\"><circle r=\"4\"/></g>",
        "<circle r=\"4px\"/>",
        "<circle r=\"-4\"/>",
        "<polygon points=\"1 2 3\"/>",
        "<circle r=\"4\"><animate/></circle>",
        "<g/>",
        "text",
    ] {
        assert!(viewport(body, (0, 0, 80, 80), 48.0).is_err(), "{body}");
    }
    let deep = format!("{}<circle r=\"1\"/>{}", "<g>".repeat(17), "</g>".repeat(17));
    assert!(viewport(&deep, (0, 0, 24, 24), 24.0).is_err());
}

#[test]
fn shape_bodies_measure_their_geometry_without_strokes() {
    let bounds = |body: &str| {
        let b = viewport(body, (0, 0, 24, 24), 24.0).unwrap_or_else(|e| panic!("{body}: {e}"));
        [b.x, b.y, b.w, b.h]
    };
    // lucide's `circle-check`.
    let lucide = "<g fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"2\"><circle cx=\"12\" cy=\"12\" r=\"10\"/><path d=\"m9 12l2 2l4-4\"/></g>";
    assert_eq!(bounds(lucide), [2.0, 2.0, 20.0, 20.0]);
    assert_eq!(
        bounds("<ellipse cx=\"12\" cy=\"10\" rx=\"6\" ry=\"3\" fill=\"#0a0\"/>"),
        [6.0, 7.0, 12.0, 6.0]
    );
    assert_eq!(
        bounds("<rect x=\"3\" y=\"4\" width=\"18\" height=\"16\" rx=\"2\"/>"),
        [3.0, 4.0, 18.0, 16.0]
    );
    assert_eq!(
        bounds("<line x1=\"20\" y1=\"4\" x2=\"4\" y2=\"20\" stroke=\"currentColor\"/>"),
        [4.0, 4.0, 16.0, 16.0]
    );
    assert_eq!(
        bounds("<polyline points=\"4,6 12,2 20,6\" fill=\"none\" stroke-dasharray=\"2 1\"/><polygon points=\"8 22 16 22 12 14\"/>"),
        [4.0, 2.0, 16.0, 20.0]
    );
    // Arcs (common in stroke packs) are measured exactly.
    assert_eq!(bounds("<path d=\"M2 12a10 10 0 0 0 20 0\"/>"), [2.0, 12.0, 20.0, 10.0]);
    // The 24 px box maps into a 48 px square.
    let b = viewport("<circle cx=\"12\" cy=\"12\" r=\"10\"/>", (0, 0, 24, 24), 48.0).unwrap();
    assert_eq!([b.x, b.y, b.w, b.h], [4.0, 4.0, 40.0, 40.0]);
    // Iconify's offsets shift the `viewBox`: `-4 -2 32 28` shows the circle
    // 6 px in, centred vertically (the 28 px height letterboxed by 2 px).
    let b = viewport("<circle cx=\"12\" cy=\"12\" r=\"10\"/>", (-4, -2, 32, 28), 32.0).unwrap();
    assert_eq!([b.x, b.y, b.w, b.h], [6.0, 6.0, 20.0, 20.0]);
}
