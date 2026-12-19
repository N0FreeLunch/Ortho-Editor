use std::io::{self, Cursor};
use bitstream_io::{BitRead, BitReader, BitWrite, BitWriter, LittleEndian};
use crate::data::generated::layout_policy::LEGACY_CHARACTER_ATTRIBUTE_WIRE_LAYOUT as CHARACTER_ATTRIBUTE_WIRE;
use super::stat_cost;

fn read_bits_dynamic(
    reader: &mut BitReader<Cursor<&[u8]>, LittleEndian>,
    count: u32,
) -> io::Result<u32> {
    let mut value = 0;
    for i in 0..count {
        if reader.read_bit()? {
            value |= 1 << i;
        }
    }
    Ok(value)
}

fn write_bits_dynamic<W: BitWrite>(
    writer: &mut W,
    count: u32,
    value: u32,
) -> io::Result<()> {
    for i in 0..count {
        writer.write_bit((value >> i) & 1 != 0)?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct AttributeEntry {
    pub stat_id: u32,
    pub param: u32,
    pub raw_value: u32,
    pub opaque_bits: Option<Vec<bool>>,
}

#[derive(Clone, Debug)]
pub struct AttributeSection {
    pub entries: Vec<AttributeEntry>,
    pub raw_bytes: Vec<u8>,
}

impl AttributeSection {
    pub fn parse(bytes: &[u8], gf_pos: usize, if_pos: usize) -> io::Result<Self> {
        let version = crate::domain::header::axiom::read_save_version(bytes);
        let is_alpha = version == 105;
        
        // Skip the 'gf' marker (2 bytes) before parsing the bitstream
        let bitstream_start = gf_pos + CHARACTER_ATTRIBUTE_WIRE.marker.len();
        let bitstream_end = if_pos;
        
        let mut reader = BitReader::endian(
            Cursor::new(&bytes[bitstream_start..bitstream_end]),
            LittleEndian,
        );
        let raw_bytes = bytes[gf_pos..if_pos].to_vec();
        let mut entries = Vec::new();
        let total_bits = ((bitstream_end - bitstream_start) * 8) as u64;
        loop {
            let pos = reader.position_in_bits()?;
            if total_bits.saturating_sub(pos) < u64::from(CHARACTER_ATTRIBUTE_WIRE.stat_id_bits) {
                break;
            }
            let stat_id = reader.read::<{ CHARACTER_ATTRIBUTE_WIRE.stat_id_bits }, u32>()?;
            if stat_id == CHARACTER_ATTRIBUTE_WIRE.terminator_id {
                break;
            }
            let cost = stat_cost(stat_id);
            if let Some(cost) = cost {
                let remaining = total_bits.saturating_sub(reader.position_in_bits()?);
                if (cost.save_param_bits as u64) > remaining {
                    break;
                }
                let param = if cost.save_param_bits > 0 {
                    read_bits_dynamic(&mut reader, cost.save_param_bits as u32)?
                } else {
                    0
                };
                let save_bits = char_stat_save_bits(stat_id, is_alpha);
                let remaining = total_bits.saturating_sub(reader.position_in_bits()?);
                if (save_bits as u64) > remaining {
                    break;
                }
                let raw_value = if save_bits > 0 {
                    read_bits_dynamic(&mut reader, save_bits as u32)?
                } else {
                    0
                };
                entries.push(AttributeEntry {
                    stat_id,
                    param,
                    raw_value,
                    opaque_bits: None,
                });
            } else {
                // Unknown stat ID: collect remaining bits as opaque block
                let mut bits = Vec::new();
                while let Ok(bit) = reader.read_bit() {
                    bits.push(bit);
                }
                entries.push(AttributeEntry {
                    stat_id,
                    param: 0,
                    raw_value: 0,
                    opaque_bits: Some(bits),
                });
                break; // After one opaque block, we stop because we don't know the next stat boundary
            }
        }
        Ok(AttributeSection { entries, raw_bytes })
    }

    pub fn to_bytes(&self, is_alpha: bool) -> io::Result<Vec<u8>> {
        self.to_bytes_from_entries(is_alpha)
    }

    pub fn to_bytes_from_entries(&self, is_alpha: bool) -> io::Result<Vec<u8>> {
        let mut buf = CHARACTER_ATTRIBUTE_WIRE.marker.to_vec();
        let mut rest = self.to_bytes_bits(is_alpha).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        buf.append(&mut rest);
        Ok(buf)
    }

    pub fn to_bytes_bits(&self, alpha_mode: bool) -> io::Result<Vec<u8>> {
        let mut writer = BitWriter::endian(Vec::new(), LittleEndian);

        for entry in &self.entries {
            // Retail omits unspent skill points, even if an opaque payload is present.
            if !alpha_mode && entry.stat_id == 5 {
                continue;
            }

            write_bits_dynamic(
                &mut writer,
                CHARACTER_ATTRIBUTE_WIRE.stat_id_bits,
                entry.stat_id,
            )?;
            if !alpha_mode {
                if let Some(bits) = &entry.opaque_bits {
                    for &bit in bits {
                        writer.write_bit(bit)?;
                    }
                    continue;
                }
            }

            let bits = char_stat_save_bits(entry.stat_id, alpha_mode);
            let param_bits = stat_cost(entry.stat_id).map_or(0, |cost| cost.save_param_bits as u32);
            if param_bits > 0 {
                write_bits_dynamic(&mut writer, param_bits, entry.param)?;
            }
            write_bits_dynamic(&mut writer, bits, entry.raw_value)?;
        }

        write_bits_dynamic(
            &mut writer,
            CHARACTER_ATTRIBUTE_WIRE.stat_id_bits,
            CHARACTER_ATTRIBUTE_WIRE.terminator_id,
        )?;
        writer.byte_align()?;

        Ok(writer.into_writer())
    }

    pub fn raw_value(&self, stat_id: u32) -> Option<u32> {
        self.entries
            .iter()
            .find(|entry| entry.stat_id == stat_id)
            .map(|entry| entry.raw_value)
    }

    pub fn set_raw(&mut self, stat_id: u32, raw_value: u32) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.stat_id == stat_id) {
            e.raw_value = raw_value;
        } else {
            self.entries.push(AttributeEntry {
                stat_id,
                param: 0,
                raw_value,
                opaque_bits: None,
            });
        }
    }

    pub fn set_value(&mut self, stat_id: u32, logical_value: i32, save_add: i32) {
        self.set_raw(stat_id, (logical_value + save_add) as u32);
    }

    pub(crate) fn set_actual_value(&mut self, stat_id: u32, logical_value: i32, is_alpha: bool) {
        self.set_value(stat_id, logical_value, char_stat_save_add(stat_id, is_alpha));
    }

    pub fn actual_value(&self, stat_id: u32, is_alpha: bool) -> Option<i32> {
        self.entries
            .iter()
            .find(|entry| entry.stat_id == stat_id)
            .and_then(|entry| {
                let save_add = char_stat_save_add(stat_id, is_alpha);
                Some(entry.raw_value as i32 - save_add)
            })
    }
}

