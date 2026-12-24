use d2r_core::data::char_base_stats::{STAT_POINTS_PER_LEVEL, class_base_rule};
use d2r_core::domain::contracts::skill::SkillMutationContract;
use d2r_core::domain::header::axiom::CHAR_LEVEL_OFFSET;
use d2r_core::domain::item::HuffmanTree;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::engine::checksum::recalculate_checksum;
use d2r_core::engine::mercenary_items::collect_mercenary_items;
use d2r_core::projection::{EditMode, EditorSession, RejectionCode, SessionEnvelope, UiIntent};
use d2r_core::save::{map_core_sections, try_apply_skill_mutation};
use std::path::{Path, PathBuf};

const NATIVE_DRUID_NM: &str =
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s";
const NATIVE_ASSASSIN: &str = "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s";

fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("read fixture {rel}: {e}"))
}

fn apply(session: &mut EditorSession, intent: UiIntent) -> SessionEnvelope {
    let envelope = session.apply_intent(intent);
    assert!(envelope.ok, "{:?}", envelope.rejection);
    envelope
}

fn maybe_export_proof(filename: &str, bytes: &[u8]) {
    let Ok(dir) = std::env::var("ORTHO_CHAR_SKILL_SYMMETRY_PROOF_DIR") else {
        return;
    };
    let path = PathBuf::from(dir).join(filename);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create proof dir");
    }
    std::fs::write(&path, bytes).expect("write proof save");
}

