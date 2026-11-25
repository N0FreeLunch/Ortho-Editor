use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemEditor, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::invariant_test;

const MAGIC_SAVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_AutoOrganized.d2s");
const RARE_SAVE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_LightningMercLvl25.d2s"
);

fn ring(seed: u32, x: u8, y: u8, page: u8, stored_in: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..Default::default()
        })
        .code("rin ")
        .version(101)
        .identity(seed, 28)
        .placement(0, 0, x, y, page)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(stored_in),
            ..Default::default()
        })
        .graphics(Some(4))
}

fn unpack(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let parsed = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    parsed.items
}

fn bit(bytes: &[u8], index: u64) -> bool {
    bytes[index as usize / 8] & (1 << (index % 8)) != 0
}

fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end).map(|offset| bit(bytes, offset)).collect()
}

fn write_proof(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_CHARGED_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

fn ice_blasts(suffix: Option<i32>, apply_effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: 20,
        slot_index: 1,
        affix_id: suffix,
        apply_effects,
    }
}

fn apply_forge(source: &[u8], intent: UiIntent) -> Vec<u8> {
    let mut session = EditorSession::from_bytes(source, "charged-affix-forge.d2s").unwrap();
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
    session.to_save_bytes().unwrap()
}

#[invariant_test]
fn forge_engages_the_packed_charged_affix_and_matches_the_native_ring() {
    let tree = HuffmanTree::new();
    let mut carrier = unpack(MAGIC_SAVE, &tree);
    let build = |suffix| {
        ring(3_302_566_384, 7, 1, 0, 1)
            .generated_magic_affixes(Some(AffixChoice::new(305, AffixRoll::Minimum)), suffix)
            .unwrap()
            .build()
    };
    carrier[20] = build(None);
    let source = rebuild_item_section(MAGIC_SAVE, &carrier, &tree, false).unwrap();
    carrier[20] = build(Some(AffixChoice::new(515, AffixRoll::Maximum)));
    let expected = rebuild_item_section(MAGIC_SAVE, &carrier, &tree, false).unwrap();

    let staged = apply_forge(&source, ice_blasts(Some(515), false));
    let session = EditorSession::from_bytes(&staged, "charged-affix-forge.d2s").unwrap();
    assert!(session.project().items[20].affix_slots[1].missing_options);
    let filled = apply_forge(&staged, ice_blasts(Some(515), true));
    let filled_items = unpack(&filled, &tree);
    let saved = charge(&filled_items[20]);
    assert_eq!((saved.param, saved.value), (2881, 5654));
    assert!(filled == expected);
    let session = EditorSession::from_bytes(&filled, "charged-affix-forge.d2s").unwrap();
    assert!(!session.project().items[20].affix_slots[1].missing_options);

    let natural = apply_forge(
        &filled,
        UiIntent::SetItemSkillCharges {
            item_index: 20,
            skill_id: 45,
            level: 1,
            current: 9,
        },
    );
    assert!(natural == MAGIC_SAVE);
    assert!(apply_forge(&natural, ice_blasts(Some(515), true)) == natural);
    assert!(apply_forge(&natural, ice_blasts(None, true)) == source);
}

#[invariant_test]
fn forge_rejects_claiming_an_existing_packed_charge_without_an_affix_owner() {
    let detached = apply_forge(MAGIC_SAVE, ice_blasts(None, false));
    let tree = HuffmanTree::new();
    assert_eq!(charge(&unpack(&detached, &tree)[20]).param, 2881);
    let mut session = EditorSession::from_bytes(&detached, "charged-affix-forge.d2s").unwrap();
    let rejected = session.apply_intent(ice_blasts(Some(515), true));
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "overlapping_charged_skill"
    );
    assert!(session.to_save_bytes().unwrap() == detached);
}

fn charge(item: &Item) -> &d2r_core::domain::stats::ItemProperty {
    let mut charges = item.properties.iter().filter(|stat| stat.stat_id == 204);
    let charge = charges.next().unwrap();
    assert!(charge.is_verified() && charges.next().is_none());
    charge
}

