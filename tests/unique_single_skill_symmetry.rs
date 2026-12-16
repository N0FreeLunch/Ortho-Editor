use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy, manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ItemPropertyView, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
type Skill = (u32, i32, i32);
const CASES: &[(i32, &str, &[Skill])] = &[
    (310, "drb", &[(232, 1, 2)]),
    (338, "amf", &[(20, 3, 3)]),
    (350, "dre", &[(221, 7, 7)]),
    (
        351,
        "7bw",
        &[(67, 4, 5), (68, 4, 5), (84, 2, 3), (93, 1, 2), (78, 2, 3)],
    ),
    (361, "bae", &[(149, 1, 2), (155, 1, 2)]),
    (368, "7lw", &[(262, 1, 2), (272, 1, 2)]),
    (370, "umb", &[(69, 1, 2)]),
    (389, "7sc", &[(124, 2, 4), (101, 2, 4)]),
    (408, "waf", &[(401, 3, 5)]),
    (
        409,
        "wae",
        &[(374, 2, 3), (380, 2, 4), (379, 2, 3), (381, 2, 3)],
    ),
    (411, "wa6", &[(376, 1, 3), (394, 1, 3), (398, 1, 3)]),
    (412, "72h", &[(392, 3, 3)]),
    (414, "7di", &[(378, 2, 3), (380, 2, 3), (382, 1, 3)]),
];
fn read(bytes: &[u8]) -> Vec<Item> {
    let s = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(s.dialect, ItemStreamDialect::D2rV3);
    assert!(s.diagnostics.is_empty());
    s.items
}
fn apply(s: &mut EditorSession, intent: UiIntent) {
    let r = s.apply_intent(intent);
    assert!(r.ok, "{:?}", r.rejection);
}
fn spec(id: i32, code: &str, max: bool) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.into(),
        kind: ManufactureKind::ManufactureUnique { unique_id: id },
        roll: if max {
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
fn spawn(spec: ManufactureItemSpec) -> UiIntent {
    UiIntent::ManufactureItem {
        spec,
        target_container: ShopSpawnTarget::SpawnInventory,
    }
}
fn manufactured(spec: ManufactureItemSpec) -> (usize, Vec<u8>) {
    let index = read(CARRIER).len();
    let mut s = EditorSession::from_bytes(CARRIER, "single-skill-carrier.d2s").unwrap();
    apply(&mut s, spawn(spec));
    (index, s.to_save_bytes().unwrap())
}
fn session(base: &[u8], index: usize, draft: bool) -> EditorSession {
    let mut s = EditorSession::from_bytes(base, "single-skill.d2s").unwrap();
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
fn keyed(index: usize, skill: i32, bonus: i32) -> UiIntent {
    UiIntent::SetItemSingleSkillBonus {
        item_index: index as i32,
        skill_id: skill,
        bonus,
    }
}
fn numeric(index: usize, delta: i32) -> UiIntent {
    UiIntent::MutateItemProperty {
        item_index: index as i32,
        stat_id: 107,
        delta,
    }
}
fn parameter(index: usize, param: i32) -> UiIntent {
    UiIntent::SetItemPropertyParam {
        item_index: index as i32,
        stat_id: 107,
        param,
    }
}
fn free(s: &mut EditorSession, index: usize, skill: i32) {
    apply(
        s,
        UiIntent::SetAffixRangeStrict {
            item_index: index as i32,
            stat_id: 107,
            param: skill,
            strict: false,
        },
    );
}
fn view(s: &EditorSession, index: usize, skill: i32) -> ItemPropertyView {
    let v = s.project();
    let card = v
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&v.items[index]);
    card.detailed_properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (107, skill))
        .unwrap()
        .clone()
}
fn profile(item: &Item) -> Vec<(u32, u32, i32, i32)> {
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
        .collect()
}
fn reject(s: &mut EditorSession, intent: UiIntent) -> String {
    let bytes = s.to_save_bytes().unwrap();
    let before = s.project();
    let r = s.apply_intent(intent);
    assert!(!r.ok);
    let after = s.project();
    assert_eq!(format!("{:?}", before.items), format!("{:?}", after.items));
    assert_eq!(
        format!("{:?}", before.active_item_draft),
        format!("{:?}", after.active_item_draft)
    );
    assert_eq!(
        (before.dirty, before.can_undo, before.can_redo),
        (after.dirty, after.can_undo, after.can_redo)
    );
    assert_eq!(s.to_save_bytes().unwrap(), bytes);
    r.rejection.unwrap().raw_code
}
fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|b| bytes[b as usize / 8] & (1 << (b % 8)) != 0)
        .collect()
}
fn collateral(bytes: &[u8]) {
    let a = read(CARRIER);
    let b = read(bytes);
    assert_eq!(a.len(), 8);
    assert_eq!(b.len(), 9);
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(
            bits(CARRIER, a.range.start, a.range.end),
            bits(bytes, b.range.start, b.range.end)
        );
    }
    for bit in 0..a[0].range.start - 16 {
        if !(64..128).contains(&bit) {
            assert_eq!(bits(CARRIER, bit, bit + 1), bits(bytes, bit, bit + 1));
        }
    }
    assert_eq!(
        bits(
            CARRIER,
            a.last().unwrap().range.end,
            CARRIER.len() as u64 * 8
        ),
        bits(bytes, b.last().unwrap().range.end, bytes.len() as u64 * 8)
    );
}
fn wire(bytes: &[u8], index: usize, skill: u32, bonus: i32) {
    let items = read(bytes);
    let p = items[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (107, skill))
        .unwrap();
    assert_eq!((p.value, p.raw_value), (bonus, bonus));
    assert!(p.is_verified() && !p.is_opaque && p.opaque_bits.is_none());
    assert_eq!(p.range.end - p.range.start, 21);
    let expected: Vec<_> = (0..9)
        .map(|b| 107 & (1 << b) != 0)
        .chain((0..9).map(|b| skill & (1 << b) != 0))
        .chain((0..3).map(|b| bonus & (1 << b) != 0))
        .collect();
    assert_eq!(bits(bytes, p.range.start, p.range.end), expected);
}
fn only_field(
    base: &[u8],
    changed: &[u8],
    index: usize,
    old_skill: u32,
    new_skill: u32,
    bonus: i32,
    value_field: bool,
) {
    let a = read(base);
    let b = read(changed);
    assert_eq!(base.len(), changed.len());
    assert_eq!(a[index].range, b[index].range);
    assert_eq!(a[index].properties.len(), b[index].properties.len());
    let p = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (107, old_skill))
        .unwrap();
    for (old, new) in a[index].properties.iter().zip(&b[index].properties) {
        if (old.stat_id, old.param) == (107, old_skill) {
            assert_eq!(
                (new.stat_id, new.param, new.value, new.raw_value),
                (107, new_skill, bonus, bonus)
            );
        } else {
            assert_eq!(
                (old.stat_id, old.param, old.value, old.raw_value),
                (new.stat_id, new.param, new.value, new.raw_value)
            );
        }
    }
    let selected = if value_field {
        p.range.start + 18..p.range.end
    } else {
        p.range.start + 9..p.range.start + 18
    };
    for bit in 0..base.len() as u64 * 8 {
        if !(64..128).contains(&bit) && !selected.contains(&bit) {
            assert_eq!(bits(base, bit, bit + 1), bits(changed, bit, bit + 1));
        }
    }
    wire(changed, index, new_skill, bonus);
    collateral(changed);
    assert_eq!(
        EditorSession::from_bytes(changed, "reopen.d2s")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        changed
    );
}
fn proof(name: &str, bytes: &[u8]) {
    if let Some(root) = std::env::var_os("D2R_SYMMETRY_PROOF_DIR") {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(std::path::PathBuf::from(root).join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[invariant_test]
fn independent_factories_resolve_all_text_keys_and_21_bit_records() {
    assert_eq!(CASES.iter().map(|c| c.2.len()).sum::<usize>(), 27);
    for &(id, code, skills) in CASES {
        for max in [false, true] {
            let recipe = spec(id, code, max);
            let model = manufacture_v3_item(&recipe, 0xA1420001).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, bytes) = manufactured(recipe);
            let (_, inferred) = manufactured(spec(id, "", max));
            assert_eq!(bytes, inferred);
            let parsed = read(&bytes);
            assert!(parsed[index].is_completely_parsed());
            assert_eq!(profile(&parsed[index]), profile(&model));
            let mut expected: Vec<_> = skills
                .iter()
                .map(|&(key, min, max_bonus)| (key, if max { max_bonus } else { min }))
                .collect();
            expected.sort_unstable();
            assert_eq!(
                parsed[index]
                    .properties
                    .iter()
                    .filter(|p| p.stat_id == 107)
                    .map(|p| (p.param, p.value))
                    .collect::<Vec<_>>(),
                expected
            );
            for (key, value) in expected {
                wire(&bytes, index, key, value);
            }
            collateral(&bytes);
            proof(&format!("single-factory-{id}-{max}.d2s"), &bytes);
        }
    }
}

#[invariant_test]
fn direct_draft_conversions_match_full_source_factories_and_history() {
    for (id, code) in [(310, "drb"), (351, "7bw"), (408, "waf")] {
        let mut plain = spec(id, code, false);
        plain.kind = ManufactureKind::ManufactureNormal;
        let (index, base) = manufactured(plain);
        let (_, expected) = manufactured(spec(id, code, false));
        for draft in [false, true] {
            let mut s = session(&base, index, draft);
            apply(
                &mut s,
                UiIntent::ConvertItemToUnique {
                    item_index: index as i32,
                    unique_id: id,
                    allow_any_base: false,
                },
            );
            if draft {
                assert_eq!(s.to_save_bytes().unwrap(), base);
            }
            commit(&mut s, draft);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            apply(&mut s, UiIntent::Undo);
            assert_eq!(s.to_save_bytes().unwrap(), base);
            apply(&mut s, UiIntent::Redo);
            assert_eq!(s.to_save_bytes().unwrap(), expected);
            let mut reopened = EditorSession::from_bytes(&expected, "delete-inverse.d2s").unwrap();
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
}

#[invariant_test]
fn keyed_edits_change_only_one_bonus_and_preserve_real_redo() {
    for (id, code, keys) in [
        (
            351,
            "7bw",
            vec![(67, 4), (68, 4), (78, 2), (84, 2), (93, 1)],
        ),
        (408, "waf", vec![(401, 3)]),
    ] {
        let (index, base) = manufactured(spec(id, code, false));
        for (skill, old) in keys {
            let mut observed = None;
            for draft in [false, true] {
                let mut s = session(&base, index, draft);
                apply(&mut s, keyed(index, skill, 7));
                apply(&mut s, UiIntent::Undo);
                assert_eq!(view(&s, index, skill).value, old);
                let v = s.project();
                assert!(if draft {
                    v.active_item_draft.unwrap().can_redo
                } else {
                    v.can_redo
                });
                for (key, value) in [(skill, 0), (skill, 8), (62, 1), (-1, 1)] {
                    assert_eq!(
                        reject(&mut s, keyed(index, key, value)),
                        "single_skill_bonus_rejected"
                    );
                }
                apply(&mut s, UiIntent::Redo);
                commit(&mut s, draft);
                let changed = s.to_save_bytes().unwrap();
                only_field(&base, &changed, index, skill as u32, skill as u32, 7, true);
                if let Some(other) = &observed {
                    assert_eq!(other, &changed);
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
                apply(&mut s, keyed(index, skill, old));
                commit(&mut s, draft);
                assert_eq!(s.to_save_bytes().unwrap(), base);
                proof(&format!("single-keyed-{id}-{skill}-{draft}.d2s"), &changed);
            }
        }
    }
}

#[invariant_test]
fn generic_numeric_and_parameter_edits_preserve_source_and_wire_contracts() {
    let (index, base) = manufactured(spec(310, "drb", false));
    for draft in [false, true] {
        let mut s = session(&base, index, draft);
        let p = view(&s, index, 232);
        assert_eq!((p.affix_min_value, p.affix_max_value), (Some(1), Some(2)));
        assert!(p.affix_source.is_some() && p.affix_range_strict);
        reject(&mut s, numeric(index, -1));
        apply(&mut s, numeric(index, 1));
        reject(&mut s, numeric(index, 1));
        commit(&mut s, draft);
        let changed = s.to_save_bytes().unwrap();
        only_field(&base, &changed, index, 232, 232, 2, true);
        apply(&mut s, UiIntent::Undo);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        apply(&mut s, UiIntent::Redo);
        assert_eq!(s.to_save_bytes().unwrap(), changed);
        let mut s = session(&base, index, draft);
        free(&mut s, index, 232);
        apply(&mut s, numeric(index, 6));
        reject(&mut s, numeric(index, 1));
        commit(&mut s, draft);
        let changed = s.to_save_bytes().unwrap();
        only_field(&base, &changed, index, 232, 232, 7, true);
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        free(&mut s, index, 232);
        apply(&mut s, numeric(index, -6));
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        proof(&format!("single-free-{draft}.d2s"), &changed);
        let mut s = session(&base, index, draft);
        reject(&mut s, parameter(index, 512));
        apply(&mut s, parameter(index, 233));
        let p = view(&s, index, 233);
        assert_eq!((p.affix_min_value, p.affix_max_value), (None, None));
        assert!(p.affix_source.is_none());
        commit(&mut s, draft);
        let changed = s.to_save_bytes().unwrap();
        only_field(&base, &changed, index, 232, 233, 1, false);
        if draft {
            apply(
                &mut s,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
        }
        apply(&mut s, parameter(index, 232));
        let p = view(&s, index, 232);
        assert_eq!((p.affix_min_value, p.affix_max_value), (Some(1), Some(2)));
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), base);
        proof(&format!("single-param-{draft}.d2s"), &changed);
    }
}

#[invariant_test]
fn complete_slot_rolls_and_failed_requests_preserve_actual_history() {
    let mut recipe = spec(351, "7bw", false);
    let values = vec![(1, 2), (2, 25), (3, 5), (4, 4), (5, 3), (6, 1), (7, 3)];
    recipe.roll = ManufactureRollPolicy::RollUnique {
        values: values.clone(),
    };
    let (index, bytes) = manufactured(recipe.clone());
    let p = read(&bytes);
    assert_eq!(
        p[index]
            .properties
            .iter()
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>(),
        [
            (83, 2, 2),
            (105, 0, 25),
            (107, 67, 5),
            (107, 68, 4),
            (107, 78, 3),
            (107, 84, 3),
            (107, 93, 1),
            (511, 0, 0)
        ]
    );
    for (skill, value) in [(67, 5), (68, 4), (78, 3), (84, 3), (93, 1)] {
        wire(&bytes, index, skill, value);
    }
    collateral(&bytes);
    proof("single-mixed.d2s", &bytes);
    let mut s = EditorSession::from_bytes(CARRIER, "single-reject.d2s").unwrap();
    apply(&mut s, spawn(spec(351, "7bw", false)));
    let valid = s.to_save_bytes().unwrap();
    apply(&mut s, UiIntent::Undo);
    assert_eq!(s.to_save_bytes().unwrap(), CARRIER);
    assert!(s.project().can_redo);
    let mut outside = values.clone();
    outside[2].1 = 6;
    let mut duplicate = values.clone();
    duplicate.push((3, 5));
    let mut missing = values;
    missing.pop();
    for values in [outside, duplicate, missing] {
        let mut bad = recipe.clone();
        bad.roll = ManufactureRollPolicy::RollUnique { values };
        reject(&mut s, spawn(bad));
    }
    let mut wrong = recipe;
    wrong.code = "hax".into();
    reject(&mut s, spawn(wrong));
    apply(&mut s, UiIntent::Redo);
    assert_eq!(s.to_save_bytes().unwrap(), valid);
}

#[invariant_test]
fn fixed_seven_and_integer_sources_keep_existing_bonus_contracts() {
    let (index, base) = manufactured(spec(350, "dre", false));
    wire(&base, index, 221, 7);
    for draft in [false, true] {
        let mut s = session(&base, index, draft);
        let p = view(&s, index, 221);
        assert_eq!((p.affix_min_value, p.affix_max_value), (Some(7), Some(7)));
        reject(&mut s, numeric(index, -1));
        assert_eq!(
            reject(&mut s, keyed(index, 221, 8)),
            "single_skill_bonus_rejected"
        );
        apply(&mut s, keyed(index, 221, 7));
        commit(&mut s, draft);
        assert_eq!(s.to_save_bytes().unwrap(), base);
    }
    for max in [false, true] {
        let (index, bytes) = manufactured(spec(11, "ywn", max));
        for key in [66, 74, 76, 77] {
            wire(&bytes, index, key, if max { 3 } else { 1 });
        }
        collateral(&bytes);
    }
}
