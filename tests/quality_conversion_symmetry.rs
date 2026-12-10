use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item, ItemQuality};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    ContainerKind, EditorSession, ItemQualityKind, SessionEnvelope, ShopSpawnTarget, UiIntent,
};

const FIXTURE: &str = "tests/fixtures/savegames/retail/amazon_initial.d2s";
const NATIVE_JEWEL_CAP: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s";
const NATIVE_WEAR: &str = "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";

#[test]
fn quality_conversion_preserves_graphics_across_direct_and_draft_edits() {
    let native = std::fs::read(NATIVE_WEAR).unwrap();
    let carrier = std::fs::read(FIXTURE).unwrap();
    let mut prepare = EditorSession::from_bytes(&carrier, "graphics.d2s").unwrap();
    apply(
        &mut prepare,
        UiIntent::ManufactureItem {
            spec: serde_json::from_value(serde_json::json!({
                "code":"rin", "kind":{"ManufactureMagic":{"prefix_id":null,"suffix_id":740}},
                "roll":"RollMinimum", "item_level":4, "graphics":4
            }))
            .unwrap(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let controlled = prepare.to_save_bytes().unwrap();
    let index = read_items(&carrier).len();
    for (input, index, graphic) in [
        (native.as_slice(), 14, Some(0)),
        (native.as_slice(), 11, None),
        (controlled.as_slice(), index, Some(4)),
    ] {
        let before = read_items(input);
        let original = &before[index];
        assert_eq!(original.multi_graphics_bits, graphic);
        for draft in [false, true] {
            for preserve_options in [false, true] {
                let mut session = EditorSession::from_bytes(input, "graphics.d2s").unwrap();
                if draft {
                    apply(
                        &mut session,
                        UiIntent::OpenItemForgeDraft {
                            item_index: index as i32,
                        },
                    );
                }
                apply(
                    &mut session,
                    UiIntent::ConvertItemQuality {
                        item_index: index as i32,
                        quality: ItemQualityKind::QualityRare,
                        preserve_options,
                        allow_free_quality: false,
                    },
                );
                if draft {
                    apply(&mut session, UiIntent::ApplyItemForgeDraft);
                }
                let output = session.to_save_bytes().unwrap();
                let after = read_items(&output);
                assert_eq!(after.len(), before.len());
                let changed = &after[index];
                assert_eq!(changed.header.quality, Some(ItemQuality::Rare));
                assert_eq!(changed.header.id, original.header.id);
                assert_eq!(changed.has_multiple_graphics, graphic.is_some());
                assert_eq!(changed.multi_graphics_bits, graphic);
                if preserve_options {
                    let profile = |item: &Item| {
                        item.properties
                            .iter()
                            .filter(|p| p.stat_id != 511)
                            .map(|p| (p.stat_id, p.param, p.raw_value, p.value))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(profile(changed), profile(original));
                    let option_bits = |save: &[u8], item: &Item| {
                        item.properties
                            .iter()
                            .filter(|p| p.stat_id != 511)
                            .map(|p| bits(save, p.range.start, p.range.end))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(option_bits(&output, changed), option_bits(input, original));
                }
                assert_only_host_changed(input, &output, original, changed);
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), input);
                apply(&mut session, UiIntent::Redo);
                assert_eq!(session.to_save_bytes().unwrap(), output);
            }
        }
    }
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let envelope = session.apply_intent(intent);
    assert!(envelope.ok, "{:?}", envelope.rejection);
    envelope
}

fn read_items(bytes: &[u8]) -> Vec<Item> {
    let stream =
        PlayerItemStream::read(bytes, &HuffmanTree::new()).expect("parse saved player list");
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty(), "{:?}", stream.diagnostics);
    stream.items
}

fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<u8> {
    assert!(start < end);
    (start..end)
        .map(|bit| (bytes[bit as usize / 8] >> (bit % 8)) & 1)
        .collect()
}

fn payload_end(host: &Item) -> u64 {
    host.socketed_items
        .last()
        .map_or(host.range.end, |child| host.range.end.max(child.range.end))
}

fn assert_only_host_changed(before: &[u8], after: &[u8], host: &Item, changed: &Item) {
    assert_eq!(&before[..8], &after[..8]);
    assert_eq!(
        u32::from_le_bytes(after[8..12].try_into().unwrap()) as usize,
        after.len()
    );
    assert_eq!(
        u32::from_le_bytes(after[12..16].try_into().unwrap()),
        recalculate_checksum(after).unwrap()
    );
    assert_eq!(
        bits(before, 16 * 8, host.range.start),
        bits(after, 16 * 8, changed.range.start)
    );
    assert_eq!(
        bits(before, payload_end(host), before.len() as u64 * 8),
        bits(after, payload_end(changed), after.len() as u64 * 8)
    );
}

fn assert_forge_conversion(
    before: &[u8],
    before_items: &[Item],
    position: usize,
    container: ContainerKind,
    socket_codes: &[&str],
) {
    let target_quality = ItemQualityKind::QualityRare;
    let code = before_items[position].code.trim();
    let host = &before_items[position];
    assert_eq!(host.socketed_items.len(), socket_codes.len());

    let mut session = EditorSession::from_bytes(before, "prepared.d2s").unwrap();
    let original = session
        .project()
        .items
        .into_iter()
        .rfind(|card| card.code.trim() == code && card.container == container)
        .expect("reload the host");
    assert!(original.allowed_quality_targets.contains(&target_quality));
    let index = original.index;
    apply(
        &mut session,
        UiIntent::OpenItemForgeDraft { item_index: index },
    );
    let draft = apply(
        &mut session,
        UiIntent::SetItemQuality {
            item_index: index,
            quality: target_quality,
            allow_free_quality: false,
        },
    )
    .session
    .unwrap();
    assert_eq!(
        draft
            .items
            .iter()
            .find(|card| card.index == index)
            .unwrap()
            .quality,
        ItemQualityKind::QualityNormal,
    );
    let draft_card = draft.active_item_draft.expect("active draft").card;
    assert_eq!(draft_card.quality, target_quality);

    apply(&mut session, UiIntent::ApplyItemForgeDraft);
    let after = session
        .to_save_bytes()
        .expect("export the applied quality change");
    let reloaded = EditorSession::from_bytes(&after, "changed.d2s").unwrap();
    let reloaded_card = reloaded
        .project()
        .items
        .into_iter()
        .rfind(|card| card.code.trim() == code && card.container == container)
        .expect("reload the changed host");
    assert_eq!(reloaded_card.quality, target_quality);
    assert_eq!(reloaded_card.affix_slots, draft_card.affix_slots);
    assert_eq!(reloaded_card.item_level, original.item_level);
    assert_eq!(reloaded_card.container, original.container);
    assert_eq!((reloaded_card.x, reloaded_card.y), (original.x, original.y));
    assert_eq!(reloaded_card.socket_count, original.socket_count);

    let after_items = read_items(&after);
    assert_eq!(before_items.len(), after_items.len());
    let changed = &after_items[position];
    assert_eq!(changed.code, host.code);
    assert_eq!(changed.header.id, host.header.id);
    assert_eq!(changed.id, host.header.id);
    assert_eq!(changed.sockets, Some(2));
    assert_eq!(changed.socketed_items.len(), socket_codes.len());
    assert_eq!(
        changed
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .filled_sockets as usize,
        socket_codes.len(),
    );
    for ((left, right), socket_code) in host
        .socketed_items
        .iter()
        .zip(&changed.socketed_items)
        .zip(socket_codes)
    {
        assert_eq!(left.code.trim(), *socket_code);
        assert_eq!(right.code.trim(), *socket_code);
        assert_eq!(
            bits(before, left.range.start, left.range.end),
            bits(&after, right.range.start, right.range.end)
        );
    }
    assert_only_host_changed(before, &after, host, changed);

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), before);
}

