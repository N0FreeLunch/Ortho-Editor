//! Cycle 22 (Slice S4) Representative Edit Symmetry Suite and Phase 1 In-Game Verification Bundle.
//!
//! Exercises 9 edit-symmetry axes across 20 saves (Acts 1-5, classes 0/2/5/6 on disk,
//! a class 7 Warlock contract, Normal and Nightmare, mercenaries, and item containers).
//! When `ORTHO_SYMMETRY_SUITE_PROOF_DIR` (or `D2R_INGAME_VERIFY_BUNDLE_DIR`) is set, emits the
//! 9 deterministic `.d2s` Phase 1 In-Game Verification Bundle files plus `manifest.json` and
//! `README.md` with `"game_confirmation": "unobserved"`.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::json;

use d2r_core::data::generated::layout_policy::D2rV3ItemHeaderLayout as W;
use d2r_core::domain::character::skills::parse_skill_section as parse_raw_skill_section;
use d2r_core::domain::contracts::{
    BatchItemContract, BatchItemWireDto, CharacterMutationContract, CharacterWireDto, ItemTarget,
    ItemWireDto, NumericOp, SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    SkillBoundaryValidator, SkillOpWireDto, SkillWireDto, WaypointMutationContract,
    WaypointWireDto, class_base_skill_id, class_id_to_code,
};
use d2r_core::domain::forensic::v105::{MercenaryFooter, MercenaryState};
use d2r_core::domain::header::axiom::{CHAR_LEVEL_OFFSET, CHAR_NAME_OFFSET, PROGRESS_FLAG_OFFSET};
use d2r_core::domain::inventory::{InventoryGrid, get_item_size};
use d2r_core::domain::item::editor::ItemEditor;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBitRange, ItemBuilder, ItemEditorExt, ItemQuality};
use d2r_core::domain::progression::{Progression, WaypointSet};
use d2r_core::domain::stats::AttributeSection;
use d2r_core::domain::vo::{CubePlacement, InventoryCoordinate, InventoryPlacement, ItemSize};
use d2r_core::engine::mercenary_items::collect_mercenary_items;
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::{
    ManufactureItemSpec, ManufactureKind, ManufactureRollPolicy,
};
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::{
    Save, map_core_sections, rebuild_item_section, rebuild_mercenary_section, recalculate_checksum,
    try_apply_batch_item_mutation, try_apply_character_mutation, try_apply_skill_mutation,
    try_apply_waypoint_mutation,
};

const FIXTURE_FRESH_START: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s";
const FIXTURE_BLOOD_RAVEN: &str = "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";
const FIXTURE_ROGUE_CAP_BOW_ARMOR: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s";
const FIXTURE_ROGUE_STATS_VERIFY: &str =
    "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Stats_Verify.d2s";
const FIXTURE_MERC_HIRED: &str =
    "tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Act2_MercHired.d2s";
const FIXTURE_RADAMENT: &str =
    "tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Q1_RadamentKilled.d2s";
const FIXTURE_SKILL_BOOK: &str =
    "tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Q1_SkillBookUsed.d2s";
const FIXTURE_COLD_MERC: &str =
    "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s";
const FIXTURE_IZUAL: &str =
    "tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_IzualKilled.d2s";
const FIXTURE_TYRAEL_SKILL: &str =
    "tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_SkillFromTyrael.d2s";
const FIXTURE_DIABLO_KILLED: &str =
    "tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_DiabloKilled.d2s";
const FIXTURE_DUAL_BARB: &str =
    "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s";
const FIXTURE_TWO_HANDED_BARB: &str =
    "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s";
const FIXTURE_LARZUK_SOCKET: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest1_LarzukSocketAdded.d2s";
const FIXTURE_NIHLATHAK: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest4_NihlathakKilled.d2s";
const FIXTURE_NIGHTMARE_ENTERED: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s";
const FIXTURE_SET_ARCTIC_MITTS: &str =
    "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Set_ArcticMitts_tgl.d2s";
const FIXTURE_UNIQUE_COLDKILL: &str =
    "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Coldkill_9ha.d2s";
const FIXTURE_RUNEWORD_CURE: &str =
    "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Runeword_Cure_xrn.d2s";
const FIXTURE_V3_AUTHORITY: &str = "tests/fixtures/savegames/beta/amazon_v105_slice2_equipment.d2s";

fn read_fixture(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()))
}

fn assert_save_integrity(bytes: &[u8]) {
    let parsed = Save::from_bytes(bytes).expect("save header must parse");
    assert_eq!(parsed.header.file_size as usize, bytes.len());
    assert_eq!(
        parsed.header.checksum,
        recalculate_checksum(bytes).expect("checksum must calculate")
    );
}

fn range_bits(bytes: &[u8], range: ItemBitRange) -> Vec<bool> {
    assert!(range.start < range.end && range.end <= bytes.len() as u64 * 8);
    (range.start..range.end)
        .map(|p| bytes[p as usize / 8] & (1 << (p % 8)) != 0)
        .collect()
}

fn build_char_dto_from_attrs(
    name: String,
    attrs: &AttributeSection,
    include_optional_absent: bool,
) -> CharacterWireDto {
    let val = |id: u32| -> Option<u32> {
        let present = attrs.entries.iter().any(|e| e.stat_id == id);
        if present || include_optional_absent {
            Some(attrs.actual_value(id, true).unwrap_or(0).max(0) as u32)
        } else {
            None
        }
    };
    CharacterWireDto {
        name: Some(name),
        level: val(12).map(|v| NumericOp::Set(v as u8)),
        experience: val(13).map(NumericOp::Set),
        strength: val(0).map(NumericOp::Set),
        energy: val(1).map(NumericOp::Set),
        dexterity: val(2).map(NumericOp::Set),
        vitality: val(3).map(NumericOp::Set),
        stat_points: val(4).map(NumericOp::Set),
        gold_character: val(14).map(NumericOp::Set),
        gold_stash: val(15).map(NumericOp::Set),
    }
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{:08X}", v)).collect()
}

struct BundleSpec {
    filename: &'static str,
    axis: &'static str,
    source_fixture: &'static str,
    dialect: &'static str,
    recipe: &'static str,
    checklist: &'static str,
}

