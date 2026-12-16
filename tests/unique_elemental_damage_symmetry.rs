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

use d2r_core::data::{
    affix_creation_policy as policy, stat_costs::STAT_COSTS,
    unique_construction::UNIQUE_CREATION_TEMPLATES,
};
use d2r_core::projection::ItemPropertyView;

fn spec(code: &str, maximum: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: 328 },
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
    let mut s = EditorSession::from_bytes(base, "elemental-symmetry").unwrap();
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
        unique_id: 328,
        allow_any_base: false,
    }
}
fn edit(index: usize, stat: u32, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: stat as i32,
        delta,
    }
}
fn free(s: &mut EditorSession, index: usize, stat: u32) {
    apply(
        s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: stat as i32,
            param: 0,
            strict: false,
        },
    );
}
fn view(s: &EditorSession, index: usize, stat: u32) -> ItemPropertyView {
    let p = s.project();
    let card = p
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&p.items[index]);
    card.detailed_properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat as i32, 0))
        .unwrap()
        .clone()
}
fn expected(values: &[(u32, i32)]) -> Vec<(u32, u32, i32)> {
    let source = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|s| s.id == 328)
        .unwrap();
    assert_eq!(source.primary.len(), 6);
    let mut result = std::collections::BTreeMap::new();
    for m in source.primary {
        let selected = values.iter().find(|(slot, _)| *slot == m.slot).unwrap().1;
        if m.code == policy::UNIQUE_SOCKET_PROPERTY.0 {
            assert_eq!(selected, 2);
            continue;
        }
        if m.code == policy::CHARGED_SKILL_PROPERTY.0 {
            assert_eq!(
                (m.source_min, m.source_max, m.resolved_parameter),
                (Some(150), Some(18), Some(27))
            );
            result.insert((204, (27 << 6) | 18), (150 << 8) | 150);
            continue;
        }
        for stat in m.stats {
            let value = if m.code == policy::ELEMENTAL_DAMAGE_PROPERTY_CODE {
                assert_eq!(stat.min, stat.max);
                stat.min
            } else {
                selected
            };
            assert!(result.insert((stat.stat_id, stat.param), value).is_none());
        }
    }
    result.insert((511, 0), 0);
    result
        .into_iter()
        .map(|((id, param), v)| (id, param, v))
        .collect()
}
fn slots(maximum: bool) -> Vec<(u32, i32)> {
    vec![
        (1, if maximum { 230 } else { 180 }),
        (2, 63),
        (3, 20),
        (4, if maximum { 150 } else { 100 }),
        (5, 2),
        (6, 150),
    ]
}
fn assert_profile(bytes: &[u8], index: usize, values: &[(u32, i32)]) {
    let items = read(bytes);
    let item = &items[index];
    assert_eq!(item.unique_id, Some(328));
    assert_eq!(
        item.properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        expected(values)
    );
    assert!(
        item.properties
            .iter()
            .all(|p| p.stat_id != 111 && p.stat_id != 194)
    );
    wire(bytes, index, 2);
}
fn group(bytes: &[u8], index: usize) {
    let items = read(bytes);
    let item = &items[index];
    let expected = [63, 324, 63, 324, 63, 324, 33];
    for ((_, id), value) in policy::ELEMENTAL_DAMAGE_CHANNELS.into_iter().zip(expected) {
        let p = item
            .properties
            .iter()
            .find(|p| (p.stat_id, p.param) == (id, 0))
            .unwrap();
        let cost = STAT_COSTS.iter().find(|c| c.id == id).unwrap();
        assert_eq!((p.value, p.raw_value), (value, value));
        let start = p.range.end - u64::from(cost.save_bits);
        assert_eq!(
            bits(bytes, start, p.range.end),
            (0..cost.save_bits)
                .map(|b| (value as u32) & (1 << b) != 0)
                .collect::<Vec<_>>()
        );
    }
}
fn selected_value_only(base: &[u8], changed: &[u8], index: usize, stat: u32, value: i32) {
    let a = read(base);
    let b = read(changed);
    assert_eq!(base.len(), changed.len());
    let old = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat, 0))
        .unwrap();
    let new = b[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat, 0))
        .unwrap();
    assert_eq!(old.range, new.range);
    assert_eq!((new.value, new.raw_value), (value, value));
    let cost = STAT_COSTS.iter().find(|c| c.id == stat).unwrap();
    let mask = old.range.end - u64::from(cost.save_bits)..old.range.end;
    assert_eq!(mask.end - mask.start, u64::from(cost.save_bits));
    assert_eq!(a[index].properties.len(), b[index].properties.len());
    for (old, new) in a[index].properties.iter().zip(&b[index].properties) {
        assert_eq!((old.stat_id, old.param), (new.stat_id, new.param));
        if old.stat_id != stat {
            assert_eq!((old.value, old.raw_value), (new.value, new.raw_value));
        }
    }
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !mask.contains(&bit) {
            assert_eq!(
                bits(base, bit, bit + 1),
                bits(changed, bit, bit + 1),
                "stat {stat} bit {bit}"
            );
        }
    }
    peers(base, changed, index);
    collateral(changed);
    assert_eq!(
        EditorSession::from_bytes(changed, "reopen-elemental")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        changed
    );
}

