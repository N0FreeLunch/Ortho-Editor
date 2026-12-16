use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use d2r_core::domain::item::stream::{ItemContainer, ItemStreamDialect, PlayerItemStream};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::ManufactureItemSpec;
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::recalculate_checksum;
use serde_json::Value;

const AMULET: &str = r#"{"code":"amu","kind":{"ManufactureMagic":{"prefix_id":570,"suffix_id":313}},"roll":"RollMaximum","item_level":85}"#;
const RUNEWORD: &str = r#"{"code":"xrs","kind":{"ManufactureRuneword":{"runeword_id":146}},"roll":"RollMaximum","item_level":85}"#;

#[test]
fn manufacture_then_name_matches_direct_and_forge_draft() {
    let scratch = Scratch::new();
    let original = fs::read(fixture()).unwrap();
    let recipes = [
        r#"{"code":"cap","kind":{"ManufactureRare":{"prefix_ids":[144,304],"suffix_ids":[740,402]}},"roll":"RollMaximum","item_level":85}"#,
        r#"{"code":"fhl","kind":{"ManufactureCrafted":{"recipe_id":64,"prefix_ids":[304],"suffix_ids":[740]}},"roll":"RollMaximum","item_level":85}"#,
    ];
    let apply = |session: &mut EditorSession, intent: UiIntent| {
        let result = session.apply_intent(intent);
        assert!(result.ok, "{:?}", result.rejection);
    };
    let bit = |bytes: &[u8], offset: usize| (bytes[offset / 8] >> (offset % 8)) & 1;
    for recipe in recipes {
        let path = scratch.0.join("manufactured.d2s");
        let mut command = cli(&fixture(), &path);
        command.args(["--manufacture-item", recipe]);
        response(command, true);
        let manufactured = fs::read(path).unwrap();
        let before = read(&manufactured);
        let index = before.items.len() - 1;
        assert_eq!(before.items.len(), read(&original).items.len() + 1);
        let item = &before.items[index];
        let names = (item.rare_name_1.unwrap(), item.rare_name_2.unwrap());
        let baseline = EditorSession::from_bytes(&manufactured, "manufactured.d2s").unwrap();
        let catalog = baseline.project().rare_name_catalog;
        let prefix = catalog
            .iter()
            .find(|n| n.is_prefix && n.id != i32::from(names.0))
            .unwrap()
            .id;
        let suffix = catalog
            .iter()
            .find(|n| !n.is_prefix && n.id != i32::from(names.1))
            .unwrap()
            .id;
        let name_intent = |first, second| UiIntent::SetItemRareName {
            item_index: index as i32,
            rare_name_1: first,
            rare_name_2: second,
        };
        let mut direct = None;
        for draft in [false, true] {
            let mut session = EditorSession::from_bytes(&manufactured, "manufactured.d2s").unwrap();
            if draft {
                apply(
                    &mut session,
                    UiIntent::OpenItemForgeDraft {
                        item_index: index as i32,
                    },
                );
            }
            for (first, second, code) in [
                (1, suffix, "invalid_rare_name_1"),
                (prefix, 0, "invalid_rare_name_2"),
            ] {
                let previous =
                    serde_json::to_value(session.project().active_item_draft.map(|d| d.card))
                        .unwrap();
                let rejected = session.apply_intent(name_intent(first, second));
                assert!(!rejected.ok);
                assert_eq!(rejected.rejection.unwrap().raw_code, code);
                assert_eq!(
                    serde_json::to_value(session.project().active_item_draft.map(|d| d.card))
                        .unwrap(),
                    previous
                );
                assert_eq!(session.to_save_bytes().unwrap(), manufactured);
            }
            apply(&mut session, name_intent(prefix, suffix));
            if draft {
                let card = session.project().active_item_draft.unwrap().card;
                assert_eq!(
                    (card.rare_name_1, card.rare_name_2),
                    (Some(prefix), Some(suffix))
                );
                assert_eq!(
                    session.to_save_bytes().unwrap(),
                    manufactured,
                    "draft must remain uncommitted"
                );
                apply(&mut session, UiIntent::ApplyItemForgeDraft);
            }
            let edited = session.to_save_bytes().unwrap();
            let after = read(&edited);
            let renamed = &after.items[index];
            assert_eq!(
                (renamed.rare_name_1, renamed.rare_name_2),
                (Some(prefix as u8), Some(suffix as u8))
            );
            assert_eq!(after.items.len(), before.items.len());
            assert_eq!(renamed.range, item.range);
            assert_eq!(renamed.header.id, item.header.id);
            assert_eq!(renamed.header.quality, item.header.quality);
            assert_eq!(renamed.rare_affixes, item.rare_affixes);
            assert_eq!(renamed.properties, item.properties);
            assert_eq!(edited.len(), manufactured.len());
            let start = item.range.start as usize;
            let end = item.range.end as usize;
            let name_changes =
                (names.0 ^ prefix as u8).count_ones() + (names.1 ^ suffix as u8).count_ones();
            assert!(name_changes > 0);
            assert_eq!(
                (start..end)
                    .filter(|&i| bit(&manufactured, i) != bit(&edited, i))
                    .count(),
                name_changes as usize,
                "only the requested name bits may change within the item"
            );
            assert!(
                (0..manufactured.len() * 8)
                    .filter(|i| !(start..end).contains(i) && !(12 * 8..16 * 8).contains(i))
                    .all(|i| bit(&manufactured, i) == bit(&edited, i)),
                "non-target bits must remain unchanged"
            );
            assert_eq!(
                u32::from_le_bytes(edited[12..16].try_into().unwrap()),
                recalculate_checksum(&edited).unwrap()
            );
            if let Some(expected) = &direct {
                assert_eq!(
                    &edited, expected,
                    "direct and Forge draft must export identical saves"
                );
            } else {
                direct = Some(edited.clone());
            }
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), manufactured);
            assert!(
                !session.project().can_undo,
                "the name edit must be one atomic history entry"
            );
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), edited);
            apply(&mut session, name_intent(prefix, suffix));
            assert_eq!(
                session.to_save_bytes().unwrap(),
                edited,
                "same-value naming must be bit-stable"
            );
            apply(
                &mut session,
                name_intent(i32::from(names.0), i32::from(names.1)),
            );
            assert_eq!(
                session.to_save_bytes().unwrap(),
                manufactured,
                "inverse naming must restore all bytes"
            );
            let mut reopened = EditorSession::from_bytes(&edited, "renamed.d2s").unwrap();
            apply(
                &mut reopened,
                UiIntent::DeleteItem {
                    item_index: index as i32,
                },
            );
            assert_eq!(reopened.to_save_bytes().unwrap(), original);
        }
        let mut discarded = EditorSession::from_bytes(&manufactured, "manufactured.d2s").unwrap();
        apply(
            &mut discarded,
            UiIntent::OpenItemForgeDraft {
                item_index: index as i32,
            },
        );
        apply(&mut discarded, name_intent(prefix, suffix));
        apply(&mut discarded, UiIntent::DiscardItemForgeDraft);
        assert_eq!(discarded.to_save_bytes().unwrap(), manufactured);
        assert!(discarded.project().active_item_draft.is_none());
    }
    assert_eq!(fs::read(fixture()).unwrap(), original);
}

