use crate::domain::item::{
    Item, ItemBuilder, ItemEditorExt,
    stream::{ItemStreamDialect, PlayerItemStream},
};
use crate::item::HuffmanTree;
use crate::save::{self, Save};
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::json;
use std::ops::Range;
use std::sync::OnceLock;

struct Fixture {
    bytes: Vec<u8>,
    items: Vec<Item>,
}

fn fixture() -> &'static Fixture {
    static SOURCE: OnceLock<Fixture> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let _ = dotenvy::dotenv();
        let root=std::env::var_os("D2R_CORE_PATH").map(std::path::PathBuf::from).unwrap_or_else(||env!("CARGO_MANIFEST_DIR").into());
        let bytes=std::fs::read(root.join("tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s")).unwrap();
        let parsed=PlayerItemStream::read(&bytes,&HuffmanTree::new()).unwrap();
        assert_eq!(parsed.dialect,ItemStreamDialect::D2rV3);assert_eq!(parsed.items.len(),33);
        Fixture { bytes, items:parsed.items }
    })
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Quantity,
    Defense,
    Durability,
}

struct Case {
    name: &'static str,
    index: usize,
    span: (u64, u64),
    field: Range<usize>,
    kind: Kind,
    before: (u32, u32),
    after: (u32, u32),
}

fn apply(item: &mut Item, case: &Case, values: (u32, u32), commit: bool) {
    let mut editor = item.edit();
    match case.kind {
        Kind::Quantity => {
            editor.set_quantity(values.0);
        }
        Kind::Defense => {
            editor.set_defense(values.0);
        }
        Kind::Durability => {
            editor.set_durability(values.0, values.1);
        }
    }
    if commit {
        editor.commit();
    }
}

fn values(item: &Item, kind: Kind) -> (u32, u32) {
    match kind {
        Kind::Quantity => {
            assert_eq!(item.quantity, item.body.quantity);
            (item.quantity().unwrap(), 0)
        }
        Kind::Defense => {
            assert_eq!(item.defense, item.body.defense);
            (item.defense().unwrap(), 0)
        }
        Kind::Durability => {
            assert_eq!(item.current_durability, item.body.current_durability);
            assert_eq!(item.max_durability, item.body.max_durability);
            (
                item.current_durability().unwrap(),
                item.max_durability().unwrap(),
            )
        }
    }
}

fn span(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn read(bits: &[bool]) -> u32 {
    assert!(bits.len() <= 32);
    bits.iter()
        .enumerate()
        .fold(0, |value, (i, bit)| value | ((u32::from(*bit)) << i))
}

fn field_value(bits: &[bool], case: &Case, expected: (u32, u32)) {
    let field = &bits[case.field.clone()];
    match case.kind {
        Kind::Quantity => {
            assert_eq!(
                field.len(),
                crate::data::generated::layout_policy::D2rV3ExtendedPayloadWidths::QUANTITY
                    as usize
            );
            assert_eq!(read(field), expected.0);
        }
        Kind::Defense => {
            assert_eq!(
                field.len(),
                crate::domain::stats::stat_save_bits(31).unwrap() as usize
            );
            let add = crate::domain::stats::stat_save_add(31).unwrap();
            assert_eq!(
                i64::from(read(field)) - i64::from(add),
                i64::from(expected.0)
            );
        }
        Kind::Durability => {
            let maximum = crate::domain::stats::stat_save_bits(73).unwrap() as usize;
            let current = crate::domain::stats::stat_save_bits(72).unwrap() as usize;
            assert_eq!(field.len(), maximum + current);
            assert_eq!(read(&field[..maximum]), expected.1);
            assert_eq!(read(&field[maximum..]), expected.0);
        }
    }
}

fn changed_only(a: &[bool], b: &[bool], allowed: Range<usize>) -> Result<Vec<usize>, &'static str> {
    if a.len() != b.len() || allowed.end > a.len() || allowed.start >= allowed.end {
        return Err("Length or window mismatch");
    }
    let changed: Vec<_> = a
        .iter()
        .zip(b)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    if changed.is_empty() {
        return Err("Requested edit is missing");
    }
    if changed.iter().any(|i| !allowed.contains(i)) {
        return Err("Collateral target bit changed");
    }
    Ok(changed)
}