pub fn char_stat_save_add(_stat_id: u32, _is_alpha: bool) -> i32 {
    0
}

pub fn char_stat_save_bits(stat_id: u32, is_alpha: bool) -> u32 {
    crate::data::generated::layout_policy::legacy_character_attribute_value_bits_override(
        stat_id, is_alpha,
    )
    .unwrap_or_else(|| stat_cost(stat_id).map(|c| c.save_bits as u32).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::{AttributeEntry, AttributeSection};
    use d2r_macros::invariant_test;

    fn section(stat_id: u32, raw_value: u32, opaque_bits: Option<Vec<bool>>) -> AttributeSection {
        AttributeSection {
            entries: vec![AttributeEntry {
                stat_id,
                param: 0,
                raw_value,
                opaque_bits,
            }],
            raw_bytes: Vec::new(),
        }
    }

    #[invariant_test]
    fn skill_points_are_omitted_only_in_retail() {
        let points = section(5, 152, Some(vec![true]));
        assert_eq!(points.to_bytes_bits(false).unwrap(), [255, 1]);
        assert_eq!(points.to_bytes_bits(true).unwrap(), [5, 48, 255, 3]);
    }

    #[invariant_test]
    fn opaque_payload_and_experience_bonus_width_follow_mode() {
        // Stat 85 has an eight-bit Alpha value and a nine-bit retail value.
        let mut bonus = section(85, 42, Some(vec![true, false, true, true, false]));
        assert_eq!(bonus.to_bytes_bits(false).unwrap(), [85, 218, 127]);
        assert_eq!(bonus.to_bytes_bits(true).unwrap(), [85, 84, 254, 3]);

        bonus.entries[0].opaque_bits = None;
        assert_eq!(bonus.to_bytes_bits(false).unwrap(), [85, 84, 252, 7]);
        assert_eq!(bonus.to_bytes_bits(true).unwrap(), [85, 84, 254, 3]);
    }
}