const BUNDLE_SPECS: [BundleSpec; 9] = [
    BundleSpec {
        filename: "01_char_level55_stats_gold_NightmareEntered.d2s",
        axis: "Axis 1 - Character Attributes & gf 0x00 Padding",
        source_fixture: FIXTURE_NIGHTMARE_ENTERED,
        dialect: "d2r-v3",
        recipe: "try_apply_character_mutation: name='CycleTwenty', level=55, exp=75000000, str+15, vit+10, gold_char=120000, gold_stash=300000, stat_pts=20",
        checklist: "Load Druid 'CycleTwenty' in D2R: verify level 55 in character screen & header, updated str/vit/gold/stat points, and re-save without corruption.",
    },
    BundleSpec {
        filename: "02_skills_respec_refund40_NightmareEntered.d2s",
        axis: "Axis 2 - Skills, Respec & Warlock Class 7 Contract",
        source_fixture: FIXTURE_NIGHTMARE_ENTERED,
        dialect: "d2r-v3",
        recipe: "try_apply_skill_mutation: respec=true (zeros all 30 Druid skills and refunds 40 spent skill points into stat 5)",
        checklist: "Load Druid in D2R: open Skill Tree, verify all 30 skills are at base 0 and 40 unspent skill points are available to allocate.",
    },
    BundleSpec {
        filename: "03_waypoints_nightmare_unlocked_NightmareEntered.d2s",
        axis: "Axis 3 - Waypoints Normal/Nightmare Isolation",
        source_fixture: FIXTURE_NIGHTMARE_ENTERED,
        dialect: "d2r-v3",
        recipe: "try_apply_waypoint_mutation: difficulty=Some(1) (Nightmare), unlock_all=true (39 Nightmare waypoints unlocked; Normal 33 WPs & NM gate flags untouched)",
        checklist: "Load Druid in Nightmare difficulty: open Waypoint menu across Acts 1-5 and verify all 39 Nightmare waypoints are active.",
    },
    BundleSpec {
        filename: "04_item_single_and_batch_mutated_BloodRaven.d2s",
        axis: "Axis 4 - Product Single & Batch Item Mutation",
        source_fixture: FIXTURE_BLOOD_RAVEN,
        dialect: "d2r-v3",
        recipe: "Edit rare cap at index 10 to defense 11 and durability 10/12, then apply batch repair and identification.",
        checklist: "Inspect the rare cap for defense 11 and repaired durability 12/12. Check identification and repair of applicable player items.",
    },
    BundleSpec {
        filename: "05_item_container_relocated_inv_stash_cube_BloodRaven.d2s",
        axis: "Axis 5 - V3 Container Placement (Inv <-> Stash <-> Cube)",
        source_fixture: FIXTURE_BLOOD_RAVEN,
        dialect: "d2r-v3",
        recipe: "set_owner_bucket & set_cube_placement: move scroll idx 12 to Stash (page 4, stored_in 5) and potion idx 4 to Cube (page 3, stored_in 4)",
        checklist: "Load Assassin in D2R: open Stash and Horadric Cube, confirm relocated scroll and potion appear at target coordinates without overlap.",
    },
    BundleSpec {
        filename: "06_item_socket_unsocketed_and_resocketed_BloodRaven.d2s",
        axis: "Axis 6 - Socket Child Removal & Restoration",
        source_fixture: FIXTURE_BLOOD_RAVEN,
        dialect: "d2r-v3",
        recipe: "ItemEditor::remove_socketed_items on ktr idx 31 (272-bit 1-child socketed claw -> 192-bit empty 1-socket claw)",
        checklist: "Load Assassin in D2R: inspect equipped/inventory superior katar (1 empty socket, durability 49/48) and verify clean socket display.",
    },
    BundleSpec {
        filename: "07_mercenary_equipment_upgraded_DualBarb_Baraya.d2s",
        axis: "Axis 7 - Mercenary Section Edit & Anchored Discovery",
        source_fixture: FIXTURE_DUAL_BARB,
        dialect: "d2r-v3",
        recipe: "ItemEditor::set_defense(+11 -> 85) on Act 5 Barbarian mercenary armor 'chn' + rebuild_mercenary_section (4 merc items intact; Rogue_CapBowArmor 3-item merc also verified)",
        checklist: "Load Assassin in D2R: open Mercenary inventory (Baraya), verify all 4 equipped items load and Chain Mail defense is 85.",
    },
    BundleSpec {
        filename: "08_manufactured_unique_set_rare_carrier_FreshStart.d2s",
        axis: "Axis 8 & 9 - Source-Free Manufactured V3 Items & Composite Transaction",
        source_fixture: FIXTURE_FRESH_START,
        dialect: "d2r-v3",
        recipe: "Insert manufactured Set Arctic Mitts, Unique Coldkill, and Rare Cap into FreshStart stash, then apply character, skill and waypoint edits.",
        checklist: "Load Assassin 'ForgeCarrier' (Lv55) and inspect the personal stash for Arctic Mitts, Coldkill and the rare cap.",
    },
    BundleSpec {
        filename: "09_manufactured_runeword_authority_slice2_equipment.d2s",
        axis: "Axis 8 - Source-Free Manufactured Runeword Authority (560-bit + 3 Runes)",
        source_fixture: FIXTURE_V3_AUTHORITY,
        dialect: "d2r-v3",
        recipe: "Remove idx 13 Authority cuirass (xrs) and reinsert source-free ItemBuilder::generated_runeword_template(2, 20509) with 3 ordered rune children (r15, r13, r08)",
        checklist: "Inspect the Authority cuirass for defense 202, durability 50/50, and three ordered rune sockets. The saved bytes match the original fixture.",
    },
];

fn bundle_dir() -> Option<PathBuf> {
    env::var_os("ORTHO_SYMMETRY_SUITE_PROOF_DIR")
        .or_else(|| env::var_os("D2R_INGAME_VERIFY_BUNDLE_DIR"))
        .map(PathBuf::from)
}

fn emit_bundle_save(filename: &str, bytes: &[u8]) {
    let Some(dir) = bundle_dir() else {
        return;
    };
    static BUNDLE_WRITE: Mutex<()> = Mutex::new(());
    let _guard = BUNDLE_WRITE.lock().expect("lock bundle writes");
    assert!(
        dir.is_absolute(),
        "bundle output directory must be absolute"
    );
    fs::create_dir_all(&dir).expect("create bundle dir");
    assert!(
        !dir.join("manifest.json").exists() && !dir.join("README.md").exists(),
        "use a fresh output directory for a new bundle"
    );
    let spec = BUNDLE_SPECS
        .iter()
        .find(|spec| spec.filename == filename)
        .expect("declared bundle file");
    let stream = PlayerItemStream::read(bytes, &HuffmanTree::new()).expect("bundle player stream");
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3, "{filename}");
    assert_eq!(spec.dialect, "d2r-v3");
    write_new(&dir.join(filename), bytes);
    refresh_bundle_manifest_if_complete(&dir);
}

fn write_new(path: &Path, bytes: &[u8]) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .unwrap_or_else(|error| panic!("could not create {}: {error}", path.display()));
}

fn refresh_bundle_manifest_if_complete(dir: &Path) {
    for spec in &BUNDLE_SPECS {
        if !dir.join(spec.filename).is_file() {
            return;
        }
    }

    let mut entries = Vec::with_capacity(BUNDLE_SPECS.len());
    let mut md = String::from(
        "# Phase 1 In-Game Verification Bundle (Cycle 22 / Slice S4)\n\n\
         - **Campaign**: Parent Task `5125` (`Cycles 19-22`) & Predecessor `5118` (`Cycles 14-18`)\n\
         - **Generator**: `d2r-core/tests/edit_symmetry_representative_suite.rs`\n\
         - **Game Confirmation Status**: `unobserved`. The manifest records test output and expected client observations. See the separate verifier report for native audit results.\n\n\
         ## Bundle Files & In-Game Checklist\n\n\
         | # | File | Dialect | Source Fixture | SHA-256 | Axis |\n\
         |---|------|---------|----------------|---------|------|\n",
    );

    for (i, spec) in BUNDLE_SPECS.iter().enumerate() {
        let out_bytes = fs::read(dir.join(spec.filename)).expect("read bundle file");
        let src_bytes = read_fixture(spec.source_fixture);
        let out_sha = sha256_hex(&out_bytes);
        let src_sha = sha256_hex(&src_bytes);
        md.push_str(&format!(
            "| {} | `{}` | `{}` | `{}` | `{}` | {} |\n",
            i + 1,
            spec.filename,
            spec.dialect,
            spec.source_fixture,
            &out_sha[..16],
            spec.axis
        ));
        entries.push(json!({
            "index": i + 1,
            "filename": spec.filename,
            "axis": spec.axis,
            "dialect": spec.dialect,
            "byte_len": out_bytes.len(),
            "sha256": out_sha,
            "source_fixture": spec.source_fixture,
            "source_sha256": src_sha,
            "mutation_recipe": spec.recipe,
            "ingame_checklist": spec.checklist,
            "game_confirmation": "unobserved"
        }));
    }

    md.push_str("\n## Detailed Recipes & Manual Verification Steps\n\n");
    for (i, spec) in BUNDLE_SPECS.iter().enumerate() {
        md.push_str(&format!(
            "### {}. `{}` ({})\n- **Source**: `{}`\n- **Recipe**: {}\n- **In-Game Check**: {}\n- **Confirmation**: `unobserved`\n\n",
            i + 1,
            spec.filename,
            spec.axis,
            spec.source_fixture,
            spec.recipe,
            spec.checklist
        ));
    }

    let manifest = json!({
        "bundle_version": "cycle22-s4-phase1/v1",
        "parent_task": "2026-11-23-5125-product-entrypoint-and-save-wide-edit-symmetry-verification",
        "mini_spec": "2026-11-23-5129-consolidate-representative-edit-symmetry-suite-and-in-game-verification-bundle-slice4",
        "representative_cohort_count": 20,
        "representative_axes_count": 9,
        "bundle_save_count": BUNDLE_SPECS.len(),
        "game_confirmation": "unobserved",
        "saves": entries
    });

    write_new(
        &dir.join("manifest.json"),
        &serde_json::to_vec_pretty(&manifest).unwrap(),
    );
    write_new(&dir.join("README.md"), md.as_bytes());
}