fn assert_non_target_sections_preserved(before: &[u8], after: &[u8], expect_if_unchanged: bool) {
    assert_eq!(
        u32::from_le_bytes(after[8..12].try_into().unwrap()) as usize,
        after.len()
    );
    assert_eq!(
        u32::from_le_bytes(after[12..16].try_into().unwrap()),
        recalculate_checksum(after).unwrap()
    );

    let b_map = map_core_sections(before).unwrap();
    let a_map = map_core_sections(after).unwrap();

    // Progression sections (Woo!..gf, including WS and w4) stay byte-exact.
    let b_woo = b_map.woo_pos.unwrap();
    let a_woo = a_map.woo_pos.unwrap();
    let b_gf = b_map.gf_pos;
    let a_gf = a_map.gf_pos;
    let b_if = b_map.if_pos;
    let a_if = a_map.if_pos;
    assert_eq!(before[b_woo..b_gf], after[a_woo..a_gf]);

    // Item + Mercenary tail (JM1..EOF) stays byte-exact.
    let b_jm = b_map.jm_positions[0];
    let a_jm = a_map.jm_positions[0];
    assert_eq!(before[b_jm..], after[a_jm..]);

    if expect_if_unchanged {
        assert_eq!(before[b_if..b_jm], after[a_if..a_jm]);
    }

    let huffman = HuffmanTree::new();
    let before_items = PlayerItemStream::read(before, &huffman).unwrap();
    let after_items = PlayerItemStream::read(after, &huffman).unwrap();
    assert_eq!(before_items.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(after_items.dialect, ItemStreamDialect::D2rV3);
    assert_eq!(before_items.items.len(), after_items.items.len());
    for (l, r) in before_items.items.iter().zip(&after_items.items) {
        assert_eq!(l.code, r.code);
        assert_eq!(l.header.id, r.header.id);
    }

    let before_merc = collect_mercenary_items(before, &b_map, &huffman, &before_items);
    let after_merc = collect_mercenary_items(after, &a_map, &huffman, &after_items);
    assert_eq!(before_merc.items.len(), after_merc.items.len());
}

#[test]
fn character_experience_high_u32_and_restore_original_symmetry() {
    for rel in [NATIVE_DRUID_NM, NATIVE_ASSASSIN] {
        let input = fixture_bytes(rel);
        let baseline = EditorSession::from_bytes(&input, "xp_base.d2s")
            .unwrap()
            .project();
        let orig_xp = baseline.original_experience;
        let orig_lvl = baseline.original_level;

        // Invalid experience inputs must reject atomically with zero mutation.
        for bad_xp in [
            -1.0_f64,
            100.5_f64,
            f64::NAN,
            f64::INFINITY,
            f64::from(u32::MAX) + 1.0,
        ] {
            let mut bad_session = EditorSession::from_bytes(&input, "xp_bad.d2s").unwrap();
            let res =
                bad_session.apply_intent(UiIntent::SetCharacterExperience { experience: bad_xp });
            assert!(
                !res.ok,
                "invalid experience {bad_xp:?} must reject atomically"
            );
            assert_eq!(
                res.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some("invalid_character_experience")
            );
            assert!(!bad_session.project().dirty);
            assert_eq!(bad_session.to_save_bytes().unwrap(), input);
            assert!(!bad_session.apply_intent(UiIntent::Undo).ok);
        }

        // Exercise boundary XP values while respecting the inventory gold cap (level * 10_000).
        let (min_xp, min_lvl_expected) = if baseline.stats.gold_inventory > 10_000 {
            let mut rejected_session = EditorSession::from_bytes(&input, "xp_reject.d2s").unwrap();
            let reject_res =
                rejected_session.apply_intent(UiIntent::SetCharacterExperience { experience: 0.0 });
            assert!(!reject_res.ok);
            assert_eq!(
                reject_res.rejection.as_ref().map(|r| r.raw_code.as_str()),
                Some("invalid_character_mutation")
            );
            assert!(!rejected_session.project().dirty);
            assert_eq!(rejected_session.to_save_bytes().unwrap(), input);
            let undo_res = rejected_session.apply_intent(UiIntent::Undo);
            assert!(!undo_res.ok);

            let min_lvl = ((baseline.stats.gold_inventory + 9_999) / 10_000).clamp(1, 99) as u8;
            let min_xp = f64::from(d2r_core::data::experience::xp_range_for_level(min_lvl).0);
            (min_xp, i32::from(min_lvl))
        } else {
            (0.0_f64, 1)
        };
        let mut session = EditorSession::from_bytes(&input, "xp_edit.d2s").unwrap();
        for (xp, expected_lvl) in [
            (min_xp, min_lvl_expected),
            (2_286_478_756.0_f64, 94),
            (3_520_485_254.0_f64, 99),
        ] {
            let mem = apply(
                &mut session,
                UiIntent::SetCharacterExperience { experience: xp },
            )
            .session
            .unwrap();
            assert_eq!(mem.experience, xp);
            assert_eq!(mem.char_level, expected_lvl);

            let saved = session.to_save_bytes().unwrap();
            assert_eq!(saved[CHAR_LEVEL_OFFSET], expected_lvl as u8);
            assert_non_target_sections_preserved(&input, &saved, true);

            let reloaded = EditorSession::from_bytes(&saved, "xp_reload.d2s")
                .unwrap()
                .project();
            assert_eq!(reloaded.experience, xp);
            assert_eq!(reloaded.char_level, expected_lvl);
            assert_eq!(reloaded.items.len(), baseline.items.len());
            assert_eq!(reloaded.merc_items.len(), baseline.merc_items.len());
        }

        // Repeat same value + RestoreOriginalExperience + Undo/Redo exact roundtrip.
        apply(
            &mut session,
            UiIntent::SetCharacterExperience {
                experience: 3_520_485_254.0,
            },
        );
        let restored_mem = apply(&mut session, UiIntent::RestoreOriginalExperience)
            .session
            .unwrap();
        assert_eq!(restored_mem.experience, orig_xp);
        assert_eq!(restored_mem.char_level, orig_lvl);

        let restored_bytes = session.to_save_bytes().unwrap();
        let restored_reloaded = EditorSession::from_bytes(&restored_bytes, "xp_restored.d2s")
            .unwrap()
            .project();
        assert_eq!(restored_reloaded.experience, orig_xp);
        assert_eq!(restored_reloaded.char_level, orig_lvl);
        assert_non_target_sections_preserved(&input, &restored_bytes, true);

        while session.project().dirty {
            apply(&mut session, UiIntent::Undo);
        }
        assert_eq!(session.to_save_bytes().unwrap(), input);
        for _ in 0..5 {
            apply(&mut session, UiIntent::Redo);
        }
        assert_eq!(session.to_save_bytes().unwrap(), restored_bytes);
    }
}

#[test]
fn reset_stats_and_sync_stat_points_to_rules_symmetry() {
    let input = fixture_bytes(NATIVE_DRUID_NM);
    let mut session = EditorSession::from_bytes(&input, "stats_reset.d2s").unwrap();
    let before = session.project();

    // Druid class_id = 5.
    let rule = class_base_rule(5);
    let expected_refund = (before.stats.strength_base - rule.base_str).max(0)
        + (before.stats.energy_base - rule.base_ene).max(0)
        + (before.stats.dexterity_base - rule.base_dex).max(0)
        + (before.stats.vitality_base - rule.base_vit).max(0);
    let expected_unspent = (before.stats.unspent_stat_points + expected_refund).clamp(0, 1023);

    let after_reset_mem = apply(&mut session, UiIntent::ResetStats).session.unwrap();
    assert_eq!(after_reset_mem.stats.strength_base, rule.base_str.max(1));
    assert_eq!(after_reset_mem.stats.energy_base, rule.base_ene.max(1));
    assert_eq!(after_reset_mem.stats.dexterity_base, rule.base_dex.max(1));
    assert_eq!(after_reset_mem.stats.vitality_base, rule.base_vit.max(1));
    assert_eq!(after_reset_mem.stats.unspent_stat_points, expected_unspent);

    let reset_bytes = session.to_save_bytes().unwrap();
    assert_non_target_sections_preserved(&input, &reset_bytes, true);
    let reset_reloaded = EditorSession::from_bytes(&reset_bytes, "stats_reset_reloaded.d2s")
        .unwrap()
        .project();
    assert_eq!(reset_reloaded.stats.strength_base, rule.base_str.max(1));
    assert_eq!(reset_reloaded.stats.energy_base, rule.base_ene.max(1));
    assert_eq!(reset_reloaded.stats.dexterity_base, rule.base_dex.max(1));
    assert_eq!(reset_reloaded.stats.vitality_base, rule.base_vit.max(1));
    assert_eq!(reset_reloaded.stats.unspent_stat_points, expected_unspent);

    // SyncStatPointsToRules after ResetStats (all points unspent, invested == 0).
    let after_sync_mem = apply(&mut session, UiIntent::SyncStatPointsToRules)
        .session
        .unwrap();
    let lam_esen_bonus = d2r_core::engine::character_sheet::count_lam_esen_bonuses(None);
    let min_expected_cap = (before.char_level - 1) * STAT_POINTS_PER_LEVEL + lam_esen_bonus;
    assert!(after_sync_mem.stats.unspent_stat_points >= min_expected_cap);

    let sync_bytes = session.to_save_bytes().unwrap();
    assert_non_target_sections_preserved(&input, &sync_bytes, true);
    maybe_export_proof("02_reset_stats_sync.d2s", &sync_bytes);
    let sync_reloaded = EditorSession::from_bytes(&sync_bytes, "stats_sync_reloaded.d2s")
        .unwrap()
        .project();
    assert_eq!(
        sync_reloaded.stats.unspent_stat_points,
        after_sync_mem.stats.unspent_stat_points
    );

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), reset_bytes);
    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), input);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), reset_bytes);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), sync_bytes);
}

