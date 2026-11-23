use crate::data::generated::layout_policy::D2rV3ItemHeaderFlags as F;
use crate::domain::contracts::{
    BatchItemContract, ItemBoundaryValidator, ItemStatOpWireDto, ItemTarget, ItemWireDto,
    NumericOp, SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    ValidationErrorResponse,
};
use crate::domain::item::{Item, ItemEditorExt};
use crate::domain::stats::{ItemProperty, StatMaturityTier};
use crate::item::{HuffmanTree, ItemBitRange};
use crate::save::{
    Save, map_core_sections, recalculate_checksum, try_apply_batch_item_mutation,
};
use d2r_macros::{invariant_test, settled_contract_test};
use std::path::PathBuf;

const BLOOD_RAVEN: &str = "gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";
const FRESH_START: &str = "gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s";
const ROGUE_VERIFY: &str = "gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s";
const ARCTIC_MITTS: &str = "gameplay/items/NEC_ITEM_Set_ArcticMitts_tgl.d2s";
const LARZUK_TALKED: &str = "gameplay/normal/act5/TESTDRUID_Quest1_LarzukTalked.d2s";
const NIHLA_KILLED: &str = "gameplay/normal/act5/TESTDRUID_Quest4_NihlathakKilled.d2s";

fn fixture(rel: &str) -> Vec<u8> {
    let _ = dotenvy::dotenv();
    let root = std::env::var_os("D2R_CORE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::fs::read(root.join("tests/fixtures/savegames").join(rel)).unwrap()
}

fn maybe_emit(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ORTHO_CYCLE19_PROOF_DIR") {
        let dir = PathBuf::from(dir);
        if dir.is_dir() {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}

fn assert_save_integrity(bytes: &[u8]) {
    let parsed = Save::from_bytes(bytes).expect("save header must parse");
    assert_eq!(parsed.header.file_size as usize, bytes.len());
    assert_eq!(
        parsed.header.checksum,
        recalculate_checksum(bytes).expect("checksum must compute")
    );
}

fn item_span(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn run_pipeline_roundtrip(
    tag: &str,
    rel: &str,
    forward_dto: ItemWireDto,
    inverse_dto: Option<ItemWireDto>,
) {
    let h = HuffmanTree::new();
    let orig = fixture(rel);
    let orig_items = Item::read_player_items_d2r_v3(&orig, &h).expect("orig V3 must parse");

    let forward_req = SaveMutationDto {
        items: vec![forward_dto.clone()],
        ..Default::default()
    };
    let forward_contract = SaveMutationValidator::validate(&forward_req, &orig, &h)
        .expect("forward validation must succeed");
    let forward = SaveMutationPipeline::execute(&orig, &forward_contract, &h)
        .expect("forward execution must succeed");

    assert_save_integrity(&forward);
    maybe_emit(&format!("{tag}-forward.d2s"), &forward);

    let fwd_items = Item::read_player_items_d2r_v3(&forward, &h)
        .expect("mutated save must parse via V3 counted list");
    assert_eq!(fwd_items.len(), orig_items.len());

    let target_idx = forward_dto.target.index.unwrap_or(0);
    for (i, (a, b)) in orig_items.iter().zip(&fwd_items).enumerate() {
        if i != target_idx {
            assert_eq!(
                item_span(&orig, a),
                item_span(&forward, b),
                "{tag}: collateral item {i} changed"
            );
        }
    }

    let orig_map = map_core_sections(&orig).unwrap();
    let fwd_map = map_core_sections(&forward).unwrap();
    assert_eq!(
        orig[orig_map.jm_positions[1]..],
        forward[fwd_map.jm_positions[1]..],
        "{tag}: post-player-item tail changed"
    );

    // Repeat identical forward mutation idempotently.
    let repeat_contract = SaveMutationValidator::validate(&forward_req, &forward, &h)
        .expect("repeat validation must succeed");
    let repeated = SaveMutationPipeline::execute(&forward, &repeat_contract, &h)
        .expect("repeat execution must succeed");
    assert_eq!(repeated, forward, "{tag}: repeat execution must be idempotent");

    if let Some(inv_dto) = inverse_dto {
        let inv_req = SaveMutationDto {
            items: vec![inv_dto],
            ..Default::default()
        };
        let inv_contract = SaveMutationValidator::validate(&inv_req, &forward, &h)
            .expect("inverse validation must succeed");
        let inverse = SaveMutationPipeline::execute(&forward, &inv_contract, &h)
            .expect("inverse execution must succeed");
        assert_save_integrity(&inverse);
        assert_eq!(inverse, orig, "{tag}: full-save inverse must match original");
    }
}

#[invariant_test]
fn save_mutation_pipeline_v3_single_item_symmetry_and_inverse() {
    let h = HuffmanTree::new();

    // 1. Arctic Mitts (Set armor): defense + stat edit roundtrip and full-save inverse.
    let arctic = fixture(ARCTIC_MITTS);
    let arctic_items = Item::read_player_items_d2r_v3(&arctic, &h).unwrap();
    let arctic_stat = arctic_items[0]
        .properties
        .iter()
        .find(|p| p.stat_id != 511)
        .expect("arctic mitts must have at least one public property")
        .clone();
    run_pipeline_roundtrip(
        "arctic-set-stat",
        ARCTIC_MITTS,
        ItemWireDto {
            target: ItemTarget::by_index(0),
            stats: vec![ItemStatOpWireDto::new(
                arctic_stat.stat_id,
                NumericOp::Set(arctic_stat.value + 5),
            )],
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(0),
            stats: vec![ItemStatOpWireDto::new(
                arctic_stat.stat_id,
                NumericOp::Set(arctic_stat.value),
            )],
            ..Default::default()
        }),
    );

    // 2. BloodRaven cap10 (Rare armor): defense + non-Normal empty-socket 0 -> 1 -> 0.
    run_pipeline_roundtrip(
        "cap10-defense",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(10),
            defense: Some(NumericOp::Set(7)),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(10),
            defense: Some(NumericOp::Set(6)),
            ..Default::default()
        }),
    );
    run_pipeline_roundtrip(
        "cap10-rare-sockets",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(10),
            sockets: Some(1),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(10),
            sockets: Some(0),
            ..Default::default()
        }),
    );

    // 3. BloodRaven cap11 (Normal empty-socket armor): durability, ethereal, and sockets 2 -> 0 -> 2.
    run_pipeline_roundtrip(
        "cap11-durability",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(11),
            durability: Some(NumericOp::Set(10)),
            max_durability: Some(NumericOp::Set(13)),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(11),
            durability: Some(NumericOp::Set(11)),
            max_durability: Some(NumericOp::Set(12)),
            ..Default::default()
        }),
    );
    run_pipeline_roundtrip(
        "cap11-ethereal",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(11),
            is_ethereal: Some(true),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(11),
            is_ethereal: Some(false),
            ..Default::default()
        }),
    );
    run_pipeline_roundtrip(
        "cap11-sockets",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(11),
            sockets: Some(0),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(11),
            sockets: Some(2),
            ..Default::default()
        }),
    );

    // 4. BloodRaven key2: stack quantity.
    run_pipeline_roundtrip(
        "key2-quantity",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(2),
            quantity: Some(NumericOp::Set(5)),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(2),
            quantity: Some(NumericOp::Set(4)),
            ..Default::default()
        }),
    );

    // 5. BloodRaven claw31 (filled socketed weapon): existing stat edit + enhanced_damage paired (17, 18).
    let br_bytes = fixture(BLOOD_RAVEN);
    let br_items = Item::read_player_items_d2r_v3(&br_bytes, &h).unwrap();
    let claw_stat = br_items[31]
        .properties
        .iter()
        .find(|p| p.stat_id != 511)
        .expect("claw31 must have property")
        .clone();
    run_pipeline_roundtrip(
        "claw31-stat",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(31),
            stats: vec![ItemStatOpWireDto::new(
                claw_stat.stat_id,
                NumericOp::Set(claw_stat.value + 1),
            )],
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(31),
            stats: vec![ItemStatOpWireDto::new(
                claw_stat.stat_id,
                NumericOp::Set(claw_stat.value),
            )],
            ..Default::default()
        }),
    );
    run_pipeline_roundtrip(
        "claw31-enhanced-damage",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(31),
            enhanced_damage: Some(NumericOp::Set(50)),
            ..Default::default()
        },
        None,
    );

    // 6. BloodRaven ring14: add_property forward.
    run_pipeline_roundtrip(
        "ring14-add-property",
        BLOOD_RAVEN,
        ItemWireDto {
            target: ItemTarget::by_index(14),
            stats: vec![ItemStatOpWireDto::new(0, NumericOp::Set(5))],
            ..Default::default()
        },
        None,
    );

    // 7. Arctic Mitts (stored, mode=0): Set identification roundtrip (true -> false -> true).
    run_pipeline_roundtrip(
        "arctic-identify",
        ARCTIC_MITTS,
        ItemWireDto {
            target: ItemTarget::by_index(0),
            is_identified: Some(false),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(0),
            is_identified: Some(true),
            ..Default::default()
        }),
    );

    // 8. Rogue_Stats_Verify root 6 (equipped cap with socketed jewel): defense roundtrip preserving child jewel.
    let rogue = fixture(ROGUE_VERIFY);
    let rogue_items = Item::read_player_items_d2r_v3(&rogue, &h).unwrap();
    let cap6_def = rogue_items[6].defense.expect("rogue root 6 cap has defense");
    run_pipeline_roundtrip(
        "rogue-cap6-jewel-defense",
        ROGUE_VERIFY,
        ItemWireDto {
            target: ItemTarget::by_index(6),
            defense: Some(NumericOp::Set(cap6_def + 1)),
            ..Default::default()
        },
        Some(ItemWireDto {
            target: ItemTarget::by_index(6),
            defense: Some(NumericOp::Set(cap6_def)),
            ..Default::default()
        }),
    );
}

