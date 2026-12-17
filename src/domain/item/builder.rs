use crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY;
use crate::domain::item::ethereal::{ethereal_defense, ethereal_maximum};
use crate::domain::item::subdomains::affix::RareAffixSegment;
use crate::domain::item::{
    Item, ItemEditorExt, ItemHeader, ItemQuality, entity::D2rV3AuxiliaryData,
};
use crate::domain::stats::ItemProperty;

mod affix_generation;
pub(crate) use affix_generation::{AffixDamageGroup, FlatDamageAffix};
pub use affix_generation::{
    AffixChoice, AffixGenerationError, AffixRoll, LowQualityDurability, LowQualityPhysicalFields,
    SetTemplateRoll, StaffmodChoice, SuperiorPhysicalRoll,
};

pub(crate) const PROPERTY_TERMINATOR_ID: u32 =
    (1_u32 << LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits) - 1;

pub(crate) fn property_terminator() -> ItemProperty {
    ItemProperty::new(
        PROPERTY_TERMINATOR_ID,
        "terminator".into(),
        0,
        0,
        0,
        Default::default(),
    )
}

#[cfg(test)]
#[path = "builder/unique_set_manufacture_tests.rs"]
mod unique_set_manufacture_tests;

#[derive(Debug, Clone)]
pub struct ItemBuilder {
    item: Item,
    generated_armor_defense: Option<GeneratedArmorDefense>,
}

#[derive(Debug, Clone, Copy)]
struct GeneratedArmorDefense {
    ordinary: u32,
    maximum: u32,
}

/// Selects an armor base's defense roll from its unmodified source range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseDefenseRoll {
    Minimum,
    Maximum,
    Exact(u16),
}

impl BaseDefenseRoll {
    fn within(self, minimum: u32, maximum: u32) -> Option<u32> {
        let value = match self {
            Self::Minimum => minimum,
            Self::Maximum => maximum,
            Self::Exact(value) => u32::from(value),
        };
        (minimum..=maximum).contains(&value).then_some(value)
    }
}

impl ItemBuilder {
    pub fn new() -> Self {
        Self::with_item(Item::empty_for_tests())
    }

    /// Sets the independent item seed and item level through the domain setters.
    pub fn identity(mut self, seed: u32, level: u8) -> Self {
        self.item.set_id(Some(seed));
        self.item.set_level(Some(level));
        self
    }

    pub fn with_item(item: Item) -> Self {
        Self {
            item,
            generated_armor_defense: None,
        }
    }

    pub fn code(mut self, code: impl Into<String>) -> Self {
        let code = code.into();
        if self.item.body.code.trim() != code.trim() {
            self.generated_armor_defense = None;
        }
        if self.item.body.code != code || self.item.code != code {
            self.item.bits.clear();
            self.item.body.alpha_code_bits.clear();
        }
        self.item.body.code = code.clone();
        self.item.code = code;
        self
    }

