//! `diagrams/cynefin/styles.ts`: the `cynefin` block of the default theme's
//! variables under the configuration's.
use super::{Options, Res, Sheet, field};
use crate::theme::vars::number;
use serde_json::Value;

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let theme = super::default_theme_under(o)?;
    let t = match theme.get("cynefin") {
        Some(t) if !t.is_null() => t.clone(),
        _ => {
            return Err("TypeError: Cannot read properties of undefined (reading 'domainFontSize')".into());
        }
    };
    // `t.x - 1` and `t.x + 2` (a string concatenates).
    let minus_one = |key: &str| zonks_num::number::to_string(number(&t.get(key).cloned()) - 1.0);
    let plus_two = match t.get("domainFontSize") {
        Some(Value::String(text)) => format!("{text}2"),
        value => zonks_num::number::to_string(number(&value.cloned()) + 2.0),
    };
    let (item_minus_one, title_size) = (minus_one("itemFontSize"), plus_two);
    s.template_with(
        r#"
.cynefinDomain{stroke:none;}
.cynefinDomainLabel{font-size:${domainFontSize}px;font-weight:bold;fill:${labelColor};}
.cynefinSubtitle{font-size:${itemMinusOne}px;fill:${textColor};font-style:italic;}
.cynefinItem{fill-opacity:0.95;stroke:${boundaryColor};stroke-width:1;}
.cynefinItemText{font-size:${itemFontSize}px;fill:${textColor};}
.cynefinItemOverflow{fill-opacity:0.6;stroke:${boundaryColor};stroke-width:1;stroke-dasharray:3 2;}
.cynefinBoundary{stroke:${boundaryColor};stroke-width:${boundaryWidth};stroke-dasharray:6 3;}
.cynefinCliff{stroke:${cliffColor};stroke-width:${cliffWidth};}
.cynefinConfusion{stroke:${boundaryColor};stroke-width:1.5;stroke-dasharray:4 2;}
.cynefinArrowLine{stroke:${arrowColor};stroke-width:${arrowWidth};fill:none;}
.cynefinArrowHead{fill:${arrowColor};stroke:none;}
.cynefinArrowLabel{font-size:${itemMinusOne}px;fill:${textColor};}
.cynefinTitle{font-size:${titleSize}px;font-weight:bold;fill:${labelColor};}
"#,
        &|name| match name {
            "itemMinusOne" => item_minus_one.clone(),
            "titleSize" => title_size.clone(),
            _ => field(&t, name),
        },
    )
}
