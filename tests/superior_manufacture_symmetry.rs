use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use d2r_core::domain::item::builder::{AffixRoll, SuperiorPhysicalRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    manufacture_v3_item, ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{
    ContainerKind, EditorSession, SessionEnvelope, ShopSpawnTarget, UiIntent,
};
use d2r_core::save::map_core_sections;
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::Value;

const AMAZON_SCROLLS: &str = "tests/fixtures/savegames/original/amazon_10_scrolls.d2s";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ortho-superior-symmetry-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn fixture_bytes(rel: &str) -> Vec<u8> {
    let path = fixture_path(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("read fixture {}: {e}", path.display()))
}

fn cli(input: &Path, output: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ortho"));
    command.arg(input).arg("--out").arg(output).arg("--json");
    command
}

fn cli_response(mut command: Command, expect_ok: bool) -> Value {
    let result = command.output().unwrap();
    assert_eq!(
        result.status.success(),
        expect_ok,
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let env = session.apply_intent(intent);
    assert!(env.ok, "intent failed: {:?}", env.rejection);
    env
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

fn maybe_export_proof(filename: &str, bytes: &[u8]) {
    let Ok(dir) = std::env::var("D2R_SUPERIOR_SYMMETRY_PROOF_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create proof dir");
    }
    fs::write(&path, bytes).expect("write proof save");
}

fn superior_spec(
    code: &str,
    subtype: i32,
    item_level: i32,
    values: Vec<(u32, i32)>,
) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.to_string(),
        kind: ManufactureKind::ManufactureSuperior { subtype },
        roll: ManufactureRollPolicy::RollSuperior { values },
        item_level: Some(item_level),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    }
}

