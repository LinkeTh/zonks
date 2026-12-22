//! `diagrams/mindmap/styles.ts`: one colour section per scale colour.
use super::Options;
use crate::theme::vars::key as K;
use crate::theme::vars::{number, upto};

/// The sections `for (let i = 0; i < options.THEME_COLOR_LIMIT; i++)` emits.
pub(in crate::theme::stylesheet) fn limit(o: &Options) -> std::ops::Range<usize> {
    upto(number(&o.get(K::THEME_COLOR_LIMIT)))
}