#[invariant_test]
fn try_apply_batch_item_mutation_v3_repair_identify_and_socket_all() {
    let h = HuffmanTree::new();
    let br = fixture(BLOOD_RAVEN);
    for (name, contract) in [
        (
            "batch-repair",
            BatchItemContract {
                repair_all: true,
                identify_all: false,
                socket_all: None,
            },
        ),
        (
            "batch-identify",
            BatchItemContract {
                repair_all: false,
                identify_all: true,
                socket_all: None,
            },
        ),
    ] {
        let out = try_apply_batch_item_mutation(&br, &contract, &h).expect(name);
        assert_save_integrity(&out);
        let parsed = Item::read_player_items_d2r_v3(&out, &h).expect("V3 readback");
        assert_eq!(parsed.len(), 33);
        maybe_emit(&format!("{name}.d2s"), &out);
    }

    let larzuk = fixture(LARZUK_TALKED);
    let socket_contract = BatchItemContract {
        repair_all: false,
        identify_all: false,
        socket_all: Some(2),
    };
    let socketed = try_apply_batch_item_mutation(&larzuk, &socket_contract, &h)
        .expect("socket_all on LarzukTalked must succeed");
    assert_save_integrity(&socketed);
    let parsed_larzuk = Item::read_player_items_d2r_v3(&socketed, &h).expect("V3 readback");
    assert_eq!(parsed_larzuk.len(), 45);
    assert!(parsed_larzuk.iter().any(|it| it.sockets.unwrap_or(0) > 0));
    maybe_emit("batch-socket-larzuk.d2s", &socketed);
}

