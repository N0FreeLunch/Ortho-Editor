use d2r_core::data::affix_creation_policy::{
    V3_RUNE_SOCKET_CHILD_FLAGS, V3_RUNE_SOCKET_CHILD_MODE,
};
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::rebuild_item_section;
use d2r_macros::{invariant_test, settled_contract_test};

const NATIVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act3/TESTDRUID_Q6_JerhynMeshifTalked.d2s");
const SWORD: usize = 32;

fn base(code: &str, id: u32, level: u8, stored_in: u8) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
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

fn exact(id: u16, rolls: &[(u32, i32)]) -> Option<AffixChoice> {
    Some(AffixChoice::new(id, AffixRoll::Values(rolls.to_vec())))
}

fn items(bytes: &[u8], tree: &HuffmanTree) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    stream.items
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|i| bytes[i as usize / 8] & (1 << (i % 8)) != 0)
        .collect()
}

fn assert_capacity(item: &Item, capacity: u8, filled: usize) {
    assert!(item.header.is_socketed);
    assert_eq!(item.sockets, Some(capacity));
    assert_eq!(item.socketed_items.len(), filled);
    assert_eq!(item.num_socketed_items as usize, filled);
    assert_eq!(
        item.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets as usize,
        filled
    );
    assert!(!item.properties.iter().any(|p| p.stat_id == 194));
}

fn assert_collateral(original: &[u8], edited: &[u8], old: &[Item], new: &[Item], target: usize) {
    assert_eq!(old.len(), new.len());
    for (index, (before, after)) in old.iter().zip(new).enumerate() {
        if index != target {
            assert_eq!(bits(original, before), bits(edited, after), "item {index}");
        }
    }
    let old_tail = old.last().unwrap().range.end as usize / 8;
    let new_tail = new.last().unwrap().range.end as usize / 8;
    assert_eq!(&original[old_tail..], &edited[new_tail..]);
}

fn el_rune() -> Item {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: V3_RUNE_SOCKET_CHILD_FLAGS,
            version: 101,
            is_compact: true,
            is_identified: true,
            ..Default::default()
        })
        .code("r01 ")
        .placement(V3_RUNE_SOCKET_CHILD_MODE, 0, 0, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(0),
            advanced_stash_quantity: Some(0),
            ..Default::default()
        })
        .build()
}

fn sword_affixes() -> [Option<AffixChoice>; 6] {
    [
        exact(389, &[(1, 7)]),
        exact(196, &[(1, 2)]),
        exact(420, &[(1, 1)]),
        exact(190, &[(1, 1), (2, 9)]),
        exact(424, &[(1, 99), (2, 33)]),
        exact(166, &[(1, 10)]),
    ]
}

#[invariant_test]
fn native_rare_socket_prefix_is_authored_and_restored_through_product_apis() {
    let tree = HuffmanTree::new();
    let original = items(NATIVE, &tree);
    let witness = &original[SWORD];
    assert_eq!((witness.range.start, witness.range.end), (11888, 12240));
    assert_capacity(witness, 1, 0);

    let authored = base("bsd", 962_067_512, 22, 4)
        .placement(0, 0, 0, 0, 3)
        .generated_base_physical(None, Some(18))
        .unwrap()
        .generated_rare_affixes([187, 4], sword_affixes())
        .unwrap()
        .build();
    assert!(authored.bits.is_empty() && authored.segments.is_empty());
    assert_capacity(&authored, 1, 0);
    assert_eq!(
        authored.to_bits_d2r_v3(&tree).unwrap(),
        bits(NATIVE, witness)
    );

    let mut edited = original.clone();
    edited.remove(SWORD);
    let vacant = rebuild_item_section(NATIVE, &edited, &tree, false).unwrap();
    edited = items(&vacant, &tree);
    assert_eq!(edited.len() + 1, original.len());
    edited.insert(SWORD, authored);
    let restored = rebuild_item_section(&vacant, &edited, &tree, false).unwrap();
    assert_eq!(restored, NATIVE);

    let rune = el_rune();
    let rune_bits = rune.to_bits_d2r_v3(&tree).unwrap();
    edited[SWORD].edit().add_socketed_item(rune).commit();
    let filled = rebuild_item_section(&restored, &edited, &tree, false).unwrap();
    let mut reparsed = items(&filled, &tree);
    assert_capacity(&reparsed[SWORD], 1, 1);
    let child = &reparsed[SWORD].socketed_items[0];
    assert_eq!(child.body.code.trim(), "r01");
    assert_eq!(bits(&filled, child), rune_bits);
    assert_eq!(child.range.start, original[SWORD].range.end);
    assert_eq!(child.range.end, reparsed[SWORD + 1].range.start);
    assert_eq!(reparsed[SWORD].properties, witness.properties);
    assert!(reparsed[SWORD + 1].range.start > original[SWORD + 1].range.start);
    assert_collateral(NATIVE, &filled, &original, &reparsed, SWORD);
    let reapplied = ItemBuilder::with_item(reparsed[SWORD].clone())
        .generated_rare_affixes([187, 4], sword_affixes())
        .unwrap()
        .build();
    assert_capacity(&reapplied, 1, 1);
    reparsed[SWORD] = reapplied;
    assert_eq!(reparsed[SWORD].edit().remove_socketed_items().len(), 1);
    assert_eq!(
        rebuild_item_section(&filled, &reparsed, &tree, false).unwrap(),
        NATIVE
    );
}