#[invariant_test]
fn independent_factories_preserve_seven_channels_charges_and_structural_sockets() {
    for maximum in [false, true] {
        for explicit in [false, true] {
            let recipe = spec(if explicit { "6hx" } else { "" }, maximum);
            let model = manufacture_v3_item(&recipe, 0xA1430001)
                .unwrap_or_else(|e| panic!("{}", e.raw_code));
            assert!(model.bits.is_empty() && model.segments.is_empty());
            assert_eq!(
                model
                    .properties
                    .iter()
                    .map(|p| (p.stat_id, p.param, p.value))
                    .collect::<Vec<_>>(),
                expected(&slots(maximum))
            );
            let (index, bytes) = manufactured(recipe);
            assert_profile(&bytes, index, &slots(maximum));
            group(&bytes, index);
            assert_eq!(profile(&read(&bytes)[index]), profile(&model));
            assert!(read(&bytes)[index].socketed_items.is_empty());
            collateral(&bytes);
            proof(
                &format!("elemental-factory-{maximum}-{explicit}.d2s"),
                &bytes,
            );
        }
    }
}

#[invariant_test]
fn direct_draft_conversion_reapply_and_delete_match_complete_independent_factory() {
    let mut normal = spec("6hx", false);
    normal.kind = ManufactureKind::ManufactureNormal;
    let (index, base) = manufactured(normal);
    let (_, expected) = manufactured(spec("6hx", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        apply(&mut s, convert(index));
        if draft {
            assert_eq!(s.to_save_bytes().unwrap(), base);
        }
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        assert_profile(&expected, index, &slots(false));
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        apply(&mut s, convert(index));
        assert_eq!(s.to_save_bytes().unwrap(), expected);
        let mut delete = EditorSession::from_bytes(&expected, "delete-elemental").unwrap();
        apply(
            &mut delete,
            UiIntent::DeleteItem {
                item_index: index as i32,
            },
        );
        assert_eq!(delete.to_save_bytes().unwrap(), CARRIER);
        apply(&mut delete, UiIntent::Undo);
        assert_eq!(delete.to_save_bytes().unwrap(), expected);
        apply(&mut delete, UiIntent::Redo);
        assert_eq!(delete.to_save_bytes().unwrap(), CARRIER);
    }
}

#[invariant_test]
fn all_seven_source_ranges_are_fixed_and_rejections_preserve_real_redo() {
    let (index, base) = manufactured(spec("6hx", false));
    for (stat, value) in policy::ELEMENTAL_DAMAGE_CHANNELS
        .into_iter()
        .map(|(_, id)| id)
        .zip([63, 324, 63, 324, 63, 324, 33])
    {
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            let p = view(&s, index, stat);
            assert_eq!(
                (p.affix_min_value, p.affix_max_value),
                (Some(value), Some(value)),
                "stat {stat}"
            );
            assert!(p.affix_source.is_some() && p.affix_range_strict);
            assert!(!reject(&mut s, edit(index, stat, -1)).is_empty());
            assert!(!reject(&mut s, edit(index, stat, 1)).is_empty());
            assert!(
                !reject(
                    &mut s,
                    UiIntent::SetItemPropertyParam {
                        item_index: index as i32,
                        stat_id: stat as i32,
                        param: 1
                    }
                )
                .is_empty()
            );
            free(&mut s, index, stat);
            apply(&mut s, edit(index, stat, -1));
            let changed = s.project();
            apply(&mut s, UiIntent::Undo);
            let current = s.project();
            assert!(
                current
                    .active_item_draft
                    .as_ref()
                    .map_or(current.can_redo, |draft| draft.can_redo)
            );
            assert!(
                !reject(
                    &mut s,
                    UiIntent::SetItemPropertyParam {
                        item_index: index as i32,
                        stat_id: stat as i32,
                        param: 1
                    }
                )
                .is_empty()
            );
            apply(&mut s, UiIntent::Redo);
            assert_eq!(
                format!("{:?}", s.project().items),
                format!("{:?}", changed.items)
            );
            commit(&mut s, draft);
            selected_value_only(&base, &s.to_save_bytes().unwrap(), index, stat, value - 1);
        }
    }
}

