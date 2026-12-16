use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    stream.items
}
fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}
fn manufactured(recipe: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let index = read(CARRIER).len();
    let mut session = EditorSession::from_bytes(CARRIER, "oskill-carrier.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: recipe,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, session.to_save_bytes().unwrap())
}
fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}
fn collateral(bytes: &[u8]) {
    let before = read(CARRIER);
    let after = read(bytes);
    assert_eq!(after.len(), before.len() + 1);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(
            bits(CARRIER, old.range.start, old.range.end),
            bits(bytes, new.range.start, new.range.end)
        );
    }
    for bit in 0..before[0].range.start - 16 {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(CARRIER, bit, bit + 1), bits(bytes, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(
            CARRIER,
            before.last().unwrap().range.end,
            CARRIER.len() as u64 * 8
        ),
        bits(
            bytes,
            after.last().unwrap().range.end,
            bytes.len() as u64 * 8
        )
    );
}
fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(std::path::PathBuf::from(root).join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}
fn reject(session: &mut EditorSession, intent: UiIntent) -> String {
    let bytes = session.to_save_bytes().unwrap();
    let before = session.project();
    let result = session.apply_intent(intent);
    assert!(!result.ok);
    let after = session.project();
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(
        format!("{:?}", before.active_item_draft),
        format!("{:?}", after.active_item_draft)
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

fn profile(i: &Item) -> Vec<(u32, u32, i32, i32)> {
    i.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn capacity_range(i: &Item) -> std::ops::Range<u64> {
    let start = i.properties.first().unwrap().range.start;
    start - 4..start
}
fn wire(bytes: &[u8], index: usize, capacity: u8) {
    let items = read(bytes);
    let i = &items[index];
    assert_eq!(i.sockets, Some(capacity));
    assert!(i.header.is_socketed && i.is_socketed);
    let range = capacity_range(i);
    assert_eq!(range.end - range.start, 4);
    assert_eq!(
        bits(bytes, range.start, range.end),
        (0..4).map(|b| capacity & (1 << b) != 0).collect::<Vec<_>>()
    );
    assert!(
        i.properties
            .iter()
            .chain(i.set_attributes.iter().flatten())
            .all(|p| p.stat_id != 194)
    );
}
fn tree_end(i: &Item) -> u64 {
    i.socketed_items
        .iter()
        .fold(i.range.end, |end, child| end.max(tree_end(child)))
}
fn peers(before: &[u8], after: &[u8], index: usize) {
    let a = read(before);
    let b = read(after);
    assert_eq!(a.len(), b.len());
    for (n, (old, new)) in a.iter().zip(&b).enumerate() {
        if n != index {
            assert_eq!(
                bits(before, old.range.start, tree_end(old)),
                bits(after, new.range.start, tree_end(new))
            );
        }
    }
    for bit in 0..a[index].range.start {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(before, bit, bit + 1), bits(after, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(before, tree_end(a.last().unwrap()), before.len() as u64 * 8),
        bits(after, tree_end(b.last().unwrap()), after.len() as u64 * 8)
    );
}

use d2r_core::data::{
    affix_creation_policy::REANIMATE_PROPERTY, stat_costs::STAT_COSTS,
    unique_construction::UNIQUE_CREATION_TEMPLATES,
};
use d2r_core::domain::stats::semantics::{PropertySemantics, decode_property_semantics};
use d2r_core::projection::ItemPropertyView;
const MONSTER: u32 = 1;
const HIGH_MONSTER: u32 = 529;
fn spec(code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: 298 },
        roll: if maximum {
            ManufactureRollPolicy::RollMaximum
        } else {
            ManufactureRollPolicy::RollMinimum
        },
        item_level: Some(99),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}
fn open(base: &[u8], index: usize, draft: bool) -> EditorSession {
    let mut s = EditorSession::from_bytes(base, "reanimate-symmetry").unwrap();
    if draft {
        apply(
            &mut s,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
    }
    s
}
fn commit(s: &mut EditorSession, draft: bool) {
    if draft {
        apply(s, UiIntent::ApplyItemForgeDraft);
    }
}
fn convert(index: usize) -> UiIntent {
    UiIntent::ConvertItemToUnique {
        item_index: index as i32,
        unique_id: 298,
        allow_any_base: false,
    }
}
fn numeric(index: usize, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: REANIMATE_PROPERTY.2 as i32,
        delta,
    }
}
fn parameter(index: usize, param: i32) -> UiIntent {
    UiIntent::SetItemPropertyParam {
        item_index: index as i32,
        stat_id: REANIMATE_PROPERTY.2 as i32,
        param,
    }
}
fn free(s: &mut EditorSession, index: usize, param: u32) {
    apply(
        s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: REANIMATE_PROPERTY.2 as i32,
            param: param as i32,
            strict: false,
        },
    );
}
fn view(s: &EditorSession, index: usize, param: u32) -> ItemPropertyView {
    let projected = s.project();
    let card = projected
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&projected.items[index]);
    card.detailed_properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (REANIMATE_PROPERTY.2 as i32, param as i32))
        .unwrap()
        .clone()
}
fn expected(maximum: bool) -> Vec<(u32, u32, i32)> {
    let source = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 298)
        .unwrap();
    let mut result = std::collections::BTreeMap::new();
    for m in source.primary {
        for p in m.stats {
            if p.stat_id == d2r_core::data::affix_creation_policy::UNIQUE_SOCKET_PROPERTY.2 {
                continue;
            }
            assert!(
                result
                    .insert((p.stat_id, p.param), if maximum { p.max } else { p.min })
                    .is_none()
            );
        }
    }
    result.insert((511, 0), 0);
    result
        .into_iter()
        .map(|((id, param), value)| (id, param, value))
        .collect()
}
fn record(bytes: &[u8], index: usize, param: u32, chance: i32) {
    let parsed = read(bytes);
    let item = &parsed[index];
    assert_eq!(item.unique_id, Some(298));
    let p = item
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (REANIMATE_PROPERTY.2, param))
        .unwrap();
    assert_eq!((p.value, p.raw_value), (chance, chance));
    assert_eq!(p.range.end - p.range.start, 26);
    let cost = STAT_COSTS.iter().find(|c| c.id == p.stat_id).unwrap();
    let id_bits =
        d2r_core::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
    assert_eq!(id_bits + cost.save_param_bits + cost.save_bits, 26);
    let start = p.range.start + u64::from(id_bits);
    assert_eq!(
        bits(bytes, start, start + u64::from(cost.save_param_bits)),
        (0..cost.save_param_bits)
            .map(|b| param & (1 << b) != 0)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        bits(bytes, start + u64::from(cost.save_param_bits), p.range.end),
        (0..cost.save_bits)
            .map(|b| (chance as u32) & (1 << b) != 0)
            .collect::<Vec<_>>()
    );
    assert!(
        matches!(decode_property_semantics(p),Some(PropertySemantics::Reanimate{monster_id,chance_percent,..}) if monster_id==param&&chance_percent==chance)
    );
    assert!(
        item.properties
            .iter()
            .all(|p| p.stat_id != 111 && p.stat_id != 194)
    );
}
fn only_field(
    before: &[u8],
    after: &[u8],
    index: usize,
    old_key: u32,
    new_key: u32,
    value: i32,
    is_value: bool,
) {
    record(after, index, new_key, value);
    let a = read(before);
    let b = read(after);
    let old = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (155, old_key))
        .unwrap();
    let new = b[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (155, new_key))
        .unwrap();
    assert_eq!(
        (old.range.start, old.range.end),
        (new.range.start, new.range.end)
    );
    assert_eq!(before.len(), after.len());
    let cost = STAT_COSTS.iter().find(|c| c.id == 155).unwrap();
    let id_bits =
        d2r_core::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits;
    let start = old.range.start
        + u64::from(id_bits)
        + if is_value {
            u64::from(cost.save_param_bits)
        } else {
            0
        };
    let mask = start
        ..start
            + u64::from(if is_value {
                cost.save_bits
            } else {
                cost.save_param_bits
            });
    for bit in 0..before.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !mask.contains(&bit) {
            assert_eq!(
                bits(before, bit, bit + 1),
                bits(after, bit, bit + 1),
                "bit{bit}"
            );
        }
    }
    peers(before, after, index);
}
fn used_range(item: &Item) -> std::ops::Range<u64> {
    use d2r_core::data::generated::layout_policy::{
        D2rV3ExtendedPayloadWidths as W, D2rV3ItemHeaderLayout as H,
    };
    let start = item.range.start
        + u64::from(
            H::FLAGS
                + H::VERSION_EXTENSION
                + H::VERSION_LOW
                + H::MODE
                + 3 * H::POSITION
                + H::STORED_IN,
        )
        + HuffmanTree::new()
            .encode(&format!("{} ", item.code.trim()))
            .unwrap()
            .len() as u64;
    start..start + u64::from(W::FILLED_SOCKETS)
}

