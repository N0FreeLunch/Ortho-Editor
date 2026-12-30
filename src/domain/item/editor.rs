use crate::domain::item::Item;
use crate::domain::vo::ItemStatValue;

/// High-level Editor API for Item mutation.
/// This provides a safe, encapsulated interface for modifying items
/// while maintaining internal consistency.
pub struct ItemEditor<'a> {
    item: &'a mut Item,
}

impl<'a> ItemEditor<'a> {
    pub fn new(item: &'a mut Item) -> Self {
        Self { item }
    }

    /// Access reference to the underlying Item.
    pub fn item(&self) -> &Item {
        self.item
    }

    /// Access mutable reference to the underlying Item.
    pub fn item_mut(&mut self) -> &mut Item {
        self.item
    }

    fn ensure_extended(&mut self) {
        self.item.header.is_compact = false;
        self.item.is_compact = false;
        if !self.item.header.save_is_alpha {
            self.item.header.flags &=
                !crate::data::generated::layout_policy::D2rV3ItemHeaderFlags::COMPACT;
        } else {
            self.item.header.flags &= !(1 << 5);
        }
        self.item.bits.clear();
        self.item.body.alpha_alignment_padding.clear();
        self.item.body.alpha_header_gap_bits.clear();
        self.item.body.alpha_header_gap = None;
        self.item.body.alpha_body_gap_bits.clear();
        if let Some(auxiliary) = self.item.body.d2r_v3_auxiliary.as_mut() {
            auxiliary.alignment_padding = None;
        }
    }

    /// Sets the item's defense value.
    pub fn set_defense(&mut self, value: u32) -> &mut Self {
        self.ensure_extended();
        self.item.set_defense(Some(value));
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Sets the current and maximum durability.
    pub fn set_durability(&mut self, current: u32, max: u32) -> &mut Self {
        self.ensure_extended();
        self.item.set_durability(Some(current), Some(max));
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Sets the stack quantity for stackable items.
    pub fn set_quantity(&mut self, value: u32) -> &mut Self {
        self.item.set_quantity(Some(value));
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Sets or updates a specific stat value by its ID.
    /// Handles Alpha v105 stat mapping internally.
    pub fn set_stat(&mut self, stat_id: u32, value: i32) -> &mut Self {
        self.ensure_extended();
        // ItemStatValue::new returns a Result. For the editor API, we unwrap
        // as we expect the provided values to be valid for the given stat ID.
        if let Ok(v) = ItemStatValue::new(value) {
            self.item.set_property_value(stat_id, v);
        }
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Sets remaining charges for an identified V3 item's primary charged skill.
    /// The saved skill, level, and maximum charges are retained.
    pub fn set_primary_skill_charges(
        &mut self,
        skill: u16,
        level: u8,
        current: u8,
    ) -> Result<&mut Self, &'static str> {
        use crate::domain::stats::semantics::{
            CHARGED_SKILL_STAT_ID, decode_skill_charges_value, encode_skill_charges_value,
            encode_skill_param,
        };

        let param = encode_skill_param(u32::from(skill), u32::from(level))
            .filter(|&value| u16::try_from(value).is_ok())
            .ok_or("Skill or level exceeds the charged skill field")?;
        let index = Self::primary_property_index(self.item, CHARGED_SKILL_STAT_ID, param)?;
        let property = &self.item.properties[index];
        if property.raw_value != property.value || u16::try_from(property.value).is_err() {
            return Err("Primary charged skill value is inconsistent");
        }
        let (previous, maximum) = decode_skill_charges_value(property.value);
        if maximum == 0 || previous > maximum || u32::from(current) > maximum {
            return Err("Current charges exceed the stored maximum");
        }
        let value = encode_skill_charges_value(current, maximum as u8);
        self.write_primary_property_value(index, value, value);
        Ok(self)
    }

    /// Sets the positive bonus of one existing single-skill property in the V3 primary list.
    pub fn set_primary_single_skill_bonus(
        &mut self,
        skill: u16,
        bonus: u8,
    ) -> Result<&mut Self, &'static str> {
        let stat_id = crate::data::affix_creation_policy::SINGLE_SKILL_PROPERTY.2;
        let width = crate::domain::stats::stat_save_bits(stat_id)
            .ok_or("Missing single-skill bonus width")?;
        let fits = |value: i32| value > 0 && (value as u32).checked_shr(width).unwrap_or(0) == 0;
        let value = i32::from(bonus);
        if !fits(value) {
            return Err("Single-skill bonus exceeds the saved field");
        }
        let index = Self::primary_property_index(self.item, stat_id, u32::from(skill))?;
        let property = &self.item.properties[index];
        if property.raw_value != property.value || !fits(property.value) {
            return Err("Primary single-skill bonus is inconsistent");
        }
        self.write_primary_property_value(index, value, value);
        Ok(self)
    }

    pub(crate) fn validate_primary_property_list(item: &Item) -> Result<(), &'static str> {
        if !crate::engine::is_explicit_v105(item)
            || !item.header.is_identified
            || item.header.is_compact
            || !item.is_completely_parsed()
            || item
                .body
                .d2r_v3_auxiliary
                .as_ref()
                .is_some_and(|a| a.concealed_stats.is_some())
        {
            return Err("Expected an identified V3 item with a resolved primary list");
        }
        if !item.stats.properties.is_empty() && item.stats.properties != item.properties {
            return Err("Primary property representations disagree");
        }
        Ok(())
    }

    pub(crate) fn primary_property_index(item: &Item, stat_id: u32, param: u32) -> Result<usize, &'static str> {
        Self::validate_primary_property_list(item)?;
        let mut matches = item
            .properties
            .iter()
            .enumerate()
            .filter(|(_, property)| property.stat_id == stat_id && property.param == param);
        let (index, property) = matches.next().ok_or("No matching primary property")?;
        if matches.next().is_some()
            || !property.is_verified()
            || property.is_opaque
            || property.opaque_bits.is_some()
        {
            return Err("Primary property ownership is unresolved");
        }
        Ok(index)
    }

