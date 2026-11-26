use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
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
    // The length/checksum header fields may change with the host body.
    assert_eq!(&before[..8], &after[..8]);
    assert_eq!(
        u32::from_le_bytes(after[8..12].try_into().unwrap()) as usize,
        after.len()
    );
    assert_eq!(
        u32::from_le_bytes(after[12..16].try_into().unwrap()),
        recalculate_checksum(&after).unwrap()
    );
    assert_eq!(
        bits(before, 16 * 8, host.range.start),
        bits(&after, 16 * 8, changed.range.start)
    );
    assert_eq!(
        bits(before, payload_end(host), before.len() as u64 * 8),
        bits(&after, payload_end(changed), after.len() as u64 * 8)
    );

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