#[test]
fn forge_quality_conversion_keeps_socket_children_and_save_boundaries() {
    let fixture = std::fs::read(FIXTURE).expect("read the V3 carrier");

    for (code, runes) in [
        ("cap", &[][..]),
        ("cap", &["r08"][..]),
        ("hax", &["r08", "r09"][..]),
    ] {
        let mut prep = EditorSession::from_bytes(&fixture, "amazon_initial.d2s").unwrap();
        let inserted = apply(
            &mut prep,
            UiIntent::ManufactureItem {
                spec: ManufactureItemSpec {
                    code: code.into(),
                    kind: ManufactureKind::ManufactureNormal,
                    item_level: Some(85),
                    ethereal: false,
                    sockets: Some(2),
                    quantity: None,
                    staffmods: vec![],
                    automagic_row_id: None,
                    graphics: None,
                    roll: ManufactureRollPolicy::RollMinimum,
                },
                target_container: ShopSpawnTarget::SpawnInventory,
            },
        );
        let index = inserted
            .session
            .unwrap()
            .items
            .into_iter()
            .rfind(|card| card.code.trim() == code)
            .expect("manufactured host")
            .index;
        for rune in runes {
            apply(
                &mut prep,
                UiIntent::InsertSocketedRune {
                    item_index: index,
                    rune_code: (*rune).into(),
                },
            );
        }
        let before = prep.to_save_bytes().expect("export the prepared input");
        let before_items = read_items(&before);
        let position = before_items
            .iter()
            .rposition(|item| item.code.trim() == code)
            .expect("find the host in wire order");
        assert_forge_conversion(
            &before,
            &before_items,
            position,
            ContainerKind::Inventory,
            runes,
        );
    }
}

