//! `diagrams/sequence/styles.js`.
use super::{Options, Res, Sheet};
use crate::theme::vars::key as K;
use crate::theme::vars::{nullish, s as text, to_string};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    let shadow = to_string(&nullish(o.get(K::DROP_SHADOW), text("none")));
    let stroke = to_string(&nullish(o.get(K::STROKE_WIDTH), Some(1.into())));
    let neo = o.config.get("look").and_then(|l| l.as_str()) == Some("neo");
    let label_box_shadow = if neo { shadow.as_str() } else { "none" };
    s.template(
        r#"
.actor{stroke:${actorBorder};fill:${actorBkg};stroke-width:${stroke};}
rect.actor.outer-path[data-look="neo"]{filter:${shadow};}
rect.note[data-look="neo"]{stroke:${noteBorderColor};fill:${noteBkgColor};filter:${shadow};}
text.actor>tspan{fill:${actorTextColor};stroke:none;}
.actor-line{stroke:${actorLineColor};}
.innerArc{stroke-width:1.5;stroke-dasharray:none;}
.messageLine0{stroke-width:1.5;stroke-dasharray:none;stroke:${signalColor};}
.messageLine1{stroke-width:1.5;stroke-dasharray:2,2;stroke:${signalColor};}
[id$="-arrowhead"] path{fill:${signalColor};stroke:${signalColor};}
.sequenceNumber{fill:${sequenceNumberColor};}
[id$="-sequencenumber"]{fill:${signalColor};}
[id$="-crosshead"] path{fill:${signalColor};stroke:${signalColor};}
.messageText{fill:${signalTextColor};stroke:none;}
.labelBox{stroke:${labelBoxBorderColor};fill:${labelBoxBkgColor};filter:${labelBoxShadow};}
.labelText,.labelText>tspan{fill:${labelTextColor};stroke:none;}
.loopText,.loopText>tspan{fill:${loopTextColor};stroke:none;}
.sectionTitle,.sectionTitle>tspan{fill:${loopTextColor};stroke:none;}
.loopLine{stroke-width:2px;stroke-dasharray:2,2;stroke:${labelBoxBorderColor};fill:${labelBoxBorderColor};}
.note{stroke:${noteBorderColor};fill:${noteBkgColor};}
.noteText,.noteText>tspan{fill:${noteTextColor};stroke:none;}
.activation0{fill:${activationBkgColor};stroke:${activationBorderColor};}
.activation1{fill:${activationBkgColor};stroke:${activationBorderColor};}
.activation2{fill:${activationBkgColor};stroke:${activationBorderColor};}
.actorPopupMenu{position:absolute;}
.actorPopupMenuPanel{position:absolute;fill:${actorBkg};box-shadow:0px 8px 16px 0px rgba(0,0,0,0.2);filter:drop-shadow(3px 5px 2px rgb(0 0 0 / 0.4));}
.actor-man circle,line{fill:${actorBkg};stroke-width:2px;}
g rect.rect{filter:${shadow};stroke:${nodeBorder};}
"#,
        o,
        &[("shadow", &shadow), ("stroke", &stroke), ("labelBoxShadow", label_box_shadow)],
    )?;
    if crate::theme::native_variables(o.config).is_some() {
        // Participant boxes can have an author-supplied background of either polarity.
        s.template(r#"
text.text,text.text tspan,.messageText,.loopText>tspan,.sectionTitle,text.actor.actor-man>tspan{stroke:${background};stroke-width:3px;stroke-linejoin:round;paint-order:stroke;}
"#, o, &[])?;
    }
    Ok(())
}
