use d2r_core::domain::header::axiom::CHECKSUM_OFFSET;
use d2r_core::projection::{EditorSession, UiIntent};
use d2r_core::save::map_core_sections;
use d2r_macros::invariant_test;

const ALIZA: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_KashyaTalked_AlizaHired.d2s"
);
const VISALA: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_SwappedToVisala.d2s"
);
const VISALA_LATER: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_Rogue_Lv8_Exp63890.d2s"
);
const FIRE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_FireMercLvl23.d2s");
const LIGHTNING: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_LightningMercLvl25.d2s"
);
const BARAYA: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_DualBarb_Baraya.d2s");
const GUSLAV: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/normal/act4/TESTASSASSIN_Act5_TwoHandedBarb_Guslav.d2s"
);

#[invariant_test]
fn v3_mercenary_identity_follows_the_named_sample_and_header_subtype() {
    for (bytes, act, subtype, id, name, stored_w4_class) in [
        (ALIZA, 1, 0, 0, "Aliza", 0),
        (VISALA, 1, 1, 12, "Visala", 0),
        (VISALA_LATER, 1, 1, 12, "Visala", 0),
        (FIRE, 3, 15, 17, "Jarulf", 9),
        (LIGHTNING, 3, 17, 17, "Jarulf", 9),
        (BARAYA, 5, 36, 0, "Varaya", 9),
        (GUSLAV, 5, 25, 26, "Guthlaf", 9),
    ] {
        let map = map_core_sections(bytes).unwrap();
        assert_eq!(bytes[map.w4_pos.unwrap() + 6], stored_w4_class);
        assert_eq!(
            u16::from_le_bytes(bytes[167..169].try_into().unwrap()),
            id as u16
        );
        let mut session = EditorSession::from_bytes(bytes, "mercenary-identity.d2s").unwrap();
        let projected = session.project();
        assert_eq!(projected.item_dialect, "d2r-v3");
        assert_eq!(
            (projected.merc.act_index, projected.merc.subtype_id),
            (act, subtype)
        );
        assert_eq!(projected.merc.name_id, id, "{name}");
        assert_eq!(projected.merc.name, name);
        let same = session.apply_intent(UiIntent::SelectMercName { name_id: id });
        assert!(same.ok, "{:?}", same.rejection);
        assert!(!session.project().dirty);
        assert!(!session.project().can_undo);
        assert_eq!(session.to_save_bytes().unwrap(), bytes);
    }
}

#[invariant_test]
fn v3_mercenary_name_edit_preserves_npc_bytes_and_has_an_exact_inverse() {
    let mut session = EditorSession::from_bytes(GUSLAV, "guslav.d2s").unwrap();
    let before = session.project();
    assert_eq!(before.merc_items.len(), 3);
    for invalid in [-1, 67] {
        let bad = session.apply_intent(UiIntent::SelectMercName { name_id: invalid });
        assert!(!bad.ok);
        assert_eq!(bad.rejection.unwrap().raw_code, "invalid_merc_name");
        assert!(!session.project().can_undo);
        assert_eq!(session.to_save_bytes().unwrap(), GUSLAV);
    }

    let result = session.apply_intent(UiIntent::SelectMercName { name_id: 0 });
    assert!(result.ok, "{:?}", result.rejection);
    let edited = session.to_save_bytes().unwrap();
    assert_eq!(edited.len(), GUSLAV.len());
    assert_eq!(edited[167..169], [0, 0]);
    let changed_offsets: Vec<_> = GUSLAV
        .iter()
        .zip(&edited)
        .enumerate()
        .filter_map(|(i, (a, b))| {
            (a != b && !(CHECKSUM_OFFSET..CHECKSUM_OFFSET + 4).contains(&i)).then_some(i)
        })
        .collect();
    assert_eq!(changed_offsets, [167]);

    assert!(
        session
            .apply_intent(UiIntent::SelectMercName { name_id: 0 })
            .ok
    );
    assert!(session.apply_intent(UiIntent::Undo).ok);
    assert!(!session.project().can_undo);
    assert_eq!(session.to_save_bytes().unwrap(), GUSLAV);
    assert!(session.apply_intent(UiIntent::Redo).ok);
    assert_eq!(session.to_save_bytes().unwrap(), edited);
    let mut reopened = EditorSession::from_bytes(&edited, "edited-name.d2s").unwrap();
    let parsed = reopened.project();
    assert_eq!(parsed.merc.name, "Varaya");
    assert_eq!(parsed.merc_items, before.merc_items);
    assert_eq!(parsed.merc.subtype_id, before.merc.subtype_id);
    assert!(
        reopened
            .apply_intent(UiIntent::SelectMercName { name_id: 26 })
            .ok
    );
    assert_eq!(reopened.to_save_bytes().unwrap(), GUSLAV);

    if let Some(dir) = std::env::var_os("ORTHO_MERC_NAME_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::Path::new(&dir).join("guslav-renamed.d2s");
        std::fs::File::create_new(path)
            .unwrap()
            .write_all(&edited)
            .unwrap();
    }
}
