//! Preserves section gaps as standalone records or padding on the preceding item.

use crate::domain::item::{Item, ItemModule, RecordedBit};

fn record_bits(item: &mut Item, bits: &[bool], absolute_start: u64) {
    item.bits
        .extend(bits.iter().enumerate().map(|(idx, &bit)| RecordedBit {
            bit,
            offset: absolute_start + idx as u64,
        }));
}

pub(super) fn standalone(
    bits: Vec<bool>,
    section_bit_offset: u64,
    start_offset: u64,
    residue_len: u64,
    opaque: bool,
) -> Item {
    let mut residue = Item::default();
    residue.expected_start_bit = start_offset;
    residue.code = "    ".to_string();
    let start = section_bit_offset + start_offset;
    record_bits(&mut residue, &bits, start);
    residue.modules.push(if opaque {
        ItemModule::Opaque(bits)
    } else {
        ItemModule::Residue(bits)
    });
    // Preserve the declared span even when the recovery reader captured fewer bits.
    residue.range.start = start;
    residue.range.end = start + residue_len;
    residue.total_bits = residue_len;
    residue
}

/// Record a captured tail inside an already declared span without widening it.
pub(super) fn record_padding(item: &mut Item, bits: Vec<bool>, absolute_start: u64) {
    record_bits(item, &bits, absolute_start);
    item.body.alpha_alignment_padding.extend(bits);
}

/// The caller owns the end position because each recovery path has a different boundary.
pub(super) fn append_padding(
    item: &mut Item,
    bits: Vec<bool>,
    section_bit_offset: u64,
    start_offset: u64,
    declared_len: u64,
) {
    if !bits.is_empty() {
        record_padding(item, bits, section_bit_offset + start_offset);
    }
    item.total_bits += declared_len;
    if let Some(width) = &mut item.logical_width {
        *width += declared_len;
    }
}

#[cfg(test)]
mod tests {
    use super::{append_padding, record_padding, standalone};
    use crate::domain::item::{Item, ItemModule, RecordedBit};

    #[d2r_macros::invariant_test]
    fn section_residue_keeps_declared_span_and_only_captured_bits() {
        for opaque in [false, true] {
            let residue = standalone(vec![true, false], 73, 35, 7, opaque);
            assert_eq!(residue.expected_start_bit, 35);
            assert_eq!((residue.range.start, residue.range.end), (108, 115));
            assert_eq!(residue.total_bits, 7);
            assert_eq!(
                residue.bits,
                [
                    RecordedBit {
                        bit: true,
                        offset: 108
                    },
                    RecordedBit {
                        bit: false,
                        offset: 109
                    },
                ]
            );
            let captured = match residue.modules.as_slice() {
                [ItemModule::Opaque(bits)] if opaque => bits,
                [ItemModule::Residue(bits)] if !opaque => bits,
                _ => panic!("unexpected residue module"),
            };
            assert_eq!(captured.as_slice(), &[true, false]);
        }
    }

    #[d2r_macros::invariant_test]
    fn captured_tail_keeps_declared_width_and_absolute_offsets() {
        let mut item = Item::default();
        item.total_bits = 9;
        item.logical_width = Some(7);
        item.range.start = 32;
        item.range.end = 41;
        item.body.alpha_alignment_padding.push(false);

        record_padding(&mut item, vec![true, false], 39);

        assert_eq!(item.bits.len(), 2);
        assert_eq!(
            item.bits[0],
            RecordedBit {
                bit: true,
                offset: 39
            }
        );
        assert_eq!(
            item.bits[1],
            RecordedBit {
                bit: false,
                offset: 40
            }
        );
        assert_eq!(item.body.alpha_alignment_padding, [false, true, false]);
        assert_eq!(item.total_bits, 9);
        assert_eq!(item.logical_width, Some(7));
        assert_eq!((item.range.start, item.range.end), (32, 41));
    }

    #[d2r_macros::invariant_test]
    fn padding_retains_prior_data_and_optional_width_on_partial_capture() {
        for width in [None, Some(9)] {
            let mut item = Item::default();
            item.total_bits = 9;
            item.logical_width = width;
            item.range.end = 41;
            item.body.alpha_alignment_padding.push(false);
            item.bits.push(RecordedBit {
                bit: false,
                offset: 40,
            });

            append_padding(&mut item, vec![true, false], 27, 14, 5);

            assert_eq!(item.body.alpha_alignment_padding, [false, true, false]);
            assert_eq!(item.total_bits, 14);
            assert_eq!(item.logical_width, width.map(|w| w + 5));
            assert_eq!(item.range.end, 41);
            assert_eq!(
                item.bits,
                [
                    RecordedBit {
                        bit: false,
                        offset: 40
                    },
                    RecordedBit {
                        bit: true,
                        offset: 41
                    },
                    RecordedBit {
                        bit: false,
                        offset: 42
                    },
                ]
            );
        }
    }
}
