use std::fs;
use std::path::{Path, PathBuf};

use d2r_core::domain::contracts::{
    BatchItemContract, ItemBoundaryValidator, ItemTarget, ItemWireDto, NumericOp, SaveMutationDto,
    SaveMutationPipeline, SaveMutationValidator,
};
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    ContainerKind, EditorSession, RejectionCode, SessionEnvelope, ShopSpawnTarget, UiIntent,
};
use d2r_core::save::{map_core_sections, try_apply_batch_item_mutation};
use d2r_macros::invariant_test;

const AMAZON_SCROLLS: &str = "tests/fixtures/savegames/original/amazon_10_scrolls.d2s";

fn fixture_bytes(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("read fixture {}: {e}", path.display()))
}

fn read_v3_items(bytes: &[u8]) -> Vec<d2r_core::domain::item::Item> {
    let stream =
        PlayerItemStream::read(bytes, &HuffmanTree::new()).expect("parse V3 player item stream");
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty(), "{:?}", stream.diagnostics);
    stream.items
}

fn section_slices(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let map = map_core_sections(bytes).expect("map sections");
    let woo = map.woo_pos.expect("Woo!");
    let ws = map.ws_pos.expect("WS");
    let w4 = map.w4_pos.expect("w4");
    (bytes[woo..ws].to_vec(), bytes[ws..w4].to_vec())
}

fn assert_save_checksum(bytes: &[u8]) {
    assert_eq!(
        u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
        recalculate_checksum(bytes).expect("recalculate checksum")
    );
}

fn maybe_export_witness(filename: &str, bytes: &[u8]) {
    let Ok(dir) = std::env::var("D2R_CYCLE162_WITNESS_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create witness dir");
    }
    fs::write(&path, bytes).expect("write witness save");
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let env = session.apply_intent(intent);
    assert!(env.ok, "intent failed: {:?}", env.rejection);
    env
}

fn superior_spec(code: &str, subtype: i32, values: Vec<(u32, i32)>) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.to_string(),
        kind: ManufactureKind::ManufactureSuperior { subtype },
        roll: ManufactureRollPolicy::RollSuperior { values },
        item_level: Some(85),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    }
}

/// Builds a baseline save containing two manufactured Superior items with stat 75 (`dur%`):
/// 1. Superior Archon Plate (`utp`, subtype 7, `dur%=12`, base=60, effective_max=67)
/// 2. Superior Berserker Axe (`7wa`, subtype 6, `dur%=14`, base=26, effective_max=29)
fn build_superior_baseline_save() -> (Vec<u8>, usize, usize) {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let orig_count = read_v3_items(&orig_bytes).len();
    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    for (code, subtype, values) in [
        ("utp", 7, vec![(1, 13), (2, 12)]),
        ("7wa", 6, vec![(1, 11), (2, 14)]),
    ] {
        let env = apply(
            &mut session,
            UiIntent::ManufactureItem {
                spec: superior_spec(code, subtype, values),
                target_container: ShopSpawnTarget::SpawnTempInventory,
            },
        );
        let idx = env.session.unwrap().items.last().unwrap().index;
        apply(
            &mut session,
            UiIntent::QuickMoveItem {
                item_index: idx,
                target_container: ContainerKind::Stash,
            },
        );
    }

    let bytes = session.to_save_bytes().expect("export baseline");
    assert_save_checksum(&bytes);
    let items = read_v3_items(&bytes);
    assert_eq!(items.len(), orig_count + 2);

    let utp_idx = orig_count;
    let axe_idx = orig_count + 1;
    assert_eq!(items[utp_idx].code.trim(), "utp");
    assert_eq!(items[utp_idx].max_durability, Some(60));
    assert_eq!(items[utp_idx].current_durability, Some(67));
    assert_eq!(items[axe_idx].code.trim(), "7wa");
    assert_eq!(items[axe_idx].max_durability, Some(26));
    assert_eq!(items[axe_idx].current_durability, Some(29));
    maybe_export_witness("01_superior_baseline.d2s", &bytes);

    (bytes, utp_idx, axe_idx)
}