#[test]
fn graphics_recipe_preserves_zero_and_rejects_invalid_wire_values() {
    let scratch = Scratch::new();
    let input = fs::read(fixture()).unwrap();
    let base = serde_json::json!({
        "code":"rin", "kind":{"ManufactureMagic":{"prefix_id":null,"suffix_id":740}},
        "roll":"RollMinimum", "item_level":1
    });
    for graphic in [None, Some(0), Some(4)] {
        let mut recipe = base.clone();
        recipe["graphics"] = serde_json::json!(graphic);
        let output = scratch.0.join("manufactured.d2s");
        let mut command = cli(&fixture(), &output);
        command.args(["--manufacture-item", &recipe.to_string()]);
        response(command, true);
        let bytes = fs::read(output).unwrap();
        let after = read(&bytes);
        let item = after.items.last().unwrap();
        assert_eq!(item.multi_graphics_bits, graphic.map(|v| v as u8));
        assert_eq!(item.has_multiple_graphics, graphic.is_some());
        let mut session = EditorSession::from_bytes(&input, "baseline.d2s").unwrap();
        assert!(session.apply_intent(manufacture(&recipe.to_string())).ok);
        assert_eq!(session.to_save_bytes().unwrap(), bytes);
        assert!(
            session
                .apply_intent(UiIntent::DeleteItem {
                    item_index: (after.items.len() - 1) as i32
                })
                .ok
        );
        assert_eq!(session.to_save_bytes().unwrap(), input);
    }
    let retained = scratch.0.join("retained.d2s");
    fs::write(&retained, b"retained").unwrap();
    let mut invalid = Vec::new();
    for graphic in [-1, 8, 256] {
        let mut recipe = base.clone();
        recipe["graphics"] = serde_json::json!(graphic);
        invalid.push(recipe);
    }
    invalid.push(serde_json::json!({"code":"r01","kind":"ManufactureNormal","roll":"RollMinimum","graphics":0}));
    for recipe in invalid {
        let mut command = cli(&fixture(), &retained);
        command.args(["--manufacture-item", &recipe.to_string()]);
        let result = response(command, false);
        assert_eq!(result["code"], 422);
        assert_eq!(fs::read(&retained).unwrap(), b"retained");
    }
    assert_eq!(fs::read(fixture()).unwrap(), input);
}