    /// Fills physical fields for a plain, identified V3 armor or weapon before applying effects.
    /// Omitted defense selects the armor's maximum roll. Weapons require omitted defense.
    /// Omitted wear starts at full durability. Stackable weapons start at full quantity.
    pub fn generated_base_physical(
        self,
        defense: Option<BaseDefenseRoll>,
        current_durability: Option<u16>,
    ) -> Result<Self, &'static str> {
        self.generated_base_physical_with_quantity(defense, current_durability, None)
    }

    /// Fills ordinary V3 physical fields, with an optional explicit stack quantity.
    /// Quantity is valid only on stackable equipment and may be zero.
    pub fn generated_base_physical_with_quantity(
        self,
        defense: Option<BaseDefenseRoll>,
        current_durability: Option<u16>,
        quantity: Option<u32>,
    ) -> Result<Self, &'static str> {
        self.generate_base_physical(defense, current_durability, false, quantity)
    }

    /// Authors an identified Ethereal V3 base before affixes or Runeword effects.
    /// Defense selects the source roll before the Ethereal adjustment. Omitted wear
    /// starts at the reduced maximum. On stackable bases quantity defaults to a full stack.
    pub fn generated_ethereal_base_physical(
        self,
        defense: Option<BaseDefenseRoll>,
        current_durability: Option<u16>,
        quantity: Option<u32>,
    ) -> Result<Self, &'static str> {
        self.generate_base_physical(defense, current_durability, true, quantity)
    }

    fn generate_base_physical(
        mut self,
        defense: Option<BaseDefenseRoll>,
        current_durability: Option<u16>,
        ethereal: bool,
        quantity: Option<u32>,
    ) -> Result<Self, &'static str> {
        use crate::data::affix_creation_policy::AFFIX_CREATION_SAVE_VERSION;
        use crate::data::generated::layout_policy::{
            D2rV3ExtendedPayloadWidths, D2rV3ItemHeaderFlags,
        };
        use crate::data::{DataRepository, item_specs::get_base_item_spec};
        use crate::domain::stats::fits_unsigned_save_field;

        let item = &self.item;
        if item.header.save_is_alpha
            || item.header.is_compact
            || !item.header.is_identified
            || item.header.is_ethereal
            || item.header.is_runeword
            || item.header.flags & (D2rV3ItemHeaderFlags::ETHEREAL | D2rV3ItemHeaderFlags::RUNEWORD)
                != 0
            || item.header.quality != Some(ItemQuality::Normal)
            || item.body.d2r_v3_auxiliary.as_ref().is_none_or(|aux| {
                aux.save_version != AFFIX_CREATION_SAVE_VERSION || aux.concealed_stats.is_some()
            })
            || item
                .properties
                .iter()
                .any(|property| property.stat_id != PROPERTY_TERMINATOR_ID)
            || !item.set_attributes.is_empty()
            || !item.runeword_attributes.is_empty()
        {
            return Err("Expected an ordinary identified V3 base before item effects");
        }
        if item.body.defense.is_some()
            || item.body.current_durability.is_some()
            || item.body.max_durability.is_some()
            || item.defense.is_some()
            || item.current_durability.is_some()
            || item.max_durability.is_some()
        {
            return Err("Base physical fields are already set");
        }

        let code = item.body.code.trim();
        let template = DataRepository::get_item_template(code).ok_or("Unknown base item code")?;
        let spec = get_base_item_spec(code).ok_or("Missing base physical source data")?;
        let base_durability = if ethereal {
            spec.durability_without_modifiers()
        } else {
            spec.durability
        };
        if !(template.is_armor || template.is_weapon)
            || (ethereal && (!template.has_durability || base_durability == 0))
            || (!template.has_durability && base_durability != 0)
            || (template.has_durability && base_durability == 0)
            || (ethereal && template.has_quest_difficulty)
        {
            return Err("Expected a durable armor or weapon base");
        }
        let no_durability = !template.has_durability && base_durability == 0;
        if no_durability && current_durability.is_some() {
            return Err("Current durability exceeds the base maximum");
        }
        let maximum = if ethereal {
            ethereal_maximum(u32::from(base_durability))
        } else {
            u32::from(base_durability)
        };
        let current = current_durability.map_or(maximum, u32::from);
        if current > maximum {
            return Err("Current durability exceeds the base maximum");
        }
        let defense = if template.is_armor {
            let roll = defense
                .unwrap_or(BaseDefenseRoll::Maximum)
                .within(u32::from(spec.min_ac), u32::from(spec.max_ac))
                .ok_or("Defense roll is outside the base range")?;
            Some(if ethereal {
                ethereal_defense(roll)
            } else {
                roll
            })
        } else {
            if defense.is_some() {
                return Err("Weapon bases do not have a defense roll");
            }
            None
        };

        if ethereal || template.is_stackable {
            if item.quantity.is_some()
                || item.body.quantity.is_some()
                || item
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .is_some_and(|aux| aux.has_quantity)
                || item.properties != item.stats.properties
                || item.properties.len() > 1
                || item.properties.iter().any(|property| property.is_opaque)
            {
                return Err(if ethereal {
                    "Expected an unaugmented Ethereal base"
                } else {
                    "Expected an unaugmented stackable base"
                });
            }
            if !fits_unsigned_save_field(72, current)
                || !fits_unsigned_save_field(73, maximum)
                || defense.is_some_and(|value| !fits_unsigned_save_field(31, value))
            {
                return Err(if ethereal {
                    "Ethereal physical fields exceed their saved widths"
                } else {
                    "Stackable physical fields exceed their saved widths"
                });
            }
        }
        let quantity = if template.is_stackable {
            let limit = template
                .max_stack
                .filter(|&limit| limit > 0)
                .ok_or("Missing base stack size")?;
            let value = quantity.unwrap_or(limit);
            if value > limit || value >= (1 << D2rV3ExtendedPayloadWidths::QUANTITY) {
                return Err("Quantity exceeds the base stack limit");
            }
            Some(value)
        } else {
            if quantity.is_some() {
                return Err("Expected a stackable base for quantity");
            }
            None
        };
        if ethereal {
            self.item.edit().set_ethereal(true);
        }
        if ethereal || quantity.is_some() {
            self.item.set_quantity(quantity);
            if let Some(auxiliary) = self.item.body.d2r_v3_auxiliary.as_mut() {
                auxiliary.has_quantity = quantity.is_some();
            }
            if self.item.properties.is_empty() {
                self = self.properties(vec![property_terminator()]);
            }
            self.item.properties_complete = true;
        }
        self.generated_armor_defense = defense.map(|ordinary| GeneratedArmorDefense {
            ordinary,
            maximum: u32::from(spec.max_ac),
        });
        self.item.set_defense(defense);
        if no_durability {
            self.item.set_durability(None, Some(0));
        } else {
            self.item.set_durability(Some(current), Some(maximum));
        }
        Ok(self)
    }

    pub fn version(mut self, version: u8) -> Self {
        if self.item.header.version != version {
            self.item.bits.clear();
        }
        self.item.header.version = version;
        self
    }

    pub fn is_compact(mut self, is_compact: bool) -> Self {
        if self.item.header.is_compact != is_compact {
            self.item.bits.clear();
        }
        self.item.header.is_compact = is_compact;
        self
    }

    pub fn quality(mut self, quality: ItemQuality) -> Self {
        if self.item.header.quality != Some(quality) {
            self.item.bits.clear();
        }
        self.item.header.quality = Some(quality);
        self
    }

    /// Supplies the archetype ID shared by Unique and Set item qualities.
    /// Quality and encoded-width validation remain the serializer's contract.
    pub fn unique_or_set_id(mut self, id: Option<u16>) -> Self {
        if self.item.unique_id != id {
            self.item.bits.clear();
        }
        self.item.unique_id = id;
        self
    }

    /// Supplies ordered public Set lists after explicit V3 layout metadata.
    /// Flag positions are retained; list order is never inferred or repaired.
    pub fn d2r_v3_set_data(
        mut self,
        flags: [bool; 5],
        groups: Vec<Vec<ItemProperty>>,
    ) -> Result<Self, &'static str> {
        if self.item.header.quality != Some(ItemQuality::Set)
            || !self.item.header.is_identified
            || self.item.header.save_is_alpha
        {
            return Err("Set data requires identified public V3 Set ownership");
        }
        let auxiliary = self
            .item
            .body
            .d2r_v3_auxiliary
            .as_mut()
            .ok_or("Set data requires explicit V3 layout metadata first")?;
        if auxiliary.concealed_stats.is_some() {
            return Err("Public Set data cannot replace a concealed owner");
        }
        let count = flags.iter().filter(|&&present| present).count();
        if groups.len() != count {
            return Err("Set presence flags and property list count disagree");
        }
        if self.item.set_list_count as usize != count
            || self.item.set_attributes != groups
            || self.item.stats.set_attributes != groups
            || auxiliary.set_property_flags != Some(flags)
        {
            self.item.bits.clear();
        }
        self.item.set_list_count = count as u8;
        self.item.set_attributes = groups.clone();
        self.item.stats.set_attributes = groups;
        auxiliary.set_property_flags = Some(flags);
        Ok(self)
    }

    pub fn magic_affixes(mut self, prefix: Option<u16>, suffix: Option<u16>) -> Self {
        if self.item.magic_prefix != prefix || self.item.magic_suffix != suffix {
            self.item.bits.clear();
        }
        self.item.magic_prefix = prefix;
        self.item.magic_suffix = suffix;
        self
    }

    /// Sets the optional item graphic and invalidates cached serialization.
    pub fn graphics(mut self, index: Option<u8>) -> Self {
        if self.item.has_multiple_graphics != index.is_some()
            || self.item.multi_graphics_bits != index
        {
            self.item.bits.clear();
        }
        self.item.has_multiple_graphics = index.is_some();
        self.item.multi_graphics_bits = index;
        self
    }

    /// Sets the low/high quality subtype; the selected quality owns its validity.
    pub fn quality_subtype(mut self, subtype: Option<u8>) -> Self {
        if self.item.low_high_graphic_bits != subtype {
            self.item.bits.clear();
        }
        self.item.low_high_graphic_bits = subtype;
        self
    }

    /// Sets rare names and affix slots from their typed wire segment.
    pub fn rare_affixes(mut self, affixes: RareAffixSegment) -> Self {
        if [self.item.rare_name_1, self.item.rare_name_2] != affixes.names
            || self.item.rare_affixes != affixes.affixes
        {
            self.item.bits.clear();
        }
        self.item.rare_name_1 = affixes.names[0];
        self.item.rare_name_2 = affixes.names[1];
        self.item.rare_affixes = affixes.affixes;
        self
    }

    /// Supplies explicit V3 runeword metadata and an already resolved property list.
    pub fn d2r_v3_runeword_data(
        mut self,
        id: u16,
        level: Option<u8>,
        properties: Vec<ItemProperty>,
    ) -> Self {
        use crate::data::generated::layout_policy::D2rV3ItemHeaderFlags as F;
        if !self.item.header.is_runeword
            || self.item.header.flags & F::RUNEWORD == 0
            || self.item.runeword_id != Some(id)
            || self.item.runeword_level != level
            || self.item.runeword_attributes != properties
            || self.item.stats.runeword_attributes != properties
        {
            self.item.bits.clear();
        }
        self.item.header.is_runeword = true;
        self.item.header.flags |= F::RUNEWORD;
        self.item.runeword_id = Some(id);
        self.item.runeword_level = level;
        self.item.stats.runeword_attributes = properties.clone();
        self.item.runeword_attributes = properties;
        self
    }

    pub fn property(mut self, property: ItemProperty) -> Self {
        self.item.bits.clear();
        self.item.properties.push(property.clone());
        self.item.stats.properties.push(property);
        self
    }

    pub fn properties(mut self, properties: Vec<ItemProperty>) -> Self {
        if self.item.properties != properties || self.item.stats.properties != properties {
            self.item.bits.clear();
        }
        self.item.stats.properties = properties.clone();
        self.item.properties = properties;
        self
    }

    pub fn properties_complete(mut self, complete: bool) -> Self {
        if self.item.properties_complete != complete {
            self.item.bits.clear();
        }
        self.item.properties_complete = complete;
        self
    }

    pub fn header(mut self, header: ItemHeader) -> Self {
        if self.item.header != header {
            self.item.bits.clear();
        }
        if self.item.header.is_ethereal != header.is_ethereal {
            self.generated_armor_defense = None;
        }
        self.item.header = header;
        self
    }

    /// Sets both placement representations and discards stale placement/replay state.
    pub fn placement(mut self, mode: u8, location: u8, x: u8, y: u8, page: u8) -> Self {
        let placement = (mode, location, x, y, page);
        if (
            self.item.header.mode,
            self.item.header.location,
            self.item.header.x,
            self.item.header.y,
            self.item.header.page,
        ) != placement
            || (
                self.item.body.mode,
                self.item.body.location,
                self.item.body.x,
                self.item.body.y,
                self.item.body.page,
            ) != placement
        {
            self.item.bits.clear();
        }
        self.item.header.mode = mode;
        self.item.header.location = location;
        self.item.header.x = x;
        self.item.header.y = y;
        self.item.header.page = page;
        self.item.body.mode = mode;
        self.item.body.location = location;
        self.item.body.x = x;
        self.item.body.y = y;
        self.item.body.page = page;
        self.item.placement_status = None;
        self
    }

    /// Sets typed V3 layout inputs; an absent alignment field uses writer-generated padding.
    pub fn d2r_v3_auxiliary(mut self, auxiliary: D2rV3AuxiliaryData) -> Self {
        if self.item.body.d2r_v3_auxiliary.as_ref() != Some(&auxiliary) {
            self.item.bits.clear();
        }
        self.item.body.d2r_v3_auxiliary = Some(auxiliary);
        self
    }

    pub fn build(self) -> Item {
        self.item
    }
}