#[invariant_test]
fn mutate_item_base_preserves_and_validates_effective_durability_direct_and_draft() {
    let (baseline_bytes, utp_idx, axe_idx) = build_superior_baseline_save();
    let baseline_sections = section_slices(&baseline_bytes);

    let mut session =
        EditorSession::from_bytes(&baseline_bytes, "superior_baseline.d2s").expect("reload");

    // 1. Idempotent edit at effective max (67 > base 60) must succeed with 0-diff whole save.
    apply(
        &mut session,
        UiIntent::MutateItemBase {
            item_index: utp_idx as i32,
            defense: None,
            current_durability: Some(67),
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        },
    );
    let idempotent_cur = session.to_save_bytes().expect("export idempotent current");
    assert_eq!(
        idempotent_cur, baseline_bytes,
        "idempotent MutateItemBase at effective max 67 must be 0-diff"
    );

    // 2. Idempotent max_durability=60 with current_durability=None must preserve 67 (no clamp to 60).
    apply(
        &mut session,
        UiIntent::MutateItemBase {
            item_index: utp_idx as i32,
            defense: None,
            current_durability: None,
            max_durability: Some(60),
            quantity: None,
            is_ethereal: None,
        },
    );
    let idempotent_max = session.to_save_bytes().expect("export idempotent max");
    assert_eq!(
        idempotent_max, baseline_bytes,
        "MutateItemBase max_durability=60 with current=None must preserve effective current 67"
    );

    // 3. Damage utp to 40 -> reparse -> repair back to 67 -> 0-diff with baseline.
    apply(
        &mut session,
        UiIntent::MutateItemBase {
            item_index: utp_idx as i32,
            defense: None,
            current_durability: Some(40),
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        },
    );
    let damaged_bytes = session.to_save_bytes().expect("export damaged");
    assert_save_checksum(&damaged_bytes);
    assert_eq!(section_slices(&damaged_bytes), baseline_sections);
    let damaged_items = read_v3_items(&damaged_bytes);
    assert_eq!(damaged_items[utp_idx].current_durability, Some(40));
    assert_eq!(damaged_items[utp_idx].max_durability, Some(60));

    apply(
        &mut session,
        UiIntent::MutateItemBase {
            item_index: utp_idx as i32,
            defense: None,
            current_durability: Some(67),
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        },
    );
    let repaired_bytes = session.to_save_bytes().expect("export repaired");
    assert_eq!(
        repaired_bytes, baseline_bytes,
        "repairing damaged utp back to effective max 67 must restore 0-diff baseline"
    );
    maybe_export_witness("02_mutate_item_base_repaired.d2s", &repaired_bytes);

    // 4. Negative control on utp: 68 (1 above effective max 67) must be rejected without mutating bytes.
    let utp_oob = session.apply_intent(UiIntent::MutateItemBase {
        item_index: utp_idx as i32,
        defense: None,
        current_durability: Some(68),
        max_durability: None,
        quantity: None,
        is_ethereal: None,
    });
    assert!(!utp_oob.ok, "68 > effective max 67 must be rejected");
    let utp_rej = utp_oob.rejection.expect("rejection payload");
    assert_eq!(utp_rej.code, RejectionCode::RejectionStatOutOfRange);
    assert_eq!(utp_rej.raw_code, "durability_out_of_range");
    assert_eq!(session.to_save_bytes().unwrap(), baseline_bytes);

    // 5. Second witness (7wa: base=26, effective_max=29): 29 accepted, 30 rejected.
    apply(
        &mut session,
        UiIntent::MutateItemBase {
            item_index: axe_idx as i32,
            defense: None,
            current_durability: Some(29),
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        },
    );
    assert_eq!(session.to_save_bytes().unwrap(), baseline_bytes);

    let axe_oob = session.apply_intent(UiIntent::MutateItemBase {
        item_index: axe_idx as i32,
        defense: None,
        current_durability: Some(30),
        max_durability: None,
        quantity: None,
        is_ethereal: None,
    });
    assert!(!axe_oob.ok, "30 > effective max 29 must be rejected");
    assert_eq!(
        axe_oob.rejection.unwrap().raw_code,
        "durability_out_of_range"
    );

    // 6. Draft path + Undo/Redo symmetry at 63/60 vs 67/60.
    apply(
        &mut session,
        UiIntent::OpenItemForgeDraft {
            item_index: utp_idx as i32,
        },
    );
    apply(
        &mut session,
        UiIntent::MutateItemBase {
            item_index: utp_idx as i32,
            defense: None,
            current_durability: Some(63),
            max_durability: None,
            quantity: None,
            is_ethereal: None,
        },
    );
    apply(&mut session, UiIntent::ApplyItemForgeDraft);
    let draft_bytes = session.to_save_bytes().expect("export draft bytes");
    assert_save_checksum(&draft_bytes);
    let draft_items = read_v3_items(&draft_bytes);
    assert_eq!(draft_items[utp_idx].current_durability, Some(63));
    assert_eq!(draft_items[utp_idx].max_durability, Some(60));

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), baseline_bytes);

    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), draft_bytes);
}