#[invariant_test]
fn independent_factories_keep_monster_key_complete_source_profile_and_structural_sockets() {
    for maximum in [false, true] {
        for explicit in [false, true] {
            let recipe = spec(if explicit { "7pa" } else { "" }, maximum);
            let model = manufacture_v3_item(&recipe, 0xA1430001)
                .unwrap_or_else(|e| panic!("{}", e.raw_code));
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_eq!(
                model
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value))
                    .collect::<Vec<_>>(),
                expected(maximum)
            );
            let (index, bytes) = manufactured(recipe);
            wire(&bytes, index, if maximum { 3 } else { 1 });
            record(&bytes, index, MONSTER, 10);
            let parsed = read(&bytes);
            assert_eq!(profile(&parsed[index]), profile(&model));
            assert!(parsed[index].socketed_items.is_empty());
            assert_eq!(parsed[index].num_socketed_items, 0);
            collateral(&bytes);
            proof(
                &format!("reanimate-factory-{maximum}-{explicit}.d2s"),
                &bytes,
            );
        }
    }
}

#[invariant_test]
fn direct_draft_conversion_reapply_and_delete_history_match_independent_factory() {
    let mut plain = spec("7pa", false);
    plain.kind = ManufactureKind::ManufactureNormal;
    let (index, base) = manufactured(plain);
    let (_, expected) = manufactured(spec("7pa", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        apply(&mut s, convert(index));
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
        }
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        record(&expected, index, 1, 10);
        wire(&expected, index, 1);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, convert(index));
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        let mut reopened = EditorSession::from_bytes(&expected, "delete-reanimate").unwrap();
        apply(
            &mut reopened,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
        apply(&mut reopened, UiIntent::Undo);
        assert_eq!(reopened.to_save_bytes().unwrap(), expected);
        apply(&mut reopened, UiIntent::Redo);
        assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
    }
}