impl Default for ItemBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "builder/cache_edit_tests.rs"]
mod cache_edit_tests;

#[cfg(test)]
#[path = "builder/manufacture_matrix_tests.rs"]
mod manufacture_matrix_tests;

#[cfg(test)]
mod tests {
    use super::{BaseDefenseRoll, ItemBuilder};
    use crate::domain::item::{
        HuffmanTree, Item, ItemHeader, ItemQuality, RecordedBit,
        editor::ItemEditor,
        entity::D2rV3AuxiliaryData,
        stream::{ItemStreamDialect, PlayerItemStream},
    };
    use crate::domain::stats::ItemProperty;
    use d2r_macros::{invariant_test, settled_contract_test};
    use serde_json::json;

    fn make_serializable_header() -> ItemHeader {
        let mut header = ItemHeader::default();
        header.flags = 0x4D4A;
        header.version = 5;
        header.is_compact = false;
        header.save_is_alpha = true;
        header
    }

    #[test]
    fn builder_mirrors_code_into_body_and_legacy_fields() {
        let item = ItemBuilder::new().code("xrs").build();

        assert_eq!(item.body.code, "xrs");
        assert_eq!(item.code, "xrs");
        assert_eq!(item.code(), "xrs");
    }

    #[test]
    fn builder_keeps_header_fields_on_item_header() {
        let item = ItemBuilder::new().version(5).is_compact(true).build();

        assert_eq!(item.header.version, 5);
        assert!(item.header.is_compact);
    }

