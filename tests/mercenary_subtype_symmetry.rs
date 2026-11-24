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
    let great_sword = setup
        .project()
        .merc_items
        .into_iter()
        .find(|item| item.code.trim() == "gsd")
        .unwrap();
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
