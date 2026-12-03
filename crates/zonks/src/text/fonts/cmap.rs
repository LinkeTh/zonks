//! Glyph coverage follows Unicode cmap records in file order.
use super::Face;
use read_fonts::{
    TableProvider,
    tables::cmap::{Cmap2, CmapSubtable, PlatformId, SubHeader},
    types::GlyphId,
};

impl Face {
    pub(crate) fn glyph_index(&self, ch: char) -> Option<GlyphId> {
        let cmap = self.font.tables().cmap().ok()?;
        cmap.encoding_records().iter().find_map(|record| {
            let subtable = record.subtable(cmap.offset_data()).ok()?;
            match (record.platform_id(), record.encoding_id()) {
                (PlatformId::Unicode, _) | (PlatformId::Windows, 1) => {}
                (PlatformId::Windows, 10) if matches!(subtable, CmapSubtable::Format12(_) | CmapSubtable::Format13(_)) => {}
                _ => return None,
            }
            match subtable {
                CmapSubtable::Format2(table) => high_byte_glyph(&table, ch),
                other => other.map_codepoint(ch),
            }
            .filter(|id| *id != GlyphId::NOTDEF)
        })
    }
}

/// Format 2 has typed records in read-fonts, but no map_codepoint implementation.
fn high_byte_glyph(table: &Cmap2<'_>, ch: char) -> Option<GlyphId> {
    let code = u16::try_from(u32::from(ch)).ok()?;
    let key = table.sub_header_keys().get(usize::from(code >> 8))?.get();
    let data = table.offset_data().slice(..usize::from(table.length()))?;
    let offset = table.sub_header_keys_byte_range().end + usize::from(key);
    let header = data.read_ref_at::<SubHeader>(offset).ok()?;
    let index = (code & 0xff).checked_sub(header.first_code())?;
    if index >= header.entry_count() {
        return None;
    }
    // idRangeOffset is relative to its own address in the subheader.
    let glyph = data
        .read_at::<u16>(offset + 6 + usize::from(header.id_range_offset()) + 2 * usize::from(index))
        .ok()?;
    (glyph != 0).then(|| GlyphId::from(glyph.wrapping_add_signed(header.id_delta())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use read_fonts::{FontData, FontRead};

    #[test]
    fn format_two_maps_single_and_double_byte_codes() {
        let mut bytes = vec![0; Cmap2::MIN_SIZE];
        bytes[..2].copy_from_slice(&2u16.to_be_bytes());
        bytes[6 + 2 * 0x12..8 + 2 * 0x12].copy_from_slice(&8u16.to_be_bytes());
        // Two subheaders followed by their glyph arrays.
        for value in [0x41u16, 1, 0, 10, 0x34, 2, 1, 4, 17, 22, 0] {
            bytes.extend(value.to_be_bytes());
        }
        let length = bytes.len() as u16;
        bytes[2..4].copy_from_slice(&length.to_be_bytes());
        let table = Cmap2::read(FontData::new(&bytes)).unwrap();
        assert_eq!(high_byte_glyph(&table, 'A'), Some(GlyphId::new(17)));
        assert_eq!(high_byte_glyph(&table, '\u{1234}'), Some(GlyphId::new(23)));
        assert_eq!(high_byte_glyph(&table, '\u{1235}'), None);
        assert_eq!(high_byte_glyph(&table, '\u{1236}'), None);
    }
}