    pub(crate) fn primary_parameterized_stat(
        item: &Item,
        stat_id: u32,
        param: u32,
    ) -> Result<(usize, std::ops::RangeInclusive<i32>, i32), &'static str> {
        let stat = crate::domain::stats::stat_cost(stat_id)
            .filter(|stat| (1..=32).contains(&stat.save_param_bits) && (1..=32).contains(&stat.save_bits))
            .ok_or("Stat does not have a writable saved parameter and value")?;
        if u64::from(param) >= (1_u64 << stat.save_param_bits) {
            return Err("Parameter exceeds its saved field");
        }
        let index = Self::primary_property_index(item, stat_id, param)?;
        let raw_max = ((1_i64 << stat.save_bits) - 1).min(i64::from(i32::MAX));
        let min = i32::try_from(-i64::from(stat.save_add)).map_err(|_| "Invalid saved value offset")?;
        let max = (raw_max - i64::from(stat.save_add)).min(i64::from(i32::MAX)) as i32;
        let bounds = min..=max;
        let property = &item.properties[index];
        if !bounds.contains(&property.value)
            || property.value.checked_add(stat.save_add) != Some(property.raw_value)
        {
            return Err("Primary property value or raw encoding is unresolved");
        }
        Ok((index, bounds, stat.save_add))
    }

    /// Sets the value of one verified parameterized property in the V3 primary list.
    pub fn set_primary_stat_value(&mut self, stat_id: u32, param: u32, value: i32) -> Result<&mut Self, &'static str> {
        let (index, bounds, save_add) = Self::primary_parameterized_stat(self.item, stat_id, param)?;
        if !bounds.contains(&value) {
            return Err("Property value exceeds its saved field");
        }
        self.write_primary_property_value(index, value, value + save_add);
        Ok(self)
    }

    fn write_primary_property_value(&mut self, index: usize, value: i32, raw_value: i32) {
        let property = &mut self.item.properties[index];
        if property.value != value {
            property.value = value;
            property.raw_value = raw_value;
            if !self.item.stats.properties.is_empty() {
                self.item.stats.properties[index] = property.clone();
            }
            self.item.bits.clear();
        }
    }

    /// Configures the total number of sockets.
    pub fn set_sockets(&mut self, count: u8) -> &mut Self {
        self.ensure_extended();
        let filled = self
            .item
            .socketed_items
            .len()
            .max(self.item.num_socketed_items as usize)
            .max(
                self.item
                    .body
                    .d2r_v3_auxiliary
                    .as_ref()
                    .map_or(0, |a| a.filled_sockets as usize),
            )
            .min(u8::MAX as usize) as u8;
        let effective = count.max(filled);
        self.item.set_sockets(effective);
        let mask = crate::data::generated::layout_policy::D2rV3ItemHeaderFlags::SOCKETED;
        if effective > 0 {
            self.item.header.flags |= mask;
            self.item.header.is_socketed = true;
        } else {
            self.item.header.flags &= !mask;
            self.item.header.is_socketed = false;
        }
        self.item.bits.clear();
        self.item.body.alpha_alignment_padding.clear();
        if let Some(auxiliary) = self.item.body.d2r_v3_auxiliary.as_mut() {
            auxiliary.alignment_padding = None;
        }
        self
    }

    /// Adds a nested item into a socket.
    /// Automatically synchronizes the payload and updates socket flags.
    pub fn add_socketed_item(&mut self, child: Item) -> &mut Self {
        self.ensure_extended();
        self.item.add_socketed_item(child);
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Empties all sockets, returning the removed items.
    /// This reflects the Horadric Cube recipe (Hel Rune + Scroll of Town Portal).
    pub fn remove_socketed_items(&mut self) -> Vec<Item> {
        let removed = std::mem::take(&mut self.item.socketed_items);
        self.item.sync_socket_payload();
        self.item.bits.clear();
        self.item.body.alpha_alignment_padding.clear();
        if let Some(auxiliary) = self.item.body.d2r_v3_auxiliary.as_mut() {
            auxiliary.alignment_padding = None;
        }
        removed
    }

    /// Sets the ethereal status of the item.
    pub fn set_ethereal(&mut self, is_ethereal: bool) -> &mut Self {
        self.ensure_extended();
        self.item.is_ethereal = is_ethereal;
        self.item.header.is_ethereal = is_ethereal;
        let mask = if self.item.header.save_is_alpha {
            crate::data::generated::layout_policy::alpha_item_header_flag_policy(
                self.item.header.version,
            )
            .ethereal_mask
        } else {
            crate::data::generated::layout_policy::D2rV3ItemHeaderFlags::ETHEREAL
        };
        if is_ethereal {
            self.item.header.flags |= mask;
        } else {
            self.item.header.flags &= !mask;
        }
        self.item.bits.clear();
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    pub(crate) fn validate_v3_personalized_name(
        item: Option<&Item>,
        name: Option<&str>,
    ) -> Result<(), &'static str> {
        if let Some(item) = item {
            let equipment =
                crate::data::repository::DataRepository::get_item_template(item.code.trim())
                    .is_some_and(|template| {
                        template.is_weapon || (template.is_armor && template.has_durability)
                    });
            if !crate::engine::is_explicit_v105(item)
                || !equipment
                || item.header.is_compact
                || !item.header.is_identified
                || !item.is_completely_parsed()
                || !matches!(item.header.mode, 0 | 1)
            {
                return Err("Personalization requires an identified, resolved V3 item in storage or equipment.");
            }
        }
        if let Some(name) = name {
            use crate::data::generated::layout_policy::D2rV3ExtendedPayloadWidths;
            if name.is_empty()
                || name.chars().count() > D2rV3ExtendedPayloadWidths::PERSONALIZED_NAME_LIMIT
                || name.chars().any(|ch| ch == '\0' || u32::from(ch) > u32::from(u8::MAX))
            {
                return Err("The personalized name must contain one to sixteen nonzero byte characters.");
            }
        }
        Ok(())
    }

    /// Sets a V3 equipment owner's name, or clears the personalization with `None`.
    pub fn set_v3_personalized_name(&mut self, name: Option<&str>) -> Result<&mut Self, &'static str> {
        use crate::data::generated::layout_policy::D2rV3ItemHeaderFlags;

        Self::validate_v3_personalized_name(Some(self.item()), name)?;
        let personalized = name.is_some();
        let mask = D2rV3ItemHeaderFlags::PERSONALIZED;
        let header = &mut self.item.header;
        let flags = if personalized { header.flags | mask } else { header.flags & !mask };
        if self.item.personalized_player_name.as_deref() != name
            || header.is_personalized != personalized
            || header.flags != flags
        {
            self.item.personalized_player_name = name.map(str::to_owned);
            header.is_personalized = personalized;
            header.flags = flags;
            self.item.bits.clear();
        }
        Ok(self)
    }

    /// Sets the identification status of the item.
    pub fn set_identified(&mut self, is_identified: bool) -> &mut Self {
        if self.item.header.is_identified != is_identified && !self.item.header.is_compact {
            let item = &mut *self.item;
            if let Some(auxiliary) = item
                .body
                .d2r_v3_auxiliary
                .as_mut()
                .filter(|auxiliary| auxiliary.save_version == 0x69)
            {
                if is_identified {
                    let public_slots_empty = item.properties.is_empty()
                        && item.set_attributes.iter().all(Vec::is_empty)
                        && item.runeword_attributes.is_empty()
                        && item.stats.properties.is_empty()
                        && item.stats.set_attributes.iter().all(Vec::is_empty)
                        && item.stats.runeword_attributes.is_empty();
                    if public_slots_empty && let Some(hidden) = auxiliary.concealed_stats.take() {
                        item.properties = hidden.properties;
                        item.set_attributes = hidden.set_attributes;
                        item.runeword_attributes = hidden.runeword_attributes;
                        item.stats.properties = item.properties.clone();
                        item.stats.set_attributes = item.set_attributes.clone();
                        item.stats.runeword_attributes = item.runeword_attributes.clone();
                    }
                } else if auxiliary.concealed_stats.is_none() {
                    let set_attributes = std::mem::take(&mut item.set_attributes);
                    if item.header.quality == Some(crate::domain::item::ItemQuality::Set) {
                        // Conceal values while retaining the declared public slot skeleton.
                        item.set_attributes
                            .resize_with(item.set_list_count as usize, Vec::new);
                    }
                    auxiliary.concealed_stats = Some(Box::new(crate::domain::stats::ItemStats {
                        properties: std::mem::take(&mut item.properties),
                        set_attributes,
                        runeword_attributes: std::mem::take(&mut item.runeword_attributes),
                    }));
                    item.stats = Default::default();
                }
            }
        }
        self.item.is_identified = is_identified;
        self.item.header.is_identified = is_identified;
        let mask = 1 << 4;
        if is_identified {
            self.item.header.flags |= mask;
        } else {
            self.item.header.flags &= !mask;
        }
        self.item.bits.clear();
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Sets the item quality.
    pub fn set_quality(&mut self, quality: crate::domain::item::ItemQuality) -> &mut Self {
        self.ensure_extended();
        self.item.quality = Some(quality);
        self.item.header.quality = Some(quality);
        self.item.bits.clear();
        self.item.body.alpha_alignment_padding.clear();
        self
    }

    /// Appends a new property to the item.
    pub fn add_property(&mut self, stat_id: u32, value: i32) -> &mut Self {
        self.ensure_extended();
        let cost = crate::domain::stats::stat_cost(stat_id);
        let name = cost
            .map(|c| c.name.to_string())
            .unwrap_or_else(|| format!("stat_{}", stat_id));
        let raw_value = cost
            .map(|c| value.wrapping_add(c.save_add))
            .unwrap_or(value);
        let prop = crate::domain::stats::ItemProperty {
            stat_id,
            raw_value,
            param: 0,
            name,
            value,
            range: crate::domain::item::ItemBitRange::default(),
            is_opaque: false,
            opaque_bits: None,
            maturity: crate::domain::stats::StatMaturityTier::Verified,
        };
        let term = crate::domain::stats::ItemProperty {
            stat_id: 511,
            raw_value: 0,
            param: 0,
            name: "item_terminator".to_string(),
            value: 0,
            range: crate::domain::item::ItemBitRange::default(),
            is_opaque: false,
            opaque_bits: None,
            maturity: crate::domain::stats::StatMaturityTier::Verified,
        };

        if let Some(pos) = self.item.properties.iter().position(|p| p.stat_id == 511) {
            self.item.properties.insert(pos, prop.clone());
        } else {
            self.item.properties.push(prop.clone());
            self.item.properties.push(term.clone());
        }

        if let Some(pos) = self
            .item
            .stats
            .properties
            .iter()
            .position(|p| p.stat_id == 511)
        {
            self.item.stats.properties.insert(pos, prop);
        } else {
            self.item.stats.properties.push(prop);
            self.item.stats.properties.push(term);
        }
        self.item.bits.clear();
        self
    }

    /// Finalizes the mutation and returns the mutated item reference.
    /// This ensures any final synchronization contracts are met.
    pub fn commit(&mut self) -> &mut Item {
        self.item.sync_socket_payload();
        self.item
    }
}