#[settled_contract_test]
fn magic_socket_rolls_respect_fixed_parameters_and_distinct_host_caps() {
    for (code, level, affix, operand, capacity) in [
        ("bsd", 85, 421, 3, 3),
        ("bsd", 85, 422, 4, 4),
        ("hax", 85, 422, 4, 2),
        ("bsd", 22, 422, 4, 3),
    ] {
        let tree = HuffmanTree::new();
        let produced = base(code, 1234, level, 1)
            .generated_base_physical(None, None)
            .unwrap()
            .generated_magic_affixes(exact(affix, &[(1, operand)]), None)
            .unwrap()
            .build();
        let save = rebuild_item_section(NATIVE, &[produced], &tree, false).unwrap();
        let reparsed = items(&save, &tree);
        assert_eq!(reparsed.len(), 1);
        assert_capacity(&reparsed[0], capacity, 0);
        assert_eq!(reparsed[0].magic_prefix, Some(affix));
    }
    let rejected = |builder: ItemBuilder, choice| {
        builder
            .generated_magic_affixes(choice, None)
            .err()
            .unwrap()
            .code
    };
    assert_eq!(
        rejected(base("hax", 1234, 85, 1), exact(422, &[(1, 2)])),
        "roll_out_of_range"
    );
    assert_eq!(
        rejected(base("rin", 1234, 85, 1), exact(420, &[(1, 1)])),
        "ineligible_item_type"
    );
    let mut preexisting = base("bsd", 1234, 85, 1).build();
    preexisting.edit().set_sockets(3).commit();
    assert_eq!(
        rejected(ItemBuilder::with_item(preexisting), exact(420, &[(1, 1)])),
        "affix_socket_capacity"
    );
}

#[settled_contract_test]
fn crafted_selected_socket_prefix_keeps_fixed_recipe_properties() {
    let tree = HuffmanTree::new();
    let crafted = base("hax", 1234, 85, 1)
        .generated_base_physical(None, None)
        .unwrap()
        .generated_crafted_template(
            81,
            &AffixRoll::Minimum,
            [187, 4],
            [exact(420, &[(1, 2)]), None, None, None, None, None],
        )
        .unwrap()
        .build();
    let save = rebuild_item_section(NATIVE, &[crafted], &tree, false).unwrap();
    let reparsed = items(&save, &tree);
    assert_eq!(reparsed.len(), 1);
    let item = &reparsed[0];
    assert_eq!(item.header.quality, Some(ItemQuality::Crafted));
    assert_eq!(item.rare_affixes[0], Some(420));
    assert_capacity(item, 2, 0);
    for stat in [7, 17, 18, 60] {
        assert!(item.properties.iter().any(|p| p.stat_id == stat));
    }
}