fn recipe_rare_cap() -> Item {
    recipe_rare_cap_with_bonus(27)
}

fn recipe_rare_cap_with_bonus(bonus: i32) -> Item {
    let recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "cap",
        "kind": { "ManufactureRare": { "prefix_ids": [144, 304], "suffix_ids": [740, 402] } },
        "roll": { "RollAffixes": { "maximum": false, "slots": [{ "slot": 0, "values": [[1, bonus]] }] } },
        "item_level": 4
    }))
    .unwrap();
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&recipe, 3988250242)
        .expect("native rare cap manufactured through the product recipe");
    let (width, height) = get_item_size(&item.code);
    item.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(1, 0).unwrap(),
            ItemSize::new(width, height).unwrap(),
        )
        .unwrap(),
    );
    item.set_owner_bucket(0, 1, 1);
    item
}

fn recipe_normal_cap() -> Item {
    let recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "cap", "kind": "ManufactureNormal", "roll": "RollMinimum",
        "item_level": 6, "sockets": 2
    }))
    .unwrap();
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&recipe, 751292568)
        .expect("native Normal cap manufactured through the product recipe");
    item.set_owner_bucket(4, 0, 0);
    ItemEditor::new(&mut item).set_defense(5);
    ItemEditor::new(&mut item).set_durability(11, 12);
    let mut header = item.header.clone();
    header.flags = 8398864;
    ItemBuilder::with_item(item).header(header).build()
}

fn recipe_magic_ring() -> Item {
    recipe_magic_ring_with_graphics(0)
}

fn recipe_magic_ring_with_graphics(graphics: i32) -> Item {
    let recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "rin", "kind": { "ManufactureMagic": { "prefix_id": null, "suffix_id": 740 } },
        "roll": "RollMinimum", "item_level": 1, "graphics": graphics
    }))
    .unwrap();
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&recipe, 454902033)
        .expect("native Magic ring manufactured through the product recipe");
    item.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(7, 0).unwrap(),
            ItemSize::new(1, 1).unwrap(),
        )
        .unwrap(),
    );
    item.set_owner_bucket(0, 7, 1);
    item
}

fn recipe_jewel_cap() -> Item {
    let child0_recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "jew", "kind": { "ManufactureMagic": { "prefix_id": 415, "suffix_id": 232 } },
        "roll": { "RollAffixes": { "maximum": false, "slots": [
            { "slot": 0, "values": [[1,13]] }, { "slot": 1, "values": [[1,3]] }
        ] } }, "item_level": 5, "graphics": 0
    }))
    .unwrap();
    let child1_recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "jew", "kind": { "ManufactureMagic": { "prefix_id": null, "suffix_id": 239 } },
        "roll": "RollMinimum", "item_level": 1, "graphics": 4
    }))
    .unwrap();
    let host_recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "cap", "kind": "ManufactureNormal", "roll": "RollMinimum",
        "item_level": 6, "sockets": 2
    }))
    .unwrap();
    let mut child0 =
        d2r_core::projection::manufacture::manufacture_v3_item(&child0_recipe, 1951013352)
            .expect("first native jewel manufactured through the product recipe");
    child0.set_owner_bucket(0, 0, 6);
    let mut child1 =
        d2r_core::projection::manufacture::manufacture_v3_item(&child1_recipe, 2419603280)
            .expect("second native jewel manufactured through the product recipe");
    child1.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(1, 0).unwrap(),
            ItemSize::new(1, 1).unwrap(),
        )
        .unwrap(),
    );
    child1.set_owner_bucket(0, 0, 6);
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&host_recipe, 751292568)
        .expect("native socket host manufactured through the product recipe");
    item.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(1, 0).unwrap(),
            ItemSize::new(2, 2).unwrap(),
        )
        .unwrap(),
    );
    item.set_owner_bucket(0, 1, 1);
    ItemEditor::new(&mut item).set_defense(5);
    ItemEditor::new(&mut item).set_durability(12, 12);
    ItemEditor::new(&mut item).add_socketed_item(child0);
    ItemEditor::new(&mut item).add_socketed_item(child1);
    item
}

fn recipe_unique_coldkill() -> Item {
    recipe_unique_coldkill_with_bonus(161)
}

fn recipe_unique_coldkill_with_bonus(bonus: i32) -> Item {
    let recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "", "kind": { "ManufactureUnique": { "unique_id": 129 } },
        "roll": { "RollUnique": { "values": [[1,40],[2,15],[3,15],[4,30],[5,10],[6,10],[7,bonus]] } },
        "item_level": 52
    })).unwrap();
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&recipe, 3505484520)
        .expect("native Coldkill manufactured through the product recipe");
    item.set_owner_bucket(4, 0, 0);
    item.edit().set_durability(26, 28).commit();
    item
}

fn recipe_set_arctic_mitts() -> Item {
    let recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "",
        "kind": { "ManufactureSet": { "set_item_id": 57 } },
        "roll": "RollMinimum",
        "item_level": 40
    }))
    .unwrap();
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&recipe, 456936841)
        .expect("native Arctic Mitts manufactured through the product recipe");
    item.set_owner_bucket(4, 0, 0);
    item.edit().set_defense(10).set_durability(13, 18).commit();
    item
}

fn recipe_runeword_authority() -> Item {
    let recipe: ManufactureItemSpec = serde_json::from_value(json!({
        "code": "xrs", "kind": { "ManufactureRuneword": { "runeword_id": 2 } },
        "roll": "RollMaximum", "item_level": 49
    }))
    .unwrap();
    let mut item = d2r_core::projection::manufacture::manufacture_v3_item(&recipe, 2770279653)
        .expect("native Authority manufactured through the product recipe");
    item.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(2, 0).unwrap(),
            ItemSize::new(2, 3).unwrap(),
        )
        .unwrap(),
    );
    item.set_owner_bucket(4, 0, 0);
    ItemEditor::new(&mut item).set_defense(202);
    ItemEditor::new(&mut item).set_durability(50, 50);
    item
}

#[test]
fn rep_axis1_character_attributes_and_gf_padding_symmetry() {
    let h = HuffmanTree::new();

    for rel in [
        FIXTURE_NIGHTMARE_ENTERED,
        FIXTURE_DUAL_BARB,
        FIXTURE_DIABLO_KILLED,
        FIXTURE_RUNEWORD_CURE,
    ] {
        let orig = read_fixture(rel);
        let save_o = Save::from_bytes(&orig).unwrap();
        let map_o = map_core_sections(&orig).unwrap();
        let attrs_o = AttributeSection::parse(&orig, map_o.gf_pos, map_o.if_pos).unwrap();

        if rel == FIXTURE_NIGHTMARE_ENTERED || rel == FIXTURE_DUAL_BARB {
            assert_eq!(&orig[map_o.if_pos - 2..map_o.if_pos], &[0xFF, 0x01]);
        } else if rel == FIXTURE_DIABLO_KILLED {
            assert_eq!(&orig[map_o.if_pos - 2..map_o.if_pos], &[0xFE, 0x03]);
        }

        let fwd_dto = CharacterWireDto {
            name: Some("CycleTwenty".to_string()),
            level: Some(NumericOp::Set(55)),
            experience: attrs_o
                .entries
                .iter()
                .any(|e| e.stat_id == 13)
                .then_some(NumericOp::Set(75_000_000)),
            strength: Some(NumericOp::Add(15)),
            vitality: Some(NumericOp::Add(10)),
            gold_character: attrs_o
                .entries
                .iter()
                .any(|e| e.stat_id == 14)
                .then_some(NumericOp::Set(120_000)),
            gold_stash: attrs_o
                .entries
                .iter()
                .any(|e| e.stat_id == 15)
                .then_some(NumericOp::Set(300_000)),
            stat_points: attrs_o
                .entries
                .iter()
                .any(|e| e.stat_id == 4)
                .then_some(NumericOp::Set(20)),
            ..Default::default()
        };
        let fwd_c = CharacterMutationContract::try_from(fwd_dto).unwrap();
        let fwd = try_apply_character_mutation(&orig, &fwd_c, &h).unwrap();
        assert_save_integrity(&fwd);
        assert_eq!(fwd[CHAR_LEVEL_OFFSET], 55);

        if rel == FIXTURE_NIGHTMARE_ENTERED {
            emit_bundle_save("01_char_level55_stats_gold_NightmareEntered.d2s", &fwd);
        }

        let inv_dto = build_char_dto_from_attrs(save_o.header.char_name, &attrs_o, false);
        let inv_c = CharacterMutationContract::try_from(inv_dto).unwrap();
        let inv = try_apply_character_mutation(&fwd, &inv_c, &h).unwrap();
        assert_eq!(inv, orig, "{rel}: Axis 1 character inverse must be 0-diff");
    }
}