#[test]
fn unique_template_values_match_native_options_and_reject_invalid_recipes() {
    let scratch = Scratch::new();
    let recipe = serde_json::json!({
        "code": "", "kind": {"ManufactureUnique": {"unique_id": 129}}, "item_level": 52,
        "roll": {"RollUnique": {"values": [[1,40],[2,15],[3,15],[4,30],[5,10],[6,10],[7,161]]}}
    });
    let output = scratch.0.join("manufactured.d2s");
    let mut command = cli(&fixture(), &output);
    command.args(["--manufacture-item", &recipe.to_string()]);
    response(command, true);
    let input = fs::read(fixture()).unwrap();
    let bytes = fs::read(&output).unwrap();
    let mut session = EditorSession::from_bytes(&input, "baseline.d2s").unwrap();
    assert!(session.apply_intent(manufacture(&recipe.to_string())).ok);
    assert_eq!(bytes, session.to_save_bytes().unwrap());
    let native_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Coldkill_9ha.d2s");
    let native = read(&fs::read(native_path).unwrap());
    let after = read(&bytes);
    let properties = |item: &d2r_core::domain::item::Item| {
        item.properties
            .iter()
            .filter(|p| p.stat_id != 511)
            .map(|p| (p.stat_id, p.param, p.value))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        properties(after.items.last().unwrap()),
        properties(&native.items[0])
    );
    assert!(
        after
            .items
            .last()
            .unwrap()
            .properties
            .iter()
            .any(|p| p.stat_id == 17 && p.value == 161)
    );
    assert!(
        session
            .apply_intent(UiIntent::DeleteItem {
                item_index: (after.items.len() - 1) as i32
            })
            .ok
    );
    assert_eq!(session.to_save_bytes().unwrap(), input);
    let retained = scratch.0.join("retained.d2s");
    fs::write(&retained, b"retained").unwrap();
    let values = recipe["roll"]["RollUnique"]["values"].as_array().unwrap();
    let mut invalid = Vec::new();
    let mut missing = values.clone();
    missing.pop();
    invalid.push(serde_json::json!(missing));
    let mut duplicate = values.clone();
    duplicate.push(serde_json::json!([7, 161]));
    invalid.push(serde_json::json!(duplicate));
    for (index, replacement) in [
        (0, serde_json::json!([1, 41])),
        (6, serde_json::json!([7, 191])),
        (6, serde_json::json!([8, 161])),
    ] {
        let mut changed = values.clone();
        changed[index] = replacement;
        invalid.push(serde_json::json!(changed));
    }
    for values in invalid {
        let mut bad = recipe.clone();
        bad["roll"]["RollUnique"]["values"] = values;
        let mut command = cli(&fixture(), &retained);
        command.args(["--manufacture-item", &bad.to_string()]);
        response(command, false);
        assert_eq!(fs::read(&retained).unwrap(), b"retained");
    }
    let mut wrong_quality = recipe;
    wrong_quality["code"] = serde_json::json!("cap");
    wrong_quality["kind"] = serde_json::json!("ManufactureNormal");
    let mut command = cli(&fixture(), &retained);
    command.args(["--manufacture-item", &wrong_quality.to_string()]);
    response(command, false);
    assert_eq!(fs::read(&retained).unwrap(), b"retained");
    assert_eq!(fs::read(fixture()).unwrap(), input);
}