#[settled_contract_test]
fn forge_manufacture_keeps_source_capacity_and_rejects_manual_conflicts() {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
    };

    let mut spec = ManufactureItemSpec {
        code: "hax".to_string(),
        kind: ManufactureKind::ManufactureMagic {
            prefix_id: Some(422),
            suffix_id: None,
        },
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let tree = HuffmanTree::new();
    let item = manufacture_v3_item(&spec, 1234).unwrap();
    let save = rebuild_item_section(NATIVE, &[item], &tree, false).unwrap();
    let reparsed = items(&save, &tree);
    assert_eq!(reparsed[0].magic_prefix, Some(422));
    assert_capacity(&reparsed[0], 2, 0);

    spec.sockets = Some(2);
    assert_capacity(&manufacture_v3_item(&spec, 1234).unwrap(), 2, 0);
    spec.sockets = Some(1);
    let error = manufacture_v3_item(&spec, 1234).err().unwrap();
    assert_eq!(error.raw_code, "sockets_conflict");
}

fn forge_hand_axe(sockets: Option<i32>) -> (EditorSession, i32) {
    use d2r_core::projection::manufacture::{
        ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    };
    use d2r_core::projection::{ContainerKind, ShopSpawnTarget};

    let mut session = EditorSession::from_bytes(NATIVE, "socket-affix.d2s").unwrap();
    let manufactured = session.apply_intent(UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: "hax".to_string(),
            kind: ManufactureKind::ManufactureMagic {
                prefix_id: None,
                suffix_id: Some(196),
            },
            roll: ManufactureRollPolicy::RollMaximum,
            item_level: Some(85),
            quantity: None,
            ethereal: false,
            sockets,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnAuto,
    });
    assert!(manufactured.ok, "{:?}", manufactured.rejection);
    let view = manufactured.session.unwrap();
    let card = view.items.last().unwrap();
    if card.container == ContainerKind::TempInventory {
        let moved = session.apply_intent(UiIntent::QuickMoveItem {
            item_index: card.index,
            target_container: ContainerKind::Stash,
        });
        assert!(moved.ok, "{:?}", moved.rejection);
    }
    (session, card.index)
}

#[invariant_test]
fn forge_reparse_preserves_unrelated_properties_and_items_after_socket_affix_edit() {
    let (mut session, item_index) = forge_hand_axe(None);
    let tree = HuffmanTree::new();
    let before = session.to_save_bytes().unwrap();
    let before_items = items(&before, &tree);
    let index = before_items
        .iter()
        .rposition(|item| item.code.trim() == "hax" && item.magic_suffix == Some(196))
        .unwrap();
    let original = &before_items[index];
    let attach = |apply_effects| UiIntent::SetItemAffixSlot {
        item_index,
        slot_index: 0,
        affix_id: Some(422),
        apply_effects,
    };

    let missing_socket = |session: &EditorSession| {
        session
            .project()
            .items
            .into_iter()
            .find(|card| card.index == item_index)
            .unwrap()
            .affix_slots[0]
            .missing_options
    };
    let id_only = session.apply_intent(attach(false));
    assert!(missing_socket(&session));
    assert!(id_only.ok, "{:?}", id_only.rejection);
    let reparsed_id_only = items(&session.to_save_bytes().unwrap(), &tree);
    assert_eq!(reparsed_id_only[index].magic_prefix, Some(422));
    assert_eq!(reparsed_id_only[index].sockets, None);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), before);

    let applied = session.apply_intent(attach(true));
    assert!(applied.ok, "{:?}", applied.rejection);
    assert!(!missing_socket(&session));
    let edited = session.to_save_bytes().unwrap();
    let after_items = items(&edited, &tree);
    let target = &after_items[index];
    assert_eq!(target.header.id, original.header.id);
    assert_eq!(target.magic_prefix, Some(422));
    assert_eq!(target.magic_suffix, Some(196));
    assert_capacity(target, 2, 0);
    let values = |item: &Item| {
        item.properties
            .iter()
            .map(|stat| (stat.stat_id, stat.param, stat.value, stat.raw_value))
            .collect::<Vec<_>>()
    };
    assert_eq!(values(target), values(original));
    assert_collateral(&before, &edited, &before_items, &after_items, index);

    let cleared = session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index,
        slot_index: 0,
        affix_id: None,
        apply_effects: true,
    });
    assert!(cleared.ok, "{:?}", cleared.rejection);
    let cleared_items = items(&session.to_save_bytes().unwrap(), &tree);
    assert_capacity(&cleared_items[index], 2, 0);
    assert!(cleared_items[index].magic_prefix.is_none_or(|id| id == 0));
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), edited);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), before);
}

