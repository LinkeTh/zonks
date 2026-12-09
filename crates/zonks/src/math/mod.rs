//! MathML labels: TeX/HTML parsing, token metrics and layout.
pub(crate) mod labels;
pub(crate) mod layout;
pub(crate) mod metrics;
pub(crate) mod row;

/// The fonts the MathML fixtures were measured with, in their capture order
/// (Liberation Serif is the bundled one; the others are test fixtures).
#[cfg(test)]
pub(crate) fn fixture_fonts() -> Vec<crate::text::fonts::FontFile> {
    [
        &include_bytes!("../../assets/fonts/sequence/LiberationSerif-Regular.ttf")[..],
        include_bytes!("../../fixtures/fonts/DejaVuSans.ttf"),
        include_bytes!("../../fixtures/fonts/DejaVuSerif.ttf"),
        include_bytes!("../../fixtures/fonts/NotoSansMath-Regular.ttf"),
    ]
    .map(crate::text::fonts::FontFile::Static)
    .to_vec()
}