#[settled_contract_test]
fn item_editor_v3_socket_ethereal_and_compact_contracts() {
    let h = HuffmanTree::new();
    let br = fixture(BLOOD_RAVEN);
    let items = Item::read_player_items_d2r_v3(&br, &h).unwrap();

    // 1. set_sockets(0) clears sockets to None and clears SOCKETED flag.
    let mut cap11 = items[11].clone();
    cap11.edit().set_sockets(0).commit();
    assert_eq!(cap11.sockets, None);
    assert!(!cap11.header.is_socketed);
    assert_eq!(cap11.header.flags & F::SOCKETED, 0);
    assert!(cap11.to_bits_d2r_v3(&h).is_ok());

    // 2. Non-Normal empty-socket armor routes via StoredArmor cleanly.
    let mut cap10 = items[10].clone();
    cap10.edit().set_sockets(1).commit();
    assert_eq!(cap10.sockets, Some(1));
    assert!(cap10.header.is_socketed);
    assert!(cap10.to_bits_d2r_v3(&h).is_ok());

    // 3. remove_socketed_items clears filled_sockets and V3 alignment_padding; set_sockets(0) clamps >= filled.
    let mut claw31 = items[31].clone();
    claw31.edit().set_sockets(0).commit();
    assert_eq!(claw31.sockets, Some(1), "must not shrink below 1 filled child");
    assert!(claw31.to_bits_d2r_v3(&h).is_ok());

    let removed = claw31.edit().remove_socketed_items();
    assert_eq!(removed.len(), 1);
    assert_eq!(
        claw31
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .alignment_padding,
        None
    );
    assert_eq!(
        claw31.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets,
        0
    );
    claw31.edit().set_sockets(0).commit();
    assert_eq!(claw31.sockets, None);
    assert!(claw31.to_bits_d2r_v3(&h).is_ok());

    // 4. ensure_extended clears COMPACT (1<<21) on non-alpha V3 items and 1<<5 on Alpha items.
    let fresh = fixture(FRESH_START);
    let fresh_items = Item::read_player_items_d2r_v3(&fresh, &h).unwrap();
    let mut compact_v3 = fresh_items
        .iter()
        .find(|it| it.header.is_compact)
        .unwrap()
        .clone();
    assert_ne!(compact_v3.header.flags & F::COMPACT, 0);
    compact_v3.edit().set_ethereal(true).commit();
    assert_eq!(compact_v3.header.flags & F::COMPACT, 0);
    assert!(!compact_v3.header.is_compact);

    // 5. set_ethereal follows V3 (1<<22) and Alpha version policy (v1 -> 1<<22, v5 -> 1<<24).
    let mut alpha_v1 = Item::empty_for_tests();
    alpha_v1.header.save_is_alpha = true;
    alpha_v1.header.version = 1;
    alpha_v1.edit().set_ethereal(true).commit();
    assert_ne!(alpha_v1.header.flags & (1 << 22), 0);
    assert_eq!(alpha_v1.header.flags & (1 << 24), 0);

    let mut alpha_v5 = Item::empty_for_tests();
    alpha_v5.header.save_is_alpha = true;
    alpha_v5.header.version = 5;
    alpha_v5.edit().set_ethereal(true).commit();
    assert_ne!(alpha_v5.header.flags & (1 << 24), 0);
}