#[test]
fn rep_axis2_skills_respec_and_warlock_class7_symmetry() {
    let h = HuffmanTree::new();

    // 1. Radament -> SkillBookUsed and Izual -> SkillFromTyrael stat 5 progression checks
    for (pre_rel, post_rel, expected_pre, expected_post) in [
        (FIXTURE_RADAMENT, FIXTURE_SKILL_BOOK, 2, 3),
        (FIXTURE_IZUAL, FIXTURE_TYRAEL_SKILL, 2, 4),
    ] {
        let pre = read_fixture(pre_rel);
        let post = read_fixture(post_rel);
        let m_pre = map_core_sections(&pre).unwrap();
        let m_post = map_core_sections(&post).unwrap();
        assert_eq!(
            AttributeSection::parse(&pre, m_pre.gf_pos, m_pre.if_pos)
                .unwrap()
                .actual_value(5, true),
            Some(expected_pre)
        );
        assert_eq!(
            AttributeSection::parse(&post, m_post.gf_pos, m_post.if_pos)
                .unwrap()
                .actual_value(5, true),
            Some(expected_post)
        );
    }

    // 2. Respec + exact reallocation on NightmareEntered (Druid) and DualBarb_Baraya (Assassin)
    for (rel, class_id, base_id, expected_spent) in [
        (FIXTURE_NIGHTMARE_ENTERED, 5u8, 221u32, 40u32),
        (FIXTURE_DUAL_BARB, 6u8, 251u32, 33u32),
    ] {
        let orig = read_fixture(rel);
        let m_o = map_core_sections(&orig).unwrap();
        let attrs_o = AttributeSection::parse(&orig, m_o.gf_pos, m_o.if_pos).unwrap();
        let sec_o =
            parse_raw_skill_section(&orig, m_o.if_pos, m_o.jm_positions.first().copied()).unwrap();
        let orig_unspent = attrs_o.actual_value(5, true).unwrap_or(0).max(0) as u8;
        let spent: u32 = sec_o.iter_skills(base_id).map(|s| s.level as u32).sum();
        assert_eq!(spent, expected_spent);

        let respec_c = SkillBoundaryValidator::validate(
            &SkillWireDto {
                respec: Some(true),
                ..Default::default()
            },
            class_id,
            Some(&sec_o),
            orig_unspent,
        )
        .unwrap();
        let respec_bytes = try_apply_skill_mutation(&orig, &respec_c, &h).unwrap();
        assert_save_integrity(&respec_bytes);
        if rel == FIXTURE_NIGHTMARE_ENTERED {
            emit_bundle_save(
                "02_skills_respec_refund40_NightmareEntered.d2s",
                &respec_bytes,
            );
        }

        let m_r = map_core_sections(&respec_bytes).unwrap();
        let attrs_r = AttributeSection::parse(&respec_bytes, m_r.gf_pos, m_r.if_pos).unwrap();
        let sec_r =
            parse_raw_skill_section(&respec_bytes, m_r.if_pos, m_r.jm_positions.first().copied())
                .unwrap();
        assert!(sec_r.0.iter().all(|&lvl| lvl == 0));
        assert_eq!(
            attrs_r.actual_value(5, true),
            Some((orig_unspent as u32 + spent) as i32)
        );

        let inv_dto = SkillWireDto {
            skills: sec_o
                .iter_skills(base_id)
                .filter(|s| s.level > 0)
                .map(|s| SkillOpWireDto::new(s.skill_id, NumericOp::Set(s.level)))
                .collect(),
            skill_points: Some(NumericOp::Set(orig_unspent)),
            respec: None,
        };
        let inv_c = SkillBoundaryValidator::validate(
            &inv_dto,
            class_id,
            Some(&sec_r),
            (orig_unspent as u32 + spent) as u8,
        )
        .unwrap();
        let inv = try_apply_skill_mutation(&respec_bytes, &inv_c, &h).unwrap();
        let m_i = map_core_sections(&inv).unwrap();
        assert_eq!(
            orig[m_o.if_pos..m_o.jm_positions[0]],
            inv[m_i.if_pos..m_i.jm_positions[0]]
        );
        assert_eq!(orig[m_o.jm_positions[0]..], inv[m_i.jm_positions[0]..]);
    }

    // 3. Warlock Class 7 contract
    assert_eq!(class_id_to_code(7), "war");
    assert_eq!(class_base_skill_id(7), Some(373));
    assert!(
        SkillBoundaryValidator::validate(
            &SkillWireDto {
                skills: vec![
                    SkillOpWireDto::new(373, NumericOp::Set(10)),
                    SkillOpWireDto::new(382, NumericOp::Set(5)),
                ],
                skill_points: Some(NumericOp::Set(2)),
                respec: None,
            },
            7,
            None,
            15,
        )
        .is_ok()
    );
}

#[test]
fn rep_axis3_waypoints_normal_nightmare_and_relocated_ws_symmetry() {
    let nm_orig = read_fixture(FIXTURE_NIGHTMARE_ENTERED);
    assert_eq!(nm_orig[271], 0);
    let prog = Progression::from_bytes(&nm_orig, true).value.unwrap();
    assert!(prog.waypoints.is_expansion());
    assert_eq!(
        prog.waypoints
            .waypoints()
            .iter()
            .filter(|w| w.is_active())
            .count(),
        33
    );

    let m_o = map_core_sections(&nm_orig).unwrap();
    let ws_pos = m_o.ws_pos.unwrap();
    let w4_pos = m_o.w4_pos.unwrap();

    let nm_c = WaypointMutationContract::try_from(WaypointWireDto {
        unlock_all: true,
        difficulty: Some(1),
        ..Default::default()
    })
    .unwrap();
    let nm_mut = try_apply_waypoint_mutation(&nm_orig, &nm_c).unwrap();
    assert_save_integrity(&nm_mut);
    emit_bundle_save(
        "03_waypoints_nightmare_unlocked_NightmareEntered.d2s",
        &nm_mut,
    );

    assert_eq!(
        WaypointSet::from_section_bytes(&nm_mut[ws_pos..w4_pos], 0, true)
            .waypoints()
            .iter()
            .filter(|w| w.is_active())
            .count(),
        33
    );
    assert_eq!(
        WaypointSet::from_section_bytes(&nm_mut[ws_pos..w4_pos], 1, true)
            .waypoints()
            .iter()
            .filter(|w| w.is_active())
            .count(),
        39
    );
    assert_eq!(nm_orig[PROGRESS_FLAG_OFFSET], nm_mut[PROGRESS_FLAG_OFFSET]);
    assert_eq!(nm_orig[w4_pos..], nm_mut[w4_pos..]);
}

