//! The values `diagrams/architecture/architectureStyles.ts` fills into its
//! rules; the architecture painter writes them
//! (`diagrams::architecture::paint::attributes`).
use crate::output::paint::Paint;
use crate::theme::stylesheet::{Options, Shared};
use crate::theme::vars::{Key, Res};

/// The architecture diagram's theme values for one render, as the paint of
/// each element kind its rules select.
#[derive(Debug)]
pub(crate) struct Theme {
    pub(crate) shared: Shared,
    /// `.edge{stroke-width:${archEdgeWidth};stroke:${archEdgeColor};fill:none}`.
    pub(crate) edge: Paint,
    /// `.arrow{fill:${archEdgeArrowColor}}`.
    pub(crate) arrow: Paint,
    /// `.node-bkg{fill:none;stroke:${archGroupBorderColor};stroke-width:${archGroupBorderWidth};stroke-dasharray:8}`.
    pub(crate) node_bkg: Paint,
    /// `.node-icon-text{display:flex;align-items:center}` (its
    /// `.node-icon-text>div` rule selects no element of the SVG).
    pub(crate) icon_text: Paint,
}

/// The architecture values for the options `o` (the stylesheet's checks
/// included).
pub(crate) fn theme(o: &Options) -> Res<Theme> {
    let v = |name: &str| o.value(Key::name(name));
    Ok(Theme {
        shared: Shared::of(o)?,
        edge: Paint::checked::<&str>(&[("stroke-width", &v("archEdgeWidth")?), ("stroke", &v("archEdgeColor")?), ("fill", "none")]),
        arrow: Paint::checked::<&str>(&[("fill", &v("archEdgeArrowColor")?)]),
        node_bkg: Paint::checked::<&str>(&[
            ("fill", "none"),
            ("stroke", &v("archGroupBorderColor")?),
            ("stroke-width", &v("archGroupBorderWidth")?),
            ("stroke-dasharray", "8"),
        ]),
        icon_text: Paint::checked::<&str>(&[("display", "flex"), ("align-items", "center")]),
    })
}
