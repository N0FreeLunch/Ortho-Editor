use std::fs;
use std::path::Path;

use crate::domain::contracts::{
    ItemStatOpWireDto, ItemTarget, ItemWireDto, NumericOp, SaveMutationDto, SaveMutationPipeline,
    SaveMutationValidator,
};
use crate::domain::forensic::v105::{MercenaryFooter, MercenaryState};
use crate::domain::header::axiom::CHAR_NAME_OFFSET;
use crate::domain::item::editor::ItemEditor;
use crate::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use crate::engine::mercenary_items::collect_mercenary_items;
use crate::item::HuffmanTree;
use crate::save::{map_core_sections, rebuild_mercenary_section};

fn read_fixture(rel: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()))
}

#[test]
fn test_cycle21_v3_mercenary_eight_fixture_roundtrip_symmetry() {
    let h = HuffmanTree::new();
    let cases = [
        (
            "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_KashyaTalked_AlizaHired.d2s",
            0usize,
            "absent",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_BowOnly.d2s",
            1usize,
            "ok",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_BowArmor.d2s",
            2usize,
            "ok",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s",
            3usize,
            "ok",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Act2_MercHired.d2s",
            1usize,
            "ok",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s",
            2usize,
            "ok",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s",
            4usize,
            "ok",
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s",
            3usize,
            "ok",
        ),
    ];

    for (rel, expected_count, expected_status) in cases {
        let orig = read_fixture(rel);
        let map_o = map_core_sections(&orig).expect("map orig");
        let w4_pos = map_o.w4_pos.expect("w4_pos");
        let jf_pos = map_o.jf_pos.expect("jf_pos");
        let kf_pos = map_o.kf_pos.expect("kf_pos");
        let lf_pos = map_o.lf_pos.expect("lf_pos");
        assert!(MercenaryFooter::from_bytes(&orig[kf_pos..]).is_standard());
        assert_eq!(lf_pos, kf_pos + 5);

        let player_stream = PlayerItemStream::read(&orig, &h).expect("player stream");
        assert_eq!(player_stream.dialect, ItemStreamDialect::D2rV3);
        let merc_state = MercenaryState::from_save(
            &orig,
            Some(&orig[w4_pos..map_o.gf_pos]),
            player_stream.dialect,
        );
        assert!(merc_state.exists(), "{rel}: mercenary must exist");

        let merc_stream = collect_mercenary_items(&orig, &map_o, &h, &player_stream);
        assert_eq!(merc_stream.items.len(), expected_count, "{rel}: item count");
        if expected_count > 0 {
            assert_eq!(
                merc_stream.evidence.status, expected_status,
                "{rel}: status"
            );
        }

        let rebuilt =
            rebuild_mercenary_section(&orig, &merc_state, &merc_stream.items, true, &h, false)
                .expect("rebuild_mercenary_section");

        let map_r = map_core_sections(&rebuilt).expect("map rebuilt");
        assert_eq!(
            orig[164..176],
            rebuilt[164..176],
            "{rel}: hdr[164..175] drifted"
        );
        assert_eq!(
            orig[w4_pos..map_o.gf_pos],
            rebuilt[map_r.w4_pos.unwrap()..map_r.gf_pos],
            "{rel}: w4 drifted"
        );
        assert_eq!(
            orig[jf_pos..kf_pos],
            rebuilt[map_r.jf_pos.unwrap()..map_r.kf_pos.unwrap()],
            "{rel}: jf..kf drifted"
        );
        assert_eq!(
            orig[kf_pos..],
            rebuilt[map_r.kf_pos.unwrap()..],
            "{rel}: kf..eof drifted"
        );
        assert_eq!(rebuilt, orig, "{rel}: expected 0-diff full-save roundtrip");
    }
}