fn edit_and_restore(
    source: &[u8],
    index: usize,
    skill: u16,
    old: u8,
    new: u8,
    changed_offset: u64,
    tree: &HuffmanTree,
) -> Vec<u8> {
    let mut items = unpack(source, tree);
    let before = charge(&items[index]).clone();
    let mut editor = ItemEditor::new(&mut items[index]);
    assert!(editor.set_primary_skill_charges(skill, 1, 23).is_err());
    editor.set_primary_skill_charges(skill, 1, new).unwrap();
    editor.commit();
    let edited = rebuild_item_section(source, &items, tree, false).unwrap();
    assert_eq!(source.len(), edited.len());
    let changed: Vec<_> = (0..(source.len() * 8) as u64)
        .filter(|&offset| {
            !(96..128).contains(&offset) && bit(source, offset) != bit(&edited, offset)
        })
        .collect();
    assert_eq!(changed, [changed_offset]);
    let mut items = unpack(&edited, tree);
    let after = charge(&items[index]);
    assert_eq!(after.param, before.param);
    assert_eq!((after.value >> 8, after.value & 255), (22, i32::from(new)));
    let mut editor = ItemEditor::new(&mut items[index]);
    editor.set_primary_skill_charges(skill, 1, old).unwrap();
    editor.commit();
    assert_eq!(
        rebuild_item_section(&edited, &items, tree, false).unwrap(),
        source
    );
    edited
}

#[invariant_test]
fn magic_ring_is_manufactured_from_source_and_preserves_native_item_and_save() {
    let tree = HuffmanTree::new();
    let index = 20;
    let mut items = unpack(MAGIC_SAVE, &tree);
    let witness = items.remove(index);
    assert_eq!(items.len(), 40);
    assert_eq!((witness.range.start, witness.range.end), (11144, 11360));
    let native = charge(&witness);
    assert_eq!((native.param, native.value), (2881, 5641));
    let authored = ring(3_302_566_384, 7, 1, 0, 1)
        .generated_magic_affixes(
            Some(AffixChoice::new(305, AffixRoll::Minimum)),
            Some(AffixChoice::new(515, AffixRoll::Values(vec![(1, 9)]))),
        )
        .unwrap()
        .build();
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    assert_eq!(
        authored.to_bits_d2r_v3(&tree).unwrap(),
        bits(MAGIC_SAVE, witness.range.start, witness.range.end)
    );
    let without = rebuild_item_section(MAGIC_SAVE, &items, &tree, false).unwrap();
    assert_eq!(unpack(&without, &tree).len(), 40);
    items.insert(index, authored);
    assert_eq!(
        rebuild_item_section(&without, &items, &tree, false).unwrap(),
        MAGIC_SAVE
    );
    let edited = edit_and_restore(MAGIC_SAVE, index, 45, 9, 8, 11334, &tree);
    write_proof("ice-blasts-ring-8.d2s", &edited);
}

#[invariant_test]
fn rare_ring_charge_channel_matches_native_warlock_effect() {
    let tree = HuffmanTree::new();
    let index = 38;
    let source = unpack(RARE_SAVE, &tree);
    let original = &source[index];
    assert_eq!(original.header.quality, Some(ItemQuality::Rare));
    assert_eq!(original.rare_affixes[5], Some(781));
    let original_charge = charge(original);
    assert_eq!(
        (original_charge.param, original_charge.value),
        (25153, 5635)
    );
    assert_eq!(
        (original_charge.range.start, original_charge.range.end),
        (14268, 14309)
    );

    let authored = ring(654_321, 9, 8, 4, 5)
        .generated_rare_affixes(
            [166, 122],
            [
                None,
                None,
                None,
                None,
                None,
                Some(AffixChoice::new(781, AffixRoll::Minimum)),
            ],
        )
        .unwrap()
        .build();
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    let empty = rebuild_item_section(RARE_SAVE, &[], &tree, false).unwrap();
    let proof = rebuild_item_section(&empty, &[authored], &tree, false).unwrap();
    let manufactured = unpack(&proof, &tree);
    let [item] = manufactured.as_slice() else {
        panic!("expected one manufactured ring")
    };
    assert_eq!(item.header.quality, Some(ItemQuality::Rare));
    assert_eq!(item.rare_affixes[5], Some(781));
    let saved = charge(item);
    assert_eq!((saved.param, saved.value), (25153, 5635));
    assert_eq!(
        bits(&proof, saved.range.start, saved.range.end),
        bits(
            RARE_SAVE,
            original_charge.range.start,
            original_charge.range.end
        )
    );
    assert_eq!(
        rebuild_item_section(&proof, &[], &tree, false).unwrap(),
        empty
    );
    let edited = edit_and_restore(RARE_SAVE, index, 393, 3, 2, 14293, &tree);
    write_proof("lethargy-ring-2.d2s", &edited);
    write_proof("lethargy-manufactured-channel.d2s", &proof);
}
