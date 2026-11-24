use d2r_core::domain::item::builder::{AffixChoice, AffixRoll, BaseDefenseRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{
    HuffmanTree, Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality,
};
use d2r_core::domain::stats::semantics::decode_skill_param;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::{invariant_test, settled_contract_test};

const NATIVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act1/TESTDRUID_Quest5_Imbued.d2s");
const BELT: usize = 31;

fn base(code: &str, id: u32, level: u8, stored_in: u8, flags: u32) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags,
            is_identified: true,
            ..Default::default()
        })
        .code(format!("{code: <4}"))
        .version(101)
        .identity(id, level)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(stored_in),
            ..Default::default()
        })
}

fn exact(id: u16, value: i32) -> Option<AffixChoice> {
    Some(AffixChoice::new(id, AffixRoll::Values(vec![(1, value)])))
}

fn belt_affixes(trigger: Option<AffixChoice>) -> [Option<AffixChoice>; 6] {
    [
        exact(143, 17),
        trigger,
        exact(213, 19),
        exact(182, 1),
        exact(351, 14),
        exact(402, 3),
    ]
}

fn items(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let parsed = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    let header = d2r_core::save::Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(
        header.checksum,
        d2r_core::save::recalculate_checksum(bytes).unwrap()
    );
    parsed.items
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|pos| (bytes[(pos / 8) as usize] & (1 << (pos % 8))) != 0)
        .collect()
}

fn assert_trigger(item: &Item, id: u32, skill: u32, level: u32, chance: i32) {
    let effects: Vec<_> = item
        .properties
        .iter()
        .filter(|p| [195, 198, 201].contains(&p.stat_id))
        .collect();
    assert_eq!(effects.len(), 1);
    let effect = effects[0];
    assert_eq!(effect.stat_id, id);
    assert_eq!(decode_skill_param(effect.param), (skill, level));
    assert_eq!((effect.value, effect.raw_value), (chance, chance));
}

#[invariant_test]
fn native_rare_belt_recreates_packed_trigger_and_reverses_the_length_change() {
    let tree = HuffmanTree::new();
    let original = items(NATIVE, &tree);
    let witness = &original[BELT];
    assert_eq!((witness.range.start, witness.range.end), (11720, 12080));
    assert_eq!(witness.header.id, Some(3_932_178_661));
    assert_eq!(witness.defense, Some(7));
    assert_trigger(witness, 201, 44, 3, 5);

    let mut authored = base("vbt", 3_932_178_661, 18, 0, 0x0080_2010)
        .placement(1, 9, 9, 0, 0)
        .generated_base_physical(Some(BaseDefenseRoll::Maximum), Some(14))
        .unwrap()
        .generated_rare_affixes([168, 110], belt_affixes(exact(428, 5)))
        .unwrap()
        .build();
    authored.edit().set_defense(7).commit();
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    assert_trigger(&authored, 201, 44, 3, 5);
    assert_eq!(
        authored.to_bits_d2r_v3(&tree).unwrap(),
        bits(NATIVE, witness)
    );

    let mut without = original.clone();
    without.remove(BELT);
    let vacant = rebuild_item_section(NATIVE, &without, &tree, false).unwrap();
    let mut replacement = items(&vacant, &tree);
    assert_eq!(replacement.len() + 1, original.len());
    replacement.insert(BELT, authored);
    let restored = rebuild_item_section(&vacant, &replacement, &tree, false).unwrap();
    assert_eq!(restored, NATIVE);

    replacement[BELT] = ItemBuilder::with_item(replacement[BELT].clone())
        .generated_rare_affixes([168, 110], belt_affixes(None))
        .unwrap()
        .build();
    let edited = rebuild_item_section(&restored, &replacement, &tree, false).unwrap();
    let mut parsed = items(&edited, &tree);
    assert_eq!(parsed.len(), original.len());
    assert_eq!(parsed[BELT].header.id, witness.header.id);
    assert_eq!(parsed[BELT].rare_affixes[1], None);
    assert_eq!(parsed[BELT].defense, Some(7));
    let values_without_trigger = |item: &Item| {
        item.properties
            .iter()
            .filter(|p| p.stat_id != 201)
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>()
    };
    assert!(!parsed[BELT].properties.iter().any(|p| p.stat_id == 201));
    assert_eq!(
        values_without_trigger(&parsed[BELT]),
        values_without_trigger(witness)
    );
    assert!(parsed[BELT + 1].range.start < original[BELT + 1].range.start);
    for (index, (old, new)) in original.iter().zip(&parsed).enumerate() {
        if index != BELT {
            assert_eq!(bits(NATIVE, old), bits(&edited, new), "item {index}");
        }
    }
    let old_tail = original.last().unwrap().range.end as usize / 8;
    let new_tail = parsed.last().unwrap().range.end as usize / 8;
    assert_eq!(&NATIVE[old_tail..], &edited[new_tail..]);
    parsed[BELT] = ItemBuilder::with_item(parsed[BELT].clone())
        .generated_rare_affixes([168, 110], belt_affixes(exact(428, 5)))
        .unwrap()
        .build();
    assert_eq!(
        rebuild_item_section(&edited, &parsed, &tree, false).unwrap(),
        NATIVE
    );
}

