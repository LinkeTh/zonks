//! MathML labels: TeX/HTML parsing, token metrics and layout.
pub(crate) mod labels;
pub(crate) mod layout;
pub(crate) mod metrics;
pub(crate) mod row;

/// The fonts the MathML fixtures were measured with, in the order of the
/// capture's family list: the bundled Noto Serif regular face, then DejaVu
/// Sans and Serif and Noto Sans Math (test fixtures, `fixtures/README.md`;
/// `tools/chromium-captures`).
#[cfg(test)]
pub(crate) fn fixture_fonts() -> Vec<crate::text::fonts::FontFile> {
    [
        &include_bytes!("../../assets/fonts/core/NotoSerif-Regular.ttf")[..],
        include_bytes!("../../fixtures/fonts/DejaVuSans.ttf"),
        include_bytes!("../../fixtures/fonts/DejaVuSerif.ttf"),
        include_bytes!("../../fixtures/fonts/NotoSansMath-Regular.ttf"),
    ]
    .map(crate::text::fonts::FontFile::Static)
    .to_vec()
}