#[settled_contract_test]
fn item_boundary_validator_v3_applicability_and_stat_contracts() {
    let h = HuffmanTree::new();
    let br = fixture(BLOOD_RAVEN);
    let br_items = Item::read_player_items_d2r_v3(&br, &h).unwrap();

    // 1. Durability on ring14 rejected at validator.
    let ring_dur = ItemWireDto {
        target: ItemTarget::by_index(14),
        durability: Some(NumericOp::Set(10)),
        ..Default::default()
    };
    let err = ValidationErrorResponse::from(
        ItemBoundaryValidator::validate(&ring_dur, Some(&br_items[14])).unwrap_err(),
    );
    assert!(err.errors.contains_key("item.durability"));

    // 2. Defense on weapon31 rejected at validator.
    let weap_def = ItemWireDto {
        target: ItemTarget::by_index(31),
        defense: Some(NumericOp::Set(50)),
        ..Default::default()
    };
    let err = ValidationErrorResponse::from(
        ItemBoundaryValidator::validate(&weap_def, Some(&br_items[31])).unwrap_err(),
    );
    assert!(err.errors.contains_key("item.defense"));

    // 3. Sockets < filled_sockets on claw31 rejected at validator.
    let claw_sock = ItemWireDto {
        target: ItemTarget::by_index(31),
        sockets: Some(0),
        ..Default::default()
    };
    let err = ValidationErrorResponse::from(
        ItemBoundaryValidator::validate(&claw_sock, Some(&br_items[31])).unwrap_err(),
    );
    assert!(err.errors.contains_key("item.sockets"));

    // 4. Compact item rejects ethereal, sockets, and stats.
    let fresh = fixture(FRESH_START);
    let fresh_items = Item::read_player_items_d2r_v3(&fresh, &h).unwrap();
    let compact = fresh_items.iter().find(|it| it.header.is_compact).unwrap();
    let compact_dto = ItemWireDto {
        is_ethereal: Some(true),
        sockets: Some(1),
        stats: vec![ItemStatOpWireDto::new(0, NumericOp::Set(5))],
        ..Default::default()
    };
    let err = ValidationErrorResponse::from(
        ItemBoundaryValidator::validate(&compact_dto, Some(compact)).unwrap_err(),
    );
    assert!(err.errors.contains_key("item.is_ethereal"));
    assert!(err.errors.contains_key("item.sockets"));
    assert!(err.errors.contains_key("item.stats"));

    // 5. Unidentified V3 item rejects property edits (Cycle 12 rule).
    let nihla = fixture(NIHLA_KILLED);
    let nihla_items = Item::read_player_items_d2r_v3(&nihla, &h).unwrap();
    let unid_v3 = nihla_items
        .iter()
        .find(|it| !it.header.is_identified && it.body.d2r_v3_auxiliary.is_some())
        .expect("Nihlathak save has unidentified V3 item");
    let unid_dto = ItemWireDto {
        stats: vec![ItemStatOpWireDto::new(0, NumericOp::Set(5))],
        ..Default::default()
    };
    let err = ValidationErrorResponse::from(
        ItemBoundaryValidator::validate(&unid_dto, Some(unid_v3)).unwrap_err(),
    );
    assert_eq!(err.errors["item.stats"][0].code, "unidentified_item");

    // 6. get_current_stat reads logical value (not save_add-offset raw_value).
    let mut ring = br_items[14].clone();
    let mut fire_prop = ItemProperty::new(
        39,
        "fireresist".to_string(),
        0,
        70, // simulated raw_value with save_add=50
        20, // logical value
        ItemBitRange::default(),
    );
    fire_prop.maturity = StatMaturityTier::Verified;
    ring.properties.insert(0, fire_prop.clone());
    ring.stats.properties.insert(0, fire_prop);
    let add_dto = ItemWireDto {
        stats: vec![ItemStatOpWireDto::new(39, NumericOp::Add(5))],
        ..Default::default()
    };
    let contract = ItemBoundaryValidator::validate(&add_dto, Some(&ring)).unwrap();
    assert_eq!(contract.stats, vec![(39, 25)]);

    // 7. enhanced_damage emits paired (17, val) and (18, val).
    let ed_dto = ItemWireDto {
        enhanced_damage: Some(NumericOp::Set(75)),
        ..Default::default()
    };
    let ed_contract = ItemBoundaryValidator::validate(&ed_dto, Some(&br_items[31])).unwrap();
    assert_eq!(ed_contract.stats, vec![(17, 75), (18, 75)]);
}
