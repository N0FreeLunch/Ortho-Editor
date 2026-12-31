//! Batch refusal must leave both the live waypoint model and serialized save unchanged.
//! Valid requests may change only selected Data waypoint bits and the checksum.
//! This suite checks the current V3 API contract, not game-client progression behavior.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use d2r_core::data::waypoints::WAYPOINTS;
use d2r_core::domain::progression::waypoint::{
    V105_WAYPOINT_PAYLOAD_START, VersionalWaypointAxiom,
};
use d2r_core::projection::{DifficultyMode, EditMode, EditorSession, SessionView, UiIntent};
use d2r_core::save::{map_core_sections, recalculate_checksum};

const FIXTURES: [&str; 2] = [
    "tests/fixtures/savegames/retail/amazon_initial.d2s",
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s",
];
const DIFFICULTIES: [DifficultyMode; 3] = [
    DifficultyMode::Normal,
    DifficultyMode::Nightmare,
    DifficultyMode::Hell,
];

fn input(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
}

fn load_session(bytes: &[u8]) -> EditorSession {
    let session = EditorSession::from_bytes(bytes, "waypoint.d2s").unwrap();
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    session
}

fn active(view: &SessionView, difficulty: usize) -> &[i32] {
    match difficulty {
        0 => &view.progression.normal_waypoints_active,
        1 => &view.progression.nightmare_waypoints_active,
        2 => &view.progression.hell_waypoints_active,
        _ => unreachable!(),
    }
}

fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}

fn batch(difficulty: DifficultyMode, bits: Vec<i32>, active: bool) -> UiIntent {
    UiIntent::SetWaypointsBatch {
        difficulty,
        bits,
        active,
    }
}

fn assert_model_same(before: &SessionView, after: &SessionView) {
    for diff in 0..3 {
        assert_eq!(active(after, diff), active(before, diff));
    }
    assert_eq!(after.dirty, before.dirty);
    assert_eq!(after.can_undo, before.can_undo);
    assert_eq!(after.can_redo, before.can_redo);
}

fn bit(bytes: &[u8], offset: usize) -> bool {
    bytes[offset / 8] & (1 << (offset % 8)) != 0
}

fn assert_valid_frame(before: &[u8], after: &[u8], diff: usize, indices: &[i32], desired: bool) {
    let original = EditorSession::from_bytes(before, "original.d2s")
        .unwrap()
        .project();
    let reloaded = EditorSession::from_bytes(after, "reloaded.d2s")
        .unwrap()
        .project();
    let map = map_core_sections(before).unwrap();
    let ws = map.ws_pos.expect("WS section");
    assert_eq!(&before[ws..ws + 2], b"WS");
    let layout = VersionalWaypointAxiom::resolve(original.progression.is_expansion);
    assert_eq!(
        original.progression.total_waypoints_per_difficulty as usize,
        layout.total_waypoints
    );
    let positions = |difficulty: usize, index: usize| {
        (ws + V105_WAYPOINT_PAYLOAD_START) * 8
            + difficulty * layout.difficulty_stride_bits
            + usize::from(WAYPOINTS[index].ws_bit)
    };
    for difficulty in 0..3 {
        for index in 0..layout.total_waypoints {
            assert_eq!(
                bit(before, positions(difficulty, index)),
                active(&original, difficulty).contains(&(index as i32)),
                "original physical waypoint anchor"
            );
        }
    }
    let expected: BTreeMap<_, _> = indices
        .iter()
        .map(|&index| (positions(diff, index as usize), desired))
        .collect();
    assert_eq!(after.len(), before.len());
    for (&position, &value) in &expected {
        assert_eq!(bit(after, position), value);
    }
    for position in 0..before.len() * 8 {
        if !(12 * 8..16 * 8).contains(&position) && !expected.contains_key(&position) {
            assert_eq!(
                bit(after, position),
                bit(before, position),
                "non-target bit {position}"
            );
        }
    }
    for difficulty in 0..3 {
        let mut values: BTreeSet<_> = active(&original, difficulty).iter().copied().collect();
        if difficulty == diff {
            for &index in indices {
                if desired {
                    values.insert(index);
                } else {
                    values.remove(&index);
                }
            }
        }
        assert_eq!(
            active(&reloaded, difficulty),
            values.into_iter().collect::<Vec<_>>()
        );
    }
    assert_eq!(
        u32::from_le_bytes(after[8..12].try_into().unwrap()) as usize,
        after.len()
    );
    assert_eq!(
        u32::from_le_bytes(after[12..16].try_into().unwrap()),
        recalculate_checksum(after).unwrap()
    );
}

