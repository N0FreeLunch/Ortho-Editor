use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    manufacture_v3_item, ManufactureAffixRoll, ManufactureItemSpec, ManufactureKind,
    ManufactureRollPolicy,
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
            "ortho-crafted-symmetry-{}-{nonce}",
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
    let Ok(dir) = std::env::var("D2R_CRAFTED_SYMMETRY_PROOF_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create proof dir");
    }
    fs::write(&path, bytes).expect("write proof save");
}

#[allow(clippy::too_many_arguments)]
fn crafted_spec(
    code: &str,
    recipe_id: i32,
    prefix_ids: Vec<i32>,
    suffix_ids: Vec<i32>,
    item_level: i32,
    fixed: Vec<(u32, i32)>,
    maximum: bool,
    slots: Vec<(u32, Vec<(u32, i32)>)>,
) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.to_string(),
        kind: ManufactureKind::ManufactureCrafted {
            recipe_id,
            prefix_ids,
            suffix_ids,
        },
        roll: ManufactureRollPolicy::RollCrafted {
            fixed,
            maximum,
            slots: slots
                .into_iter()
                .map(|(slot, values)| ManufactureAffixRoll { slot, values })
                .collect(),
        },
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
fn crafted_explicit_roll_reproduces_blood_safety_and_caster_whole_save() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let orig_sections = section_slices(&orig_bytes);
    let orig_items = read_v3_items(&orig_bytes);

    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    struct Case {
        code: &'static str,
        recipe_id: i32,
        prefixes: Vec<i32>,
        suffixes: Vec<i32>,
        ilvl: i32,
        fixed: Vec<(u32, i32)>,
        maximum: bool,
        slots: Vec<(u32, Vec<(u32, i32)>)>,
        expected_affixes: [Option<u16>; 6],
        expected_defense: Option<u32>,
        expected_stats: Vec<(u32, i32)>,
    }

    let cases = [
        // Blood Ring (recipe 80): lifesteal 2, hp 15, str 4 + Rugged 214 (14 stam) + of Strength 378 (2 str) => str 6.
        Case {
            code: "rin",
            recipe_id: 80,
            prefixes: vec![214],
            suffixes: vec![378],
            ilvl: 20,
            fixed: vec![(1, 2), (2, 15), (3, 4)],
            maximum: false,
            slots: vec![(0, vec![(1, 14)]), (1, vec![(1, 2)])],
            expected_affixes: [Some(214), Some(378), None, None, None, None],
            expected_defense: None,
            expected_stats: vec![(0, 6), (7, 15), (11, 14), (60, 2)],
        },
        // Safety Boots (recipe 92): red-dmg 3, red-mag 2, res-fire 8, ac% 22 + Sturdy 143 (17 ac%) + of Self-Repair 402 => ac% 39, defense 17.
        Case {
            code: "hbt",
            recipe_id: 92,
            prefixes: vec![143],
            suffixes: vec![402],
            ilvl: 20,
            fixed: vec![(1, 3), (2, 2), (3, 8), (4, 22)],
            maximum: false,
            slots: vec![(0, vec![(1, 17)])],
            expected_affixes: [Some(143), Some(402), None, None, None, None],
            expected_defense: Some(17),
            expected_stats: vec![(16, 39), (34, 3), (35, 2), (39, 8), (252, 3)],
        },
        // Caster Boots (recipe 83): regen-mana 7, mana 16, mana% 4 + Sturdy 143 (17 ac%) + of Self-Repair 402.
        Case {
            code: "lbt",
            recipe_id: 83,
            prefixes: vec![143],
            suffixes: vec![402],
            ilvl: 20,
            fixed: vec![(1, 7), (2, 16), (3, 4)],
            maximum: false,
            slots: vec![(0, vec![(1, 17)])],
            expected_affixes: [Some(143), Some(402), None, None, None, None],
            expected_defense: Some(4),
            expected_stats: vec![(9, 16), (16, 17), (27, 7), (77, 4), (252, 3)],
        },
    ];

    for case in &cases {
        let env = apply(
            &mut session,
            UiIntent::ManufactureItem {
                spec: crafted_spec(
                    case.code,
                    case.recipe_id,
                    case.prefixes.clone(),
                    case.suffixes.clone(),
                    case.ilvl,
                    case.fixed.clone(),
                    case.maximum,
                    case.slots.clone(),
                ),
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

    let exported = session.to_save_bytes().expect("export crafted save");
    assert_eq!(
        u32::from_le_bytes(exported[12..16].try_into().unwrap()),
        recalculate_checksum(&exported).unwrap()
    );
    assert_eq!(section_slices(&exported), orig_sections);
    maybe_export_proof("01_crafted_explicit_rolls.d2s", &exported);

    let reloaded_items = read_v3_items(&exported);
    assert_eq!(reloaded_items.len(), orig_items.len() + cases.len());
    for case in &cases {
        let found = reloaded_items
            .iter()
            .find(|item| {
                item.code.trim() == case.code
                    && item.quality == Some(ItemQuality::Crafted)
                    && item.rare_affixes == case.expected_affixes
            })
            .unwrap_or_else(|| panic!("missing exported Crafted item {}", case.code));
        assert_eq!(found.defense, case.expected_defense);
        for &(stat_id, expected_val) in &case.expected_stats {
            let prop = found
                .properties
                .iter()
                .find(|p| p.stat_id == stat_id)
                .unwrap_or_else(|| {
                    panic!(
                        "missing stat {stat_id} on Crafted {} ({:?})",
                        case.code, found.properties
                    )
                });
            assert_eq!(prop.value, expected_val, "stat {stat_id} on {}", case.code);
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
fn crafted_explicit_roll_rejections_preserve_redo_and_cli_matches_session() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    // Stage an Undo/Redo history before issuing invalid RollCrafted intents.
    let blood_ring = crafted_spec(
        "rin",
        80,
        vec![214],
        vec![378],
        20,
        vec![(1, 2), (2, 15), (3, 4)],
        false,
        vec![(0, vec![(1, 14)]), (1, vec![(1, 2)])],
    );
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: blood_ring.clone(),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let after_one_bytes = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    assert!(session.project().can_redo);
    assert_eq!(session.to_save_bytes().unwrap(), orig_bytes);

    let roll_crafted = |fixed: Vec<(u32, i32)>, slots: Vec<(u32, Vec<(u32, i32)>)>| {
        ManufactureRollPolicy::RollCrafted {
            fixed,
            maximum: false,
            slots: slots
                .into_iter()
                .map(|(slot, values)| ManufactureAffixRoll { slot, values })
                .collect(),
        }
    };

    let invalid_cases = [
        (
            ManufactureItemSpec {
                code: "cap".to_string(),
                kind: ManufactureKind::ManufactureNormal,
                roll: roll_crafted(vec![(1, 1)], vec![]),
                item_level: Some(20),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            "crafted_roll_quality",
        ),
        (
            ManufactureItemSpec {
                code: "rin".to_string(),
                kind: ManufactureKind::ManufactureRare {
                    prefix_ids: vec![214],
                    suffix_ids: vec![378],
                },
                roll: roll_crafted(vec![(1, 2), (2, 15), (3, 4)], vec![]),
                item_level: Some(20),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            "crafted_roll_quality",
        ),
        (
            crafted_spec(
                "rin",
                80,
                vec![214],
                vec![378],
                20,
                vec![(1, 2), (2, 15), (3, 4)],
                false,
                vec![(2, vec![(1, 14)])],
            ),
            "invalid_affix_roll_slots",
        ),
        (
            crafted_spec(
                "rin",
                80,
                vec![214],
                vec![378],
                20,
                vec![(1, 2), (2, 15), (3, 4)],
                false,
                vec![(0, vec![(1, 14)]), (0, vec![(1, 15)])],
            ),
            "invalid_affix_roll_slots",
        ),
        (
            crafted_spec(
                "rin",
                80,
                vec![214],
                vec![378],
                20,
                vec![(1, 4), (2, 15), (3, 4)],
                false,
                vec![(0, vec![(1, 14)]), (1, vec![(1, 2)])],
            ),
            "roll_out_of_range",
        ),
        (
            crafted_spec(
                "rin",
                80,
                vec![214],
                vec![378],
                20,
                vec![(1, 2), (2, 15)],
                false,
                vec![(0, vec![(1, 14)]), (1, vec![(1, 2)])],
            ),
            "invalid_roll_slots",
        ),
        (
            crafted_spec(
                "rin",
                80,
                vec![],
                vec![],
                20,
                vec![(1, 2), (2, 15), (3, 4)],
                false,
                vec![],
            ),
            "crafted_affix_count",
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
    assert_eq!(session.to_save_bytes().unwrap(), after_one_bytes);

    // CLI parity: Blood Ring
    let scratch = Scratch::new();
    let input = fixture_path(AMAZON_SCROLLS);
    let cli_ring_out = scratch.0.join("cli-blood-ring.d2s");
    let ring_json = serde_json::json!({
        "code": "rin",
        "kind": { "ManufactureCrafted": { "recipe_id": 80, "prefix_ids": [214], "suffix_ids": [378] } },
        "roll": {
            "RollCrafted": {
                "fixed": [[1, 2], [2, 15], [3, 4]],
                "maximum": false,
                "slots": [{ "slot": 0, "values": [[1, 14]] }, { "slot": 1, "values": [[1, 2]] }]
            }
        },
        "item_level": 20
    });
    let mut ring_cmd = cli(&input, &cli_ring_out);
    ring_cmd.args(["--manufacture-item", &ring_json.to_string()]);
    let _ = cli_response(ring_cmd, true);
    let cli_ring_bytes = fs::read(&cli_ring_out).unwrap();
    assert_eq!(cli_ring_bytes, after_one_bytes);
    maybe_export_proof("02_crafted_cli_blood_ring.d2s", &cli_ring_bytes);

    // CLI parity: Safety Boots
    let mut safety_session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");
    apply(
        &mut safety_session,
        UiIntent::ManufactureItem {
            spec: crafted_spec(
                "hbt",
                92,
                vec![143],
                vec![402],
                20,
                vec![(1, 3), (2, 2), (3, 8), (4, 22)],
                false,
                vec![(0, vec![(1, 17)])],
            ),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let safety_session_bytes = safety_session.to_save_bytes().unwrap();
    let cli_safety_out = scratch.0.join("cli-safety-boots.d2s");
    let safety_json = serde_json::json!({
        "code": "hbt",
        "kind": { "ManufactureCrafted": { "recipe_id": 92, "prefix_ids": [143], "suffix_ids": [402] } },
        "roll": {
            "RollCrafted": {
                "fixed": [[1, 3], [2, 2], [3, 8], [4, 22]],
                "maximum": false,
                "slots": [{ "slot": 0, "values": [[1, 17]] }]
            }
        },
        "item_level": 20
    });
    let mut safety_cmd = cli(&input, &cli_safety_out);
    safety_cmd.args(["--manufacture-item", &safety_json.to_string()]);
    let _ = cli_response(safety_cmd, true);
    let cli_safety_bytes = fs::read(&cli_safety_out).unwrap();
    assert_eq!(cli_safety_bytes, safety_session_bytes);
    maybe_export_proof("03_crafted_cli_safety_boots.d2s", &cli_safety_bytes);
}

#[settled_contract_test]
fn crafted_explicit_roll_matches_domain_builder_bits_zero_diff() {
    let huffman = HuffmanTree::new();
    let seed = 0x5152_5354;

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
            .identity(seed, 20)
            .placement(0, 0, 0, 0, 0)
            .quality(ItemQuality::Normal)
            .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                save_version: 105,
                stored_in: Some(1),
                alignment_padding: None,
                ..Default::default()
            })
    };

    // 1. Blood Ring (rin)
    let ring_spec = crafted_spec(
        "rin",
        80,
        vec![214],
        vec![378],
        20,
        vec![(1, 2), (2, 15), (3, 4)],
        false,
        vec![(0, vec![(1, 14)]), (1, vec![(1, 2)])],
    );
    let ring_public = manufacture_v3_item(&ring_spec, seed).unwrap();
    let ring_domain = build_plain("rin")
        .generated_crafted_template(
            80,
            &AffixRoll::Values(vec![(1, 2), (2, 15), (3, 4)]),
            [168, 61],
            [
                Some(AffixChoice::new(214, AffixRoll::Values(vec![(1, 14)]))),
                Some(AffixChoice::new(378, AffixRoll::Values(vec![(1, 2)]))),
                None,
                None,
                None,
                None,
            ],
        )
        .unwrap()
        .build();
    assert_eq!(
        ring_public.to_bits_d2r_v3(&huffman).unwrap(),
        ring_domain.to_bits_d2r_v3(&huffman).unwrap()
    );

    // 2. Safety Boots (hbt)
    let safety_spec = crafted_spec(
        "hbt",
        92,
        vec![143],
        vec![402],
        20,
        vec![(1, 3), (2, 2), (3, 8), (4, 22)],
        false,
        vec![(0, vec![(1, 17)])],
    );
    let safety_public = manufacture_v3_item(&safety_spec, seed).unwrap();
    let safety_domain = build_plain("hbt")
        .generated_base_physical(None, None)
        .unwrap()
        .generated_crafted_template(
            92,
            &AffixRoll::Values(vec![(1, 3), (2, 2), (3, 8), (4, 22)]),
            [168, 61],
            [
                Some(AffixChoice::new(143, AffixRoll::Values(vec![(1, 17)]))),
                Some(AffixChoice::new(402, AffixRoll::Minimum)),
                None,
                None,
                None,
                None,
            ],
        )
        .unwrap()
        .build();
    assert_eq!(
        safety_public.to_bits_d2r_v3(&huffman).unwrap(),
        safety_domain.to_bits_d2r_v3(&huffman).unwrap()
    );

    // 3. Caster Boots (lbt)
    let caster_spec = crafted_spec(
        "lbt",
        83,
        vec![143],
        vec![402],
        20,
        vec![(1, 7), (2, 16), (3, 4)],
        false,
        vec![(0, vec![(1, 17)])],
    );
    let caster_public = manufacture_v3_item(&caster_spec, seed).unwrap();
    let caster_domain = build_plain("lbt")
        .generated_base_physical(None, None)
        .unwrap()
        .generated_crafted_template(
            83,
            &AffixRoll::Values(vec![(1, 7), (2, 16), (3, 4)]),
            [168, 61],
            [
                Some(AffixChoice::new(143, AffixRoll::Values(vec![(1, 17)]))),
                Some(AffixChoice::new(402, AffixRoll::Minimum)),
                None,
                None,
                None,
                None,
            ],
        )
        .unwrap()
        .build();
    assert_eq!(
        caster_public.to_bits_d2r_v3(&huffman).unwrap(),
        caster_domain.to_bits_d2r_v3(&huffman).unwrap()
    );
}