#[test]
fn explicit_affix_rolls_match_cli_and_editor_and_preserve_the_carrier() {
    let scratch = Scratch::new();
    let input = fs::read(fixture()).unwrap();
    let recipes = [
        (
            r#"{"code":"cap","kind":{"ManufactureRare":{"prefix_ids":[144,304],"suffix_ids":[740,402]}},"roll":{"RollAffixes":{"maximum":false,"slots":[{"slot":0,"values":[[1,27]]}]}},"item_level":4}"#,
            16,
            27,
        ),
        (
            r#"{"code":"cap","kind":{"ManufactureMagic":{"prefix_id":144,"suffix_id":null}},"roll":{"RollAffixes":{"maximum":false,"slots":[{"slot":0,"values":[[1,27]]}]}},"item_level":4}"#,
            16,
            27,
        ),
        (
            r#"{"code":"rin","kind":{"ManufactureCrafted":{"recipe_id":80,"prefix_ids":[214],"suffix_ids":[378]}},"roll":{"RollAffixes":{"maximum":true,"slots":[{"slot":1,"values":[[1,1]]}]}},"item_level":85}"#,
            0,
            6,
        ),
    ];
    for (recipe, stat, value) in recipes {
        let output = scratch.0.join("manufactured.d2s");
        let mut command = cli(&fixture(), &output);
        command.args(["--manufacture-item", recipe]);
        response(command, true);
        let bytes = fs::read(&output).unwrap();
        let mut session = EditorSession::from_bytes(&input, "baseline.d2s").unwrap();
        assert!(session.apply_intent(manufacture(recipe)).ok);
        assert_eq!(bytes, session.to_save_bytes().unwrap());
        let before = read(&input);
        let after = read(&bytes);
        assert_eq!(after.items.len(), before.items.len() + 1);
        let made = after.items.last().unwrap();
        assert!(
            made.properties
                .iter()
                .any(|p| p.stat_id == stat && p.value == value)
        );
        for (original, retained) in before.items.iter().zip(&after.items) {
            let get_bits = |save: &[u8], item: &d2r_core::domain::item::Item| {
                (item.range.start..item.range.end)
                    .map(|bit| (save[bit as usize / 8] >> (bit % 8)) & 1)
                    .collect::<Vec<_>>()
            };
            assert_eq!(get_bits(&input, original), get_bits(&bytes, retained));
        }
        if stat == 16 && made.header.quality == Some(d2r_core::domain::item::ItemQuality::Rare) {
            let actual: Vec<_> = made
                .properties
                .iter()
                .filter(|p| p.stat_id != 511)
                .map(|p| (p.stat_id, p.param, p.value))
                .collect();
            assert_eq!(actual, [(1, 0, 1), (9, 0, 3), (16, 0, 27), (252, 0, 3)]);
        }
        let result = session.apply_intent(UiIntent::DeleteItem {
            item_index: before.items.len() as i32,
        });
        assert!(result.ok, "{:?}", result.rejection);
        assert_eq!(session.to_save_bytes().unwrap(), input);
    }
}

