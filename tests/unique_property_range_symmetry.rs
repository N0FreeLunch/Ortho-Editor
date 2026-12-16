use d2r_core::data::unique_construction::UNIQUE_CREATION_TEMPLATES;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{HuffmanTree, Item};
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    EditorSession, ItemPropertyEdit, ItemPropertyView, ShopSpawnTarget, UiIntent,
};
use d2r_macros::invariant_test;

const CARRIER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/savegames/retail/amazon_initial.d2s"
));

fn read(bytes: &[u8]) -> Vec<Item> {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty());
    let header = d2r_core::save::Save::from_bytes(bytes).unwrap().header;
    assert_eq!(header.file_size as usize, bytes.len());
    assert_eq!(
        header.checksum,
        d2r_core::save::recalculate_checksum(bytes).unwrap()
    );
    stream.items
}
fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}
fn recipe(id: u32, maximum: bool) -> ManufactureItemSpec {
    let source = UNIQUE_CREATION_TEMPLATES
        .iter()
        .find(|t| t.id == id)
        .unwrap();
    ManufactureItemSpec {
        code: source.code.into(),
        kind: ManufactureKind::ManufactureUnique {
            unique_id: id as i32,
        },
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
fn spawn(session: &mut EditorSession, spec: ManufactureItemSpec) {
    apply(
        session,
        UiIntent::ManufactureItem {
            spec,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
}
fn base(id: u32, maximum: bool) -> (Vec<u8>, usize) {
    let mut session = EditorSession::from_bytes(CARRIER, "range-base").unwrap();
    let index = read(CARRIER).len();
    spawn(&mut session, recipe(id, maximum));
    let mut cap = recipe(id, maximum);
    cap.code = "cap".into();
    cap.kind = ManufactureKind::ManufactureNormal;
    spawn(&mut session, cap);
    (session.to_save_bytes().unwrap(), index)
}
fn open(bytes: &[u8], index: usize, draft: bool) -> EditorSession {
    let mut session = EditorSession::from_bytes(bytes, "range-edit").unwrap();
    if draft {
        apply(
            &mut session,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
    }
    session
}
fn row(session: &EditorSession, index: usize, stat: u32, param: u32) -> ItemPropertyView {
    let p = session.project();
    let card = p
        .active_item_draft
        .as_ref()
        .map(|d| &d.card)
        .unwrap_or(&p.items[index]);
    card.detailed_properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat as i32, param as i32))
        .unwrap()
        .clone()
}
fn edit(index: usize, stat: u32, param: u32, delta: i32) -> UiIntent {
    UiIntent::EditItemProperty {
        item_index: index as i32,
        stat_id: stat as i32,
        param: param as i32,
        edit: ItemPropertyEdit::AdjustPropertyValue { delta },
    }
}
fn param_bits(stat: u32) -> u64 {
    d2r_core::data::stat_costs::STAT_COSTS
        .iter()
        .find(|s| s.id == stat)
        .unwrap()
        .save_param_bits as u64
}
fn adjust(index: usize, stat: u32, param: u32, delta: i32) -> UiIntent {
    if param_bits(stat) == 0 {
        UiIntent::MutateItemProperty {
            item_index: index as i32,
            stat_id: stat as i32,
            delta,
        }
    } else {
        edit(index, stat, param, delta)
    }
}
fn reject_with_redo(session: &mut EditorSession, intent: UiIntent) {
    let before = session.project();
    assert!(
        before
            .active_item_draft
            .as_ref()
            .map_or(before.can_redo, |d| d.can_redo)
    );
    let bytes = session.to_save_bytes().unwrap();
    let result = session.apply_intent(intent);
    assert!(!result.ok);
    assert_eq!(
        result.rejection.unwrap().raw_code,
        "affix_stat_value_out_of_range"
    );
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    assert_eq!(format!("{:?}", before), format!("{:?}", session.project()));
}
fn bit(bytes: &[u8], offset: u64) -> bool {
    bytes[offset as usize / 8] & (1 << (offset % 8)) != 0
}
fn verify(
    before: &[u8],
    after: &[u8],
    index: usize,
    stat: u32,
    old_param: u32,
    new_param: u32,
    charge: bool,
    parameter: bool,
) {
    let a = read(before);
    let b = read(after);
    assert_eq!(before.len(), after.len());
    assert_eq!(a.len(), b.len());
    let old = a[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat, old_param))
        .unwrap();
    let new = b[index]
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (stat, new_param))
        .unwrap();
    assert_eq!(old.range, new.range);
    let allowed = if parameter {
        old.range.start + 9..old.range.start + 9 + param_bits(stat)
    } else if charge {
        old.range.end - 16..old.range.end - 8
    } else {
        old.range.end - u64::from(d2r_core::domain::stats::stat_save_bits(stat).unwrap())
            ..old.range.end
    };
    for p in 0..before.len() as u64 * 8 {
        if !(64..128).contains(&p) && !allowed.contains(&p) {
            assert_eq!(bit(before, p), bit(after, p), "collateral bit {p}");
        }
    }
    assert_eq!(
        b[index].to_bits_d2r_v3(&HuffmanTree::new()).unwrap(),
        (b[index].range.start..b[index].range.end)
            .map(|p| bit(after, p))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        EditorSession::from_bytes(after, "reopen")
            .unwrap()
            .to_save_bytes()
            .unwrap(),
        after
    );
}
fn finish(session: &mut EditorSession, draft: bool) -> Vec<u8> {
    if draft {
        apply(session, UiIntent::ApplyItemForgeDraft);
    }
    session.to_save_bytes().unwrap()
}
fn save(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("UNIQUE_RANGE_PROOF_DIR") {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(std::path::PathBuf::from(dir).join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

#[invariant_test]
fn unique_catalog_detailed_ranges_follow_factory_keys() {
    let mut cells = 0;
    let mut definitions = 0;
    let mut rows = 0;
    for source in UNIQUE_CREATION_TEMPLATES.iter().filter(|s| s.spawnable) {
        definitions += 1;
        for maximum in [false, true] {
            let (bytes, index) = base(source.id, maximum);
            let session = open(&bytes, index, false);
            let p = session.project();
            let card = &p.items[index];
            for effect in &card.unique_effects {
                let detail = row(&session, index, effect.stat_id as u32, effect.param as u32);
                let (low, high) = if effect.stat_id == 204 {
                    let capacity = (effect.max_value >> 8) & 255;
                    assert_eq!((effect.min_value >> 8) & 255, capacity);
                    (capacity << 8, (capacity << 8) | capacity)
                } else {
                    (effect.min_value, effect.max_value)
                };
                assert_eq!(
                    (detail.affix_min_value, detail.affix_max_value),
                    (
                        Some(low.max(detail.min_value)),
                        Some(high.min(detail.max_value))
                    ),
                    "unique {} key {}:{}",
                    source.id,
                    effect.stat_id,
                    effect.param
                );
                assert!(
                    detail.affix_range_strict
                        && detail
                            .affix_source
                            .as_ref()
                            .unwrap()
                            .starts_with(&format!("Unique #{} ", source.id))
                );
                assert!((low..=high).contains(&detail.value));
                rows += 1;
            }
            cells += 1;
        }
    }
    assert_eq!((definitions, cells), (393, 786));
    if let Some(path) = std::env::var_os("UNIQUE_RANGE_CATALOG_RESULT") {
        std::fs::write(path,serde_json::to_vec_pretty(&serde_json::json!({"definitions":definitions,"cells":cells,"property_rows":rows,"status":"exact_source_ranges","axis":"canonical detailed projection; not native/game proof"})).unwrap()).unwrap();
    }
}

#[invariant_test]
fn charged_state_edits_preserve_capacity_bits_and_history() {
    let mut cases = 0;
    for id in [319, 400] {
        for maximum in [false, true] {
            let (bytes, index) = base(id, maximum);
            for property in read(&bytes)[index]
                .properties
                .iter()
                .filter(|p| p.stat_id == 204)
            {
                let capacity = (property.value >> 8) & 255;
                assert_eq!(property.value & 255, capacity);
                for draft in [false, true] {
                    let mut session = open(&bytes, index, draft);
                    assert_eq!(
                        (
                            row(&session, index, 204, property.param).affix_min_value,
                            row(&session, index, 204, property.param).affix_max_value
                        ),
                        (Some(capacity << 8), Some((capacity << 8) | capacity))
                    );
                    apply(&mut session, edit(index, 204, property.param, -1));
                    assert_eq!(
                        row(&session, index, 204, property.param).charge_current,
                        Some(capacity - 1)
                    );
                    apply(&mut session, UiIntent::Undo);
                    reject_with_redo(&mut session, edit(index, 204, property.param, 1));
                    apply(&mut session, UiIntent::Redo);
                    assert_eq!(
                        row(&session, index, 204, property.param).value,
                        property.value - 1
                    );
                    apply(
                        &mut session,
                        edit(index, 204, property.param, -(capacity - 1)),
                    );
                    assert_eq!(
                        row(&session, index, 204, property.param).charge_current,
                        Some(0)
                    );
                    apply(
                        &mut session,
                        UiIntent::RestoreUniqueEffect {
                            item_index: index as i32,
                            stat_id: None,
                            param: None,
                        },
                    );
                    assert_eq!(
                        row(&session, index, 204, property.param).charge_current,
                        Some(0)
                    );
                    let after = finish(&mut session, draft);
                    verify(
                        &bytes,
                        &after,
                        index,
                        204,
                        property.param,
                        property.param,
                        true,
                        false,
                    );
                    assert_eq!(
                        read(&after)[index]
                            .properties
                            .iter()
                            .find(|p| (p.stat_id, p.param) == (204, property.param))
                            .unwrap()
                            .value,
                        capacity << 8
                    );
                    save(
                        &format!("charges-{id}-{maximum}-{}-{draft}.d2s", property.param),
                        &after,
                    );
                    apply(&mut session, UiIntent::Undo);
                    if draft {
                        assert_eq!(session.to_save_bytes().unwrap(), bytes);
                    } else {
                        // A byte-preserving bulk restore still owns a history entry.
                        assert_eq!(session.to_save_bytes().unwrap(), after);
                        apply(&mut session, UiIntent::Undo);
                        assert_eq!(
                            row(&session, index, 204, property.param).charge_current,
                            Some(capacity - 1)
                        );
                        apply(&mut session, UiIntent::Redo);
                    }
                    apply(&mut session, UiIntent::Redo);
                    assert_eq!(session.to_save_bytes().unwrap(), after);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 16);
}

#[invariant_test]
fn ordinary_and_variable_trigger_ranges_guard_free_edits() {
    let mut cases = 0;
    for maximum in [false, true] {
        let (bytes, index) = base(136, maximum);
        for stat in [73, 198] {
            let prop = read(&bytes)[index]
                .properties
                .iter()
                .find(|p| p.stat_id == stat)
                .unwrap()
                .clone();
            for draft in [false, true] {
                let mut session = open(&bytes, index, draft);
                assert_eq!(
                    (
                        row(&session, index, stat, prop.param).affix_min_value,
                        row(&session, index, stat, prop.param).affix_max_value
                    ),
                    (Some(prop.value), Some(prop.value))
                );
                apply(
                    &mut session,
                    UiIntent::SetAffixRangeStrict {
                        item_index: index as i32,
                        stat_id: stat as i32,
                        param: prop.param as i32,
                        strict: false,
                    },
                );
                apply(&mut session, adjust(index, stat, prop.param, 1));
                apply(&mut session, UiIntent::Undo);
                apply(
                    &mut session,
                    UiIntent::SetAffixRangeStrict {
                        item_index: index as i32,
                        stat_id: stat as i32,
                        param: prop.param as i32,
                        strict: true,
                    },
                );
                reject_with_redo(&mut session, adjust(index, stat, prop.param, 1));
                apply(&mut session, UiIntent::Redo);
                assert_eq!(row(&session, index, stat, prop.param).value, prop.value + 1);
                let after = finish(&mut session, draft);
                verify(
                    &bytes, &after, index, stat, prop.param, prop.param, false, false,
                );
                save(&format!("range-{maximum}-{stat}-{draft}.d2s"), &after);
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 8);
}

#[invariant_test]
fn foreign_charged_key_withholds_template_attribution() {
    let (bytes, index) = base(400, false);
    let prop = read(&bytes)[index]
        .properties
        .iter()
        .find(|p| p.stat_id == 204)
        .unwrap()
        .clone();
    let foreign = prop.param + 64;
    for draft in [false, true] {
        let mut session = open(&bytes, index, draft);
        apply(
            &mut session,
            UiIntent::EditItemProperty {
                item_index: index as i32,
                stat_id: 204,
                param: prop.param as i32,
                edit: ItemPropertyEdit::ChangePropertyParam {
                    new_param: foreign as i32,
                },
            },
        );
        let detail = row(&session, index, 204, foreign);
        assert_eq!(
            (
                detail.affix_source,
                detail.affix_min_value,
                detail.affix_max_value,
                detail.affix_range_strict
            ),
            (None, None, None, false)
        );
        apply(&mut session, UiIntent::Undo);
        assert!(row(&session, index, 204, prop.param).affix_source.is_some());
        apply(&mut session, UiIntent::Redo);
        let after = finish(&mut session, draft);
        verify(&bytes, &after, index, 204, prop.param, foreign, false, true);
        save(&format!("foreign-{draft}.d2s"), &after);
        apply(&mut session, UiIntent::Undo);
        assert_eq!(session.to_save_bytes().unwrap(), bytes);
        apply(&mut session, UiIntent::Redo);
        assert_eq!(session.to_save_bytes().unwrap(), after);
    }
}