#[test]
fn forge_quality_conversion_preserves_native_equipped_jewels() {
    let before = std::fs::read(NATIVE_JEWEL_CAP).expect("read the native two-jewel cap save");
    let before_items = read_items(&before);
    let position = 6;
    assert_eq!(before_items[position].code.trim(), "cap");
    assert_eq!(before_items[position].header.id, Some(751292568));
    assert_eq!(before_items[position].level, Some(6));
    assert_forge_conversion(
        &before,
        &before_items,
        position,
        ContainerKind::Equipment,
        &["jew", "jew"],
    );
}

#[test]
fn reopened_quality_conversion_preserves_identity_instead_of_colliding() {
    let carrier = std::fs::read(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s",
    )
    .unwrap();
    let item_index = read_items(&carrier).len();
    let mut prepare = EditorSession::from_bytes(&carrier, "carrier.d2s").unwrap();
    let manufacture = |code: &str, kind, item_level| UiIntent::ManufactureItem {
        spec: ManufactureItemSpec {
            code: code.into(),
            kind,
            roll: ManufactureRollPolicy::RollMinimum,
            item_level: Some(item_level),
            quantity: None,
            ethereal: false,
            sockets: None,
            staffmods: Vec::new(),
            automagic_row_id: None,
            graphics: None,
        },
        target_container: ShopSpawnTarget::SpawnInventory,
    };
    apply(
        &mut prepare,
        manufacture("cap", ManufactureKind::ManufactureNormal, 1),
    );
    for _ in 0..=item_index {
        apply(
            &mut prepare,
            manufacture(
                "rin",
                ManufactureKind::ManufactureMagic {
                    prefix_id: Some(214),
                    suffix_id: None,
                },
                20,
            ),
        );
    }
    apply(
        &mut prepare,
        UiIntent::AddItemProperty {
            item_index: item_index as i32,
            stat_id: 7,
            value: 25,
            param: 0,
        },
    );
    let initial = prepare.to_save_bytes().unwrap();
    let before = read_items(&initial);
    let host = &before[item_index];
    let retained = before.last().unwrap();
    let id = host.header.id.expect("manufactured cap has a saved ID");
    assert_eq!(host.header.level, Some(1));
    assert_eq!(retained.header.id, Some(id + 1 + item_index as u32));
    let has_custom_life = |item: &Item| {
        item.properties
            .iter()
            .any(|row| row.stat_id == 7 && row.param == 0 && row.value == 25)
    };
    assert!(has_custom_life(host));

    let index = item_index as i32;
    for (intent, expected_quality, keeps_life, unique_id) in [
        (
            UiIntent::ConvertItemQuality {
                item_index: index,
                quality: ItemQualityKind::QualityMagic,
                preserve_options: true,
                allow_free_quality: false,
            },
            ItemQuality::Magic,
            true,
            None,
        ),
        (
            UiIntent::ConvertItemQuality {
                item_index: index,
                quality: ItemQualityKind::QualityMagic,
                preserve_options: false,
                allow_free_quality: false,
            },
            ItemQuality::Magic,
            false,
            None,
        ),
        (
            UiIntent::ConvertItemToUnique {
                item_index: index,
                unique_id: 71,
                allow_any_base: false,
            },
            ItemQuality::Unique,
            false,
            Some(71),
        ),
    ] {
        let mut reopened = EditorSession::from_bytes(&initial, "prepared.d2s").unwrap();
        apply(&mut reopened, intent);
        let output = reopened.to_save_bytes().unwrap();
        let after = read_items(&output);
        assert_eq!(after.len(), before.len());
        assert_eq!(after[item_index].header.quality, Some(expected_quality));
        assert_eq!(after[item_index].unique_id, unique_id);
        assert_eq!(has_custom_life(&after[item_index]), keeps_life);
        assert_eq!(after[item_index].header.id, Some(id));
        assert_eq!(after[item_index].id, Some(id));
        assert_eq!(after.last().unwrap().header.id, retained.header.id);
        assert_eq!(
            after
                .iter()
                .filter(|item| item.header.id == Some(id))
                .count(),
            1
        );
        assert_only_host_changed(&initial, &output, host, &after[item_index]);

        apply(&mut reopened, UiIntent::Undo);
        assert_eq!(reopened.to_save_bytes().unwrap(), initial);
        apply(&mut reopened, UiIntent::Redo);
        assert_eq!(reopened.to_save_bytes().unwrap(), output);
    }
}

