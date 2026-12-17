//! `diagrams/usecase/styles.ts`: role colours (`usecase*` variables over the
//! generic ones) and, under the colour themes, the palette per boundary (and
//! per element with `usecase.colorScheme: rotate`).
use super::palette::{container_palette, is_color_theme, palette};
use super::{Options, Res, Sheet};
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    colors(s, o)?;
    // `a ?? b ?? c`: the first that is neither null nor undefined.
    let chain = |keys: &[&str]| {
        let mut value = None;
        for key in keys {
            value = nullish(value, o.get(crate::theme::vars::Key::name(key)));
        }
        to_string(&value)
    };
    let actor_border = chain(&["usecaseActorBorder", "actorBorder", "primaryColor"]);
    let bkg = chain(&["usecaseBkg", "mainBkg"]);
    let border = chain(&["usecaseBorder", "nodeBorder", "primaryColor"]);
    let actor_text = chain(&["actorTextColor", "primaryTextColor"]);
    let locals: Vec<(&str, String)> = vec![
        ("actorText", actor_text),
        ("roleActorBkg", chain(&["usecaseActorBkg", "actorBkg", "mainBkg"])),
        ("roleActorBorder", actor_border),
        ("roleBkg", bkg),
        ("roleBorder", border),
        ("boundaryBkg", chain(&["usecaseBoundaryBkg", "clusterBkg"])),
        ("boundaryBorder", chain(&["usecaseBoundaryBorder", "clusterBorder"])),
        ("includeLine", chain(&["usecaseIncludeLine", "lineColor"])),
        ("extendLine", chain(&["usecaseExtendLine", "lineColor"])),
        ("title", chain(&["titleColor", "primaryTextColor"])),
        ("tableBorder", chain(&["nodeBorder", "primaryColor"])),
    ];
    let locals: Vec<(&str, &str)> = locals.iter().map(|(k, v)| (*k, v.as_str())).collect();
    s.template(
        r#"
.usecase-actor{color:${actorText};}
.usecase-actor-shape,.usecase-actor-hollow,.usecase-actor-awesome,.usecase-actor-icon{fill:${roleActorBkg};stroke:${roleActorBorder};stroke-width:2px;}
"#,
        o,
        &locals,
    )?;
    s.template(
        ".node.usecase-actor .usecase-actor-glyph path,.node.usecase-actor .usecase-actor-glyph circle{stroke:${roleActorBorder};}",
        o,
        &locals,
    )?;
    s.template(
        r#"
.usecase-actor .nodeLabel,.actor-label{color:${actorText};fill:${actorText};font-family:var(--mermaid-usecase-actor-font-family, ${fontFamily});font-size:var(--mermaid-usecase-actor-font-size, 14px);font-weight:var(--mermaid-usecase-actor-font-weight, normal);}
.usecase-element ellipse,.usecase-element rect,.usecase-business ellipse,.usecase-business rect{fill:${roleBkg};stroke:${roleBorder};stroke-width:2px;}
"#,
        o,
        &locals,
    )?;
    s.template(
        r#"
[data-look].node.usecase-element ellipse,[data-look].node.usecase-element rect{fill:${roleBkg};stroke:${roleBorder};}
[data-look].node.usecase-element .usecase-business-marker{stroke:${roleBorder};}
"#,
        o,
        &locals,
    )?;
    s.template(
        r#"
.usecase-element .nodeLabel,.usecase-label{color:${primaryTextColor};fill:${primaryTextColor};font-family:var(--mermaid-usecase-font-family, ${fontFamily});font-size:var(--mermaid-usecase-font-size, 12px);font-weight:var(--mermaid-usecase-font-weight, normal);}
.usecase-stereotype,.usecase-business-marker{color:${primaryTextColor};fill:${primaryTextColor};stroke:${roleBorder};}
.system-boundary rect.boundary-body,.system-boundary rect.boundary-tab,.system-boundary-package-tab{fill:${boundaryBkg};stroke:${boundaryBorder};stroke-width:1px;}
.system-boundary-title text{fill:${title};}
.system-boundary-title span{color:${title};}
.usecase-note{fill:${noteBkgColor};stroke:${noteBorderColor};color:${noteTextColor};}
.usecase-note .nodeLabel{color:${noteTextColor};fill:${noteTextColor};}
.usecase-json-table,.usecase-json-table rect,.usecase-json-cell{fill:${mainBkg};stroke:${tableBorder};}
.usecase-json-title,.usecase-json-key,.usecase-json-value{color:${primaryTextColor};fill:${primaryTextColor};}
.relationship{fill:none;stroke:${lineColor};}
.relationship-include,.relationship-extend,.relationship-note{stroke-dasharray:3;}
.relationship-include{stroke:${includeLine};}
.relationship-extend{stroke:${extendLine};}
.relationship.edge-animation-fast,.relationship.edge-animation-slow{stroke-linecap:round;}
.edgeLabel,.edgeLabel p{background-color:${edgeLabelBackground};}
.labelBkg{background-color:${edgeLabelBackground};padding:0 2px;}
.edgeLabel .label rect{fill:${edgeLabelBackground};}
.relationship-label,.edgeLabel{color:${primaryTextColor};fill:${primaryTextColor};font-family:${fontFamily};font-size:10px;font-weight:normal;}
.marker,.marker.point,.marker.circle,.marker.cross{fill:${lineColor};stroke:${lineColor};}
.marker.extension{fill:${mainBkg};stroke:${lineColor};}
"#,
        o,
        &locals,
    )
}

