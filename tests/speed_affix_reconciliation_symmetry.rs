use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureAffixRoll, ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
    manufacture_v3_item,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_macros::invariant_test;
use std::io::Write;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));
#[derive(Clone, Copy, Debug)]
struct Case {
    code: &'static str,
    quality: u8,
    prefix: i32,
    suffix: i32,
    replacement: i32,
    recipe: i32,
    stat: u32,
    value: i32,
}
const CASES: &[Case] = &[
    Case {
        code: "lgl",
        quality: 0,
        prefix: 436,
        suffix: 675,
        replacement: 170,
        recipe: 0,
        stat: 93,
        value: 10,
    },
    Case {
        code: "lgl",
        quality: 1,
        prefix: 436,
        suffix: 170,
        replacement: 675,
        recipe: 0,
        stat: 93,
        value: 20,
    },
    Case {
        code: "mac",
        quality: 2,
        prefix: 238,
        suffix: 166,
        replacement: 167,
        recipe: 72,
        stat: 93,
        value: 10,
    },
    Case {
        code: "amu",
        quality: 2,
        prefix: 304,
        suffix: 174,
        replacement: 21,
        recipe: 88,
        stat: 105,
        value: 10,
    },
    Case {
        code: "lbt",
        quality: 0,
        prefix: 1,
        suffix: 394,
        replacement: 394,
        recipe: 0,
        stat: 96,
        value: 10,
    },
    Case {
        code: "cap",
        quality: 0,
        prefix: 1,
        suffix: 262,
        replacement: 262,
        recipe: 0,
        stat: 99,
        value: 10,
    },
    Case {
        code: "buc",
        quality: 0,
        prefix: 1,
        suffix: 172,
        replacement: 173,
        recipe: 0,
        stat: 102,
        value: 15,
    },
];

fn recipe(case: Case, suffix: Option<i32>, maximum: bool) -> ManufactureItemSpec {
    let kind = match case.quality {
        0 => ManufactureKind::ManufactureMagic {
            prefix_id: Some(case.prefix),
            suffix_id: suffix,
        },
        1 => ManufactureKind::ManufactureRare {
            prefix_ids: vec![case.prefix],
            suffix_ids: suffix.into_iter().collect(),
        },
        _ => ManufactureKind::ManufactureCrafted {
            recipe_id: case.recipe,
            prefix_ids: vec![case.prefix],
            suffix_ids: suffix.into_iter().collect(),
        },
    };
    ManufactureItemSpec {
        code: case.code.into(),
        kind,
        roll: if maximum {
            ManufactureRollPolicy::RollMaximum
        } else {
            ManufactureRollPolicy::RollMinimum
        },
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: vec![],
        automagic_row_id: None,
        graphics: None,
    }
}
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
    let mut session = EditorSession::from_bytes(CARRIER, "speed-carrier.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: recipe,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    (index, session.to_save_bytes().unwrap())
}
fn affix(index: usize, slot: i32, id: Option<i32>, effects: bool) -> UiIntent {
    UiIntent::SetItemAffixSlot {
        item_index: index as i32,
        slot_index: slot,
        affix_id: id,
        apply_effects: effects,
    }
}
fn missing(session: &EditorSession, index: usize, slot: usize) -> bool {
    session
        .project()
        .items
        .iter()
        .find(|item| item.index == index as i32)
        .unwrap()
        .affix_slots[slot]
        .missing_options
}
fn value(item: &Item, stat: u32) -> Option<i32> {
    let mut props = item
        .properties
        .iter()
        .filter(|property| (property.stat_id, property.param) == (stat, 0));
    let property = props.next()?;
    assert!(props.next().is_none());
    assert!(property.is_verified() && !property.is_opaque && property.opaque_bits.is_none());
    Some(property.value)
}
fn bits(bytes: &[u8], start: u64, end: u64) -> Vec<bool> {
    (start..end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}
fn wire(bytes: &[u8], index: usize, stat: u32, expected: i32) {
    let items = read(bytes);
    assert_eq!(value(&items[index], stat), Some(expected));
    let property = items[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat, 0))
        .unwrap();
    assert_eq!(property.raw_value, expected + 20);
    let word = (0..9)
        .map(|bit| stat & (1 << bit) != 0)
        .chain((0..7).map(|bit| (expected + 20) & (1 << bit) != 0))
        .collect::<Vec<_>>();
    assert_eq!(
        bits(bytes, property.range.end - 16, property.range.end),
        word
    );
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
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    result.rejection.unwrap().raw_code
}