#[test]
fn quality_conversion_preserves_native_weapon_and_armor_wear() {
    let input = std::fs::read(NATIVE_WEAR).unwrap();
    let before = read_items(&input);
    for (index, intent, quality, current, maximum) in [
        (
            32,
            UiIntent::ConvertItemQuality {
                item_index: 32,
                quality: ItemQualityKind::QualityRare,
                preserve_options: true,
                allow_free_quality: false,
            },
            ItemQuality::Rare,
            45,
            48,
        ),
        (
            11,
            UiIntent::ConvertItemToUnique {
                item_index: 11,
                unique_id: 71,
                allow_any_base: false,
            },
            ItemQuality::Unique,
            11,
            12,
        ),
    ] {
        let original = &before[index];
        assert_eq!(original.current_durability(), Some(current));
        assert_eq!(original.max_durability(), Some(maximum));
        let mut session = EditorSession::from_bytes(&input, "native-wear.d2s").unwrap();
        apply(&mut session, intent);
        let output = session.to_save_bytes().unwrap();
        let after = read_items(&output);
        let converted = &after[index];
        assert_eq!(after.len(), before.len());
        assert_eq!(converted.header.id, original.header.id);
        assert_eq!(converted.header.quality, Some(quality));
        assert_eq!(converted.current_durability(), Some(current));
        assert_eq!(converted.max_durability(), Some(maximum));
        assert_only_host_changed(&input, &output, original, converted);
        apply(&mut session, UiIntent::Undo);
        assert_eq!(session.to_save_bytes().unwrap(), input);
    }
}

#[test]
fn quality_conversion_keeps_wear_when_effective_maximum_changes() {
    let input = std::fs::read(NATIVE_WEAR).unwrap();
    let item_index = 32;
    let mut prepare = EditorSession::from_bytes(&input, "native-wear.d2s").unwrap();
    apply(
        &mut prepare,
        UiIntent::AddItemProperty {
            item_index,
            stat_id: 75,
            value: 20,
            param: 0,
        },
    );
    let prepared = prepare.to_save_bytes().unwrap();
    let lossy = || UiIntent::ConvertItemQuality {
        item_index,
        quality: ItemQualityKind::QualityRare,
        preserve_options: false,
        allow_free_quality: false,
    };

    let before = read_items(&prepared);
    let original = &before[item_index as usize];
    assert_eq!(original.current_durability(), Some(45));
    assert_eq!(original.max_durability(), Some(48));
    assert!(
        original
            .properties
            .iter()
            .any(|row| row.stat_id == 75 && row.value == 20)
    );
    let mut opened = EditorSession::from_bytes(&prepared, "modifier.d2s").unwrap();
    apply(&mut opened, lossy());
    let output = opened.to_save_bytes().unwrap();
    let after = read_items(&output);
    let converted = &after[item_index as usize];
    assert_eq!(converted.header.quality, Some(ItemQuality::Rare));
    assert_eq!(converted.header.id, original.header.id);
    assert_eq!(converted.max_durability(), Some(48));
    assert!(converted.properties.iter().all(|row| row.stat_id != 75));
    // A 20% bonus on 48 truncates to 9. The 12 points of wear carry from 57 to 48.
    assert_eq!(converted.current_durability(), Some(36));
    assert_only_host_changed(&prepared, &output, original, converted);
    apply(&mut opened, UiIntent::Undo);
    assert_eq!(opened.to_save_bytes().unwrap(), prepared);

    for (source_current, expected) in [(1, None), (0, Some(0))] {
        let mut prepare = EditorSession::from_bytes(&prepared, "modifier.d2s").unwrap();
        apply(
            &mut prepare,
            UiIntent::MutateItemBase {
                item_index,
                defense: None,
                current_durability: Some(source_current),
                max_durability: None,
                quantity: None,
                is_ethereal: None,
            },
        );
        let worn = prepare.to_save_bytes().unwrap();
        let mut opened = EditorSession::from_bytes(&worn, "worn.d2s").unwrap();
        let result = opened.apply_intent(lossy());
        match expected {
            Some(current) => {
                assert!(result.ok, "{:?}", result.rejection);
                let changed = read_items(&opened.to_save_bytes().unwrap());
                assert_eq!(
                    changed[item_index as usize].current_durability(),
                    Some(current)
                );
            }
            None => {
                assert!(!result.ok);
                assert_eq!(
                    result.rejection.unwrap().raw_code,
                    "quality_conversion_wear_out_of_range"
                );
                assert_eq!(opened.to_save_bytes().unwrap(), worn);
            }
        }
    }
}