#[invariant_test]
fn superior_explicit_roll_reproduces_armor_and_weapon_subtypes_whole_save() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let orig_sections = section_slices(&orig_bytes);
    let orig_items = read_v3_items(&orig_bytes);

    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    struct Case {
        code: &'static str,
        subtype: i32,
        ilvl: i32,
        values: Vec<(u32, i32)>,
        expected_defense: Option<u32>,
        expected_base_max_durability: u32,
        expected_current_durability: u32,
        expected_stats: Vec<(u32, i32)>,
    }

    let cases = [
        // 1. Superior Archon Plate (utp, subtype 7: ac% 5..15 + dur% 10..15)
        // max_ac = 524 => enhanced defense = 525; base durability = 60, current = 60 * 112 / 100 = 67.
        Case {
            code: "utp",
            subtype: 7,
            ilvl: 85,
            values: vec![(1, 13), (2, 12)],
            expected_defense: Some(525),
            expected_base_max_durability: 60,
            expected_current_durability: 67,
            expected_stats: vec![(16, 13), (75, 12)],
        },
        // 2. Superior Berserker Axe (7wa, subtype 6: dmg% 5..15 + dur% 10..15)
        // base durability = 26, current = 26 * 114 / 100 = 29.
        Case {
            code: "7wa",
            subtype: 6,
            ilvl: 85,
            values: vec![(1, 11), (2, 14)],
            expected_defense: None,
            expected_base_max_durability: 26,
            expected_current_durability: 29,
            expected_stats: vec![(17, 11), (18, 11), (75, 14)],
        },
        // 3. Superior Berserker Axe (7wa, subtype 3: att 1..3 + dmg% 5..15)
        Case {
            code: "7wa",
            subtype: 3,
            ilvl: 85,
            values: vec![(1, 2), (2, 9)],
            expected_defense: None,
            expected_base_max_durability: 26,
            expected_current_durability: 26,
            expected_stats: vec![(19, 2), (17, 9), (18, 9)],
        },
    ];

    for case in &cases {
        let env = apply(
            &mut session,
            UiIntent::ManufactureItem {
                spec: superior_spec(case.code, case.subtype, case.ilvl, case.values.clone()),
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

    let exported = session.to_save_bytes().expect("export superior save");
    assert_eq!(
        u32::from_le_bytes(exported[12..16].try_into().unwrap()),
        recalculate_checksum(&exported).unwrap()
    );
    assert_eq!(section_slices(&exported), orig_sections);
    maybe_export_proof("01_superior_explicit_rolls.d2s", &exported);

    let reloaded_items = read_v3_items(&exported);
    assert_eq!(reloaded_items.len(), orig_items.len() + cases.len());
    for (offset, case) in cases.iter().enumerate() {
        let found = &reloaded_items[orig_items.len() + offset];
        assert_eq!(found.code.trim(), case.code);
        assert_eq!(found.quality, Some(ItemQuality::High));
        assert_eq!(found.defense, case.expected_defense);
        assert_eq!(
            found.max_durability,
            Some(case.expected_base_max_durability)
        );
        assert_eq!(
            found.current_durability,
            Some(case.expected_current_durability)
        );
        for &(stat_id, expected_val) in &case.expected_stats {
            let prop = found
                .properties
                .iter()
                .find(|p| p.stat_id == stat_id)
                .unwrap_or_else(|| {
                    panic!(
                        "missing stat {stat_id} on Superior {} subtype {} ({:?})",
                        case.code, case.subtype, found.properties
                    )
                });
            assert_eq!(prop.value, expected_val);
        }
    }

    let mut reopened = EditorSession::from_bytes(&exported, "reopened.d2s").expect("reload save");
    assert_eq!(
        reopened.project().items.len(),
        orig_items.len() + cases.len()
    );
    for i in (0..cases.len()).rev() {
        let del_idx = (orig_items.len() + i) as i32;
        apply(
            &mut reopened,
            UiIntent::DeleteItem {
                item_index: del_idx,
            },
        );
    }
    assert_eq!(reopened.to_save_bytes().unwrap(), orig_bytes);
}

#[invariant_test]
fn superior_explicit_roll_rejections_preserve_redo_and_cli_matches_session() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    // Stage an Undo/Redo history before issuing invalid RollSuperior intents.
    let utp_spec = superior_spec("utp", 7, 85, vec![(1, 13), (2, 12)]);
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: utp_spec,
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let after_armor_bytes = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    assert!(session.project().can_redo);
    assert_eq!(session.to_save_bytes().unwrap(), orig_bytes);

    let invalid_cases = [
        (
            ManufactureItemSpec {
                code: "utp".to_string(),
                kind: ManufactureKind::ManufactureNormal,
                roll: ManufactureRollPolicy::RollSuperior {
                    values: vec![(1, 13)],
                },
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            "superior_roll_quality",
        ),
        (
            ManufactureItemSpec {
                code: "rin".to_string(),
                kind: ManufactureKind::ManufactureRare {
                    prefix_ids: vec![214],
                    suffix_ids: vec![378],
                },
                roll: ManufactureRollPolicy::RollSuperior {
                    values: vec![(1, 13)],
                },
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            "superior_roll_quality",
        ),
        (
            superior_spec("utp", 7, 85, vec![(1, 16), (2, 12)]),
            "roll_out_of_range",
        ),
        (
            superior_spec("utp", 7, 85, vec![(1, 13), (2, 9)]),
            "roll_out_of_range",
        ),
        (
            superior_spec("utp", 7, 85, vec![(1, 13)]),
            "invalid_roll_slots",
        ),
        (
            superior_spec("utp", 2, 85, vec![(1, 13), (2, 12)]),
            "invalid_roll_slots",
        ),
    ];

    for (spec, expected_code) in invalid_cases {
        let rej = session.apply_intent(UiIntent::ManufactureItem {
            spec,
            target_container: ShopSpawnTarget::SpawnInventory,
        });
        assert!(!rej.ok, "expected failure code {expected_code}");
        assert_eq!(
            rej.rejection.as_ref().map(|r| r.raw_code.as_str()),
            Some(expected_code)
        );
        let retained = rej.session.unwrap();
        assert!(retained.can_redo, "failed intent must preserve redo stack");
        assert_eq!(session.to_save_bytes().unwrap(), orig_bytes);
    }

    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), after_armor_bytes);

    // CLI parity: Superior utp subtype 7
    let scratch = Scratch::new();
    let input = fixture_path(AMAZON_SCROLLS);
    let cli_armor_out = scratch.0.join("cli-superior-armor.d2s");
    let armor_json = serde_json::json!({
        "code": "utp",
        "kind": { "ManufactureSuperior": { "subtype": 7 } },
        "roll": { "RollSuperior": { "values": [[1, 13], [2, 12]] } },
        "item_level": 85
    });
    let mut armor_cmd = cli(&input, &cli_armor_out);
    armor_cmd.args(["--manufacture-item", &armor_json.to_string()]);
    let _ = cli_response(armor_cmd, true);
    let cli_armor_bytes = fs::read(&cli_armor_out).unwrap();
    assert_eq!(cli_armor_bytes, after_armor_bytes);
    maybe_export_proof("02_superior_cli_armor.d2s", &cli_armor_bytes);

    // CLI parity: Superior 7wa subtype 3
    let mut axe_session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");
    apply(
        &mut axe_session,
        UiIntent::ManufactureItem {
            spec: superior_spec("7wa", 3, 85, vec![(1, 2), (2, 9)]),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let axe_session_bytes = axe_session.to_save_bytes().unwrap();
    let cli_axe_out = scratch.0.join("cli-superior-weapon.d2s");
    let axe_json = serde_json::json!({
        "code": "7wa",
        "kind": { "ManufactureSuperior": { "subtype": 3 } },
        "roll": { "RollSuperior": { "values": [[1, 2], [2, 9]] } },
        "item_level": 85
    });
    let mut axe_cmd = cli(&input, &cli_axe_out);
    axe_cmd.args(["--manufacture-item", &axe_json.to_string()]);
    let _ = cli_response(axe_cmd, true);
    let cli_axe_bytes = fs::read(&cli_axe_out).unwrap();
    assert_eq!(cli_axe_bytes, axe_session_bytes);
    maybe_export_proof("03_superior_cli_weapon.d2s", &cli_axe_bytes);
}

#[settled_contract_test]
fn superior_explicit_roll_matches_domain_builder_bits_zero_diff() {
    let huffman = HuffmanTree::new();
    let seed = 0x6162_6364;

    let build_plain = |code: &str| {
        ItemBuilder::new()
            .header(ItemHeader {
                flags: 8_388_624,
                version: 101,
                is_identified: true,
                is_compact: false,
                save_is_alpha: false,
                ..Default::default()
            })
            .code(format!("{code:<4}"))
            .identity(seed, 85)
            .placement(0, 0, 0, 0, 0)
            .quality(ItemQuality::Normal)
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(1),
                alignment_padding: None,
                ..Default::default()
            })
    };

    for (code, subtype, values) in [
        ("utp", 7u8, vec![(1, 13), (2, 12)]),
        ("7wa", 6u8, vec![(1, 11), (2, 14)]),
        ("7wa", 3u8, vec![(1, 2), (2, 9)]),
    ] {
        let public = manufacture_v3_item(
            &superior_spec(code, i32::from(subtype), 85, values.clone()),
            seed,
        )
        .unwrap();
        let domain = build_plain(code)
            .generated_superior(
                subtype,
                &AffixRoll::Values(values),
                SuperiorPhysicalRoll::default(),
            )
            .unwrap()
            .build();
        assert_eq!(
            public.to_bits_d2r_v3(&huffman).unwrap(),
            domain.to_bits_d2r_v3(&huffman).unwrap(),
            "bit divergence for {code} subtype {subtype}"
        );
    }
}