#[invariant_test]
fn numeric_chance_edits_use_only_seven_bits_and_keep_real_redo_and_exact_inverse() {
    let (index, base) = manufactured(spec("7pa", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        let p = view(&s, index, 1);
        assert_eq!((p.affix_min_value, p.affix_max_value), (Some(10), Some(10)));
        assert!(p.affix_source.is_some() && p.affix_range_strict);
        reject(&mut s, numeric(index, 1));
        reject(&mut s, numeric(index, -1));
        apply(&mut s, numeric(index, 0));
        assert_eq!(s.to_save_bytes().unwrap(), base);
        free(&mut s, index, 1);
        apply(&mut s, numeric(index, 117));
        reject(&mut s, numeric(index, 1));
        reject(&mut s, numeric(index, -128));
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
        }
        commit(&mut s, draft);
        let changed = s.to_save_bytes().unwrap();
        only_field(&base, &changed, index, 1, 1, 127, true);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        assert!(s.project().can_redo);
        reject(&mut s, numeric(index, i32::MAX));
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        free(&mut s, index, 1);
        apply(&mut s, numeric(index, -117));
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        proof(&format!("reanimate-free-{draft}.d2s"), &changed);
    }
}

#[invariant_test]
fn monster_parameter_edits_use_ten_bits_preserve_chance_and_restore_source_range() {
    assert!(
        d2r_core::data::monsters::MONSTERS
            .iter()
            .any(|m| m.id == HIGH_MONSTER)
    );
    let (index, base) = manufactured(spec("7pa", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        reject(&mut s, parameter(index, 1024));
        reject(&mut s, parameter(index, -1));
        apply(&mut s, parameter(index, HIGH_MONSTER as i32));
        let p = view(&s, index, HIGH_MONSTER);
        assert_eq!((p.affix_min_value, p.affix_max_value), (None, None));
        assert!(p.affix_source.is_none());
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
        }
        commit(&mut s, draft);
        let changed = s.to_save_bytes().unwrap();
        only_field(&base, &changed, index, 1, HIGH_MONSTER, 10, false);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        assert!(s.project().can_redo);
        reject(&mut s, parameter(index, 1024));
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut s, parameter(index, 1));
        let p = view(&s, index, 1);
        assert_eq!((p.affix_min_value, p.affix_max_value), (Some(10), Some(10)));
        assert!(p.affix_source.is_some());
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        proof(&format!("reanimate-param-{draft}.d2s"), &changed);
    }
}