/// `genColor(options)`: boundaries (and, rotating, elements and actors) per
/// palette slot.
fn colors(s: &mut Sheet, o: &Options) -> Res<()> {
    let border = o.get(K::BORDER_COLOR_ARRAY);
    let rotate = o.config.pointer("/usecase/colorScheme").and_then(|v| v.as_str()) == Some("rotate");
    // `containerColors` colours the boundaries only.
    let (borders, fills, rotate) = if is_color_theme(&o.get(K::THEME), &border) {
        (palette(&border)?.unwrap_or_default(), palette(&o.get(K::BKG_COLOR_ARRAY))?, rotate)
    } else if let Some((borders, fills)) = container_palette(o)? {
        (borders, fills, false)
    } else {
        return Ok(());
    };
    for (i, color) in borders.iter().enumerate() {
        let fill = fills.as_ref().map_or(String::new(), |f| format!("fill:{};", f[i % f.len()]));
        let slot = format!(r#"[data-look][data-color-id="color-{i}"]"#);
        let list = |parts: &[&str]| parts.iter().map(|p| format!("{slot}{p}")).collect::<Vec<_>>().join(",");
        let stroke = format!("stroke:{color};");
        s.rule(
            &list(&[
                ".system-boundary rect.boundary-body",
                ".system-boundary rect.boundary-tab",
                ".system-boundary .boundary-body path",
                ".system-boundary .boundary-tab path",
            ]),
            &format!("{stroke}{fill}"),
        )?;
        if !rotate {
            continue;
        }
        s.rule(&list(&[".usecase-element ellipse", ".usecase-element rect"]), &format!("{stroke}{fill}"))?;
        s.rule(&list(&[".usecase-element .usecase-business-marker"]), &stroke)?;
        s.rule(
            &list(&[
                ".usecase-actor .usecase-actor-shape",
                ".usecase-actor .usecase-actor-hollow",
                ".usecase-actor .usecase-actor-awesome",
                ".usecase-actor .usecase-actor-icon",
            ]),
            &format!("{stroke}{fill}"),
        )?;
        s.rule(
            &list(&[".usecase-actor .usecase-actor-glyph path", ".usecase-actor .usecase-actor-glyph circle"]),
            &stroke,
        )?;
    }
    Ok(())
}
