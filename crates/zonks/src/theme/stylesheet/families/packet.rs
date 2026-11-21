//! `diagrams/packet/styles.ts`.
use super::{Options, Res, Sheet, field, merged};
use serde_json::json;

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let options = merged(
        o,
        json!({
            "byteFontSize": "10px",
            "startByteColor": "black",
            "endByteColor": "black",
            "labelColor": "black",
            "labelFontSize": "12px",
            "titleColor": "black",
            "titleFontSize": "14px",
            "blockStrokeColor": "black",
            "blockStrokeWidth": "1",
            "blockFillColor": "#efefef",
        }),
        "packet",
    );
    s.template_with(
        r#"
.packetByte{font-size:${byteFontSize};}
.packetByte.start{fill:${startByteColor};}
.packetByte.end{fill:${endByteColor};}
.packetLabel{fill:${labelColor};font-size:${labelFontSize};}
.packetTitle{fill:${titleColor};font-size:${titleFontSize};}
.packetBlock{stroke:${blockStrokeColor};stroke-width:${blockStrokeWidth};fill:${blockFillColor};}
"#,
        &|name| field(&options, name),
    )
}
