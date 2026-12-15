use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use d2r_core::data::affix_creation_policy::RUNEWORD_SAVED_ID_WITNESSES;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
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
        let path =
            std::env::temp_dir().join(format!("ortho-rw-symmetry-{}-{nonce}", std::process::id()));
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
    let Ok(dir) = std::env::var("D2R_RUNEWORD_SYMMETRY_PROOF_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create proof dir");
    }
    fs::write(&path, bytes).expect("write proof save");
}

fn rw_spec(
    code: &str,
    runeword_id: i32,
    item_level: i32,
    ethereal: bool,
    values: Vec<(u32, i32)>,
) -> ManufactureItemSpec {
    ManufactureItemSpec {
        code: code.to_string(),
        kind: ManufactureKind::ManufactureRuneword { runeword_id },
        roll: ManufactureRollPolicy::RollRuneword { values },
        item_level: Some(item_level),
        quantity: None,
        ethereal,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    }
}

fn collect_d2s_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_d2s_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("d2s") {
            out.push(path);
        }
    }
}

#[invariant_test]
fn runeword_explicit_roll_reproduces_all_witnessed_runewords_whole_save() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let orig_sections = section_slices(&orig_bytes);
    let orig_items = read_v3_items(&orig_bytes);

    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    struct Case {
        code: &'static str,
        recipe_id: i32,
        saved_id: u16,
        ilvl: i32,
        ethereal: bool,
        values: Vec<(u32, i32)>,
        runes: &'static [&'static str],
        expected_stats: Vec<(u32, i32)>,
        to_stash: bool,
    }

    let cases = [
        Case {
            code: "xrn",
            recipe_id: 176,
            saved_id: 27367,
            ilvl: 58,
            ethereal: true,
            values: vec![(1, 5), (2, 77), (3, 15), (4, 50), (5, 1)],
            runes: &["r13", "r16", "r07"],
            expected_stats: vec![(16, 77), (45, 15), (76, 5), (110, 50), (151, 1)],
            to_stash: true,
        },
        Case {
            code: "72h",
            recipe_id: 170,
            saved_id: 27361,
            ilvl: 77,
            ethereal: false,
            values: vec![(1, 5), (2, 10), (3, 188), (4, 1)],
            runes: &["r13", "r18", "r02"],
            expected_stats: vec![(17, 188), (18, 188), (93, 10), (151, 1), (198, 5)],
            to_stash: true,
        },
        Case {
            code: "uea",
            recipe_id: 146,
            saved_id: 20653,
            ilvl: 76,
            ethereal: false,
            values: vec![(1, 25), (2, 5), (3, 2), (4, 45)],
            runes: &["r13", "r10", "r20"],
            expected_stats: vec![(83, 2), (93, 45), (198, 25), (201, 5)],
            to_stash: true,
        },
        Case {
            code: "xrs",
            recipe_id: 2,
            saved_id: 20509,
            ilvl: 85,
            ethereal: false,
            values: vec![(1, 2), (2, 10), (3, 2), (4, 50)],
            runes: &["r15", "r13", "r08"],
            expected_stats: vec![(201, 2), (198, 10), (83, 2), (17, 50), (18, 50)],
            to_stash: true,
        },
        Case {
            code: "spr",
            recipe_id: 79,
            saved_id: 20586,
            ilvl: 5,
            ethereal: false,
            values: vec![(1, 100), (2, -100), (3, 1), (4, 33), (5, -1), (6, -5)],
            runes: &["r06", "r01", "r05"],
            expected_stats: vec![
                (17, 33),
                (18, 33),
                (74, -5),
                (89, -1),
                (117, 1),
                (120, -100),
                (135, 100),
            ],
            to_stash: true,
        },
        Case {
            code: "ces",
            recipe_id: 137,
            saved_id: 20644,
            ilvl: 20,
            ethereal: false,
            values: vec![(1, 20), (2, 35), (3, 10), (4, 25)],
            runes: &["r11", "r03"],
            expected_stats: vec![(0, 20), (3, 10), (17, 35), (18, 35), (136, 25)],
            to_stash: true,
        },
    ];

    for case in &cases {
        let env = apply(
            &mut session,
            UiIntent::ManufactureItem {
                spec: rw_spec(
                    case.code,
                    case.recipe_id,
                    case.ilvl,
                    case.ethereal,
                    case.values.clone(),
                ),
                target_container: ShopSpawnTarget::SpawnTempInventory,
            },
        );
        if case.to_stash {
            let idx = env.session.unwrap().items.last().unwrap().index;
            apply(
                &mut session,
                UiIntent::QuickMoveItem {
                    item_index: idx,
                    target_container: ContainerKind::Stash,
                },
            );
        }
    }

    let exported = session.to_save_bytes().expect("export runeword save");
    assert_eq!(
        u32::from_le_bytes(exported[12..16].try_into().unwrap()),
        recalculate_checksum(&exported).unwrap()
    );
    assert_eq!(section_slices(&exported), orig_sections);
    maybe_export_proof("01_runeword_explicit_rolls.d2s", &exported);

    let reloaded_items = read_v3_items(&exported);
    assert_eq!(reloaded_items.len(), orig_items.len() + cases.len());
    for case in &cases {
        let found = reloaded_items
            .iter()
            .find(|item| item.code.trim() == case.code && item.runeword_id == Some(case.saved_id))
            .unwrap_or_else(|| {
                panic!(
                    "missing exported Runeword {} ({})",
                    case.code, case.saved_id
                )
            });
        let expected_sockets = u8::try_from(case.runes.len()).unwrap();
        assert!(found.header.is_runeword);
        assert!(found.header.is_socketed);
        assert_eq!(found.header.is_ethereal, case.ethereal);
        assert_eq!(found.sockets, Some(expected_sockets));
        assert_eq!(found.num_socketed_items, expected_sockets);
        let child_codes: Vec<&str> = found.socketed_items.iter().map(|c| c.code.trim()).collect();
        assert_eq!(child_codes, case.runes);
        for &(stat_id, expected_val) in &case.expected_stats {
            let prop = found
                .runeword_attributes
                .iter()
                .find(|p| p.stat_id == stat_id)
                .unwrap_or_else(|| {
                    panic!(
                        "missing runeword stat {stat_id} on {} ({:?})",
                        case.code, found.runeword_attributes
                    )
                });
            assert_eq!(prop.value, expected_val, "stat {stat_id} on {}", case.code);
        }
    }

    // Undo and Redo all manufactured actions cleanly back to original bytes.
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
fn runeword_explicit_roll_rejections_preserve_redo_and_cli_matches_session() {
    let orig_bytes = fixture_bytes(AMAZON_SCROLLS);
    let mut session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");

    // Stage an undo/redo history before issuing invalid RollRuneword intents.
    apply(
        &mut session,
        UiIntent::ManufactureItem {
            spec: rw_spec(
                "xrn",
                176,
                58,
                true,
                vec![(1, 5), (2, 77), (3, 15), (4, 50), (5, 1)],
            ),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let after_one_bytes = session.to_save_bytes().unwrap();
    apply(&mut session, UiIntent::Undo);
    let baseline_after_undo = session.project();
    assert!(baseline_after_undo.can_redo);
    assert_eq!(session.to_save_bytes().unwrap(), orig_bytes);

    let invalid_cases = [
        (
            ManufactureItemSpec {
                code: "cap".to_string(),
                kind: ManufactureKind::ManufactureNormal,
                roll: ManufactureRollPolicy::RollRuneword {
                    values: vec![(1, 5)],
                },
                item_level: Some(85),
                quantity: None,
                ethereal: false,
                sockets: None,
                staffmods: Vec::new(),
                automagic_row_id: None,
                graphics: None,
            },
            "runeword_roll_quality",
        ),
        (
            rw_spec(
                "lrg",
                0,
                85,
                false,
                vec![(1, 30), (2, 13), (3, 50), (4, 10)],
            ),
            "unmapped_runeword_saved_id",
        ),
        (
            rw_spec(
                "72h",
                3,
                85,
                false,
                vec![(1, 40), (2, 9), (3, 250), (4, 30)],
            ),
            "unmapped_runeword_saved_id",
        ),
        (
            rw_spec(
                "xrs",
                170,
                77,
                false,
                vec![(1, 5), (2, 10), (3, 188), (4, 1)],
            ),
            "ineligible_runeword_host",
        ),
        (
            rw_spec(
                "xrn",
                176,
                58,
                true,
                vec![(1, 5), (2, 101), (3, 15), (4, 50), (5, 1)],
            ),
            "roll_out_of_range",
        ),
        (
            rw_spec(
                "spr",
                79,
                5,
                false,
                vec![(1, 100), (2, -100), (3, 1), (4, 33), (5, -1), (6, -6)],
            ),
            "roll_out_of_range",
        ),
        (
            rw_spec(
                "xrn",
                176,
                58,
                true,
                vec![(1, 5), (2, 77), (3, 15), (4, 50)],
            ),
            "invalid_roll_slots",
        ),
        (
            rw_spec(
                "xrn",
                176,
                58,
                true,
                vec![(1, 5), (2, 77), (2, 77), (3, 15), (4, 50), (5, 1)],
            ),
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

    // Confirm Redo still reconstructs the previously undone Cure item identically.
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), after_one_bytes);

    // Verify CLI parity on Cure RollRuneword JSON recipe.
    let scratch = Scratch::new();
    let input = fixture_path(AMAZON_SCROLLS);
    let cli_out = scratch.0.join("cli-cure.d2s");
    let recipe_json = serde_json::json!({
        "code": "xrn",
        "kind": { "ManufactureRuneword": { "runeword_id": 176 } },
        "roll": { "RollRuneword": { "values": [[1, 5], [2, 77], [3, 15], [4, 50], [5, 1]] } },
        "item_level": 58,
        "ethereal": true
    });
    let mut cmd = cli(&input, &cli_out);
    cmd.args(["--manufacture-item", &recipe_json.to_string()]);
    let _ = cli_response(cmd, true);
    let cli_bytes = fs::read(&cli_out).unwrap();
    assert_eq!(cli_bytes, after_one_bytes);
    maybe_export_proof("02_runeword_cli_cure.d2s", &cli_bytes);

    // Verify Strength (2-socket ces, saved_id 20644) session vs CLI byte-exact parity.
    let mut strength_session =
        EditorSession::from_bytes(&orig_bytes, "amazon_10_scrolls.d2s").expect("load fixture");
    apply(
        &mut strength_session,
        UiIntent::ManufactureItem {
            spec: rw_spec(
                "ces",
                137,
                20,
                false,
                vec![(1, 20), (2, 35), (3, 10), (4, 25)],
            ),
            target_container: ShopSpawnTarget::SpawnInventory,
        },
    );
    let strength_session_bytes = strength_session.to_save_bytes().unwrap();
    let strength_cli_out = scratch.0.join("cli-strength.d2s");
    let strength_recipe_json = serde_json::json!({
        "code": "ces",
        "kind": { "ManufactureRuneword": { "runeword_id": 137 } },
        "roll": { "RollRuneword": { "values": [[1, 20], [2, 35], [3, 10], [4, 25]] } },
        "item_level": 20,
        "ethereal": false
    });
    let mut strength_cmd = cli(&input, &strength_cli_out);
    strength_cmd.args(["--manufacture-item", &strength_recipe_json.to_string()]);
    let _ = cli_response(strength_cmd, true);
    let strength_cli_bytes = fs::read(&strength_cli_out).unwrap();
    assert_eq!(strength_cli_bytes, strength_session_bytes);
    maybe_export_proof("03_runeword_cli_strength.d2s", &strength_cli_bytes);
}

#[settled_contract_test]
fn runeword_corpus_saved_id_witness_census_matches_policy() {
    let root = fixture_path("tests/fixtures/savegames");
    let mut files = Vec::new();
    collect_d2s_files(&root, &mut files);
    files.sort();

    let huffman = HuffmanTree::new();
    let known_saved_ids: BTreeSet<u16> = RUNEWORD_SAVED_ID_WITNESSES
        .iter()
        .map(|&(_, saved_id)| saved_id)
        .collect();
    let mut observed: BTreeMap<u16, (Vec<String>, Vec<String>)> = BTreeMap::new();
    let mut v3_saves_scanned = 0usize;

    for path in &files {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let Ok(stream) = PlayerItemStream::read(&bytes, &huffman) else {
            continue;
        };
        if stream.dialect != ItemStreamDialect::D2rV3 || !stream.diagnostics.is_empty() {
            continue;
        }
        v3_saves_scanned += 1;
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        for item in &stream.items {
            if item.header.is_runeword {
                if let Some(rw_id) = item.runeword_id {
                    let runes: Vec<String> = item
                        .socketed_items
                        .iter()
                        .map(|c| c.code.trim().to_string())
                        .collect();
                    let entry = observed.entry(rw_id).or_insert_with(|| (runes, Vec::new()));
                    entry.1.push(rel.clone());
                }
            }
        }
    }

    assert!(v3_saves_scanned > 0, "must scan V3 corpus saves");
    for known_id in &known_saved_ids {
        assert!(
            observed.contains_key(known_id),
            "registered RUNEWORD_SAVED_ID_WITNESSES saved_id {known_id} missing from corpus"
        );
    }
    let unmapped: BTreeMap<u16, &(Vec<String>, Vec<String>)> = observed
        .iter()
        .filter(|(id, _)| !known_saved_ids.contains(id))
        .map(|(&id, info)| (id, info))
        .collect();
    eprintln!(
        "CORPUS_RUNEWORD_CENSUS: v3_saves_scanned={v3_saves_scanned}, known={known_saved_ids:?}, unmapped={unmapped:?}"
    );
    assert_eq!(known_saved_ids.len(), 6);
    assert_eq!(observed.len(), 6);
    assert!(
        unmapped.is_empty(),
        "unmapped V3 corpus Runeword saved IDs remain after witness registration: {unmapped:?}"
    );
}