#[test]
fn invalid_explicit_affix_rolls_preserve_existing_output() {
    let scratch = Scratch::new();
    let output = scratch.0.join("retained.d2s");
    fs::write(&output, b"retained").unwrap();
    let template: Value = serde_json::from_str(r#"{"code":"cap","kind":{"ManufactureMagic":{"prefix_id":144,"suffix_id":null}},"roll":{"RollAffixes":{"maximum":false,"slots":[]}},"item_level":4}"#).unwrap();
    for slots in [
        serde_json::json!([{"slot":0,"values":[[1,27]]},{"slot":0,"values":[[1,27]]}]),
        serde_json::json!([{"slot":1,"values":[[1,27]]}]),
        serde_json::json!([{"slot":0,"values":[]}]),
        serde_json::json!([{"slot":0,"values":[[1,31]]}]),
        serde_json::json!([{"slot":0,"values":[[1,27],[1,27]]}]),
    ] {
        let mut recipe = template.clone();
        recipe["roll"]["RollAffixes"]["slots"] = slots;
        let mut command = cli(&fixture(), &output);
        command.args(["--manufacture-item", &recipe.to_string()]);
        response(command, false);
        assert_eq!(fs::read(&output).unwrap(), b"retained");
    }
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/savegames/retail/amazon_initial.d2s")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ortho-manufacture-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for name in [
            "recipe.json",
            "manufactured.d2s",
            "full.d2s",
            "retained.d2s",
        ] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn cli(input: &Path, output: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ortho"));
    command.arg(input).arg("--out").arg(output).arg("--json");
    command
}

fn response(mut command: Command, ok: bool) -> Value {
    let result = command.output().unwrap();
    assert_eq!(
        result.status.success(),
        ok,
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr),
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn manufacture(recipe: &str) -> UiIntent {
    let spec: ManufactureItemSpec = serde_json::from_str(recipe).unwrap();
    UiIntent::ManufactureItem {
        spec,
        target_container: ShopSpawnTarget::SpawnInventory,
    }
}

fn read(bytes: &[u8]) -> PlayerItemStream {
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    assert!(stream.diagnostics.is_empty(), "{:?}", stream.diagnostics);
    stream
}

#[test]
fn manufacture_chooses_a_free_id_after_deletion_and_reopen() {
    let scratch = Scratch::new();
    let original = fs::read(fixture()).unwrap();
    let base_count = read(&original).items.len();
    let mut session = EditorSession::from_bytes(&original, "original.d2s").unwrap();
    for _ in 0..2 {
        assert!(session.apply_intent(manufacture(AMULET)).ok);
    }
    assert!(
        session
            .apply_intent(UiIntent::DeleteItem {
                item_index: base_count as i32
            })
            .ok
    );
    let retained_bytes = session.to_save_bytes().unwrap();
    let input = scratch.0.join("retained.d2s");
    let output = scratch.0.join("manufactured.d2s");
    fs::write(&input, &retained_bytes).unwrap();
    let mut command = cli(&input, &output);
    command.args(["--manufacture-item", AMULET]);
    assert_eq!(response(command, true)["manufactured_items"], 1);
    let edited = fs::read(&output).unwrap();
    assert_eq!(fs::read(&input).unwrap(), retained_bytes);

    let before = read(&retained_bytes);
    let after = read(&edited);
    assert_eq!(after.items.len(), before.items.len() + 1);
    let retained = &before.items[base_count];
    let replacement = &after.items[base_count + 1];
    let id = replacement
        .header
        .id
        .expect("manufactured item requires a saved ID");
    assert!(before.items.iter().all(|item| item.header.id != Some(id)));
    assert_eq!(after.items[base_count].header.id, retained.header.id);
    assert_eq!(replacement.code, retained.code);
    assert_eq!(replacement.magic_prefix, retained.magic_prefix);
    assert_eq!(replacement.magic_suffix, retained.magic_suffix);

    let mut reopened = EditorSession::from_bytes(&edited, "manufactured.d2s").unwrap();
    assert!(
        reopened
            .apply_intent(UiIntent::DeleteItem {
                item_index: (base_count + 1) as i32
            })
            .ok
    );
    assert_eq!(reopened.to_save_bytes().unwrap(), retained_bytes);
    assert!(reopened.apply_intent(UiIntent::Undo).ok);
    assert_eq!(reopened.to_save_bytes().unwrap(), edited);
}

#[test]
fn repeating_catalog_spawn_keeps_original_ids_and_idless_compacts() {
    let original = fs::read(fixture()).unwrap();
    let before = read(&original);
    let base_count = before.items.len();
    let mut session = EditorSession::from_bytes(&original, "original.d2s").unwrap();
    for catalog_id in ["base:cap", "base:cap", "base:r33", "base:r33"] {
        let added = session.apply_intent(UiIntent::SpawnShopItem {
            catalog_id: catalog_id.into(),
            target_container: ShopSpawnTarget::SpawnInventory,
        });
        assert!(added.ok, "{catalog_id}: {:?}", added.rejection);
    }
    let edited = session.to_save_bytes().unwrap();
    let after = read(&edited);
    assert_eq!(after.items.len(), base_count + 4);
    let mut saved_ids: BTreeSet<_> = before
        .items
        .iter()
        .filter_map(|item| item.header.id)
        .collect();
    for (previous, current) in before.items.iter().zip(&after.items) {
        assert_eq!(previous.header.id, current.header.id);
    }
    for cap in &after.items[base_count..base_count + 2] {
        assert_eq!(cap.code.trim(), "cap");
        assert!(saved_ids.insert(cap.header.id.expect("full cap needs a saved ID")));
    }
    for rune in &after.items[base_count + 2..] {
        assert_eq!(rune.code.trim(), "r33");
        assert!(rune.header.is_compact);
        assert_eq!(rune.header.id, None);
    }
    let mut reopened = EditorSession::from_bytes(&edited, "manufactured.d2s").unwrap();
    for item_index in (base_count..base_count + 4).rev() {
        assert!(
            reopened
                .apply_intent(UiIntent::DeleteItem {
                    item_index: item_index as i32
                })
                .ok
        );
    }
    assert_eq!(reopened.to_save_bytes().unwrap(), original);
}

#[test]
fn cli_recipes_match_the_editor_and_preserve_save_boundaries() {
    let scratch = Scratch::new();
    let input = fixture();
    let recipe = scratch.0.join("recipe.json");
    let output = scratch.0.join("manufactured.d2s");
    fs::write(&recipe, AMULET).unwrap();
    let original = fs::read(&input).unwrap();

    let run = |dry_run: bool| {
        let mut command = cli(&input, &output);
        command
            .arg("--manufacture-item")
            .arg(&recipe)
            .args(["--manufacture-item", RUNEWORD]);
        if dry_run {
            command.arg("--dry-run");
        }
        response(command, true)
    };
    let simulation = run(true);
    assert_eq!(simulation["dry_run"], true);
    assert_eq!(simulation["manufactured_items"], 2);
    assert!(!output.exists());
    let applied = run(false);
    assert_eq!(applied["item_mutated"], true);
    assert_eq!(applied["manufactured_items"], 2);
    assert_eq!(applied["new_checksum"], simulation["new_checksum"]);
    let edited = fs::read(&output).unwrap();
    assert_eq!(fs::read(&input).unwrap(), original);

    let mut session = EditorSession::from_bytes(&original, "baseline.d2s").unwrap();
    for recipe in [AMULET, RUNEWORD] {
        let consumed = session.apply_intent(manufacture(recipe));
        assert!(consumed.ok, "{:?}", consumed.rejection);
    }
    assert_eq!(edited, session.to_save_bytes().unwrap());

    let before = read(&original);
    let after = read(&edited);
    let base_count = before.items.len();
    assert_eq!(after.items.len(), base_count + 2);
    let amulet = &after.items[base_count];
    assert_eq!(amulet.code.trim(), "amu");
    assert_eq!(
        (amulet.magic_prefix, amulet.magic_suffix),
        (Some(570), Some(313))
    );
    let class_skills: Vec<_> = amulet
        .properties
        .iter()
        .filter(|row| row.stat_id == 83)
        .map(|row| (row.param, row.value))
        .collect();
    assert_eq!(class_skills, [(2, 1)]);
    assert!(
        amulet
            .properties
            .iter()
            .any(|row| row.stat_id == 7 && row.value == 5)
    );
    let runeword = &after.items[base_count + 1];
    assert_eq!(runeword.code.trim(), "xrs");
    // Treachery's source recipe row 146 maps to its distinct V3 saved ID.
    assert_eq!(runeword.runeword_id, Some(20653));
    assert_eq!(runeword.sockets, Some(3));
    let rune_codes: Vec<_> = runeword
        .socketed_items
        .iter()
        .map(|rune| rune.code.trim())
        .collect();
    assert_eq!(rune_codes, ["r13", "r10", "r20"]);
    assert!(
        runeword
            .runeword_attributes
            .iter()
            .any(|row| row.stat_id == 83 && row.param == 6 && row.value == 2)
    );
    for item in [amulet, runeword] {
        assert_eq!(after.placement(item).container, ItemContainer::Inventory);
    }

    let count_offset = before.items[0].range.start as usize / 8 - 2;
    let original_tail = before.items.last().unwrap().range.end as usize / 8;
    let edited_tail = runeword.range.end as usize / 8;
    assert_eq!(amulet.range.start as usize / 8, original_tail);
    assert_eq!(&original[..8], &edited[..8]);
    assert_eq!(&original[16..count_offset], &edited[16..count_offset]);
    assert_eq!(
        &original[count_offset + 2..original_tail],
        &edited[count_offset + 2..original_tail]
    );
    assert_eq!(&original[original_tail..], &edited[edited_tail..]);
    assert_eq!(
        u32::from_le_bytes(edited[8..12].try_into().unwrap()) as usize,
        edited.len()
    );
    assert_eq!(
        u32::from_le_bytes(edited[12..16].try_into().unwrap()),
        recalculate_checksum(&edited).unwrap()
    );

    let mut reopened = EditorSession::from_bytes(&edited, "manufactured.d2s").unwrap();
    for item_index in [base_count + 1, base_count] {
        assert!(
            reopened
                .apply_intent(UiIntent::DeleteItem {
                    item_index: item_index as i32
                })
                .ok
        );
    }
    assert_eq!(reopened.to_save_bytes().unwrap(), original);
}

#[test]
fn cli_rolls_back_a_late_bad_recipe_and_refuses_full_inventory() {
    let scratch = Scratch::new();
    let input = fixture();
    let output = scratch.0.join("manufactured.d2s");
    let original = fs::read(&input).unwrap();

    fs::write(&output, b"existing output").unwrap();
    let mut invalid = cli(&input, &output);
    invalid.args([
        "--name",
        "Renamed",
        "--manufacture-item",
        AMULET,
        "--manufacture-item",
        "{invalid json}",
    ]);
    let rejected = response(invalid, false);
    assert_eq!(rejected["code"], 422);
    assert_eq!(
        rejected["errors"]["manufacture_items[1]"][0]["code"],
        "invalid_manufacture_recipe"
    );
    assert_eq!(fs::read(&output).unwrap(), b"existing output");
    assert_eq!(fs::read(&input).unwrap(), original);
    fs::remove_file(&output).unwrap();

    let mut full = EditorSession::from_bytes(&original, "full-inventory.d2s").unwrap();
    let count = (0..=40)
        .find(|_| {
            let inserted = full.apply_intent(manufacture(AMULET));
            if inserted.ok {
                return false;
            }
            assert_eq!(inserted.rejection.unwrap().raw_code, "no_free_slot");
            true
        })
        .expect("inventory must reach its capacity");
    assert!(count > 0);
    let filled = full.to_save_bytes().unwrap();
    let filled_path = scratch.0.join("full.d2s");
    fs::write(&filled_path, &filled).unwrap();
    let mut no_space = cli(&filled_path, &output);
    no_space.args(["--manufacture-item", AMULET]);
    let checked = response(no_space, false);
    assert_eq!(checked["code"], 422);
    assert_eq!(
        checked["errors"]["manufacture_items[0]"][0]["code"],
        "no_free_slot"
    );
    assert!(!output.exists());
    assert_eq!(fs::read(&filled_path).unwrap(), filled);
}

#[test]
fn explicit_set_rolls_match_cli_and_keep_rejected_output() {
    let scratch = Scratch::new();
    let original = fs::read(fixture()).unwrap();
    let output = scratch.0.join("explicit-set.d2s");
    for (mana, poison) in [(21, 26), (22, 25)] {
        let recipe = serde_json::json!({"code":"lrg","kind":{"ManufactureSet":{"set_item_id":0}},"roll":{"RollSet":{"primary":[[1,15],[2,15]],"bonuses":[[[1,mana]],[[1,poison]],[],[],[]]}},"item_level":85});
        let mut command = cli(&fixture(), &output);
        command.args(["--manufacture-item", &recipe.to_string()]);
        response(command, true);
        let saved = fs::read(&output).unwrap();
        let mut session = EditorSession::from_bytes(&original, "cli-set").unwrap();
        assert!(session.apply_intent(manufacture(&recipe.to_string())).ok);
        assert_eq!(saved, session.to_save_bytes().unwrap());
        let parsed = read(&saved);
        let made = parsed.items.last().unwrap();
        assert_eq!(made.set_attributes[0][0].value, mana);
        assert_eq!(made.set_attributes[1][0].value, poison);
        let mut bad = recipe.clone();
        bad["roll"]["RollSet"]["bonuses"][0] = serde_json::json!([[1, 23]]);
        let mut command = cli(&fixture(), &output);
        command.args(["--manufacture-item", &bad.to_string()]);
        response(command, false);
        assert_eq!(fs::read(&output).unwrap(), saved);
        assert_eq!(fs::read(fixture()).unwrap(), original);
    }
}