#[test]
fn rep_axis4_product_item_single_and_batch_mutation_symmetry() {
    let h = HuffmanTree::new();
    let orig = read_fixture(FIXTURE_BLOOD_RAVEN);
    let stream_o = PlayerItemStream::read(&orig, &h).unwrap();
    let orig_def = stream_o.items[10].defense.unwrap();
    let orig_dur = stream_o.items[10].current_durability.unwrap();

    // 1. Reversible single-item mutation via SaveMutationPipeline
    let fwd_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(10),
            defense: Some(NumericOp::Set(orig_def + 5)),
            durability: Some(NumericOp::Set(orig_dur - 2)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let fwd_c = SaveMutationValidator::validate(&fwd_dto, &orig, &h).unwrap();
    let fwd = SaveMutationPipeline::execute(&orig, &fwd_c, &h).unwrap();
    assert_save_integrity(&fwd);
    let changed = PlayerItemStream::read(&fwd, &h).unwrap();
    assert_eq!(changed.items[10].defense, Some(orig_def + 5));
    assert_eq!(changed.items[10].current_durability, Some(orig_dur - 2));

    let inv_dto = SaveMutationDto {
        items: vec![ItemWireDto {
            target: ItemTarget::by_index(10),
            defense: Some(NumericOp::Set(orig_def)),
            durability: Some(NumericOp::Set(orig_dur)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let inv_c = SaveMutationValidator::validate(&inv_dto, &fwd, &h).unwrap();
    let inv = SaveMutationPipeline::execute(&fwd, &inv_c, &h).unwrap();
    assert_eq!(inv, orig, "Axis 4 single-item inverse must be 0-diff");

    // 2. Combined single + batch mutation for bundle 04 + Nihlathak & Larzuk checks
    let batch_c = BatchItemContract::from(BatchItemWireDto {
        repair_all: Some(true),
        identify_all: Some(true),
        socket_all: None,
    });
    let bundle04 = try_apply_batch_item_mutation(&fwd, &batch_c, &h).unwrap();
    assert_save_integrity(&bundle04);
    let repaired = PlayerItemStream::read(&bundle04, &h).unwrap();
    let cap = &repaired.items[10];
    assert_eq!(cap.defense, Some(11));
    assert_eq!(
        (cap.current_durability, cap.max_durability),
        (Some(12), Some(12))
    );
    assert!(cap.is_identified);
    emit_bundle_save("04_item_single_and_batch_mutated_BloodRaven.d2s", &bundle04);

    for rel in [FIXTURE_NIHLATHAK, FIXTURE_LARZUK_SOCKET] {
        let bytes = read_fixture(rel);
        let repaired = try_apply_batch_item_mutation(&bytes, &batch_c, &h).unwrap();
        assert_save_integrity(&repaired);
        let stream_r = PlayerItemStream::read(&repaired, &h).unwrap();
        assert_eq!(stream_r.dialect, ItemStreamDialect::D2rV3);
        assert!(
            stream_r
                .items
                .iter()
                .filter(|it| !it.header.is_compact)
                .all(|it| it.header.is_identified)
        );
    }
}

#[test]
fn rep_axis5_v3_container_placement_inv_stash_cube_symmetry() {
    let h = HuffmanTree::new();
    let orig = read_fixture(FIXTURE_BLOOD_RAVEN);
    let stream_o = PlayerItemStream::read(&orig, &h).unwrap();

    // Move scroll idx 12 to Stash (page 4) and potion idx 4 to Cube (page 3)
    let mut grid = InventoryGrid::new_stash();
    for (i, item) in stream_o.items.iter().enumerate() {
        if i != 12 && item.header.mode == 0 && item.header.page == 4 {
            let (w, height) = get_item_size(&item.code);
            assert!(grid.occupy(item.header.x, item.header.y, w, height));
        }
    }
    let (w12, h12) = get_item_size(&stream_o.items[12].code);
    let (sx, sy) = grid.find_free_slot(w12, h12).unwrap();

    let mut items = stream_o.items.clone();
    let old12_pos = (items[12].header.x, items[12].header.y);
    let old12_bucket = (
        items[12].header.page,
        items[12].header.location,
        items[12].header.mode,
    );
    let old4_pos = (items[4].header.x, items[4].header.y);
    let old4_bucket = (
        items[4].header.page,
        items[4].header.location,
        items[4].header.mode,
    );

    items[12].set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(sx, sy).unwrap(),
            ItemSize::new(w12, h12).unwrap(),
        )
        .unwrap(),
    );
    items[12].set_owner_bucket(4, 0, 0);

    let (w4, h4) = get_item_size(&items[4].code);
    items[4].set_cube_placement(CubePlacement::new(0, 0, ItemSize::new(w4, h4).unwrap()).unwrap());

    let placement_start = (W::FLAGS + W::VERSION_EXTENSION + W::VERSION_LOW) as usize;
    let placement_end = placement_start + (W::MODE + 3 * W::POSITION + W::STORED_IN) as usize;
    assert_eq!((placement_start, placement_end), (35, 53));

    let fwd = rebuild_item_section(&orig, &items, &h, false).unwrap();
    assert_save_integrity(&fwd);
    emit_bundle_save(
        "05_item_container_relocated_inv_stash_cube_BloodRaven.d2s",
        &fwd,
    );

    let parsed_f = PlayerItemStream::read(&fwd, &h).unwrap();
    assert_eq!(parsed_f.items[12].header.page, 4);
    assert_eq!(
        parsed_f.items[12]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .stored_in,
        Some(5)
    );
    assert_eq!(parsed_f.items[4].header.page, 3);
    assert_eq!(
        parsed_f.items[4]
            .body
            .d2r_v3_auxiliary
            .as_ref()
            .unwrap()
            .stored_in,
        Some(4)
    );

    let mut restored = parsed_f.items;
    restored[12].set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(old12_pos.0, old12_pos.1).unwrap(),
            ItemSize::new(w12, h12).unwrap(),
        )
        .unwrap(),
    );
    restored[12].set_owner_bucket(old12_bucket.0, old12_bucket.1, old12_bucket.2);
    restored[4].set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(old4_pos.0, old4_pos.1).unwrap(),
            ItemSize::new(w4, h4).unwrap(),
        )
        .unwrap(),
    );
    restored[4].set_owner_bucket(old4_bucket.0, old4_bucket.1, old4_bucket.2);

    let inv = rebuild_item_section(&fwd, &restored, &h, false).unwrap();
    assert_eq!(
        inv, orig,
        "Axis 5 container relocation inverse must be 0-diff"
    );
}

#[test]
fn rep_axis6_socket_child_remove_and_restore_symmetry() {
    let h = HuffmanTree::new();

    // 1. Player socketed claw (idx 31 on BloodRaven: 272 -> 192 -> 272 bits)
    let orig = read_fixture(FIXTURE_BLOOD_RAVEN);
    let stream_o = PlayerItemStream::read(&orig, &h).unwrap();
    assert_eq!(stream_o.items[31].socketed_items.len(), 1);
    let mut items = stream_o.items.clone();
    let removed_children = ItemEditor::new(&mut items[31]).remove_socketed_items();
    assert_eq!(removed_children.len(), 1);
    assert_eq!(items[31].to_bits_d2r_v3(&h).unwrap().len(), 192);

    let unsocketed_save = rebuild_item_section(&orig, &items, &h, false).unwrap();
    assert_save_integrity(&unsocketed_save);
    emit_bundle_save(
        "06_item_socket_unsocketed_and_resocketed_BloodRaven.d2s",
        &unsocketed_save,
    );

    for child in removed_children {
        ItemEditor::new(&mut items[31]).add_socketed_item(child);
    }
    let resocketed_save = rebuild_item_section(&unsocketed_save, &items, &h, false).unwrap();
    assert_eq!(
        resocketed_save, orig,
        "Axis 6 player socket inverse must be 0-diff"
    );

    // 2. Mercenary 2-rune socketed helm (`fhl` on ColdMercLvl21)
    let cold = read_fixture(FIXTURE_COLD_MERC);
    let m_c = map_core_sections(&cold).unwrap();
    let ms_c = MercenaryState::from_save(
        &cold,
        Some(&cold[m_c.w4_pos.unwrap()..m_c.gf_pos]),
        ItemStreamDialect::D2rV3,
    );
    let s_c = PlayerItemStream::read(&cold, &h).unwrap();
    let merc_c = collect_mercenary_items(&cold, &m_c, &h, &s_c);
    let helm_idx = merc_c
        .items
        .iter()
        .position(|it| it.code.trim() == "fhl")
        .unwrap();
    assert_eq!(merc_c.items[helm_idx].socketed_items.len(), 2);

    let mut merc_items = merc_c.items.clone();
    let removed_runes = ItemEditor::new(&mut merc_items[helm_idx]).remove_socketed_items();
    assert_eq!(removed_runes.len(), 2);
    let cold_unsock =
        rebuild_mercenary_section(&cold, &ms_c, &merc_items, true, &h, false).unwrap();
    assert_save_integrity(&cold_unsock);

    for rune in removed_runes {
        ItemEditor::new(&mut merc_items[helm_idx]).add_socketed_item(rune);
    }
    let cold_restored =
        rebuild_mercenary_section(&cold_unsock, &ms_c, &merc_items, true, &h, false).unwrap();
    assert_eq!(
        cold_restored, cold,
        "Axis 6 merc socket inverse must be 0-diff"
    );
}

