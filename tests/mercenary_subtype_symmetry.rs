use d2r_core::domain::header::axiom::CHECKSUM_OFFSET;
use d2r_core::projection::{ContainerKind, EditorSession, UiIntent};
use d2r_core::save::{Save, recalculate_checksum};
use d2r_macros::invariant_test;

const BARAYA: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s");
const GUSLAV: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s"
);
const ROGUE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_CapBowArmor.d2s"
);
const DESERT: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act2/TESTDRUID_Act2_MercHired.d2s");
const WOLF: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s");
const SUBTYPE_BYTE: usize = 169;
const FRENZY_WEAPON_REJECTION: &str = "merc_frenzy_requires_one_handed_sword";

fn select(act_index: i32, subtype_id: i32) -> UiIntent {
    UiIntent::SelectMercSubtype {
        act_index,
        subtype_id,
    }
}

#[invariant_test]
fn native_mercenary_subtype_choices_keep_the_exact_saved_id() {
    for (bytes, act, id, label, choices) in [
        (BARAYA, 5, 36, "Frenzy", 2),
        (GUSLAV, 5, 25, "Bash / Stun", 2),
        (ROGUE, 1, 0, "Fire Arrow", 2),
        (DESERT, 2, 8, "Blessed Aim", 6),
        (WOLF, 3, 16, "Cold", 3),
    ] {
        let mut session = EditorSession::from_bytes(bytes, "native-merc.d2s").unwrap();
        let view = session.project();
        assert_eq!(
            (view.item_dialect.as_str(), view.merc.act_index),
            ("d2r-v3", act)
        );
        assert_eq!(bytes[SUBTYPE_BYTE], id as u8);
        assert_eq!(view.merc.subtype_id, id, "Act {act} {label}");
        assert!(
            view.merc.subtype_name.starts_with(label),
            "{}",
            view.merc.subtype_name
        );
        assert_eq!(view.merc.available_subtypes.len(), choices);
        let active = view
            .merc
            .available_subtypes
            .iter()
            .find(|opt| opt.label == label)
            .unwrap();
        assert_eq!(active.subtype_id, id);

        for _ in 0..2 {
            let result = session.apply_intent(select(act, active.subtype_id));
            assert!(result.ok, "{:?}", result.rejection);
            let view = result.session.unwrap();
            assert!(!view.dirty && !view.can_undo);
            assert_eq!(session.to_save_bytes().unwrap(), bytes);
        }
    }
}

