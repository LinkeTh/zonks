//! Line break opportunities: the Unicode line breaking algorithm (UAX #14,
//! `unicode-linebreak`). Scripts that need a dictionary (Thai, Lao, Khmer,
//! Myanmar) do not break inside words; soft hyphens fail explicitly (their
//! break would draw a hyphen).
use anyhow::{Result, ensure};

/// The break opportunities of `text` (character indices `k`, `0 < k <
/// len`: a line may start at character `k`).
pub(crate) fn opportunities(text: &[char]) -> Result<Vec<usize>> {
    ensure!(!text.contains(&'\u{ad}'), "line breaking at soft hyphens is not implemented");
    let s: String = text.iter().collect();
    // Byte offsets to character indices.
    let mut index = vec![0; s.len() + 1];
    for (k, (byte, _)) in s.char_indices().enumerate() {
        index[byte] = k;
    }
    index[s.len()] = text.len();
    Ok(unicode_linebreak::linebreaks(&s)
        .map(|(byte, _)| index[byte])
        .filter(|&k| k > 0 && k < text.len())
        .collect())
}

#[cfg(test)]
mod tests;