fn integrity(bytes: &[u8]) {
    let parsed = Save::from_bytes(bytes).unwrap();
    assert_eq!(parsed.header.file_size as usize, bytes.len());
    assert_eq!(
        parsed.header.checksum,
        save::recalculate_checksum(bytes).unwrap()
    );
}

fn emit(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ORTHO_NUMERIC_PROOF_DIR") {
        use std::io::Write;
        let dir = std::path::PathBuf::from(dir);
        assert!(dir.is_absolute() && dir.is_dir());
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    }
}

fn exercise(case: Case) {
    let source = fixture();
    let h = HuffmanTree::new();
    let old = &source.items[case.index];
    assert_eq!((old.range.start, old.range.end), case.span);
    assert_eq!(values(old, case.kind), case.before);
    let a = span(&source.bytes, old);
    field_value(&a, &case, case.before);
    for commit in [false, true] {
        let mut same = old.clone();
        apply(&mut same, &case, case.before, commit);
        assert_eq!(
            same.to_bits_d2r_v3(&h).unwrap(),
            a,
            "same-input replay semantics"
        );
    }
    let mut items = source.items.clone();
    apply(&mut items[case.index], &case, case.after, false);
    assert_eq!(values(&items[case.index], case.kind), case.after);
    let uncommitted = items[case.index].to_bits_d2r_v3(&h).unwrap();
    items[case.index].edit().commit();
    assert_eq!(items[case.index].to_bits_d2r_v3(&h).unwrap(), uncommitted);
    let forward = save::rebuild_item_section(&source.bytes, &items, &h, false).unwrap();
    integrity(&forward);
    let parsed = PlayerItemStream::read(&forward, &h).unwrap();
    assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(parsed.items.len(), 33);
    let target = &parsed.items[case.index];
    assert_eq!(values(target, case.kind), case.after);
    let b = span(&forward, target);
    field_value(&b, &case, case.after);
    let differences = changed_only(&a, &b, case.field.clone()).unwrap();
    for (index, (a, b)) in source.items.iter().zip(&parsed.items).enumerate() {
        if index != case.index {
            assert_eq!(
                span(&source.bytes, a),
                span(&forward, b),
                "collateral {index}"
            );
        }
    }
    assert_eq!(old.socketed_items.len(), target.socketed_items.len());
    for (a, b) in old.socketed_items.iter().zip(&target.socketed_items) {
        assert_eq!(span(&source.bytes, a), span(&forward, b));
    }
    let original_map = save::map_core_sections(&source.bytes).unwrap();
    let forward_map = save::map_core_sections(&forward).unwrap();
    assert_eq!(
        &source.bytes[original_map.jm_positions[1]..],
        &forward[forward_map.jm_positions[1]..]
    );
    let mut repeated = target.clone();
    for _ in 0..2 {
        apply(&mut repeated, &case, case.after, true);
        assert_eq!(repeated.to_bits_d2r_v3(&h).unwrap(), b);
    }
    let mut restored = parsed.items.clone();
    apply(&mut restored[case.index], &case, case.before, true);
    let inverse = save::rebuild_item_section(&forward, &restored, &h, false).unwrap();
    integrity(&inverse);
    assert_eq!(inverse, source.bytes, "full-save API inverse");
    let parsed_inverse = PlayerItemStream::read(&inverse, &h).unwrap();
    assert_eq!(parsed_inverse.items.len(), 33);
    assert_eq!(
        values(&parsed_inverse.items[case.index], case.kind),
        case.before
    );
    emit(&format!("{}-forward.d2s", case.name), &forward);
    emit(&format!("{}-inverse.d2s", case.name), &inverse);
    emit(&format!("{}-proof.json",case.name),&serde_json::to_vec_pretty(&json!({
        "name":case.name,"index":case.index,"target_bits":a.len(),"children":old.socketed_items.len(),"roots":33,
        "field_range":[case.field.start,case.field.end],"before":case.before,"after":case.after,"differences":differences,
        "collateral_exact":32,"field_value_from_raw_verified":true,"same_input_exact":true,"commit_exact":true,
        "repeat_exact":true,"inverse_full_save_exact":true,"game_confirmation":"unobserved"
    })).unwrap());
}