/// Extension trait to provide editor access directly on Item.
pub trait ItemEditorExt {
    fn edit(&mut self) -> ItemEditor<'_>;
}

impl ItemEditorExt for Item {
    fn edit(&mut self) -> ItemEditor<'_> {
        ItemEditor::new(self)
    }
}

#[cfg(test)]
#[path = "editor/identification_symmetry_tests.rs"]
mod identification_symmetry_tests;

#[cfg(test)]
#[path = "editor/numeric_symmetry_tests.rs"]
mod numeric_symmetry_tests;

#[cfg(test)]
#[path = "editor/set_identification_symmetry_tests.rs"]
mod set_identification_symmetry_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::item::{Item, ItemQuality};

    #[test]
    fn test_editor_defense_durability_mutation() {
        let mut item = Item::empty_for_tests();
        item.edit()
            .set_defense(350)
            .set_durability(45, 50)
            .set_ethereal(true)
            .commit();

        assert_eq!(item.defense(), Some(350));
        assert_eq!(item.current_durability(), Some(45));
        assert_eq!(item.max_durability(), Some(50));
        assert!(item.is_ethereal);
    }

    #[test]
    fn test_editor_socket_insertion_and_removal() {
        let mut parent = Item::empty_for_tests();
        parent.code = "crs ".to_string(); // Crystal Sword
        parent.edit().set_sockets(4).commit();

        assert_eq!(parent.sockets, Some(4));
        assert!(parent.header.is_socketed);

        let mut rune1 = Item::empty_for_tests();
        rune1.code = "r01 ".to_string(); // El Rune
        let mut rune2 = Item::empty_for_tests();
        rune2.code = "r02 ".to_string(); // Eld Rune

        parent
            .edit()
            .add_socketed_item(rune1)
            .add_socketed_item(rune2)
            .commit();

        assert_eq!(parent.socketed_items.len(), 2);
        assert_eq!(parent.num_socketed_items, 2);

        // Remove socketed items (Cube recipe simulation)
        let removed = parent.edit().remove_socketed_items();
        assert_eq!(removed.len(), 2);
        assert_eq!(parent.socketed_items.len(), 0);
        assert_eq!(parent.num_socketed_items, 0);
    }

    #[test]
    fn test_editor_property_mutation() {
        let mut item = Item::empty_for_tests();
        item.edit()
            .add_property(0, 20) // Strength +20
            .add_property(17, 150) // Enhanced Damage 150%
            .commit();

        assert_eq!(item.properties.len(), 2);
        assert_eq!(item.properties[0].stat_id, 0);
        assert_eq!(item.properties[0].value, 20);

        // Update stat value
        item.edit().set_stat(0, 30).commit();
        assert_eq!(item.properties[0].value, 30);
    }
}