#[invariant_test]
fn mapped_speed_forge_matches_factory_and_per_intent_history() {
    for &case in CASES {
        for maximum in [false, true] {
            let spec = recipe(case, Some(case.suffix), maximum);
            let model = manufacture_v3_item(&spec, 0xA113_0000).unwrap();
            assert!(model.bits.is_empty() && model.segments.is_empty());
            let (index, base) = manufactured(recipe(case, None, maximum));
            let (_, expected) = manufactured(spec);
            let (_, replacement) = manufactured(recipe(case, Some(case.replacement), maximum));
            let old = read(&base);
            let new = read(&expected);
            let sum = value(&old[index], case.stat).unwrap_or(0) + case.value;
            wire(&expected, index, case.stat, sum);
            collateral(&expected);
            assert_eq!(
                (
                    old[index].defense,
                    old[index].max_durability,
                    old[index].current_durability,
                    old[index].quantity
                ),
                (
                    new[index].defense,
                    new[index].max_durability,
                    new[index].current_durability,
                    new[index].quantity
                )
            );
            let peers = |item: &Item| {
                item.properties
                    .iter()
                    .filter(|p| p.stat_id != case.stat && !(case.stat == 102 && p.stat_id == 20))
                    .map(|p| (p.stat_id, p.param, p.value, p.raw_value))
                    .collect::<Vec<_>>()
            };
            assert_eq!(peers(&old[index]), peers(&new[index]));
            for draft in [false, true] {
                let mut session = EditorSession::from_bytes(&base, "speed-forge.d2s").unwrap();
                if draft {
                    apply(
                        &mut session,
                        UiIntent::OpenItemForgeDraft {
                            item_index: index as i32,
                        },
                    );
                }
                apply(&mut session, affix(index, 1, Some(case.suffix), true));
                if draft {
                    assert_eq!(session.to_save_bytes().unwrap(), base);
                    apply(&mut session, UiIntent::ApplyItemForgeDraft);
                }
                assert_eq!(
                    session.to_save_bytes().unwrap(),
                    expected,
                    "source_speed_symmetry/{case:?}/{maximum}/{draft}"
                );
                assert!(!missing(&session, index, 1));
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), base);
                apply(&mut session, UiIntent::Redo);
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, affix(index, 1, Some(case.suffix), true));
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, UiIntent::Undo);
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, UiIntent::Redo);
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, affix(index, 1, Some(case.replacement), true));
                assert_eq!(session.to_save_bytes().unwrap(), replacement);
                apply(&mut session, affix(index, 1, Some(case.suffix), true));
                assert_eq!(session.to_save_bytes().unwrap(), expected);
                apply(&mut session, affix(index, 1, None, true));
                assert_eq!(session.to_save_bytes().unwrap(), base);
            }
            let mut cancel = EditorSession::from_bytes(&base, "speed-cancel.d2s").unwrap();
            apply(
                &mut cancel,
                UiIntent::OpenItemForgeDraft {
                    item_index: index as i32,
                },
            );
            apply(&mut cancel, affix(index, 1, Some(case.suffix), true));
            apply(&mut cancel, UiIntent::DiscardItemForgeDraft);
            assert_eq!(cancel.to_save_bytes().unwrap(), base);
            let mut reopened = EditorSession::from_bytes(&expected, "speed-reopen.d2s").unwrap();
            apply(
                &mut reopened,
                UiIntent::DeleteItem {
                    item_index: index as i32,
                },
            );
            assert_eq!(reopened.to_save_bytes().unwrap(), CARRIER);
            proof(
                &format!("speed-{}-{}-{maximum}.d2s", case.quality, case.code),
                &expected,
            );
        }
    }
}

