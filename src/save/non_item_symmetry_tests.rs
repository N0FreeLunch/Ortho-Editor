use std::fs;
use std::path::Path;

use crate::domain::character::skills::parse_skill_section;
use crate::domain::contracts::{
    CharacterMutationContract, CharacterWireDto, ItemTarget, ItemWireDto, NumericOp,
    SaveMutationDto, SaveMutationPipeline, SaveMutationValidator, SkillBoundaryValidator,
    SkillOpWireDto, SkillWireDto, WaypointMutationContract, WaypointWireDto,
    class_base_skill_id, class_id_to_code,
};
use crate::domain::header::axiom::{CHAR_LEVEL_OFFSET, PROGRESS_FLAG_OFFSET};
use crate::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use crate::domain::progression::{Progression, WaypointSet};
use crate::domain::stats::AttributeSection;
use crate::engine::mercenary_items::collect_mercenary_items;
use crate::item::HuffmanTree;
use crate::save::{
    Save, map_core_sections, try_apply_character_mutation, try_apply_skill_mutation,
    try_apply_waypoint_mutation,
};

fn read_fixture(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()))
}

fn assert_collateral_sections_unchanged(orig: &[u8], cand: &[u8], h: &HuffmanTree) {
    let m_o = map_core_sections(orig).expect("orig map");
    let m_c = map_core_sections(cand).expect("cand map");
    let woo_o = m_o.woo_pos.unwrap_or(403);
    let woo_c = m_c.woo_pos.unwrap_or(403);
    let ws_o = m_o.ws_pos.unwrap_or(701);
    let ws_c = m_c.ws_pos.unwrap_or(701);
    let w4_o = m_o.w4_pos.unwrap_or(782);
    let w4_c = m_c.w4_pos.unwrap_or(782);
    let jm_o_0 = m_o.jm_positions[0];
    let jm_c_0 = m_c.jm_positions[0];
    let jm_o_1 = m_o.jm_positions.get(1).copied().unwrap_or(orig.len());
    let jm_c_1 = m_c.jm_positions.get(1).copied().unwrap_or(cand.len());

    assert_eq!(orig[woo_o..ws_o], cand[woo_c..ws_c], "quests section drifted");
    assert_eq!(orig[ws_o..w4_o], cand[ws_c..w4_c], "waypoints section drifted");
    assert_eq!(orig[w4_o..m_o.gf_pos], cand[w4_c..m_c.gf_pos], "w4 section drifted");
    assert_eq!(orig[m_o.if_pos..jm_o_0], cand[m_c.if_pos..jm_c_0], "if/skills section drifted");
    assert_eq!(orig[jm_o_0..jm_o_1], cand[jm_c_0..jm_c_1], "player items section drifted");
    assert_eq!(orig[jm_o_1..], cand[jm_c_1..], "post-player section (corpse/merc) drifted");

    let stream_o = PlayerItemStream::read(orig, h).expect("orig stream");
    let stream_c = PlayerItemStream::read(cand, h).expect("cand stream");
    assert_eq!(stream_o.dialect, stream_c.dialect, "item dialect drifted");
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

#[test]
fn test_cycle20_character_gf_padding_and_runeword_dialect_symmetry() {
    let h = HuffmanTree::new();

    // 1. Leveled 7-bit-aligned V3 fixtures must end in FF 01 (0x00 padding) and roundtrip 0-diff
    for rel in [
        "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s",
        "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s",
        "tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_DiabloKilled.d2s",
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
        "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Runeword_Cure_xrn.d2s",
    ] {
        let orig = read_fixture(rel);
        let save_o = Save::from_bytes(&orig).expect("orig save");
        let map_o = map_core_sections(&orig).expect("orig map");
        let attrs_o = AttributeSection::parse(&orig, map_o.gf_pos, map_o.if_pos).expect("orig attrs");

        if rel.contains("NightmareEntered") || rel.contains("DualBarb_Baraya") {
            let tail = &orig[map_o.if_pos - 2..map_o.if_pos];
            assert_eq!(tail, &[0xFF, 0x01], "{rel}: expected FF 01 gf tail");
        }

        let fwd_dto = CharacterWireDto {
            name: Some("CycleTwenty".to_string()),
            level: Some(NumericOp::Set(55)),
            experience: Some(NumericOp::Set(75_000_000)),
            strength: Some(NumericOp::Add(15)),
            vitality: Some(NumericOp::Add(10)),
            gold_character: Some(NumericOp::Set(120_000)),
            gold_stash: Some(NumericOp::Set(300_000)),
            stat_points: Some(NumericOp::Set(20)),
            ..Default::default()
        };
        let fwd_contract = CharacterMutationContract::try_from(fwd_dto).expect("fwd contract");
        let fwd = try_apply_character_mutation(&orig, &fwd_contract, &h).expect("fwd char");

        let save_f = Save::from_bytes(&fwd).expect("fwd save");
        assert_eq!(save_f.header.char_name, "CycleTwenty");
        assert_eq!(save_f.header.char_level, 55);
        assert_eq!(fwd[CHAR_LEVEL_OFFSET], 55);

        let stream_f = PlayerItemStream::read(&fwd, &h).expect("fwd item stream");
        assert_eq!(stream_f.dialect, ItemStreamDialect::D2rV3, "{rel}: must retain V3 dialect");
        assert_collateral_sections_unchanged(&orig, &fwd, &h);

        // Exact inverse restores all originally present entries 0-diff
        let has_all_mutated = [12, 13, 0, 3, 4, 14, 15]
            .iter()
            .all(|id| attrs_o.entries.iter().any(|e| e.stat_id == *id));
        if has_all_mutated {
            let inv_dto = build_char_dto_from_attrs(save_o.header.char_name.clone(), &attrs_o, false);
            let inv_contract = CharacterMutationContract::try_from(inv_dto).expect("inv contract");
            let inv = try_apply_character_mutation(&fwd, &inv_contract, &h).expect("inv char");
            assert_eq!(inv, orig, "{rel}: expected 0-diff exact full-save inverse");
        }
    }

    // 2. Also verify exact 0-diff inverse when mutating ONLY present stats on BloodRaven & Cure_xrn
    for rel in [
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s",
        "tests/fixtures/savegames/gameplay/items/NEC_ITEM_Runeword_Cure_xrn.d2s",
    ] {
        let orig = read_fixture(rel);
        let save_o = Save::from_bytes(&orig).expect("orig save");
        let map_o = map_core_sections(&orig).expect("orig map");
        let attrs_o = AttributeSection::parse(&orig, map_o.gf_pos, map_o.if_pos).expect("orig attrs");

        let fwd_dto = CharacterWireDto {
            name: Some("RunewordSafe".to_string()),
            level: Some(NumericOp::Set(42)),
            strength: Some(NumericOp::Add(8)),
            ..Default::default()
        };
        let fwd = try_apply_character_mutation(
            &orig,
            &CharacterMutationContract::try_from(fwd_dto).unwrap(),
            &h,
        )
        .expect("fwd present-only");
        let inv_dto = CharacterWireDto {
            name: Some(save_o.header.char_name),
            level: Some(NumericOp::Set(attrs_o.actual_value(12, true).unwrap() as u8)),
            strength: Some(NumericOp::Set(attrs_o.actual_value(0, true).unwrap() as u32)),
            ..Default::default()
        };
        let inv = try_apply_character_mutation(
            &fwd,
            &CharacterMutationContract::try_from(inv_dto).unwrap(),
            &h,
        )
        .expect("inv present-only");
        assert_eq!(inv, orig, "{rel}: expected 0-diff inverse on present stats + V3 runeword");
    }
}

#[test]
fn test_cycle20_skills_respec_and_warlock_contract() {
    let h = HuffmanTree::new();

    // 1. Verify Radament -> SkillBookUsed and Izual -> SkillFromTyrael stat 5 deltas
    let radament = read_fixture("tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Q1_RadamentKilled.d2s");
    let skillbook = read_fixture("tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Q1_SkillBookUsed.d2s");
    let m_rad = map_core_sections(&radament).unwrap();
    let m_sb = map_core_sections(&skillbook).unwrap();
    assert_eq!(
        AttributeSection::parse(&radament, m_rad.gf_pos, m_rad.if_pos).unwrap().actual_value(5, true),
        Some(2)
    );
    assert_eq!(
        AttributeSection::parse(&skillbook, m_sb.gf_pos, m_sb.if_pos).unwrap().actual_value(5, true),
        Some(3)
    );

    let izual = read_fixture("tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_IzualKilled.d2s");
    let tyrael = read_fixture("tests/fixtures/savegames/gameplay/normal/act4/TESTDRUID_Act4_SkillFromTyrael.d2s");
    let m_iz = map_core_sections(&izual).unwrap();
    let m_ty = map_core_sections(&tyrael).unwrap();
    assert_eq!(
        AttributeSection::parse(&izual, m_iz.gf_pos, m_iz.if_pos).unwrap().actual_value(5, true),
        Some(2)
    );
    assert_eq!(
        AttributeSection::parse(&tyrael, m_ty.gf_pos, m_ty.if_pos).unwrap().actual_value(5, true),
        Some(4)
    );

    // 2. Respec + exact reallocation on leveled Druid & Assassin saves
    for (rel, expected_class, expected_base, expected_spent) in [
        (
            "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s",
            5u8,
            221u32,
            40u32,
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s",
            6u8,
            251u32,
            33u32,
        ),
    ] {
        let orig = read_fixture(rel);
        let save_o = Save::from_bytes(&orig).unwrap();
        assert_eq!(save_o.header.char_class, expected_class);
        assert_eq!(class_base_skill_id(expected_class), Some(expected_base));

        let m_o = map_core_sections(&orig).unwrap();
        let attrs_o = AttributeSection::parse(&orig, m_o.gf_pos, m_o.if_pos).unwrap();
        let sec_o = parse_skill_section(&orig, m_o.if_pos, m_o.jm_positions.first().copied()).unwrap();
        let orig_unspent = attrs_o.actual_value(5, true).unwrap_or(0).max(0) as u8;
        let spent_sum: u32 = sec_o.iter_skills(expected_base).map(|s| s.level as u32).sum();
        assert_eq!(spent_sum, expected_spent);

        let respec_dto = SkillWireDto {
            respec: Some(true),
            ..Default::default()
        };
        let respec_contract = SkillBoundaryValidator::validate(
            &respec_dto,
            expected_class,
            Some(&sec_o),
            orig_unspent,
        )
        .expect("respec validate");
        let respec_bytes = try_apply_skill_mutation(&orig, &respec_contract, &h).expect("respec apply");

        let m_r = map_core_sections(&respec_bytes).unwrap();
        let attrs_r = AttributeSection::parse(&respec_bytes, m_r.gf_pos, m_r.if_pos).unwrap();
        let sec_r = parse_skill_section(&respec_bytes, m_r.if_pos, m_r.jm_positions.first().copied()).unwrap();
        assert!(sec_r.0.iter().all(|&lvl| lvl == 0), "{rel}: respec must zero all 30 skills");
        assert_eq!(
            attrs_r.actual_value(5, true),
            Some((orig_unspent as u32 + spent_sum) as i32),
            "{rel}: respec refund mismatch"
        );
        // Collateral header[16..]/quests/waypoints/w4/player_items/merc must remain untouched
        // (file_size[8..12] and checksum[12..16] legitimately update when stat 5 grows gf).
        assert_eq!(orig[..8], respec_bytes[..8]);
        assert_eq!(orig[16..m_o.gf_pos], respec_bytes[16..m_r.gf_pos]);
        assert_eq!(
            orig[m_o.jm_positions[0]..m_o.jm_positions[1]],
            respec_bytes[m_r.jm_positions[0]..m_r.jm_positions[1]]
        );
        assert_eq!(
            orig[m_o.jm_positions[1]..],
            respec_bytes[m_r.jm_positions[1]..]
        );

        // Inverse reallocation restores exact `if` skills section
        let orig_skills: Vec<SkillOpWireDto> = sec_o
            .iter_skills(expected_base)
            .filter(|s| s.level > 0)
            .map(|s| SkillOpWireDto::new(s.skill_id, NumericOp::Set(s.level)))
            .collect();
        let inv_dto = SkillWireDto {
            skills: orig_skills,
            skill_points: Some(NumericOp::Set(orig_unspent)),
            respec: None,
        };
        let inv_contract = SkillBoundaryValidator::validate(
            &inv_dto,
            expected_class,
            Some(&sec_r),
            (orig_unspent as u32 + spent_sum) as u8,
        )
        .expect("inv skill validate");
        let inv_bytes = try_apply_skill_mutation(&respec_bytes, &inv_contract, &h).expect("inv skill apply");
        let m_i = map_core_sections(&inv_bytes).unwrap();
        assert_eq!(
            orig[m_o.if_pos..m_o.jm_positions[0]],
            inv_bytes[m_i.if_pos..m_i.jm_positions[0]],
            "{rel}: skills section did not restore identically"
        );
        assert_eq!(
            orig[m_o.jm_positions[0]..],
            inv_bytes[m_i.jm_positions[0]..],
            "{rel}: player/merc items drifted after skill inverse"
        );
    }

    // 3. Warlock class 7 contract resolution
    assert_eq!(class_id_to_code(7), "war");
    assert_eq!(class_base_skill_id(7), Some(373));
    let warlock_valid = SkillWireDto {
        skills: vec![
            SkillOpWireDto::new(373, NumericOp::Set(5)),
            SkillOpWireDto::new(382, NumericOp::Set(1)),
        ],
        skill_points: Some(NumericOp::Set(4)),
        respec: None,
    };
    assert!(SkillBoundaryValidator::validate(&warlock_valid, 7, None, 10).is_ok());
    let warlock_wrong_skill = SkillWireDto {
        skills: vec![SkillOpWireDto::new(6, NumericOp::Set(1))],
        ..Default::default()
    };
    assert!(SkillBoundaryValidator::validate(&warlock_wrong_skill, 7, None, 10).is_err());
}

#[test]
fn test_cycle20_waypoints_isolation_and_relocated_ws_pos() {
    let nm_orig = read_fixture("tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s");
    assert_eq!(nm_orig[271], 0);
    let prog = Progression::from_bytes(&nm_orig, true).value.expect("prog");
    assert!(prog.waypoints.is_expansion());
    assert_eq!(
        prog.waypoints.waypoints().iter().filter(|w| w.is_active()).count(),
        33
    );

    let m_o = map_core_sections(&nm_orig).unwrap();
    let ws_pos = m_o.ws_pos.unwrap();
    let w4_pos = m_o.w4_pos.unwrap();

    let nm_dto = WaypointWireDto {
        unlock_all: true,
        difficulty: Some(1),
        ..Default::default()
    };
    let nm_contract = WaypointMutationContract::try_from(nm_dto).unwrap();
    let nm_mut = try_apply_waypoint_mutation(&nm_orig, &nm_contract).expect("unlock NM");

    assert_eq!(
        WaypointSet::from_section_bytes(&nm_mut[ws_pos..w4_pos], 0, true)
            .waypoints()
            .iter()
            .filter(|w| w.is_active())
            .count(),
        33,
        "Normal waypoints must stay unchanged"
    );
    assert_eq!(
        WaypointSet::from_section_bytes(&nm_mut[ws_pos..w4_pos], 1, true)
            .waypoints()
            .iter()
            .filter(|w| w.is_active())
            .count(),
        39,
        "Nightmare waypoints must unlock to 39"
    );
    assert_eq!(
        WaypointSet::from_section_bytes(&nm_mut[ws_pos..w4_pos], 2, true)
            .waypoints()
            .iter()
            .filter(|w| w.is_active())
            .count(),
        1,
        "Hell waypoints must stay unchanged"
    );
    assert_eq!(nm_orig[PROGRESS_FLAG_OFFSET], nm_mut[PROGRESS_FLAG_OFFSET]);
    assert_eq!(nm_orig[m_o.woo_pos.unwrap()..ws_pos], nm_mut[m_o.woo_pos.unwrap()..ws_pos]);
    assert_eq!(nm_orig[w4_pos..], nm_mut[w4_pos..]);

    // Synthetic relocated ws_pos != 701 (both < 701 and > 701) must never underflow or corrupt "WS"
    let base = read_fixture("tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s");
    let bm = map_core_sections(&base).unwrap();
    let ws0 = bm.ws_pos.unwrap();
    let w40 = bm.w4_pos.unwrap();
    let gf0 = bm.gf_pos;

    for target_ws in [650usize, 740usize] {
        let mut synthetic = Vec::new();
        if target_ws < ws0 {
            synthetic.extend_from_slice(&base[..target_ws]);
            synthetic.extend_from_slice(&base[ws0..]);
        } else {
            synthetic.extend_from_slice(&base[..ws0]);
            synthetic.resize(target_ws, 0);
            synthetic.extend_from_slice(&base[ws0..]);
        }
        let delta = target_ws as isize - ws0 as isize;
        let new_ws = target_ws;
        let new_w4 = (w40 as isize + delta) as usize;
        let new_gf = (gf0 as isize + delta) as usize;
        assert_eq!(&synthetic[new_ws..new_ws + 2], b"WS");
        assert_eq!(&synthetic[new_w4..new_w4 + 2], b"w4");
        assert_eq!(&synthetic[new_gf..new_gf + 2], b"gf");

        let wp_dto = WaypointWireDto {
            unlock_all: false,
            difficulty: Some(0),
            activate_waypoints: vec!["Act 1 - Wilderness 2".to_string()],
        };
        let out = try_apply_waypoint_mutation(
            &synthetic,
            &WaypointMutationContract::try_from(wp_dto).unwrap(),
        )
        .expect("relocated ws_pos mutation");
        assert_eq!(&out[new_ws..new_ws + 2], b"WS", "WS marker corrupted at {target_ws}");
        assert_eq!(out[new_ws + 10], 0x03, "Normal Cold Plains bit must toggle at {target_ws}");
        assert_eq!(out[new_ws + 34], synthetic[new_ws + 34], "Nightmare byte must not change");
        assert_eq!(out[new_gf..], synthetic[new_gf..], "gf..eof must not drift at {target_ws}");
    }
}

#[test]
fn test_cycle20_composite_pipeline_symmetry_and_v3_domain_gate() {
    let h = HuffmanTree::new();

    for (rel, expected_merc_count) in [
        (
            "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s",
            3usize,
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Act2_MercHired.d2s",
            1usize,
        ),
    ] {
        let orig = read_fixture(rel);
        let save_o = Save::from_bytes(&orig).expect("orig save");
        let m_o = map_core_sections(&orig).expect("orig map");
        let attrs_o = AttributeSection::parse(&orig, m_o.gf_pos, m_o.if_pos).expect("orig attrs");
        let stream_o = PlayerItemStream::read(&orig, &h).expect("orig stream");
        assert_eq!(stream_o.dialect, ItemStreamDialect::D2rV3);
        let merc_o = collect_mercenary_items(&orig, &m_o, &h, &stream_o);
        assert_eq!(merc_o.items.len(), expected_merc_count);

        let target_idx = stream_o
            .items
            .iter()
            .position(|it| !it.header.is_compact && it.defense.is_some())
            .expect("fixture must have defense item");
        let orig_def = stream_o.items[target_idx].defense.unwrap();
        let class_id = save_o.header.char_class;
        let base_id = class_base_skill_id(class_id).unwrap();
        let sec_o = parse_skill_section(&orig, m_o.if_pos, m_o.jm_positions.first().copied()).unwrap();
        let orig_skill0 = sec_o.get_level(base_id, base_id);

        // Step A: Composite edit including already-active Act 1 - Town so full-save 0-diff inverse is exact
        let mut dto_a = SaveMutationDto {
            character: Some(build_char_dto_from_attrs(
                "AtomHero".to_string(),
                &attrs_o,
                false,
            )),
            waypoints: Some(WaypointWireDto {
                unlock_all: false,
                difficulty: Some(0),
                activate_waypoints: vec!["Act 1 - Town".to_string()],
            }),
            skills: Some(SkillWireDto {
                skills: vec![SkillOpWireDto::new(base_id, NumericOp::Set(12))],
                skill_points: attrs_o
                    .entries
                    .iter()
                    .any(|e| e.stat_id == 5)
                    .then(|| NumericOp::Set(4)),
                respec: None,
            }),
            batch_items: None,
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(target_idx),
                defense: Some(NumericOp::Set(orig_def + 9)),
                ..Default::default()
            }],
        };
        if let Some(ref mut ch) = dto_a.character {
            ch.level = Some(NumericOp::Set(save_o.header.char_level.max(25)));
            ch.strength = Some(NumericOp::Add(7));
        }

        let contract_a = SaveMutationValidator::validate(&dto_a, &orig, &h).expect("validate A");
        let fwd = SaveMutationPipeline::execute(&orig, &contract_a, &h).expect("execute A");

        let m_f = map_core_sections(&fwd).expect("fwd map");
        let stream_f = PlayerItemStream::read(&fwd, &h).expect("fwd stream");
        assert_eq!(stream_f.dialect, ItemStreamDialect::D2rV3);
        assert_eq!(stream_f.items[target_idx].defense, Some(orig_def + 9));
        let merc_f = collect_mercenary_items(&fwd, &m_f, &h, &stream_f);
        assert_eq!(merc_f.items.len(), expected_merc_count);
        assert_eq!(
            orig[m_o.jm_positions[1]..],
            fwd[m_f.jm_positions[1]..],
            "{rel}: corpse/merc tail must remain byte-identical"
        );
        assert_eq!(
            orig[m_o.woo_pos.unwrap()..m_o.ws_pos.unwrap()],
            fwd[m_f.woo_pos.unwrap()..m_f.ws_pos.unwrap()],
            "{rel}: quests must remain byte-identical"
        );
        assert_eq!(
            orig[m_o.w4_pos.unwrap()..m_o.gf_pos],
            fwd[m_f.w4_pos.unwrap()..m_f.gf_pos],
            "{rel}: w4 must remain byte-identical"
        );

        // Step B: V3 readback and equipped-identified domain invariant check on composite mutated save
        let audit_items = crate::domain::item::entity::Item::read_player_items_d2r_v3(&fwd, &h)
            .expect("v3 readback for invariant check");
        assert!(
            audit_items
                .iter()
                .filter(|it| it.mode == 1 && !it.header.is_compact)
                .all(|it| it.header.is_identified),
            "{rel}: equipped item must remain identified after composite edit"
        );

        // Step C: Exact full-save 0-diff inverse
        let inv_dto = SaveMutationDto {
            character: Some(build_char_dto_from_attrs(
                save_o.header.char_name.clone(),
                &attrs_o,
                false,
            )),
            waypoints: None,
            skills: Some(SkillWireDto {
                skills: vec![SkillOpWireDto::new(base_id, NumericOp::Set(orig_skill0))],
                skill_points: attrs_o
                    .entries
                    .iter()
                    .any(|e| e.stat_id == 5)
                    .then(|| NumericOp::Set(attrs_o.actual_value(5, true).unwrap().max(0) as u8)),
                respec: None,
            }),
            batch_items: None,
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(target_idx),
                defense: Some(NumericOp::Set(orig_def)),
                ..Default::default()
            }],
        };
        let inv_contract = SaveMutationValidator::validate(&inv_dto, &fwd, &h).expect("validate inv");
        let inv = SaveMutationPipeline::execute(&fwd, &inv_contract, &h).expect("execute inv");
        assert_eq!(inv, orig, "{rel}: composite pipeline inverse must be 0-diff exact");
    }
}
