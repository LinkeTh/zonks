//! `diagrams/venn/styles.ts`.
use super::{Options, Res, Sheet};

pub(super) fn styles(s: &mut Sheet, o: &Options) -> Res<()> {
    s.template(
        r#"
.venn-title{font-size:32px;fill:${vennTitleTextColor};font-family:${fontFamily};}
.venn-circle text{font-size:48px;font-family:${fontFamily};}
.venn-intersection text{font-size:48px;fill:${vennSetTextColor};font-family:${fontFamily};}
.venn-text-node{font-family:${fontFamily};color:${vennSetTextColor};}
"#,
        o,
        &[],
    )
}