#[invariant_test]
fn recipe_rate_and_compound_missing_effects_restore_after_reopen() {
    let case = CASES[3];
    for maximum in [false, true] {
        let (index, base) = manufactured(recipe(case, None, maximum));
        let (_, expected) = manufactured(recipe(case, Some(case.suffix), maximum));
        let mut staged = EditorSession::from_bytes(&base, "staged-rate.d2s").unwrap();
        apply(&mut staged, affix(index, 1, Some(case.suffix), false));
        assert!(
            missing(&staged, index, 1),
            "recipe-only FCR must be visibly missing"
        );
        let bytes = staged.to_save_bytes().unwrap();
        let mut reopened = EditorSession::from_bytes(&bytes, "staged-rate-reopened.d2s").unwrap();
        for session in [&mut staged, &mut reopened] {
            assert!(missing(session, index, 1));
            apply(session, affix(index, 1, Some(case.suffix), true));
            assert_eq!(session.to_save_bytes().unwrap(), expected);
            assert!(!missing(session, index, 1));
        }
    }
    let case = CASES[6];
    let (index, expected) = manufactured(recipe(case, Some(case.suffix), true));
    let mut session = EditorSession::from_bytes(&expected, "partial-blocking.d2s").unwrap();
    apply(
        &mut session,
        UiIntent::RemoveItemProperty {
            item_index: index as i32,
            stat_id: 102,
        },
    );
    assert_eq!(
        value(&read(&session.to_save_bytes().unwrap())[index], 20),
        Some(10)
    );
    assert!(missing(&session, index, 1));
    apply(&mut session, affix(index, 1, Some(case.suffix), true));
    assert_eq!(session.to_save_bytes().unwrap(), expected);
}

fn rare_shared(suffixes: Vec<i32>) -> ManufactureItemSpec {
    let mut spec = recipe(CASES[1], None, true);
    spec.kind = ManufactureKind::ManufactureRare {
        prefix_ids: vec![436],
        suffix_ids: suffixes,
    };
    spec
}
#[invariant_test]
fn rate_peer_contributions_and_sparse_slot_inverse_match_factory() {
    let (index, original) = manufactured(rare_shared(vec![675, 15]));
    let (_, replaced) = manufactured(rare_shared(vec![170, 15]));
    let (_, packed_peer) = manufactured(rare_shared(vec![15]));
    let mut peer = EditorSession::from_bytes(&packed_peer, "sparse-peer.d2s").unwrap();
    apply(&mut peer, affix(index, 1, None, false));
    apply(&mut peer, affix(index, 3, Some(15), false));
    let peer = peer.to_save_bytes().unwrap();
    let mut session = EditorSession::from_bytes(&original, "speed-shared.d2s").unwrap();
    wire(&original, index, 93, 20);
    apply(&mut session, affix(index, 1, Some(170), true));
    assert_eq!(session.to_save_bytes().unwrap(), replaced);
    wire(&replaced, index, 93, 30);
    apply(&mut session, affix(index, 1, Some(675), true));
    assert_eq!(session.to_save_bytes().unwrap(), original);
    apply(&mut session, affix(index, 1, None, true));
    assert_eq!(session.to_save_bytes().unwrap(), peer);
    apply(&mut session, affix(index, 1, Some(675), false));
    assert!(missing(&session, index, 1));
    apply(&mut session, affix(index, 1, Some(675), true));
    assert_eq!(session.to_save_bytes().unwrap(), original);
    reject(&mut session, affix(index, 5, Some(170), true));
    proof("speed-shared-rare.d2s", &original);
}