#[test]
fn test_cycle21_cross_section_player_item_length_change_preserves_mercenary() {
    let h = HuffmanTree::new();

    for (rel, expected_merc_count) in [
        (
            "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s",
            3usize,
        ),
        (
            "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s",
            4usize,
        ),
    ] {
        let orig = read_fixture(rel);
        let m_o = map_core_sections(&orig).expect("map orig");
        let s_o = PlayerItemStream::read(&orig, &h).expect("stream orig");
        let merc_o = collect_mercenary_items(&orig, &m_o, &h, &s_o);
        assert_eq!(merc_o.items.len(), expected_merc_count);

        let target_idx = s_o
            .items
            .iter()
            .position(|it| !it.header.is_compact && it.defense.is_some())
            .expect("target player item");
        let orig_def = s_o.items[target_idx].defense.unwrap();

        // 1. Reversible player-item mutation + exact 0-diff full-save inverse
        let fwd_dto = SaveMutationDto {
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(target_idx),
                defense: Some(NumericOp::Set(orig_def + 13)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let fwd_c = SaveMutationValidator::validate(&fwd_dto, &orig, &h).expect("validate fwd");
        let fwd = SaveMutationPipeline::execute(&orig, &fwd_c, &h).expect("execute fwd");
        let m_f = map_core_sections(&fwd).expect("map fwd");
        assert_eq!(
            orig[m_o.jm_positions[1]..],
            fwd[m_f.jm_positions[1]..],
            "{rel}: corpse/merc tail must stay identical"
        );

        let inv_dto = SaveMutationDto {
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(target_idx),
                defense: Some(NumericOp::Set(orig_def)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let inv_c = SaveMutationValidator::validate(&inv_dto, &fwd, &h).expect("validate inv");
        let inv = SaveMutationPipeline::execute(&fwd, &inv_c, &h).expect("execute inv");
        assert_eq!(inv, orig, "{rel}: expected 0-diff full-save inverse");

        // 2. Additive property mutation growing player-item section byte length (+2 bytes)
        let grow_dto = SaveMutationDto {
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(target_idx),
                defense: Some(NumericOp::Set(orig_def + 5)),
                stats: vec![ItemStatOpWireDto {
                    stat_id: 9,
                    op: NumericOp::Set(15),
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let grow_c = SaveMutationValidator::validate(&grow_dto, &orig, &h).expect("validate grow");
        let grown = SaveMutationPipeline::execute(&orig, &grow_c, &h).expect("execute grow");
        let m_g = map_core_sections(&grown).expect("map grown");
        let player_len_before = m_o.jm_positions[1] - m_o.jm_positions[0];
        let player_len_after = m_g.jm_positions[1] - m_g.jm_positions[0];
        assert!(
            player_len_after > player_len_before,
            "{rel}: player item section should grow ({player_len_before} -> {player_len_after})"
        );
        assert_eq!(
            orig[m_o.w4_pos.unwrap()..m_o.gf_pos],
            grown[m_g.w4_pos.unwrap()..m_g.gf_pos],
            "{rel}: w4 must stay byte-identical after player section growth"
        );
        assert_eq!(
            orig[m_o.jm_positions[1]..],
            grown[m_g.jm_positions[1]..],
            "{rel}: corpse JM + jf..kf..lf must stay byte-identical after player section growth"
        );
        let s_g = PlayerItemStream::read(&grown, &h).expect("stream grown");
        let merc_g = collect_mercenary_items(&grown, &m_g, &h, &s_g);
        assert_eq!(merc_g.evidence.status, "ok");
        assert_eq!(merc_g.items.len(), expected_merc_count);
    }
}

#[test]
fn test_cycle21_mercenary_item_mutation_and_remove_restore_symmetry() {
    let h = HuffmanTree::new();

    // 1. Mercenary armor/helm defense edit + exact 0-diff inverse
    for rel in [
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s",
        "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s",
        "tests/fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s",
    ] {
        let orig = read_fixture(rel);
        let m_o = map_core_sections(&orig).unwrap();
        let s_o = PlayerItemStream::read(&orig, &h).unwrap();
        let ms_o = MercenaryState::from_save(
            &orig,
            Some(&orig[m_o.w4_pos.unwrap()..m_o.gf_pos]),
            s_o.dialect,
        );
        let merc_o = collect_mercenary_items(&orig, &m_o, &h, &s_o);

        let idx = merc_o
            .items
            .iter()
            .position(|it| !it.header.is_compact && it.defense.is_some())
            .expect("merc defense item");
        let orig_def = merc_o.items[idx].defense.unwrap();

        let mut fwd_items = merc_o.items.clone();
        {
            let mut ed = ItemEditor::new(&mut fwd_items[idx]);
            ed.set_defense(orig_def + 11);
            ed.commit();
        }
        let fwd = rebuild_mercenary_section(&orig, &ms_o, &fwd_items, true, &h, false)
            .expect("rebuild fwd");
        if rel.contains("Rogue_CapBowArmor") {
            let out_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../agent_artifacts/2026-11-23-edit-symmetry-cycle-21");
            let _ = fs::create_dir_all(&out_dir);
            let _ = fs::write(out_dir.join("proof-rogue-merc-def-forward.d2s"), &fwd);
        } else if rel.contains("DualBarb_Baraya") {
            let out_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../agent_artifacts/2026-11-23-edit-symmetry-cycle-21");
            let _ = fs::create_dir_all(&out_dir);
            let _ = fs::write(out_dir.join("proof-dualbarb-merc-def-forward.d2s"), &fwd);
        }
        let m_f = map_core_sections(&fwd).unwrap();
        let s_f = PlayerItemStream::read(&fwd, &h).unwrap();
        let merc_f = collect_mercenary_items(&fwd, &m_f, &h, &s_f);
        assert_eq!(merc_f.evidence.status, "ok");
        assert_eq!(merc_f.items[idx].defense, Some(orig_def + 11));

        let mut inv_items = merc_f.items.clone();
        {
            let mut ed = ItemEditor::new(&mut inv_items[idx]);
            ed.set_defense(orig_def);
            ed.commit();
        }
        let inv = rebuild_mercenary_section(&fwd, &ms_o, &inv_items, true, &h, false)
            .expect("rebuild inv");
        assert_eq!(inv, orig, "{rel}: merc item defense inverse must be 0-diff");
    }

    // 2. Act 2 MercHired weapon durability edit + exact 0-diff inverse
    let merc2_rel = "tests/fixtures/savegames/gameplay/normal/act2/TESTDRUID_Act2_MercHired.d2s";
    let merc2_orig = read_fixture(merc2_rel);
    let m2_o = map_core_sections(&merc2_orig).unwrap();
    let s2_o = PlayerItemStream::read(&merc2_orig, &h).unwrap();
    let ms2_o = MercenaryState::from_save(
        &merc2_orig,
        Some(&merc2_orig[m2_o.w4_pos.unwrap()..m2_o.gf_pos]),
        s2_o.dialect,
    );
    let merc2_items_o = collect_mercenary_items(&merc2_orig, &m2_o, &h, &s2_o);
    assert_eq!(merc2_items_o.items.len(), 1);
    let orig_cur_dur = merc2_items_o.items[0].current_durability.unwrap();
    let orig_max_dur = merc2_items_o.items[0].max_durability.unwrap();
    let mut fwd_wep = merc2_items_o.items.clone();
    {
        let mut ed = ItemEditor::new(&mut fwd_wep[0]);
        ed.set_durability(orig_cur_dur.saturating_sub(2).max(1), orig_max_dur);
        ed.commit();
    }
    let merc2_fwd =
        rebuild_mercenary_section(&merc2_orig, &ms2_o, &fwd_wep, true, &h, false).unwrap();
    let m2_f = map_core_sections(&merc2_fwd).unwrap();
    let s2_f = PlayerItemStream::read(&merc2_fwd, &h).unwrap();
    let merc2_items_f = collect_mercenary_items(&merc2_fwd, &m2_f, &h, &s2_f);
    assert_eq!(merc2_items_f.evidence.status, "ok");
    assert_eq!(
        merc2_items_f.items[0].current_durability,
        Some(orig_cur_dur.saturating_sub(2).max(1))
    );
    let mut inv_wep = merc2_items_f.items.clone();
    {
        let mut ed = ItemEditor::new(&mut inv_wep[0]);
        ed.set_durability(orig_cur_dur, orig_max_dur);
        ed.commit();
    }
    let merc2_inv =
        rebuild_mercenary_section(&merc2_fwd, &ms2_o, &inv_wep, true, &h, false).unwrap();
    assert_eq!(
        merc2_inv, merc2_orig,
        "MercHired weapon durability inverse must be 0-diff"
    );

    // 3. Structural remove (3 -> 2) and restore (2 -> 3) on Rogue_CapBowArmor
    let cap_orig = read_fixture(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s",
    );
    let cap_m = map_core_sections(&cap_orig).unwrap();
    let cap_s = PlayerItemStream::read(&cap_orig, &h).unwrap();
    let cap_ms = MercenaryState::from_save(
        &cap_orig,
        Some(&cap_orig[cap_m.w4_pos.unwrap()..cap_m.gf_pos]),
        cap_s.dialect,
    );
    let cap_merc = collect_mercenary_items(&cap_orig, &cap_m, &h, &cap_s);
    assert_eq!(cap_merc.items.len(), 3);

    let removed = cap_merc.items[0].clone();
    let reduced = cap_merc.items[1..].to_vec();
    let after_remove =
        rebuild_mercenary_section(&cap_orig, &cap_ms, &reduced, true, &h, false).unwrap();
    let rm_m = map_core_sections(&after_remove).unwrap();
    let rm_s = PlayerItemStream::read(&after_remove, &h).unwrap();
    let rm_merc = collect_mercenary_items(&after_remove, &rm_m, &h, &rm_s);
    assert_eq!(rm_merc.evidence.status, "ok");
    assert_eq!(rm_merc.items.len(), 2);

    let mut restored = Vec::with_capacity(3);
    restored.push(removed);
    restored.extend(rm_merc.items.iter().cloned());
    let after_restore =
        rebuild_mercenary_section(&after_remove, &cap_ms, &restored, true, &h, false).unwrap();
    assert_eq!(
        after_restore, cap_orig,
        "Mercenary item remove/restore must be 0-diff"
    );
}

#[test]
fn test_cycle21_anchored_section_discovery_collision_immunity() {
    let orig = read_fixture(
        "tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s",
    );
    let base_map = map_core_sections(&orig).expect("base map");
    assert_eq!(base_map.woo_pos, Some(403));
    assert_eq!(base_map.ws_pos, Some(701));
    assert_eq!(base_map.w4_pos, Some(782));
    assert_eq!(base_map.jf_pos, Some(1383));
    assert_eq!(base_map.kf_pos, Some(1504));
    assert_eq!(base_map.lf_pos, Some(1509));

    let player_payload_offset = base_map.jm_positions[0] + 16;
    assert!(player_payload_offset + 4 < base_map.jm_positions[1]);

    for tag in [
        &b"w4"[..],
        &b"jf"[..],
        &b"kf"[..],
        &b"lf"[..],
        &b"WS"[..],
        &b"Woo!"[..],
    ] {
        // 1. Inject tag inside character name field (299..347)
        let mut by_name = orig.clone();
        by_name[CHAR_NAME_OFFSET..CHAR_NAME_OFFSET + tag.len()].copy_from_slice(tag);
        let name_map = map_core_sections(&by_name).expect("name collision map");
        assert_eq!(
            name_map.woo_pos, base_map.woo_pos,
            "name tag {tag:?} shifted woo_pos"
        );
        assert_eq!(
            name_map.ws_pos, base_map.ws_pos,
            "name tag {tag:?} shifted ws_pos"
        );
        assert_eq!(
            name_map.w4_pos, base_map.w4_pos,
            "name tag {tag:?} shifted w4_pos"
        );
        assert_eq!(
            name_map.jf_pos, base_map.jf_pos,
            "name tag {tag:?} shifted jf_pos"
        );
        assert_eq!(
            name_map.kf_pos, base_map.kf_pos,
            "name tag {tag:?} shifted kf_pos"
        );
        assert_eq!(
            name_map.lf_pos, base_map.lf_pos,
            "name tag {tag:?} shifted lf_pos"
        );

        // 2. Inject tag inside player item stream payload (between jm0 and jm1)
        if tag != b"Woo!" && tag != b"WS" && tag != b"w4" {
            let mut by_item = orig.clone();
            by_item[player_payload_offset..player_payload_offset + tag.len()].copy_from_slice(tag);
            let item_map = map_core_sections(&by_item).expect("item payload collision map");
            assert_eq!(
                item_map.jf_pos, base_map.jf_pos,
                "item tag {tag:?} shifted jf_pos"
            );
            assert_eq!(
                item_map.kf_pos, base_map.kf_pos,
                "item tag {tag:?} shifted kf_pos"
            );
            assert_eq!(
                item_map.lf_pos, base_map.lf_pos,
                "item tag {tag:?} shifted lf_pos"
            );
        }
    }

    // 3. Inject "kf" inside mercenary item stream payload (between jf+6 and kf)
    let merc_payload_offset = base_map.jf_pos.unwrap() + 12;
    assert!(merc_payload_offset + 2 < base_map.kf_pos.unwrap());
    let mut by_merc = orig.clone();
    by_merc[merc_payload_offset..merc_payload_offset + 2].copy_from_slice(b"kf");
    let merc_map = map_core_sections(&by_merc).expect("merc payload kf collision map");
    assert_eq!(
        merc_map.kf_pos, base_map.kf_pos,
        "kf inside merc item payload must not shadow standard MercenaryFooter"
    );
    assert_eq!(merc_map.lf_pos, base_map.lf_pos);
}