#[invariant_test]
fn actual_three_rune_children_survive_chance_edits_reapply_clear_and_draft_history() {
    let (index, source) = manufactured(spec("7pa", false));
    let mut prepared = EditorSession::from_bytes(&source, "prepare-reanimate-host").unwrap();
    apply(
        &mut prepared,
        UiIntent::SetItemSockets {
            item_index: index as i32,
            sockets: 3,
        },
    );
    let base = prepared.to_save_bytes().unwrap();
    wire(&base, index, 3);
    record(&base, index, 1, 10);
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        let insert = |code: &str| UiIntent::InsertSocketedRune {
            item_index: index as i32,
            rune_code: code.into(),
        };
        for code in ["r08", "r09", "r10"] {
            apply(&mut s, insert(code));
        }
        assert_eq!(reject(&mut s, insert("r11")), "no_empty_socket");
        apply(&mut s, UiIntent::Undo);
        reject(&mut s, insert("rin"));
        apply(&mut s, UiIntent::Redo);
        commit(&mut s, draft);
        let filled = s.to_save_bytes().unwrap();
        let a = read(&base);
        let b = read(&filled);
        let host = &b[index];
        let parent_end = host.socketed_items.first().unwrap().range.start;
        assert_eq!(
            a[index].range.end - a[index].range.start,
            parent_end - host.range.start
        );
        let mask = used_range(&a[index]);
        assert_eq!(mask.end - mask.start, 3);
        for bit in a[index].range.start..a[index].range.end {
            if !mask.contains(&bit) {
                assert_eq!(bits(&base, bit, bit + 1), bits(&filled, bit, bit + 1));
            }
        }
        assert_eq!(profile(&a[index]), profile(host));
        assert_eq!(
            (
                host.num_socketed_items,
                host.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets
            ),
            (3, 3)
        );
        assert_eq!(
            host.socketed_items
                .iter()
                .map(|c| c.code.trim())
                .collect::<Vec<_>>(),
            ["r08", "r09", "r10"]
        );
        for child in &host.socketed_items {
            assert_eq!(child.header.mode, 6);
            assert!(
                child.header.is_compact
                    && child.header.id.is_none()
                    && child.socketed_items.is_empty()
            );
            assert!(child.range.end > child.range.start);
        }
        for pair in host.socketed_items.windows(2) {
            assert!(pair[0].range.end <= pair[1].range.start);
        }
        record(&filled, index, 1, 10);
        peers(&base, &filled, index);
        let mut edited = open(&filled, index, draft);
        free(&mut edited, index, 1);
        apply(&mut edited, numeric(index, 1));
        commit(&mut edited, draft);
        let changed = edited.to_save_bytes().unwrap();
        only_field(&filled, &changed, index, 1, 1, 11, true);
        let c = read(&changed);
        for (old, new) in host.socketed_items.iter().zip(&c[index].socketed_items) {
            assert_eq!(
                bits(&filled, old.range.start, tree_end(old)),
                bits(&changed, new.range.start, tree_end(new))
            );
        }
        apply(&mut edited, UiIntent::Undo);
        assert_eq!(edited.to_save_bytes().unwrap(), filled);
        apply(&mut edited, UiIntent::Redo);
        assert_eq!(edited.to_save_bytes().unwrap(), changed);
        let mut reapply = open(&filled, index, draft);
        apply(&mut reapply, convert(index));
        commit(&mut reapply, draft);
        assert_eq!(reapply.to_save_bytes().unwrap(), filled);
        let mut clear = open(&filled, index, draft);
        apply(
            &mut clear,
            UiIntent::ClearSocketedItems {
                item_index: index as i32,
            },
        );
        if draft {
            assert_eq!(clear.to_save_bytes().unwrap(), filled);
        }
        commit(&mut clear, draft);
        assert_eq!(clear.to_save_bytes().unwrap(), base);
        apply(&mut clear, UiIntent::Undo);
        assert_eq!(clear.to_save_bytes().unwrap(), filled);
        apply(&mut clear, UiIntent::Redo);
        assert_eq!(clear.to_save_bytes().unwrap(), base);
        let mut cancel = open(&base, index, true);
        apply(&mut cancel, insert("r08"));
        apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
        assert_eq!(cancel.to_save_bytes().unwrap(), base);
        proof(&format!("reanimate-tree-{draft}.d2s"), &filled);
    }
}