#[test]
fn rep_axis7_mercenary_section_edit_and_anchored_discovery_symmetry() {
    let h = HuffmanTree::new();

    for (rel, expected_count) in [
        (FIXTURE_ROGUE_CAP_BOW_ARMOR, 3usize),
        (FIXTURE_MERC_HIRED, 1usize),
        (FIXTURE_COLD_MERC, 2usize),
        (FIXTURE_DUAL_BARB, 4usize),
        (FIXTURE_TWO_HANDED_BARB, 3usize),
    ] {
        let orig = read_fixture(rel);
        let m_o = map_core_sections(&orig).unwrap();
        let w4_pos = m_o.w4_pos.unwrap();
        let kf_pos = m_o.kf_pos.unwrap();
        assert!(MercenaryFooter::from_bytes(&orig[kf_pos..]).is_standard());
        let s_o = PlayerItemStream::read(&orig, &h).unwrap();
        let ms = MercenaryState::from_save(&orig, Some(&orig[w4_pos..m_o.gf_pos]), s_o.dialect);
        let merc = collect_mercenary_items(&orig, &m_o, &h, &s_o);
        assert_eq!(merc.evidence.status, "ok");
        assert_eq!(merc.items.len(), expected_count);

        let rt = rebuild_mercenary_section(&orig, &ms, &merc.items, true, &h, false).unwrap();
        assert_eq!(rt, orig, "{rel}: merc identity roundtrip must be 0-diff");
    }

    // Merc armor defense edit + 0-diff inverse on Rogue_CapBowArmor and DualBarb_Baraya
    for rel in [FIXTURE_ROGUE_CAP_BOW_ARMOR, FIXTURE_DUAL_BARB] {
        let orig = read_fixture(rel);
        let m_o = map_core_sections(&orig).unwrap();
        let ms = MercenaryState::from_save(
            &orig,
            Some(&orig[m_o.w4_pos.unwrap()..m_o.gf_pos]),
            ItemStreamDialect::D2rV3,
        );
        let s_o = PlayerItemStream::read(&orig, &h).unwrap();
        let merc = collect_mercenary_items(&orig, &m_o, &h, &s_o);
        let idx = merc
            .items
            .iter()
            .position(|it| it.defense.is_some())
            .unwrap();
        let orig_def = merc.items[idx].defense.unwrap();

        let mut fwd_items = merc.items.clone();
        {
            let mut ed = ItemEditor::new(&mut fwd_items[idx]);
            ed.set_defense(orig_def + 11);
            ed.commit();
        }
        let fwd = rebuild_mercenary_section(&orig, &ms, &fwd_items, true, &h, false).unwrap();
        assert_save_integrity(&fwd);
        if rel == FIXTURE_DUAL_BARB {
            let map = map_core_sections(&fwd).unwrap();
            let player = PlayerItemStream::read(&fwd, &h).unwrap();
            let edited = collect_mercenary_items(&fwd, &map, &h, &player);
            assert_eq!(edited.items.len(), 4);
            assert_eq!(edited.items[idx].code.trim(), "chn");
            assert_eq!(edited.items[idx].defense, Some(85));
            emit_bundle_save("07_mercenary_equipment_upgraded_DualBarb_Baraya.d2s", &fwd);
        }

        let mut inv_items = fwd_items;
        {
            let mut ed = ItemEditor::new(&mut inv_items[idx]);
            ed.set_defense(orig_def);
            ed.commit();
        }
        let inv = rebuild_mercenary_section(&fwd, &ms, &inv_items, true, &h, false).unwrap();
        assert_eq!(
            inv, orig,
            "{rel}: Axis 7 merc defense inverse must be 0-diff"
        );
    }

    // Anchored section discovery collision check
    let rogue = read_fixture(FIXTURE_ROGUE_CAP_BOW_ARMOR);
    let base_map = map_core_sections(&rogue).unwrap();
    for tag in [&b"w4"[..], &b"jf"[..], &b"kf"[..], &b"lf"[..]] {
        let mut by_name = rogue.clone();
        by_name[CHAR_NAME_OFFSET..CHAR_NAME_OFFSET + tag.len()].copy_from_slice(tag);
        let m = map_core_sections(&by_name).unwrap();
        assert_eq!(
            (m.w4_pos, m.jf_pos, m.kf_pos, m.lf_pos),
            (
                base_map.w4_pos,
                base_map.jf_pos,
                base_map.kf_pos,
                base_map.lf_pos
            )
        );
    }
}

fn assert_crafted_product_symmetry(carrier: &[u8], huffman: &HuffmanTree) {
    let original = PlayerItemStream::read(carrier, huffman).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    assert!(original.diagnostics.is_empty());
    let item_index = original.items.len();
    let original_tail = original.items.last().unwrap().range.end as usize / 8;
    let count_offset = original.items[0].range.start as usize / 8 - 2;
    let spec = ManufactureItemSpec {
        code: "rin".into(),
        kind: ManufactureKind::ManufactureCrafted {
            recipe_id: 80,
            prefix_ids: vec![214],
            suffix_ids: vec![378],
        },
        roll: ManufactureRollPolicy::RollMaximum,
        item_level: Some(20),
        quantity: None,
        ethereal: false,
        sockets: None,
        staffmods: Vec::new(),
        automagic_row_id: None,
        graphics: None,
    };
    let manufacture = |spec| UiIntent::ManufactureItem {
        spec,
        target_container: ShopSpawnTarget::SpawnInventory,
    };
    let mut session = EditorSession::from_bytes(carrier, "crafted-carrier.d2s").unwrap();
    let wrong_base = ManufactureItemSpec {
        code: "amu".into(),
        ..spec.clone()
    };
    let rejected = session.apply_intent(manufacture(wrong_base));
    assert!(!rejected.ok);
    assert_eq!(
        rejected.rejection.unwrap().raw_code,
        "ineligible_crafted_base"
    );
    assert_eq!(session.to_save_bytes().unwrap(), carrier);

    let result = session.apply_intent(manufacture(spec));
    assert!(result.ok, "{:?}", result.rejection);
    let manufactured = session.to_save_bytes().unwrap();
    let assert_ring = |bytes: &[u8], suffix, strength, width| {
        assert_save_integrity(bytes);
        let parsed = PlayerItemStream::read(bytes, huffman).unwrap();
        assert_eq!(parsed.dialect, ItemStreamDialect::D2rV3);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.items.len(), item_index + 1);
        let ring = &parsed.items[item_index];
        assert_eq!(ring.code.trim(), "rin");
        assert_eq!(ring.header.quality, Some(ItemQuality::Crafted));
        assert_eq!(
            ring.rare_affixes,
            [Some(214), suffix, None, None, None, None]
        );
        assert_eq!(ring.range.start as usize / 8, original_tail);
        assert_eq!(ring.range.end - ring.range.start, width);

        // Recipe 80 contributes strength, life and life steal. Affixes 214 and 378 add stamina and strength.
        let rows: Vec<_> = ring
            .properties
            .iter()
            .filter(|row| row.stat_id != 511)
            .map(|row| (row.stat_id, row.param, row.value, row.raw_value))
            .collect();
        assert_eq!(
            rows,
            [
                (0, 0, strength, 32 + strength),
                (7, 0, 20, 52),
                (11, 0, 20, 52),
                (60, 0, 3, 3)
            ]
        );
        let ring_end = ring.range.end as usize / 8;
        assert_eq!(&bytes[..8], &carrier[..8]);
        assert_eq!(&bytes[16..count_offset], &carrier[16..count_offset]);
        assert_eq!(
            &bytes[count_offset + 2..original_tail],
            &carrier[count_offset + 2..original_tail]
        );
        assert_eq!(&bytes[ring_end..], &carrier[original_tail..]);
        ring.header.id.expect("Crafted ring has a saved ID")
    };
    let id = assert_ring(&manufactured, Some(378), 7, 248);

    let affix_edit = |affix_id| UiIntent::SetItemAffixSlot {
        item_index: item_index as i32,
        slot_index: 1,
        affix_id,
        apply_effects: true,
    };
    let mut reopened = EditorSession::from_bytes(&manufactured, "manufactured.d2s").unwrap();
    let removed = reopened.apply_intent(affix_edit(None));
    assert!(removed.ok, "{:?}", removed.rejection);
    let without_suffix = reopened.to_save_bytes().unwrap();
    assert_eq!(assert_ring(&without_suffix, None, 5, 240), id);

    let mut reopened = EditorSession::from_bytes(&without_suffix, "cleared.d2s").unwrap();
    let reapplied = reopened.apply_intent(affix_edit(Some(378)));
    assert!(reapplied.ok, "{:?}", reapplied.rejection);
    assert_eq!(reopened.to_save_bytes().unwrap(), manufactured);
    let deleted = reopened.apply_intent(UiIntent::DeleteItem {
        item_index: item_index as i32,
    });
    assert!(deleted.ok, "{:?}", deleted.rejection);
    assert_eq!(reopened.to_save_bytes().unwrap(), carrier);
}