#[test]
fn invalid_batches_reject_without_model_save_or_history_changes() {
    for name in FIXTURES {
        let bytes = input(name);
        for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
            let initial = load_session(&bytes).project();
            let desired = !active(&initial, diff).contains(&0);
            for invalid in [-1, initial.progression.total_waypoints_per_difficulty] {
                for bits in [
                    vec![invalid],
                    vec![0, invalid],
                    vec![invalid, 0],
                    vec![0, 0, invalid],
                ] {
                    let mut session = load_session(&bytes);
                    let before = session.project();
                    let result = session.apply_intent(batch(difficulty, bits, desired));
                    assert!(!result.ok);
                    assert_eq!(
                        result.rejection.unwrap().raw_code,
                        "waypoint_bit_out_of_range"
                    );
                    assert_model_same(&before, &session.project());
                    assert_eq!(
                        session.to_save_bytes().unwrap(),
                        bytes,
                        "rejected batch must not retain a valid prefix"
                    );
                }
            }
        }
        assert_eq!(input(name), bytes);
    }
}

#[test]
fn rejected_batch_preserves_an_existing_redo_and_empty_request_policy() {
    for name in FIXTURES {
        let bytes = input(name);
        for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
            let mut session = load_session(&bytes);
            apply(
                &mut session,
                UiIntent::SelectWaypointMode {
                    mode: EditMode::Free,
                },
            );
            let initial = session.project();
            apply(
                &mut session,
                batch(difficulty, vec![1], !active(&initial, diff).contains(&1)),
            );
            let changed = session.to_save_bytes().unwrap();
            assert_ne!(changed, bytes);
            apply(&mut session, UiIntent::Undo);
            assert_eq!(session.to_save_bytes().unwrap(), bytes);
            let before = session.project();
            assert!(before.can_redo);
            let result = session.apply_intent(batch(
                difficulty,
                vec![1, i32::MAX],
                !active(&before, diff).contains(&1),
            ));
            assert!(!result.ok);
            assert_eq!(
                result.rejection.unwrap().raw_code,
                "waypoint_bit_out_of_range"
            );
            assert_model_same(&before, &session.project());
            assert_eq!(session.to_save_bytes().unwrap(), bytes);

            if diff == 0 {
                let inv_result =
                    session.apply_intent(batch(DifficultyMode::Normal, vec![0], false));
                assert!(!inv_result.ok);
                assert_eq!(
                    inv_result.rejection.unwrap().raw_code,
                    "waypoint_invariant_violation"
                );
                assert_model_same(&before, &session.project());
                assert_eq!(session.to_save_bytes().unwrap(), bytes);
            }

            apply(&mut session, batch(difficulty, vec![], true));
            assert_model_same(&before, &session.project());
            assert_eq!(session.to_save_bytes().unwrap(), bytes);
            apply(&mut session, UiIntent::Redo);
            assert_eq!(session.to_save_bytes().unwrap(), changed);

            let mut empty = load_session(&bytes);
            let initial_empty = empty.project();
            assert!(!initial_empty.dirty && !initial_empty.can_undo && !initial_empty.can_redo);
            apply(&mut empty, batch(difficulty, vec![], true));
            assert_model_same(&initial_empty, &empty.project());
            assert_eq!(empty.to_save_bytes().unwrap(), bytes);
        }
        assert_eq!(input(name), bytes);
    }
}

#[test]
fn valid_duplicate_batches_change_only_selected_bits_and_restore_exactly() {
    let indices = vec![1, 2, 3, 1];
    for (fixture_index, name) in FIXTURES.iter().enumerate() {
        let bytes = input(name);
        for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
            for desired in [false, true] {
                let mut session = load_session(&bytes);
                apply(
                    &mut session,
                    UiIntent::SelectWaypointMode {
                        mode: EditMode::Free,
                    },
                );
                let before = session.project();
                apply(&mut session, batch(difficulty, indices.clone(), desired));
                let changed = session.to_save_bytes().unwrap();
                assert_valid_frame(&bytes, &changed, diff, &indices, desired);
                let already_set = indices
                    .iter()
                    .all(|index| active(&before, diff).contains(index) == desired);
                if already_set {
                    assert_eq!(changed, bytes);
                    assert_model_same(&before, &session.project());
                } else {
                    assert_ne!(changed, bytes);
                    apply(&mut session, UiIntent::Undo);
                    assert_eq!(session.to_save_bytes().unwrap(), bytes);
                    assert!(!session.project().can_undo);
                    apply(&mut session, UiIntent::Redo);
                    assert_eq!(session.to_save_bytes().unwrap(), changed);
                }
                for restored in [false, true] {
                    let bits = [1, 2, 3]
                        .into_iter()
                        .filter(|index| active(&before, diff).contains(index) == restored)
                        .collect::<Vec<_>>();
                    if !bits.is_empty() {
                        apply(&mut session, batch(difficulty, bits, restored));
                    }
                }
                assert_eq!(
                    session.to_save_bytes().unwrap(),
                    bytes,
                    "grouped public inverse must restore every source byte"
                );
                if diff == 0 && desired != active(&before, diff).contains(&1) {
                    if let Some(dir) = std::env::var_os("ORTHO_WAYPOINT_PROOF_DIR") {
                        use std::io::Write;
                        fs::create_dir_all(&dir).unwrap();
                        let path =
                            Path::new(&dir).join(format!("waypoint-batch-{fixture_index}.d2s"));
                        fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(path)
                            .unwrap()
                            .write_all(&changed)
                            .unwrap();
                    }
                }
            }
        }
        assert_eq!(input(name), bytes);
    }
}