#[invariant_test]
fn complete_mixed_source_and_invalid_recipes_preserve_real_redo_and_runeword_identity_guard() {
    let source = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == 298)
        .unwrap();
    let values = source
        .primary
        .iter()
        .map(|m| {
            (
                m.slot,
                if m.slot == 10 {
                    2
                } else if m.slot % 2 == 1 {
                    m.source_max.unwrap()
                } else {
                    m.source_min.unwrap()
                },
            )
        })
        .collect::<Vec<_>>();
    let mut recipe = spec("7pa", false);
    recipe.roll = ManufactureRollPolicy::RollUnique {
        values: values.clone(),
    };
    let (index, mixed) = manufactured(recipe);
    let mut mixed_profile = std::collections::BTreeMap::new();
    for modifier in source.primary {
        let selected = values
            .iter()
            .find(|(slot, _)| *slot == modifier.slot)
            .unwrap()
            .1;
        for stat in modifier.stats {
            if stat.stat_id != d2r_core::data::affix_creation_policy::UNIQUE_SOCKET_PROPERTY.2 {
                assert!(
                    mixed_profile
                        .insert((stat.stat_id, stat.param), selected)
                        .is_none()
                );
            }
        }
    }
    mixed_profile.insert((511, 0), 0);
    assert_eq!(
        read(&mixed)[index]
            .properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        mixed_profile
            .into_iter()
            .map(|((id, param), value)| (id, param, value))
            .collect::<Vec<_>>()
    );
    wire(&mixed, index, 2);
    record(&mixed, index, 1, 10);
    collateral(&mixed);
    proof("reanimate-mixed.d2s", &mixed);
    let (_, base) = manufactured(spec("7pa", false));
    for case in 0..5 {
        let mut recipe = spec("7pa", false);
        if case == 0 {
            recipe.code = "7cr".into();
        }
        if (1..=3).contains(&case) {
            let mut slots = source
                .primary
                .iter()
                .map(|m| (m.slot, m.source_min.unwrap()))
                .collect::<Vec<_>>();
            if case == 1 {
                slots.iter_mut().find(|p| p.0 == 8).unwrap().1 = 11;
            }
            if case == 2 {
                slots.retain(|p| p.0 != 8);
            }
            if case == 3 {
                slots.push((8, 10));
            }
            recipe.roll = ManufactureRollPolicy::RollUnique { values: slots };
        }
        if case == 4 {
            recipe.code = "lwb".into();
            recipe.kind = ManufactureKind::ManufactureRuneword { runeword_id: 37 };
        }
        let mut s = EditorSession::from_bytes(&base, "reanimate-reject").unwrap();
        apply(
            &mut s,
            UiIntent::SetItemSockets {
                item_index: index as i32,
                sockets: 2,
            },
        );
        let changed = s.to_save_bytes().unwrap();
        apply(&mut s, UiIntent::Undo);
        assert!(s.project().can_redo);
        let expected = match case {
            0 => "template_base_mismatch",
            1 => "roll_out_of_range",
            2 | 3 => "invalid_roll_slots",
            _ => "unmapped_runeword_saved_id",
        };
        assert_eq!(
            reject(
                &mut s,
                UiIntent::ManufactureItem {
                    spec: recipe,
                    target_container: ShopSpawnTarget::SpawnInventory
                }
            ),
            expected
        );
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
    }
}