#[test]
fn skill_reset_and_unspent_wire_cap_symmetry() {
    let input = fixture_bytes(NATIVE_DRUID_NM);
    let mut session = EditorSession::from_bytes(&input, "skills_reset.d2s").unwrap();
    let before = session.project();
    let total_spent: i32 = before.skills.iter().map(|s| s.level).sum();
    assert!(total_spent > 0, "native Druid NM must have spent skills");

    // Negative control: incrementing a skill with unmet prerequisites in Legit mode rejects atomically.
    if let Some(locked) = before.skills.iter().find(|s| {
        !s.prereq_ids.is_empty()
            && s.level == 0
            && s.req_level <= before.char_level
            && s.prereq_ids.iter().any(|pid| {
                before
                    .skills
                    .iter()
                    .find(|p| p.skill_id == *pid)
                    .is_some_and(|p| p.level == 0)
            })
    }) {
        let rej = session.apply_intent(UiIntent::AdjustSkillRank {
            skill_id: locked.skill_id,
            delta: 1,
        });
        assert!(!rej.ok);
        assert_eq!(
            rej.rejection.as_ref().map(|r| r.code),
            Some(RejectionCode::RejectionSkillPrerequisiteNotMet)
        );
        assert!(!session.project().dirty);
        assert_eq!(session.to_save_bytes().unwrap(), input);
    }

    // ResetSkills refunds all spent skills and clears active_skill_count cleanly.
    let expected_unspent = (before.stats.unspent_skill_points + total_spent).clamp(0, 255);
    let reset_mem = apply(&mut session, UiIntent::ResetSkills).session.unwrap();
    assert_eq!(reset_mem.stats.active_skill_count, 0);
    assert_eq!(reset_mem.stats.unspent_skill_points, expected_unspent);
    assert!(reset_mem.skills.iter().all(|s| s.level == 0));

    let reset_bytes = session.to_save_bytes().unwrap();
    assert_non_target_sections_preserved(&input, &reset_bytes, false);
    let reset_reloaded = EditorSession::from_bytes(&reset_bytes, "skills_reset_reload.d2s")
        .unwrap()
        .project();
    assert_eq!(reset_reloaded.stats.active_skill_count, 0);
    assert_eq!(reset_reloaded.stats.unspent_skill_points, expected_unspent);
    assert!(reset_reloaded.skills.iter().all(|s| s.level == 0));

    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), input);
    apply(&mut session, UiIntent::Redo);
    assert_eq!(session.to_save_bytes().unwrap(), reset_bytes);

    // Legit rejects an overflowing refund without changing the character or its save.
    let assert_overflow = |session: &mut EditorSession, intent: UiIntent, original: &[u8]| {
        let before = session.project();
        assert_eq!(before.skill_mode, EditMode::Legit);
        let result = session.apply_intent(intent);
        assert!(!result.ok);
        let rejection = result.rejection.expect("expected a skill refund rejection");
        assert_eq!(rejection.code, RejectionCode::RejectionStatOutOfRange);
        assert_eq!(rejection.raw_code, "skill_points_overflow");
        assert_eq!(rejection.target_id.as_deref(), Some("skill_points"));
        let after = session.project();
        assert!(!after.dirty);
        assert_eq!(after.can_undo, before.can_undo);
        assert_eq!(after.can_redo, before.can_redo);
        assert_eq!(after.stats.unspent_skill_points, before.stats.unspent_skill_points);
        assert!(after
            .skills
            .iter()
            .map(|s| s.level)
            .eq(before.skills.iter().map(|s| s.level)));
        assert_eq!(session.to_save_bytes().unwrap(), original);
    };
    assert!(250 + total_spent > 255);
    let huffman = HuffmanTree::new();
    let high_unspent_bytes = try_apply_skill_mutation(
        &input,
        &SkillMutationContract {
            skills: Vec::new(),
            skill_points: Some(250),
            respec: false,
        },
        &huffman,
    )
    .unwrap();
    let mut cap_session = EditorSession::from_bytes(&high_unspent_bytes, "cap_reset.d2s").unwrap();
    assert_overflow(&mut cap_session, UiIntent::ResetSkills, &high_unspent_bytes);
    assert_eq!(cap_session.project().stats.unspent_skill_points, 250);

    // Free reset caps the refunded pool at the eight-bit limit.
    apply(&mut cap_session, UiIntent::SelectSkillMode { mode: EditMode::Free });
    let cap_mem = apply(&mut cap_session, UiIntent::ResetSkills)
        .session
        .unwrap();
    assert_eq!(
        cap_mem.stats.unspent_skill_points, 255,
        "ResetSkills must clamp in-memory unspent skill points to wire max 255"
    );
    let cap_saved = cap_session.to_save_bytes().unwrap();
    let cap_reloaded = EditorSession::from_bytes(&cap_saved, "cap_reset_reload.d2s")
        .unwrap()
        .project();
    assert_eq!(cap_reloaded.stats.unspent_skill_points, 255);

    // Keep a rank invested so the prerequisite guard cannot mask the refund check.
    let max_unspent_bytes = try_apply_skill_mutation(
        &input,
        &SkillMutationContract {
            skills: Vec::new(),
            skill_points: Some(255),
            respec: false,
        },
        &huffman,
    )
    .unwrap();
    let mut dec_session = EditorSession::from_bytes(&max_unspent_bytes, "cap_dec.d2s").unwrap();
    let spent_skill_id = dec_session
        .project()
        .skills
        .iter()
        .find(|s| s.level > 1)
        .expect("multi-rank skill in native Druid NM")
        .skill_id;
    let decrement = || UiIntent::AdjustSkillRank {
        skill_id: spent_skill_id,
        delta: -1,
    };
    assert_overflow(&mut dec_session, decrement(), &max_unspent_bytes);
    apply(&mut dec_session, UiIntent::SelectSkillMode { mode: EditMode::Free });
    let rank = |view: &d2r_core::projection::SessionView| {
        view.skills
            .iter()
            .find(|s| s.skill_id == spent_skill_id)
            .unwrap()
            .level
    };
    let previous_rank = rank(&dec_session.project());
    let dec_mem = apply(&mut dec_session, decrement()).session.unwrap();
    assert_eq!(rank(&dec_mem), previous_rank - 1);
    assert_eq!(
        dec_mem.stats.unspent_skill_points, 255,
        "A Free rank edit must leave the unspent pool unchanged"
    );
    let dec_saved = dec_session.to_save_bytes().unwrap();
    let dec_reloaded = EditorSession::from_bytes(&dec_saved, "cap_dec_reload.d2s")
        .unwrap()
        .project();
    assert_eq!(dec_reloaded.stats.unspent_skill_points, 255);
    assert_eq!(rank(&dec_reloaded), previous_rank - 1);
}