#[test]
fn rep_axis8_source_free_manufacturing_all_families_symmetry() {
    let h = HuffmanTree::new();

    // 1. V3 Normal, Magic, Rare on BloodRaven + Socketed Jewel Cap on Rogue_Stats_Verify
    for (rel, idx, expected_range, build_fn) in [
        (
            FIXTURE_BLOOD_RAVEN,
            10usize,
            (8296u64, 8592u64),
            recipe_rare_cap as fn() -> Item,
        ),
        (
            FIXTURE_BLOOD_RAVEN,
            11usize,
            (8592u64, 8760u64),
            recipe_normal_cap as fn() -> Item,
        ),
        (
            FIXTURE_BLOOD_RAVEN,
            14usize,
            (8992u64, 9168u64),
            recipe_magic_ring as fn() -> Item,
        ),
        (
            FIXTURE_ROGUE_STATS_VERIFY,
            6usize,
            (8072u64, 8664u64),
            recipe_jewel_cap as fn() -> Item,
        ),
    ] {
        let orig = read_fixture(rel);
        let stream = PlayerItemStream::read(&orig, &h).unwrap();
        assert_eq!(
            (stream.items[idx].range.start, stream.items[idx].range.end),
            expected_range
        );
        let expected_bits = range_bits(&orig, stream.items[idx].range);
        let built = build_fn();
        assert!(built.bits.is_empty());
        assert_eq!(built.to_bits_d2r_v3(&h).unwrap(), expected_bits);
        assert_eq!(
            built.socketed_items.len(),
            stream.items[idx].socketed_items.len()
        );
        for (child, original_child) in built
            .socketed_items
            .iter()
            .zip(&stream.items[idx].socketed_items)
        {
            assert_eq!(
                child.to_bits_d2r_v3(&h).unwrap(),
                range_bits(&orig, original_child.range)
            );
        }

        if rel == FIXTURE_BLOOD_RAVEN && idx == 14 {
            let wrong = recipe_magic_ring_with_graphics(4)
                .to_bits_d2r_v3(&h)
                .unwrap();
            assert_eq!(wrong.len(), expected_bits.len());
            assert_eq!(
                wrong
                    .iter()
                    .zip(&expected_bits)
                    .filter(|(a, b)| a != b)
                    .count(),
                1
            );
        }

        if rel == FIXTURE_BLOOD_RAVEN && idx == 10 {
            let wrong_roll = recipe_rare_cap_with_bonus(26);
            let wrong_bits = wrong_roll.to_bits_d2r_v3(&h).unwrap();
            assert_eq!(wrong_bits.len(), expected_bits.len());
            assert_eq!(
                wrong_bits
                    .iter()
                    .zip(&expected_bits)
                    .filter(|(a, b)| a != b)
                    .count(),
                1,
                "a one-bit wrong roll must fail the native full-span oracle"
            );
        }

        let mut remaining = stream.items.clone();
        remaining.remove(idx);
        let removed = rebuild_item_section(&orig, &remaining, &h, false).unwrap();
        let mut reinserted = PlayerItemStream::read(&removed, &h).unwrap().items;
        reinserted.insert(idx, built);
        let restored = rebuild_item_section(&removed, &reinserted, &h, false).unwrap();
        assert_eq!(restored, orig);
    }

    // 2. V3 Set Arctic Mitts (tgl) and Unique Coldkill (9ha)
    for (rel, build_fn) in [
        (
            FIXTURE_SET_ARCTIC_MITTS,
            recipe_set_arctic_mitts as fn() -> Item,
        ),
        (
            FIXTURE_UNIQUE_COLDKILL,
            recipe_unique_coldkill as fn() -> Item,
        ),
    ] {
        let orig = read_fixture(rel);
        let stream = PlayerItemStream::read(&orig, &h).unwrap();
        let expected_bits = range_bits(&orig, stream.items[0].range);
        let built = build_fn();
        assert!(built.bits.is_empty());
        assert_eq!(built.to_bits_d2r_v3(&h).unwrap(), expected_bits);

        if rel == FIXTURE_UNIQUE_COLDKILL {
            let wrong = recipe_unique_coldkill_with_bonus(160)
                .to_bits_d2r_v3(&h)
                .unwrap();
            assert_eq!(wrong.len(), expected_bits.len());
            assert_eq!(
                wrong
                    .iter()
                    .zip(&expected_bits)
                    .filter(|(a, b)| a != b)
                    .count(),
                2
            );
        }
        {
            let mut remaining = stream.items.clone();
            remaining.remove(0);
            let removed = rebuild_item_section(&orig, &remaining, &h, false).unwrap();
            let mut reinserted = PlayerItemStream::read(&removed, &h).unwrap().items;
            reinserted.insert(0, built);
            assert_eq!(
                rebuild_item_section(&removed, &reinserted, &h, false).unwrap(),
                orig,
                "product-manufactured template must restore the complete native save"
            );
        }
    }

    // 3. Runeword Authority (560-bit + 3 ordered rune children on amazon_v105_slice2_equipment)
    let auth_orig = read_fixture(FIXTURE_V3_AUTHORITY);
    let auth_stream = PlayerItemStream::read(&auth_orig, &h).unwrap();
    assert_eq!(auth_stream.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(
        (
            auth_stream.items[13].range.start,
            auth_stream.items[13].range.end
        ),
        (9240, 9800)
    );
    let auth_expected_bits = range_bits(&auth_orig, auth_stream.items[13].range);
    let auth_built = recipe_runeword_authority();
    assert_eq!(auth_built.to_bits_d2r_v3(&h).unwrap(), auth_expected_bits);
    assert_eq!(
        auth_built.socketed_items.len(),
        auth_stream.items[13].socketed_items.len()
    );
    for (child, original_child) in auth_built
        .socketed_items
        .iter()
        .zip(&auth_stream.items[13].socketed_items)
    {
        assert_eq!(
            child.to_bits_d2r_v3(&h).unwrap(),
            range_bits(&auth_orig, original_child.range)
        );
    }
    let mut auth_rem = auth_stream.items.clone();
    auth_rem.remove(13);
    let auth_removed = rebuild_item_section(&auth_orig, &auth_rem, &h, false).unwrap();
    let mut auth_reins = PlayerItemStream::read(&auth_removed, &h).unwrap().items;
    auth_reins.insert(13, auth_built);
    let auth_restored = rebuild_item_section(&auth_removed, &auth_reins, &h, false).unwrap();
    assert_eq!(auth_restored, auth_orig);
    emit_bundle_save(
        "09_manufactured_runeword_authority_slice2_equipment.d2s",
        &auth_restored,
    );

    // 4. Emit bundle 08: FreshStart carrying manufactured Set Arctic Mitts, Unique Coldkill, and Rare Cap in Stash
    let fresh = read_fixture(FIXTURE_FRESH_START);
    assert_crafted_product_symmetry(&fresh, &h);
    let mut fresh_items = PlayerItemStream::read(&fresh, &h).unwrap().items;
    let mut set_it = recipe_set_arctic_mitts();
    set_it.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(0, 0).unwrap(),
            ItemSize::new(2, 2).unwrap(),
        )
        .unwrap(),
    );
    set_it.set_owner_bucket(4, 0, 0);

    let mut uniq_it = recipe_unique_coldkill();
    uniq_it.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(2, 0).unwrap(),
            ItemSize::new(1, 3).unwrap(),
        )
        .unwrap(),
    );
    uniq_it.set_owner_bucket(4, 0, 0);

    let mut rare_it = recipe_rare_cap();
    rare_it.set_placement(
        InventoryPlacement::new(
            InventoryCoordinate::new(4, 0).unwrap(),
            ItemSize::new(2, 2).unwrap(),
        )
        .unwrap(),
    );
    rare_it.set_owner_bucket(4, 0, 0);

    fresh_items.push(set_it);
    fresh_items.push(uniq_it);
    fresh_items.push(rare_it);
    let carrier = rebuild_item_section(&fresh, &fresh_items, &h, false).unwrap();
    let carrier_dto = SaveMutationDto {
        character: Some(CharacterWireDto {
            name: Some("ForgeCarrier".to_string()),
            level: Some(NumericOp::Set(55)),
            strength: Some(NumericOp::Set(120)),
            dexterity: Some(NumericOp::Set(120)),
            vitality: Some(NumericOp::Set(150)),
            ..Default::default()
        }),
        waypoints: Some(WaypointWireDto {
            unlock_all: true,
            difficulty: Some(0),
            ..Default::default()
        }),
        skills: Some(SkillWireDto {
            skills: vec![SkillOpWireDto::new(251, NumericOp::Set(10))],
            skill_points: Some(NumericOp::Set(5)),
            respec: None,
        }),
        ..Default::default()
    };
    let carrier_c = SaveMutationValidator::validate(&carrier_dto, &carrier, &h).unwrap();
    let bundle08 = SaveMutationPipeline::execute(&carrier, &carrier_c, &h).unwrap();
    assert_save_integrity(&bundle08);
    let restored = PlayerItemStream::read(&bundle08, &h).unwrap();
    assert_eq!(restored.items.len(), 11);
    for (item, expected_code, expected_x) in [
        (&restored.items[8], "tgl", 0),
        (&restored.items[9], "9ha", 2),
        (&restored.items[10], "cap", 4),
    ] {
        assert_eq!(item.code.trim(), expected_code);
        assert_eq!((item.page, item.x, item.y), (4, expected_x, 0));
        assert_eq!(
            item.body.d2r_v3_auxiliary.as_ref().unwrap().stored_in,
            Some(5)
        );
        assert!(item.is_identified && item.properties_complete);
    }
    emit_bundle_save(
        "08_manufactured_unique_set_rare_carrier_FreshStart.d2s",
        &bundle08,
    );
}