#[invariant_test]
fn each_free_channel_changes_only_its_saved_value_bits_and_restores_exactly() {
    let (index, base) = manufactured(spec("6hx", false));
    for (_, stat) in policy::ELEMENTAL_DAMAGE_CHANNELS {
        let original = read(&base)[index]
            .properties
            .iter()
            .find(|p| p.stat_id == stat)
            .unwrap()
            .value;
        let mut observed = None;
        for draft in [false, true] {
            let mut s = open(&base, index, draft);
            free(&mut s, index, stat);
            apply(&mut s, edit(index, stat, -1));
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            commit(&mut s, draft);
            let changed = s.to_save_bytes().unwrap();
            selected_value_only(&base, &changed, index, stat, original - 1);
            if let Some(previous) = &observed {
                assert_eq!(previous, &changed);
            } else {
                observed = Some(changed.clone());
            }
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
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
            free(&mut s, index, stat);
            apply(&mut s, edit(index, stat, 1));
            commit(&mut s, draft);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            let mut limit = open(&base, index, draft);
            free(&mut limit, index, stat);
            let width = STAT_COSTS.iter().find(|c| c.id == stat).unwrap().save_bits;
            let maximum = (1i32 << width) - 1;
            apply(&mut limit, edit(index, stat, maximum - original));
            assert!(!reject(&mut limit, edit(index, stat, 1)).is_empty());
            apply(&mut limit, edit(index, stat, -maximum));
            assert!(!reject(&mut limit, edit(index, stat, -1)).is_empty());
            commit(&mut limit, draft);
            selected_value_only(&base, &limit.to_save_bytes().unwrap(), index, stat, 0);
            if stat == 56 {
                proof(&format!("elemental-free-{draft}.d2s"), &changed);
            }
        }
    }
}

#[invariant_test]
fn two_real_rune_children_survive_channel_edits_reapply_clear_and_draft_history() {
    let (index, base) = manufactured(spec("6hx", false));
    for draft in [false, true] {
        let mut s = open(&base, index, draft);
        let insert = |code: &str| UiIntent::InsertSocketedRune {
            item_index: index as i32,
            rune_code: code.into(),
        };
        for code in ["r08", "r09"] {
            apply(&mut s, insert(code));
        }
        assert_eq!(reject(&mut s, insert("r10")), "no_empty_socket");
        commit(&mut s, draft);
        let filled = s.to_save_bytes().unwrap();
        let a = read(&base);
        let b = read(&filled);
        let host = &b[index];
        assert_eq!(profile(&a[index]), profile(host));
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
        assert_eq!(
            (
                host.num_socketed_items,
                host.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets
            ),
            (2, 2)
        );
        assert_eq!(
            host.socketed_items
                .iter()
                .map(|c| c.code.trim())
                .collect::<Vec<_>>(),
            ["r08", "r09"]
        );
        for child in &host.socketed_items {
            assert_eq!(child.header.mode, 6);
            assert!(
                child.header.is_compact
                    && child.header.id.is_none()
                    && child.socketed_items.is_empty()
            );
        }
        assert!(host.socketed_items[0].range.end <= host.socketed_items[1].range.start);
        assert_profile(&filled, index, &slots(false));
        group(&filled, index);
        peers(&base, &filled, index);
        let mut edited = open(&filled, index, draft);
        free(&mut edited, index, 50);
        apply(&mut edited, edit(index, 50, -1));
        commit(&mut edited, draft);
        let changed = edited.to_save_bytes().unwrap();
        selected_value_only(&filled, &changed, index, 50, 62);
        for (old, new) in host
            .socketed_items
            .iter()
            .zip(&read(&changed)[index].socketed_items)
        {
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
        proof(&format!("elemental-tree-{draft}.d2s"), &filled);
    }
}

#[invariant_test]
fn mixed_complete_source_and_invalid_recipes_preserve_real_redo_and_identity_guard() {
    let mut recipe = spec("6hx", false);
    let values = vec![(1, 205), (2, 63), (3, 20), (4, 123), (5, 2), (6, 150)];
    recipe.roll = ManufactureRollPolicy::RollUnique {
        values: values.clone(),
    };
    let (index, mixed) = manufactured(recipe);
    assert_profile(&mixed, index, &values);
    group(&mixed, index);
    collateral(&mixed);
    proof("elemental-mixed.d2s", &mixed);
    let (_, base) = manufactured(spec("6hx", false));
    for case in 0..5 {
        let mut recipe = spec("6hx", false);
        let mut values = slots(false);
        if case == 0 {
            recipe.code = "7cr".into();
        }
        if case == 1 {
            values.iter_mut().find(|p| p.0 == 2).unwrap().1 = 64;
        }
        if case == 2 {
            values.retain(|p| p.0 != 2);
        }
        if case == 3 {
            values.push((2, 63));
        }
        if (1..=3).contains(&case) {
            recipe.roll = ManufactureRollPolicy::RollUnique { values };
        }
        if case == 4 {
            recipe.code = "lwb".into();
            recipe.kind = ManufactureKind::ManufactureRuneword { runeword_id: 48 };
        }
        let mut s = open(&base, index, false);
        free(&mut s, index, 48);
        apply(&mut s, edit(index, 48, -1));
        let changed = s.to_save_bytes().unwrap();
        apply(&mut s, UiIntent::Undo);
        assert!(s.project().can_redo);
        let reason = reject(
            &mut s,
            UiIntent::ManufactureItem {
                spec: recipe,
                target_container: ShopSpawnTarget::SpawnInventory,
            },
        );
        if case == 1 {
            assert_eq!(reason, "roll_out_of_range");
        } else if case == 2 || case == 3 {
            assert_eq!(reason, "invalid_roll_slots");
        } else if case == 4 {
            assert_eq!(reason, "unmapped_runeword_saved_id");
        } else {
            assert!(!reason.is_empty());
        }
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
    }
}