    #[test]
    fn builder_roundtrips_quality_and_stats() {
        let huffman = HuffmanTree::new();
        let item = ItemBuilder::new()
            .header(make_serializable_header())
            .code("ci0 ")
            .quality(ItemQuality::Magic)
            .magic_affixes(Some(12), Some(34))
            .build();

        let bytes = item
            .to_bytes(0, &huffman, true)
            .expect("builder-authored item should serialize");
        let parsed =
            Item::from_bytes(&bytes, &huffman, true).expect("serialized item should roundtrip");

        assert!(
            parsed.header.quality == Some(ItemQuality::Magic)
                || parsed.header.alpha_quality_raw == Some(ItemQuality::Magic as u8)
        );
        assert_eq!(parsed.magic_prefix, Some(12));
        assert_eq!(parsed.magic_suffix, Some(34));
    }

    fn plain_base(code: &str, flags: u32) -> ItemBuilder {
        ItemBuilder::new()
            .header(ItemHeader {
                flags,
                version: 101,
                is_identified: true,
                ..Default::default()
            })
            .code(code)
            .quality(ItemQuality::Normal)
            .placement(0, 0, 0, 0, 4)
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(5),
                ..Default::default()
            })
    }

    #[settled_contract_test]
    fn base_physical_rolls_follow_armor_and_weapon_tables() {
        for (roll, expected) in [
            (Some(BaseDefenseRoll::Minimum), 3),
            (Some(BaseDefenseRoll::Exact(4)), 4),
            (None, 5),
        ] {
            let armor = plain_base("cap ", 0x0080_0010)
                .generated_base_physical(roll, None)
                .unwrap()
                .build();
            assert_eq!(armor.defense, Some(expected));
            assert_eq!(armor.defense, armor.body.defense);
            assert_eq!(
                (armor.current_durability, armor.max_durability),
                (Some(12), Some(12))
            );
        }
        let weapon = plain_base("ktr ", 0x0080_0010)
            .generated_base_physical(None, Some(45))
            .unwrap()
            .build();
        assert_eq!(weapon.defense, None);
        assert_eq!(
            (weapon.current_durability, weapon.max_durability),
            (Some(45), Some(48))
        );
        assert_eq!(weapon.current_durability, weapon.body.current_durability);
        assert_eq!(weapon.max_durability, weapon.body.max_durability);
    }

    #[settled_contract_test]
    fn base_physical_rejects_values_and_contexts_outside_plain_gear() {
        let base = |code| plain_base(code, 0x0080_0010);
        assert_eq!(
            base("cap")
                .generated_base_physical(Some(BaseDefenseRoll::Exact(6)), None)
                .unwrap_err(),
            "Defense roll is outside the base range"
        );
        assert_eq!(
            base("cap")
                .generated_base_physical(None, Some(13))
                .unwrap_err(),
            "Current durability exceeds the base maximum"
        );
        assert_eq!(
            base("ktr")
                .generated_base_physical(Some(BaseDefenseRoll::Minimum), None)
                .unwrap_err(),
            "Weapon bases do not have a defense roll"
        );
        assert_eq!(
            base("rin").generated_base_physical(None, None).unwrap_err(),
            "Expected a durable armor or weapon base"
        );
        assert!(
            base("cap")
                .quality(ItemQuality::High)
                .generated_base_physical(None, None)
                .is_err()
        );
        assert!(
            base("cap")
                .is_compact(true)
                .generated_base_physical(None, None)
                .is_err()
        );
        assert_eq!(
            base("cap")
                .generated_base_physical(None, None)
                .unwrap()
                .generated_base_physical(None, None)
                .unwrap_err(),
            "Base physical fields are already set"
        );
    }

    fn manufactured_cap() -> Item {
        let property_bits =
            crate::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
        let terminator = ItemProperty::new(
            (1u32 << property_bits) - 1,
            "terminator".to_string(),
            0,
            0,
            0,
            Default::default(),
        );
        let mut item = plain_base("cap ", 0x0080_2010)
            .identity(751_292_568, 6)
            .generated_base_physical(None, Some(11))
            .unwrap()
            .properties(vec![terminator])
            .properties_complete(true)
            .build();
        ItemEditor::new(&mut item).set_sockets(2);
        item
    }

    fn fixture_bytes(name: &str) -> Vec<u8> {
        let _ = dotenvy::dotenv();
        let root = std::env::var_os("D2R_CORE_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        std::fs::read(
            root.join("tests/fixtures/savegames/gameplay/normal/act1")
                .join(name),
        )
        .expect("manufacturing witness fixture must exist")
    }

    fn range_bits(bytes: &[u8], range: crate::domain::item::ItemBitRange) -> Vec<bool> {
        assert!(range.start < range.end && range.end <= bytes.len() as u64 * 8);
        (range.start..range.end)
            .map(|offset| bytes[offset as usize / 8] & (1 << (offset % 8)) != 0)
            .collect()
    }

    fn bit_comparison(expected: &[bool], actual: &[bool]) -> serde_json::Value {
        let changed = expected.iter().zip(actual).filter(|(a, b)| a != b).count();
        json!({
            "expected_bits": expected.len(), "actual_bits": actual.len(),
            "hamming_distance_in_overlap": changed,
            "length_delta_bits": actual.len() as i64 - expected.len() as i64,
            "exact_match": expected == actual,
            "first_difference": expected.iter().zip(actual).position(|(a,b)| a != b)
                .or_else(|| (expected.len() != actual.len()).then_some(expected.len().min(actual.len())))
        })
    }

    #[settled_contract_test]
    fn manufacture_builder_inputs_and_comparator_controls() {
        let mut cached = Item::default();
        cached.bits.push(RecordedBit {
            bit: true,
            offset: 123,
        });
        cached.placement_status = Some(crate::domain::item::LevelResult::Resolved(
            crate::domain::item::ItemPlacement {
                container: 7,
                page: Some(1),
                x: 9,
                y: 9,
            },
        ));
        let item = ItemBuilder::with_item(cached)
            .placement(1, 3, 4, 2, 0)
            .build();
        assert_eq!(
            (
                item.header.mode,
                item.header.location,
                item.header.x,
                item.header.y,
                item.header.page
            ),
            (1, 3, 4, 2, 0)
        );
        assert_eq!(
            (
                item.body.mode,
                item.body.location,
                item.body.x,
                item.body.y,
                item.body.page
            ),
            (1, 3, 4, 2, 0)
        );
        assert!(item.bits.is_empty());
        assert!(item.placement_status.is_none());
        let mut cached = item;
        cached.bits.push(RecordedBit {
            bit: false,
            offset: 456,
        });
        let item = ItemBuilder::with_item(cached)
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(5),
                ..Default::default()
            })
            .build();
        assert!(item.bits.is_empty());
        assert_eq!(
            item.body.d2r_v3_auxiliary.as_ref().unwrap().stored_in,
            Some(5)
        );
        assert_eq!(
            bit_comparison(&[true, false], &[true, false])["exact_match"],
            true
        );
        assert_eq!(
            bit_comparison(&[true, false], &[false, false])["hamming_distance_in_overlap"],
            1
        );
        assert_eq!(
            bit_comparison(&[true, false], &[true])["exact_match"],
            false
        );
    }

    #[invariant_test]
    fn manufacture_cap_matches_reference_and_preserves_insertion_boundaries() {
        let huffman = HuffmanTree::new();
        let item = manufactured_cap();
        assert!(item.bits.is_empty() && item.segments.is_empty() && item.gap_bits.is_empty());
        assert!(item.body.alpha_code_bits.is_empty() && item.modules.is_empty());
        assert_eq!((item.range.start, item.range.end), (0, 0));
        assert!(item.parser_consumption.bits().is_none());
        assert!(
            item.body
                .d2r_v3_auxiliary
                .as_ref()
                .unwrap()
                .alignment_padding
                .is_none()
        );
        let generated = item
            .to_bits_d2r_v3(&huffman)
            .expect("manufactured item must encode");

        let reference = fixture_bytes("TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s");
        let reference_stream = PlayerItemStream::read(&reference, &huffman).unwrap();
        assert_eq!(reference_stream.dialect, ItemStreamDialect::D2rV3);
        let target = &reference_stream.items[11];
        assert_eq!(target.code.trim(), "cap");
        assert_eq!(target.id, Some(751_292_568));
        assert_eq!((target.range.start, target.range.end), (8592, 8760));
        let original = range_bits(
            &reference,
            crate::domain::item::ItemBitRange {
                start: 8592,
                end: 8760,
            },
        );
        assert_eq!(generated.len(), 168);
        assert_eq!(bit_comparison(&original, &generated)["exact_match"], true);
        let mut wrong = manufactured_cap();
        ItemEditor::new(&mut wrong).set_defense(6);
        let wrong_bits = wrong.to_bits_d2r_v3(&huffman).unwrap();
        assert_eq!(wrong_bits.len(), original.len());
        let negative = bit_comparison(&original, &wrong_bits);
        assert_eq!(negative["exact_match"], false);
        assert!(negative["hamming_distance_in_overlap"].as_u64().unwrap() > 0);

        let base = fixture_bytes("TESTASSASSIN_Act1_FreshStart.d2s");
        let base_stream = PlayerItemStream::read(&base, &huffman).unwrap();
        assert_eq!(base_stream.dialect, ItemStreamDialect::D2rV3);
        let count = base_stream.items.len();
        assert_eq!(count, 8);
        assert!(
            base_stream
                .items
                .iter()
                .all(|item| item.id != Some(751_292_568))
        );
        let before_map = crate::save::map_core_sections(&base).unwrap();
        let mut items = base_stream.items.clone();
        items.push(item);
        let output = crate::save::rebuild_item_section(&base, &items, &huffman, false)
            .expect("public insertion assembly must accept the manufactured item");
        let after = PlayerItemStream::read(&output, &huffman).unwrap();
        assert_eq!(after.items.len(), count + 1);
        let inserted = &after.items[count];
        let inserted_bits = range_bits(&output, inserted.range);
        assert_eq!(
            bit_comparison(&original, &inserted_bits)["exact_match"],
            true
        );
        assert_eq!(inserted.id, Some(751_292_568));
        assert_eq!(inserted.quality, Some(ItemQuality::Normal));
        assert_eq!(
            (
                inserted.defense,
                inserted.current_durability,
                inserted.max_durability,
                inserted.sockets
            ),
            (Some(5), Some(11), Some(12), Some(2))
        );
        assert!(inserted.socketed_items.is_empty());
        let mut collateral = Vec::new();
        for (index, (before, item)) in base_stream.items.iter().zip(&after.items).enumerate() {
            let comparison = bit_comparison(
                &range_bits(&base, before.range),
                &range_bits(&output, item.range),
            );
            assert_eq!(comparison["exact_match"], true, "collateral item {index}");
            collateral.push(json!({"index": index, "code": before.code, "comparison": comparison}));
        }
        let after_map = crate::save::map_core_sections(&output).unwrap();
        let first_jm = before_map.first_jm();
        assert_eq!(after_map.first_jm(), first_jm);
        let before_count = u16::from_le_bytes(base[first_jm + 2..first_jm + 4].try_into().unwrap());
        let after_count =
            u16::from_le_bytes(output[first_jm + 2..first_jm + 4].try_into().unwrap());
        assert_eq!(before_count as usize, count);
        assert_eq!(after_count, before_count + 1);
        let prefix_differences: Vec<_> = (0..first_jm)
            .filter(|&offset| {
                use crate::domain::header::axiom::{CHECKSUM_OFFSET, FILE_SIZE_OFFSET};
                !(FILE_SIZE_OFFSET..FILE_SIZE_OFFSET + std::mem::size_of::<u32>()).contains(&offset)
                    && !(CHECKSUM_OFFSET..CHECKSUM_OFFSET + std::mem::size_of::<u32>())
                        .contains(&offset)
                    && base[offset] != output[offset]
            })
            .collect();
        assert!(prefix_differences.is_empty());
        let suffix_before = before_map.jm_positions[1];
        let suffix_after = after_map.jm_positions[1];
        assert_eq!(&base[suffix_before..], &output[suffix_after..]);
        assert_eq!(suffix_after - suffix_before, generated.len() / 8);
        let saved = crate::save::Save::from_bytes(&output).unwrap();
        assert_eq!(saved.header.file_size as usize, output.len());
        assert_eq!(
            saved.header.checksum,
            crate::save::recalculate_checksum(&output).unwrap()
        );
        let restored =
            crate::save::rebuild_item_section(&output, &after.items[..count], &huffman, false)
                .expect("removing the authored Cap must restore the initial save");
        assert_eq!(restored, base);
        let report = json!({
            "schema_version": 1, "recipe_source_independent": true, "source_cache_bits_used": 0,
            "recipe": {"code":"cap", "id":751_292_568u32,"level":6,"defense":5,
                "current_durability":11,"maximum_durability":12,"sockets":2,"filled_sockets":0,
                "item_version":101,"save_version":105,"stored_in":5,"mode":0,"location":0,"x":0,"y":0,"page":4},
            "target_source_range":[8592,8760],"target_before_insertion":bit_comparison(&original,&generated),
            "target_after_insertion":bit_comparison(&original,&inserted_bits),
            "inserted_range":[inserted.range.start,inserted.range.end],"negative_defense_control":negative,
            "collateral_items":collateral,"declared_count_before":before_count,"declared_count_after":after_count,
            "parsed_count_before":count,"parsed_count_after":after.items.len(),
            "prefix_preserved_except_integrity_words":true,"suffix_preserved":true,"exact_inverse":true,
            "before_bytes":base.len(),"after_bytes":output.len(),"checksum_valid":true,
            "game_load":"unobserved","game_resave":"unobserved"
        });
        if let Some(directory) = std::env::var_os("ORTHO_MANUFACTURE_PROOF_DIR") {
            let directory = std::path::PathBuf::from(directory);
            assert!(directory.is_absolute() && directory.is_dir());
            let mut save_file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join("manufactured-cap.d2s"))
                .unwrap();
            std::io::Write::write_all(&mut save_file, &output).unwrap();
            let report_file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join("manufacture-proof.json"))
                .unwrap();
            serde_json::to_writer_pretty(report_file, &report).unwrap();
        }
        println!(
            "manufacture witness: target={}bits0diff, collateral={}items0diff, count={}->{}, checksum valid",
            generated.len(),
            count,
            before_count,
            after_count
        );
    }
}