#[invariant_test]
fn key_quantity_full_save_inverse() {
    exercise(Case {
        name: "key-quantity",
        index: 2,
        span: (7576, 7720),
        field: 124..133,
        kind: Kind::Quantity,
        before: (4, 0),
        after: (5, 0),
    });
}
#[invariant_test]
fn tome_quantity_full_save_inverse() {
    exercise(Case {
        name: "tome-quantity",
        index: 18,
        span: (9536, 9688),
        field: 127..136,
        kind: Kind::Quantity,
        before: (20, 0),
        after: (19, 0),
    });
}
#[invariant_test]
fn equipped_rare_defense_full_save_inverse() {
    exercise(Case {
        name: "rare-defense",
        index: 10,
        span: (8296, 8592),
        field: 185..196,
        kind: Kind::Defense,
        before: (6, 0),
        after: (7, 0),
    });
}
#[invariant_test]
fn empty_socket_defense_full_save_inverse() {
    exercise(Case {
        name: "socket-defense",
        index: 11,
        span: (8592, 8760),
        field: 119..130,
        kind: Kind::Defense,
        before: (5, 0),
        after: (6, 0),
    });
}
#[invariant_test]
fn empty_socket_current_and_max_durability_full_save_inverse() {
    exercise(Case {
        name: "socket-durability",
        index: 11,
        span: (8592, 8760),
        field: 130..147,
        kind: Kind::Durability,
        before: (11, 12),
        after: (10, 13),
    });
}
#[invariant_test]
fn filled_claw_current_and_max_durability_full_save_inverse() {
    exercise(Case {
        name: "claw-durability",
        index: 31,
        span: (11488, 11760),
        field: 123..140,
        kind: Kind::Durability,
        before: (49, 48),
        after: (48, 49),
    });
}

#[settled_contract_test]
fn comparator_controls_are_fixture_free() {
    let a = [false; 6];
    let mut b = a;
    b[2] = true;
    assert_eq!(changed_only(&a, &b, 2..4), Ok(vec![2]));
    b[0] = true;
    assert!(changed_only(&a, &b, 2..4).is_err());
    assert!(changed_only(&a, &b[..5], 2..4).is_err());
    assert!(changed_only(&a, &a, 2..4).is_err());
    assert!(changed_only(&a, &a, 2..7).is_err());
    emit("comparator-controls.json",&serde_json::to_vec_pretty(&json!({"count":5,"fixture_dependencies":0,"controls":["allowed-change","outside-window","length-change","missed-edit","bad-window"]})).unwrap());
}

#[settled_contract_test]
fn numeric_setters_synchronize_fields_in_memory() {
    let mut armor = ItemBuilder::new().code("cap").build();
    armor.edit().set_defense(6).set_durability(10, 13).commit();
    assert_eq!(
        (armor.defense(), armor.defense, armor.body.defense),
        (Some(6), Some(6), Some(6))
    );
    assert_eq!(
        (
            armor.current_durability(),
            armor.current_durability,
            armor.body.current_durability
        ),
        (Some(10), Some(10), Some(10))
    );
    assert_eq!(
        (
            armor.max_durability(),
            armor.max_durability,
            armor.body.max_durability
        ),
        (Some(13), Some(13), Some(13))
    );
    let mut key = ItemBuilder::new().code("key").build();
    key.edit().set_quantity(5).commit();
    assert_eq!(
        (key.quantity(), key.quantity, key.body.quantity),
        (Some(5), Some(5), Some(5))
    );
    emit("setter-controls.json",&serde_json::to_vec_pretty(&json!({"count":4,"fixture_dependencies":0,"controls":["defense-mirrors","current-mirrors","maximum-mirrors","quantity-mirrors"],"serialized_game_witness":false})).unwrap());
}