#[invariant_test]
fn mercenary_subtype_edit_changes_only_the_saved_type_and_undo_restores_it() {
    let mut setup = EditorSession::from_bytes(GUSLAV, "guslav.d2s").unwrap();
    let native = setup.project();
    let great_sword = native
        .merc_items
        .iter()
        .find(|item| item.code.trim() == "gsd")
        .unwrap();
    assert!(setup.apply_intent(select(5, 25)).ok);
    for subtype in [36, 37] {
        let blocked = setup.apply_intent(select(5, subtype));
        assert_eq!(blocked.rejection.unwrap().raw_code, FRENZY_WEAPON_REJECTION);
        assert_eq!(setup.project().merc_items, native.merc_items);
        assert!(!setup.project().can_undo);
        assert_eq!(setup.to_save_bytes().unwrap(), GUSLAV);
    }
    let moved = setup.apply_intent(UiIntent::QuickMoveItem {
        item_index: great_sword.index,
        target_container: ContainerKind::Stash,
    });
    assert!(moved.ok, "{:?}", moved.rejection);
    let carrier = setup.to_save_bytes().unwrap();
    assert!(setup.apply_intent(UiIntent::Undo).ok);
    assert_eq!(setup.to_save_bytes().unwrap(), GUSLAV);

    let mut session = EditorSession::from_bytes(&carrier, "guslav-with-armor.d2s").unwrap();
    let before = session.project();
    assert_eq!(before.merc_items.len(), 2);
    assert!(
        before
            .items
            .iter()
            .any(|item| item.code.trim() == "gsd" && item.container == ContainerKind::Stash)
    );

    for (act, id) in [(5, 0), (5, 16), (5, 255), (5, -1)] {
        let result = session.apply_intent(select(act, id));
        assert!(!result.ok);
        assert_eq!(result.rejection.unwrap().raw_code, "invalid_merc_subtype");
        assert_eq!(session.to_save_bytes().unwrap(), carrier);
        assert!(!session.project().can_undo);
    }

    let changed = session.apply_intent(select(5, 36));
    assert!(changed.ok, "{:?}", changed.rejection);
    let changed = changed.session.unwrap();
    assert!(changed.can_undo && changed.dirty);
    assert_eq!(changed.merc.subtype_id, 36);
    assert!(changed.merc.subtype_name.starts_with("Frenzy"));
    assert_eq!(changed.merc_items, before.merc_items);
    assert_eq!(changed.merc.name_id, before.merc.name_id);
    assert_eq!(changed.merc.experience, before.merc.experience);

    let output = session.to_save_bytes().unwrap();
    assert_eq!(output.len(), carrier.len());
    assert_eq!(output[SUBTYPE_BYTE], 36);
    assert_eq!(
        Save::from_bytes(&output).unwrap().header.checksum,
        recalculate_checksum(&output).unwrap()
    );
    let observed: Vec<_> = carrier
        .iter()
        .zip(&output)
        .enumerate()
        .filter_map(|(i, (a, b))| {
            (a != b && !(CHECKSUM_OFFSET..CHECKSUM_OFFSET + 4).contains(&i)).then_some(i)
        })
        .collect();
    assert_eq!(observed, [SUBTYPE_BYTE]);

    assert!(session.apply_intent(select(5, 36)).ok);
    assert_eq!(session.to_save_bytes().unwrap(), output);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), carrier);
    assert!(!session.project().can_undo);
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), output);

    let mut reopened = EditorSession::from_bytes(&output, "edited-guslav.d2s").unwrap();
    assert_eq!(reopened.project().merc.subtype_id, 36);
    assert!(reopened.apply_intent(select(5, 25)).ok);
    assert_eq!(reopened.to_save_bytes().unwrap(), carrier);

    if let Some(dir) = std::env::var_os("ORTHO_MERC_SUBTYPE_PROOF_DIR") {
        use std::io::Write;
        for (name, bytes) in [
            ("guslav-weapon-in-stash.d2s", carrier),
            ("guslav-frenzy.d2s", output),
        ] {
            let path = std::path::Path::new(&dir).join(name);
            std::fs::File::create_new(path)
                .unwrap()
                .write_all(&bytes)
                .unwrap();
        }
    }
}

#[invariant_test]
fn frenzy_weapon_gates_cover_both_slots_quick_move_and_replaced_staging() {
    let mut session = EditorSession::from_bytes(GUSLAV, "guslav.d2s").unwrap();
    let sword = session
        .project()
        .merc_items
        .iter()
        .find(|item| item.code.trim() == "gsd")
        .unwrap()
        .index;
    let stash = UiIntent::QuickMoveItem {
        item_index: sword,
        target_container: ContainerKind::Stash,
    };
    assert!(session.apply_intent(stash.clone()).ok);
    let equip = |target_container, x| UiIntent::MoveItem {
        item_index: sword,
        target_container,
        x,
        y: 0,
    };
    assert!(
        session
            .apply_intent(equip(ContainerKind::MercEquipment, 4))
            .ok
    );
    assert_eq!(session.to_save_bytes().unwrap(), GUSLAV);
    assert!(session.apply_intent(stash).ok);
    assert!(session.apply_intent(select(5, 38)).ok);
    let frenzy = session.to_save_bytes().unwrap();
    let selection = session.apply_intent(UiIntent::SelectItemForMove {
        item_index: Some(sword),
    });
    let allowed = selection.session.unwrap().allowed_move_targets;
    assert!(
        !allowed
            .iter()
            .any(|target| target.container == ContainerKind::MercEquipment)
    );
    for intent in [
        equip(ContainerKind::MercEquipment, 4),
        equip(ContainerKind::MercEquipment, 5),
        UiIntent::QuickMoveItem {
            item_index: sword,
            target_container: ContainerKind::MercEquipment,
        },
    ] {
        let blocked = session.apply_intent(intent);
        assert_eq!(blocked.rejection.unwrap().raw_code, FRENZY_WEAPON_REJECTION);
        assert_eq!(session.to_save_bytes().unwrap(), frenzy);
    }

    assert!(
        session
            .apply_intent(UiIntent::SelectMercAct { act_index: 2 })
            .ok
    );
    let staged = session.project();
    assert_eq!(staged.merc_replaced_items.len(), 2);
    let blocked = session.apply_intent(equip(ContainerKind::MercReplaced, 4));
    assert_eq!(blocked.rejection.unwrap().raw_code, FRENZY_WEAPON_REJECTION);
    assert_eq!(session.project(), staged);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), frenzy);
}

