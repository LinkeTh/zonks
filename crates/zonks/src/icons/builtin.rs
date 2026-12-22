//! zonks' own built-in icons (architecture services, and the unknown icon
//! every icon fallback draws), in the 80 x 80 view box.

/// The built-in icons' tile and pen, in the 80 x 80 view box.
const ICON_BACKGROUND: &str = "<rect width=\"80\" height=\"80\" rx=\"10\" style=\"fill: #2f6690; stroke-width: 0px;\"></rect>";
const ICON_STROKE: &str = "style=\"fill: none; stroke: #fff; stroke-width: 3px; stroke-linecap: round; stroke-linejoin: round;\"";

fn strokes(name: &str) -> &'static str {
    match name {
        "cloud" => "<path d=\"M21 56h34a10 10 0 0 0 1-20a14 14 0 0 0-27-4a13 13 0 0 0-8 24z\"></path>",
        "database" => concat!(
            "<ellipse cx=\"40\" cy=\"24\" rx=\"18\" ry=\"6\"></ellipse>",
            "<path d=\"M22 24v32a18 6 0 0 0 36 0v-32M22 40a18 6 0 0 0 36 0\"></path>"
        ),
        "disk" => concat!(
            "<rect x=\"16\" y=\"26\" width=\"48\" height=\"28\" rx=\"4\"></rect>",
            "<path d=\"M16 44h48M24 49h14\"></path>",
            "<circle cx=\"55\" cy=\"49\" r=\"2\" style=\"fill: #fff; stroke: none;\"></circle>"
        ),
        "server" => concat!(
            "<rect x=\"18\" y=\"18\" width=\"44\" height=\"18\" rx=\"3\"></rect>",
            "<rect x=\"18\" y=\"44\" width=\"44\" height=\"18\" rx=\"3\"></rect>",
            "<path d=\"M25 27h14M25 53h14\"></path>",
            "<circle cx=\"54\" cy=\"27\" r=\"2\" style=\"fill: #fff; stroke: none;\"></circle>",
            "<circle cx=\"54\" cy=\"53\" r=\"2\" style=\"fill: #fff; stroke: none;\"></circle>"
        ),
        "internet" => concat!(
            "<circle cx=\"40\" cy=\"40\" r=\"21\"></circle>",
            "<ellipse cx=\"40\" cy=\"40\" rx=\"9\" ry=\"21\"></ellipse>",
            "<path d=\"M19 40h42M23 29h34M23 51h34\"></path>"
        ),
        "blank" => "",
        // The pen inline too: hosts' `path` rules (use-case actor glyphs)
        // would beat the inherited group style.
        _ => concat!(
            "<path d=\"M31 31a9 9 0 1 1 13 8c-3 1.5-4 3.5-4 6v3\" style=\"fill: none; stroke: #fff; stroke-width: 3px;\"></path>",
            "<circle cx=\"40\" cy=\"57\" r=\"2.5\" style=\"fill: #fff; stroke: none;\"></circle>"
        ),
    }
}

/// A built-in icon's markup (tile and strokes) by its name; `unknown`, a
/// question mark, for any other name.
pub(crate) fn builtin_icon(name: &str) -> String {
    format!("{ICON_BACKGROUND}<g {ICON_STROKE}>{}</g>", strokes(name))
}

/// The unknown icon for small sizes (tree views draw it at 14 px, where the
/// 3-unit pen would be half a pixel): a larger question mark, a 9-unit pen.
/// Its paint is written as attributes (Mermaid 13's SVG, jdi #697).
pub(crate) fn unknown_icon_small() -> String {
    concat!(
        "<rect width=\"80\" height=\"80\" rx=\"10\" fill=\"#2f6690\" stroke-width=\"0px\"></rect>",
        "<path d=\"M27 30a13 13 0 1 1 19 11.5c-4 2-6 4.5-6 8.5v2\" fill=\"none\" stroke=\"#fff\" stroke-width=\"9px\" stroke-linecap=\"round\" stroke-linejoin=\"round\"></path>",
        "<circle cx=\"40\" cy=\"65\" r=\"5.5\" fill=\"#fff\" stroke=\"none\"></circle>"
    )
    .to_owned()
}