#[test]
fn rep_axis9_atomic_multi_section_composite_transaction_symmetry() {
    let h = HuffmanTree::new();

    for (rel, expected_merc_count) in [
        (FIXTURE_ROGUE_CAP_BOW_ARMOR, 3usize),
        (FIXTURE_MERC_HIRED, 1usize),
    ] {
        let orig = read_fixture(rel);
        let save_o = Save::from_bytes(&orig).unwrap();
        let m_o = map_core_sections(&orig).unwrap();
        let attrs_o = AttributeSection::parse(&orig, m_o.gf_pos, m_o.if_pos).unwrap();
        let stream_o = PlayerItemStream::read(&orig, &h).unwrap();
        let target_idx = stream_o
            .items
            .iter()
            .position(|it| !it.header.is_compact && it.defense.is_some())
            .unwrap();
        let orig_def = stream_o.items[target_idx].defense.unwrap();
        let base_id = class_base_skill_id(save_o.header.char_class).unwrap();
        let sec_o =
            parse_raw_skill_section(&orig, m_o.if_pos, m_o.jm_positions.first().copied()).unwrap();
        let orig_skill0 = sec_o.get_level(base_id, base_id);

        let mut fwd_char = build_char_dto_from_attrs("CompositeS4".to_string(), &attrs_o, false);
        fwd_char.level = Some(NumericOp::Set(35));
        fwd_char.strength = Some(NumericOp::Add(10));

        let fwd_dto = SaveMutationDto {
            character: Some(fwd_char),
            waypoints: Some(WaypointWireDto {
                unlock_all: false,
                difficulty: Some(0),
                activate_waypoints: vec!["Act 1 - Town".to_string()],
            }),
            skills: Some(SkillWireDto {
                skills: vec![SkillOpWireDto::new(base_id, NumericOp::Set(14))],
                skill_points: attrs_o
                    .entries
                    .iter()
                    .any(|e| e.stat_id == 5)
                    .then_some(NumericOp::Set(6)),
                respec: None,
            }),
            batch_items: None,
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(target_idx),
                defense: Some(NumericOp::Set(orig_def + 8)),
                ..Default::default()
            }],
        };
        let fwd_c = SaveMutationValidator::validate(&fwd_dto, &orig, &h).unwrap();
        let fwd = SaveMutationPipeline::execute(&orig, &fwd_c, &h).unwrap();
        assert_save_integrity(&fwd);

        let m_f = map_core_sections(&fwd).unwrap();
        let stream_f = PlayerItemStream::read(&fwd, &h).unwrap();
        assert_eq!(stream_f.dialect, ItemStreamDialect::D2rV3);
        let merc_f = collect_mercenary_items(&fwd, &m_f, &h, &stream_f);
        assert_eq!(merc_f.evidence.status, "ok");
        assert_eq!(merc_f.items.len(), expected_merc_count);
        assert_eq!(orig[m_o.jm_positions[1]..], fwd[m_f.jm_positions[1]..]);

        let inv_dto =
            SaveMutationDto {
                character: Some(build_char_dto_from_attrs(
                    save_o.header.char_name,
                    &attrs_o,
                    false,
                )),
                waypoints: None,
                skills: Some(SkillWireDto {
                    skills: vec![SkillOpWireDto::new(base_id, NumericOp::Set(orig_skill0))],
                    skill_points: attrs_o.entries.iter().any(|e| e.stat_id == 5).then(|| {
                        NumericOp::Set(attrs_o.actual_value(5, true).unwrap().max(0) as u8)
                    }),
                    respec: None,
                }),
                batch_items: None,
                items: vec![ItemWireDto {
                    target: ItemTarget::by_index(target_idx),
                    defense: Some(NumericOp::Set(orig_def)),
                    ..Default::default()
                }],
            };
        let inv_c = SaveMutationValidator::validate(&inv_dto, &fwd, &h).unwrap();
        let inv = SaveMutationPipeline::execute(&fwd, &inv_c, &h).unwrap();
        assert_eq!(inv, orig, "{rel}: Axis 9 composite inverse must be 0-diff");
    }
}