fn ordinary_recipe(
    maximum: bool,
    with_prefix: bool,
    explicit_maximum: bool,
) -> ManufactureItemSpec {
    let mut spec = recipe(CASES[3], None, maximum);
    spec.code = "rin".into();
    spec.kind = ManufactureKind::ManufactureCrafted {
        recipe_id: 89,
        prefix_ids: if with_prefix { vec![52] } else { vec![] },
        suffix_ids: vec![310],
    };
    if explicit_maximum {
        spec.roll = ManufactureRollPolicy::RollAffixes {
            maximum,
            slots: vec![ManufactureAffixRoll {
                slot: 0,
                values: vec![(1, 5)],
            }],
        };
    }
    spec
}
#[invariant_test]
fn ordinary_recipe_missing_is_proven_and_overlap_stays_ambiguous() {
    let (index, base) = manufactured(ordinary_recipe(false, false, false));
    let (_, expected) = manufactured(ordinary_recipe(false, true, true));
    let mut session = EditorSession::from_bytes(&base, "ordinary-recipe.d2s").unwrap();
    apply(&mut session, affix(index, 0, Some(52), false));
    assert_eq!(
        value(&read(&session.to_save_bytes().unwrap())[index], 9),
        Some(10)
    );
    assert!(missing(&session, index, 0));
    apply(&mut session, affix(index, 0, Some(52), true));
    assert_eq!(session.to_save_bytes().unwrap(), expected);
    assert!(!missing(&session, index, 0));
    proof("speed-ordinary-recipe-control.d2s", &expected);
    let (_, base) = manufactured(ordinary_recipe(true, false, false));
    let mut ambiguous = EditorSession::from_bytes(&base, "overlap-recipe.d2s").unwrap();
    apply(&mut ambiguous, affix(index, 0, Some(52), false));
    assert!(!missing(&ambiguous, index, 0));
    apply(
        &mut ambiguous,
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: 27,
            delta: -1,
        },
    );
    let redo = ambiguous.to_save_bytes().unwrap();
    apply(&mut ambiguous, UiIntent::Undo);
    assert!(ambiguous.project().can_redo);
    assert_eq!(
        reject(&mut ambiguous, affix(index, 0, Some(52), true)),
        "affix_shared_stat_unresolved"
    );
    apply(&mut ambiguous, UiIntent::Redo);
    assert_eq!(ambiguous.to_save_bytes().unwrap(), redo);
}

#[invariant_test]
fn rate_foreign_recipe_and_context_rejections_preserve_redo() {
    let case = CASES[0];
    let (index, base) = manufactured(recipe(case, None, true));
    let mut foreign = EditorSession::from_bytes(&base, "foreign-rate.d2s").unwrap();
    apply(
        &mut foreign,
        UiIntent::AddItemProperty {
            item_index: index as i32,
            stat_id: 93,
            value: 10,
            param: 0,
        },
    );
    apply(&mut foreign, affix(index, 1, Some(case.suffix), false));
    let redo = foreign.to_save_bytes().unwrap();
    apply(&mut foreign, UiIntent::Undo);
    assert!(foreign.project().can_redo);
    assert_eq!(
        reject(&mut foreign, affix(index, 1, Some(case.suffix), true)),
        "affix_scalar_owner_unresolved"
    );
    apply(&mut foreign, UiIntent::Redo);
    assert_eq!(foreign.to_save_bytes().unwrap(), redo);
    let case = CASES[3];
    let (_, expected) = manufactured(recipe(case, Some(case.suffix), true));
    let mut unresolved = EditorSession::from_bytes(&expected, "unknown-rate-recipe.d2s").unwrap();
    apply(
        &mut unresolved,
        UiIntent::RemoveItemProperty {
            item_index: index as i32,
            stat_id: 27,
        },
    );
    apply(
        &mut unresolved,
        UiIntent::AddItemProperty {
            item_index: index as i32,
            stat_id: 27,
            value: 9,
            param: 0,
        },
    );
    let redo = unresolved.to_save_bytes().unwrap();
    apply(&mut unresolved, UiIntent::Undo);
    assert!(unresolved.project().can_redo);
    assert_eq!(
        reject(&mut unresolved, affix(index, 1, None, true)),
        "affix_recipe_owner_unresolved"
    );
    apply(&mut unresolved, UiIntent::Redo);
    assert_eq!(unresolved.to_save_bytes().unwrap(), redo);
    let case = CASES[0];
    let (_, expected) = manufactured(recipe(case, Some(case.suffix), true));
    for delta in [-1, 1] {
        let mut session = EditorSession::from_bytes(&expected, "fixed-rate-range.d2s").unwrap();
        reject(
            &mut session,
            UiIntent::MutateItemProperty {
                item_index: index as i32,
                stat_id: 93,
                delta,
            },
        );
    }
    let mut session = EditorSession::from_bytes(&expected, "invalid-rate-context.d2s").unwrap();
    reject(&mut session, affix(index, 1, Some(174), true));
    reject(&mut session, affix(index, 2, Some(675), true));
}