#[settled_contract_test]
fn forge_draft_socket_edit_stages_and_restores_while_conflicts_are_atomic() {
    let (mut session, item_index) = forge_hand_axe(None);
    let before = session.to_save_bytes().unwrap();
    let attach = |item_index| UiIntent::SetItemAffixSlot {
        item_index,
        slot_index: 0,
        affix_id: Some(422),
        apply_effects: true,
    };
    assert!(
        session
            .apply_intent(UiIntent::OpenItemForgeDraft { item_index })
            .ok
    );
    let applied = session.apply_intent(attach(item_index));
    assert!(applied.ok, "{:?}", applied.rejection);
    assert_eq!(
        applied
            .session
            .unwrap()
            .active_item_draft
            .unwrap()
            .card
            .socket_count,
        2
    );
    assert_eq!(session.to_save_bytes().unwrap(), before);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(
        session
            .project()
            .active_item_draft
            .unwrap()
            .card
            .socket_count,
        0
    );
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(
        session
            .project()
            .active_item_draft
            .unwrap()
            .card
            .socket_count,
        2
    );
    assert!(session.apply_intent(UiIntent::ApplyItemForgeDraft).ok);
    let saved = session.to_save_bytes().unwrap();
    let reparsed = items(&saved, &HuffmanTree::new());
    let item = reparsed
        .iter()
        .rfind(|item| item.code.trim() == "hax" && item.magic_prefix == Some(422))
        .unwrap();
    assert_capacity(item, 2, 0);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), before);

    let (mut conflict, index) = forge_hand_axe(Some(1));
    let untouched = conflict.to_save_bytes().unwrap();
    let rejected = conflict.apply_intent(attach(index));
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "affix_socket_capacity"
    );
    assert_eq!(conflict.to_save_bytes().unwrap(), untouched);
}

#[invariant_test]
fn forge_reapplies_native_mechanists_at_its_saved_roll_and_rejects_a_second_slot() {
    let mut session = EditorSession::from_bytes(NATIVE, "socket-affix.d2s").unwrap();
    let before = session.to_save_bytes().unwrap();
    let card = session
        .project()
        .items
        .into_iter()
        .find(|item| item.code == "bsd" && item.socket_count == 1 && item.rare_name_1 == Some(187))
        .unwrap();
    let attach = |slot_index| UiIntent::SetItemAffixSlot {
        item_index: card.index,
        slot_index,
        affix_id: Some(420),
        apply_effects: true,
    };
    let duplicate = session.apply_intent(attach(0));
    assert!(!duplicate.ok);
    assert_eq!(
        duplicate.rejection.unwrap().raw_code,
        "overlapping_socket_effects"
    );
    assert_eq!(session.to_save_bytes().unwrap(), before);
    let repeated = session.apply_intent(attach(2));
    assert!(repeated.ok, "{:?}", repeated.rejection);
    let edited = session.to_save_bytes().unwrap();
    let reparsed = items(&edited, &HuffmanTree::new());
    assert_capacity(&reparsed[SWORD], 1, 0);
    assert_eq!(edited, before);
    assert!(!session.project().items[card.index as usize].affix_slots[2].missing_options);

    let tree = HuffmanTree::new();
    let mut items_with_rune = reparsed;
    items_with_rune[SWORD]
        .edit()
        .add_socketed_item(el_rune())
        .commit();
    let filled_save = rebuild_item_section(&edited, &items_with_rune, &tree, false).unwrap();
    let mut filled_session =
        EditorSession::from_bytes(&filled_save, "filled-socket-affix.d2s").unwrap();
    let filled_target = filled_session
        .project()
        .items
        .into_iter()
        .find(|item| item.code == "bsd" && item.socket_count == 1 && item.rare_name_1 == Some(187))
        .unwrap();
    assert_eq!(filled_target.socketed_items.len(), 1);
    let repeated = filled_session.apply_intent(UiIntent::SetItemAffixSlot {
        item_index: filled_target.index,
        slot_index: 2,
        affix_id: Some(420),
        apply_effects: true,
    });
    assert!(repeated.ok, "{:?}", repeated.rejection);
    assert_eq!(filled_session.to_save_bytes().unwrap(), filled_save);
}