#[invariant_test]
fn item_boundary_validator_and_repair_all_honor_effective_max_durability() {
    let h = HuffmanTree::new();
    let (baseline_bytes, utp_idx, axe_idx) = build_superior_baseline_save();
    let baseline_items = read_v3_items(&baseline_bytes);
    let utp = &baseline_items[utp_idx];

    // 1. ItemBoundaryValidator accepts effective max (67) and rejects 68.
    let valid_dto = ItemWireDto {
        target: ItemTarget {
            index: Some(utp_idx),
            ..Default::default()
        },
        durability: Some(NumericOp::Set(67)),
        ..Default::default()
    };
    ItemBoundaryValidator::validate(&valid_dto, Some(utp))
        .expect("validator must accept effective max 67 on Superior utp");

    let oob_dto = ItemWireDto {
        target: ItemTarget {
            index: Some(utp_idx),
            ..Default::default()
        },
        durability: Some(NumericOp::Set(68)),
        ..Default::default()
    };
    assert!(
        ItemBoundaryValidator::validate(&oob_dto, Some(utp)).is_err(),
        "validator must reject 68 > effective max 67"
    );

    // 2. Damage utp to 61 (> base 60, < effective_max 67) via SaveMutationPipeline,
    //    then repair_all: must restore 67/60 with 0-diff vs baseline!
    let damage_above_base_req = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget {
                index: Some(utp_idx),
                ..Default::default()
            },
            durability: Some(NumericOp::Set(61)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let damage_contract =
        SaveMutationValidator::validate(&damage_above_base_req, &baseline_bytes, &h)
            .expect("validate durability Set(61) on utp");
    let damaged_above_base = SaveMutationPipeline::execute(&baseline_bytes, &damage_contract, &h)
        .expect("execute durability Set(61)");
    assert_eq!(
        read_v3_items(&damaged_above_base)[utp_idx].current_durability,
        Some(61)
    );

    let repair_contract = BatchItemContract {
        repair_all: true,
        identify_all: false,
        socket_all: None,
    };
    let repaired_from_above_base =
        try_apply_batch_item_mutation(&damaged_above_base, &repair_contract, &h)
            .expect("repair_all from 61/60");
    assert_save_checksum(&repaired_from_above_base);
    assert_eq!(
        repaired_from_above_base, baseline_bytes,
        "repair_all must restore utp from 61/60 to 67/60 (0-diff with baseline)"
    );
    maybe_export_witness(
        "03_batch_repair_all_above_base.d2s",
        &repaired_from_above_base,
    );

    // 3. Damage utp to 40 (< base 60) and 7wa to 27 (> base 26, < effective_max 29), then repair_all.
    let multi_damage_req = SaveMutationDto {
        items: vec![
            ItemWireDto {
                target: ItemTarget {
                    index: Some(utp_idx),
                    ..Default::default()
                },
                durability: Some(NumericOp::Set(40)),
                ..Default::default()
            },
            ItemWireDto {
                target: ItemTarget {
                    index: Some(axe_idx),
                    ..Default::default()
                },
                durability: Some(NumericOp::Set(27)),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let multi_contract = SaveMutationValidator::validate(&multi_damage_req, &baseline_bytes, &h)
        .expect("validate multi damage");
    let multi_damaged = SaveMutationPipeline::execute(&baseline_bytes, &multi_contract, &h)
        .expect("execute multi damage");
    let multi_repaired = try_apply_batch_item_mutation(&multi_damaged, &repair_contract, &h)
        .expect("repair_all across utp and 7wa");
    assert_eq!(
        multi_repaired, baseline_bytes,
        "repair_all must restore both utp (40->67) and 7wa (27->29) to baseline 0-diff"
    );
}