#[invariant_test]
fn native_frenzy_long_sword_can_be_quick_equipped_and_restored() {
    let mut session = EditorSession::from_bytes(BARAYA, "baraya.d2s").unwrap();
    let original = session.project();
    assert_eq!(original.merc.subtype_id, 36);
    let offhand = original
        .merc_items
        .iter()
        .find(|item| item.code.trim() == "lsd" && item.x == 5)
        .unwrap();
    let move_to = |target_container| UiIntent::QuickMoveItem {
        item_index: offhand.index,
        target_container,
    };
    assert!(session.apply_intent(move_to(ContainerKind::Stash)).ok);
    let unequipped = session.to_save_bytes().unwrap();
    assert_eq!(session.project().merc_items.len(), 3);
    let equipped = session.apply_intent(move_to(ContainerKind::MercEquipment));
    assert!(equipped.ok, "{:?}", equipped.rejection);
    let reequipped = session.to_save_bytes().unwrap();
    let reopened = EditorSession::from_bytes(&reequipped, "baraya-reequipped.d2s").unwrap();
    assert_eq!(reopened.project().merc_items, original.merc_items);
    assert_eq!(reequipped, BARAYA);
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), unequipped);
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), BARAYA);
}

#[invariant_test]
fn consecutive_act_switch_preserves_replaced_staging_owner_when_interim_has_no_gear() {
    let mut session = EditorSession::from_bytes(BARAYA, "baraya.d2s").unwrap();
    let initial = session.project();
    assert_eq!(initial.merc.act_index, 5);
    let initial_gear_count = initial.merc_items.len();
    assert!(initial_gear_count > 0);

    assert!(
        session
            .apply_intent(UiIntent::SelectMercAct { act_index: 2 })
            .ok
    );
    let after_act2 = session.project();
    assert_eq!(after_act2.merc.act_index, 2);
    assert_eq!(after_act2.merc_items.len(), 0);
    assert_eq!(after_act2.merc_replaced_items.len(), initial_gear_count);
    assert_eq!(
        after_act2.merc.dismissed.as_ref().map(|d| d.act_index),
        Some(5)
    );

    // Switching again from an unequipped Act 2 interim merc to Act 3 must keep Act 5 as dismissed owner.
    assert!(
        session
            .apply_intent(UiIntent::SelectMercAct { act_index: 3 })
            .ok
    );
    let after_act3 = session.project();
    assert_eq!(after_act3.merc.act_index, 3);
    assert_eq!(after_act3.merc_replaced_items.len(), initial_gear_count);
    assert_eq!(
        after_act3.merc.dismissed.as_ref().map(|d| d.act_index),
        Some(5)
    );

    // Restoring should bring back the Act 5 mercenary and all original gear.
    assert!(session.apply_intent(UiIntent::RestoreReplacedMerc).ok);
    let restored = session.project();
    assert_eq!(restored.merc.act_index, 5);
    assert_eq!(restored.merc_items.len(), initial_gear_count);
    assert!(restored.merc_replaced_items.is_empty());
}