#[settled_contract_test]
fn selected_magic_attack_and_hit_keep_distinct_packed_identities() {
    let tree = HuffmanTree::new();
    for (suffix, stat, chance, level) in [(419, 195, 5, 3), (418, 198, 10, 8)] {
        let item = base("hax", 19, 85, 1, 0x0080_0010)
            .generated_base_physical(None, None)
            .unwrap()
            .generated_magic_affixes(None, exact(suffix, chance))
            .unwrap()
            .build();
        let save = rebuild_item_section(NATIVE, &[item], &tree, false).unwrap();
        let reloaded = items(&save, &tree);
        assert_trigger(&reloaded[0], stat, 36, level, chance);
    }
    let invalid_roll = base("hax", 19, 85, 1, 0x0080_0010)
        .generated_magic_affixes(None, exact(419, 3))
        .err()
        .unwrap();
    assert_eq!(invalid_roll.code, "roll_out_of_range");
    let invalid_host = base("vbt", 19, 85, 1, 0x0080_0010)
        .generated_magic_affixes(None, exact(418, 10))
        .err()
        .unwrap();
    assert_eq!(invalid_host.code, "ineligible_item_type");
}

#[invariant_test]
fn forge_slot_attachment_and_projection_use_the_same_packed_trigger() {
    let tree = HuffmanTree::new();
    let mut item = base("vbt", 23, 18, 1, 0x0080_0010)
        .generated_base_physical(Some(BaseDefenseRoll::Maximum), Some(14))
        .unwrap()
        .generated_magic_affixes(exact(143, 17), None)
        .unwrap()
        .build();
    item.edit().set_defense(7).commit();
    let save = rebuild_item_section(NATIVE, &[item], &tree, false).unwrap();
    let mut session = EditorSession::from_bytes(&save, "trigger-forge.d2s").unwrap();
    let edit = |apply_effects| UiIntent::SetItemAffixSlot {
        item_index: 0,
        slot_index: 1,
        affix_id: Some(428),
        apply_effects,
    };
    let id_only = session.apply_intent(edit(false));
    assert!(id_only.ok, "{:?}", id_only.rejection);
    assert!(id_only.session.unwrap().items[0].affix_slots[1].missing_options);
    let applied = session.apply_intent(edit(true));
    assert!(applied.ok, "{:?}", applied.rejection);
    let updated = session.to_save_bytes().unwrap();
    let reparsed = items(&updated, &tree);
    assert_trigger(&reparsed[0], 201, 44, 3, 5);
    let projected = applied.session.unwrap();
    assert!(!projected.items[0].affix_slots[1].missing_options);
    let property = projected.items[0]
        .detailed_properties
        .iter()
        .find(|p| p.stat_id == 201)
        .unwrap();
    assert_eq!(property.param, 2819);
    assert_eq!(
        (property.affix_min_value, property.affix_max_value),
        (Some(5), Some(5))
    );
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), save);
}