#[test]
fn combined_character_xp_and_skill_reset_writeback_symmetry() {
    let input = fixture_bytes(NATIVE_DRUID_NM);
    let mut session = EditorSession::from_bytes(&input, "combined.d2s").unwrap();
    let before = session.project();
    let total_spent: i32 = before.skills.iter().map(|s| s.level).sum();
    let expected_unspent = (before.stats.unspent_skill_points + total_spent).clamp(0, 255);

    apply(
        &mut session,
        UiIntent::SetCharacterExperience {
            experience: 3_520_485_254.0,
        },
    );
    apply(&mut session, UiIntent::ResetSkills);

    let output = session.to_save_bytes().unwrap();
    assert_non_target_sections_preserved(&input, &output, false);
    maybe_export_proof("01_xp_level99_and_skill_reset.d2s", &output);

    let reloaded = EditorSession::from_bytes(&output, "combined_reload.d2s")
        .unwrap()
        .project();
    assert_eq!(reloaded.experience, 3_520_485_254.0);
    assert_eq!(reloaded.char_level, 99);
    assert_eq!(reloaded.stats.active_skill_count, 0);
    assert_eq!(reloaded.stats.unspent_skill_points, expected_unspent);
    assert!(reloaded.skills.iter().all(|s| s.level == 0));
    assert_eq!(reloaded.items.len(), before.items.len());
    assert_eq!(reloaded.merc_items.len(), before.merc_items.len());

    apply(&mut session, UiIntent::Undo);
    apply(&mut session, UiIntent::Undo);
    assert_eq!(session.to_save_bytes().unwrap(), input);
}
