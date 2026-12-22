//! Quest-word edits must preserve all other bytes except the checksum.
//! Raw progression retains every Data quest record; the UI omits Act 5 when expansion is disabled.
//! Semantic presets canonicalize the selected word; native game reward behavior is not observed.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use d2r_core::data::quests::{
    QUEST_BIT_CLOSED, QUEST_BIT_COMPLETED, QUEST_PRESET_COMPLETED, QUEST_PRESET_IN_PROGRESS,
    QUEST_PRESET_REWARD_PENDING, QUEST_PRESET_UNSTARTED, V105_QUESTS,
};
use d2r_core::domain::progression::Progression;
use d2r_core::projection::{
    DifficultyMode, EditorSession, QuestSemanticStatusView, QuestStateEntryView, SessionView,
    UiIntent,
};
use d2r_core::save::recalculate_checksum;

const FIXTURES: [&str; 2] = [
    "tests/fixtures/savegames/retail/amazon_initial.d2s",
    "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s",
];
const DIFFICULTIES: [DifficultyMode; 3] = [
    DifficultyMode::Normal,
    DifficultyMode::Nightmare,
    DifficultyMode::Hell,
];

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
}

fn session(bytes: &[u8]) -> EditorSession {
    let session = EditorSession::from_bytes(bytes, "quest.d2s").unwrap();
    assert_eq!(session.to_save_bytes().unwrap(), bytes);
    session
}

fn apply(session: &mut EditorSession, intent: UiIntent) {
    let result = session.apply_intent(intent);
    assert!(result.ok, "{:?}", result.rejection);
}

fn states(view: &SessionView, difficulty: usize) -> &[QuestStateEntryView] {
    match difficulty {
        0 => &view.progression.normal_quest_states,
        1 => &view.progression.nightmare_quest_states,
        2 => &view.progression.hell_quest_states,
        _ => unreachable!(),
    }
}

fn offset(difficulty: usize, act: u8, index: u8) -> usize {
    V105_QUESTS
        .iter()
        .find(|q| usize::from(q.difficulty) == difficulty && q.act == act && q.index == index)
        .unwrap()
        .v105_offset
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

fn preset(status: QuestSemanticStatusView) -> u16 {
    match status {
        QuestSemanticStatusView::QuestUnstarted => QUEST_PRESET_UNSTARTED,
        QuestSemanticStatusView::QuestInProgress => QUEST_PRESET_IN_PROGRESS,
        QuestSemanticStatusView::QuestRewardPending => QUEST_PRESET_REWARD_PENDING,
        QuestSemanticStatusView::QuestCompleted => QUEST_PRESET_COMPLETED,
    }
}

fn assert_frame(input: &[u8], output: &[u8], expected: &BTreeMap<usize, u16>) {
    assert_eq!(output.len(), input.len());
    assert_eq!(
        u32::from_le_bytes(output[8..12].try_into().unwrap()) as usize,
        output.len()
    );
    assert_eq!(
        u32::from_le_bytes(output[12..16].try_into().unwrap()),
        recalculate_checksum(output).unwrap()
    );
    for (&at, &value) in expected {
        assert_eq!(word(output, at), value, "quest word at {at}");
    }
    for at in 0..input.len() {
        if !(12..16).contains(&at)
            && !expected
                .keys()
                .any(|&start| (start..start + 2).contains(&at))
        {
            assert_eq!(output[at], input[at], "non-target byte {at}");
        }
    }
    let before = EditorSession::from_bytes(input, "before.d2s")
        .unwrap()
        .project();
    let after = EditorSession::from_bytes(output, "after.d2s")
        .unwrap()
        .project();
    let raw_before = Progression::from_bytes(input, true).value.unwrap();
    let raw_after = Progression::from_bytes(output, true).value.unwrap();
    assert_eq!(
        after.progression.is_expansion,
        before.progression.is_expansion
    );
    let max_act = if before.progression.is_expansion {
        5
    } else {
        4
    };
    for entry in V105_QUESTS {
        let key = format!("a{}q{}", entry.act, entry.index + 1);
        let difficulty = usize::from(entry.difficulty);
        let previous = raw_before
            .quests
            .quests()
            .iter()
            .find(|q| {
                q.difficulty() == entry.difficulty
                    && q.act() == entry.act
                    && q.index() == entry.index
            })
            .unwrap();
        let next = raw_after
            .quests
            .quests()
            .iter()
            .find(|q| {
                q.difficulty() == entry.difficulty
                    && q.act() == entry.act
                    && q.index() == entry.index
            })
            .unwrap();
        assert_eq!(
            previous.state(),
            word(input, entry.v105_offset),
            "original physical anchor {key}"
        );
        let value = expected
            .get(&entry.v105_offset)
            .copied()
            .unwrap_or(previous.state());
        assert_eq!(next.state(), value, "difficulty {difficulty}, {key}");
        let previous_ui = states(&before, difficulty).iter().find(|q| q.key == key);
        let next_ui = states(&after, difficulty).iter().find(|q| q.key == key);
        if entry.act <= max_act {
            assert_eq!(
                previous_ui.expect("visible original quest").raw_state,
                i32::from(previous.state())
            );
            assert_eq!(
                next_ui.expect("visible edited quest").raw_state,
                i32::from(value)
            );
        } else {
            assert!(
                previous_ui.is_none() && next_ui.is_none(),
                "disabled expansion hides Act 5 only in the UI"
            );
        }
    }
}

fn exercise(
    input: &[u8],
    intent: UiIntent,
    expected: &BTreeMap<usize, u16>,
) -> (EditorSession, Vec<u8>) {
    let mut session = session(input);
    apply(&mut session, intent);
    let output = session.to_save_bytes().unwrap();
    assert_frame(input, &output, expected);
    if output != input {
        apply(&mut session, UiIntent::Undo);
        assert_eq!(session.to_save_bytes().unwrap(), input);
        assert!(
            !session.project().can_undo,
            "one request must be one history entry"
        );
        apply(&mut session, UiIntent::Redo);
        assert_eq!(session.to_save_bytes().unwrap(), output);
    }
    (session, output)
}

#[test]
fn quest_semantic_presets_preserve_other_words_and_restore_native_bytes() {
    let statuses = [
        QuestSemanticStatusView::QuestUnstarted,
        QuestSemanticStatusView::QuestInProgress,
        QuestSemanticStatusView::QuestRewardPending,
        QuestSemanticStatusView::QuestCompleted,
    ];
    let mut canonical = 0;
    let mut noncanonical = 0;
    for (fixture_index, name) in FIXTURES.iter().enumerate() {
        let input = fixture(name);
        let initial = session(&input).project();
        for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
            let at = offset(diff, 1, 0);
            let original = states(&initial, diff)
                .iter()
                .find(|q| q.key == "a1q1")
                .unwrap();
            let intent = |status| UiIntent::SetQuestSemanticStatus {
                difficulty,
                key: "a1q1".into(),
                status,
            };
            for status in statuses {
                let expected = BTreeMap::from([(at, preset(status))]);
                let (mut edited, output) = exercise(&input, intent(status), &expected);
                let view = EditorSession::from_bytes(&output, "reparsed.d2s")
                    .unwrap()
                    .project();
                assert_eq!(
                    states(&view, diff)
                        .iter()
                        .find(|q| q.key == "a1q1")
                        .unwrap()
                        .status,
                    status
                );
                apply(&mut edited, intent(status));
                assert_eq!(
                    edited.to_save_bytes().unwrap(),
                    output,
                    "same-value preset must be bit-stable"
                );
                apply(&mut edited, intent(original.status));
                let inverse = edited.to_save_bytes().unwrap();
                assert_frame(
                    &input,
                    &inverse,
                    &BTreeMap::from([(at, preset(original.status))]),
                );
                if word(&input, at) == preset(original.status) {
                    canonical += 1;
                    assert_eq!(
                        inverse, input,
                        "canonical starting word must have an exact inverse"
                    );
                } else {
                    noncanonical += 1;
                    assert_ne!(
                        inverse, input,
                        "semantic preset intentionally canonicalizes the target word"
                    );
                }
                if diff == 0 && status == QuestSemanticStatusView::QuestRewardPending {
                    if let Some(dir) = std::env::var_os("ORTHO_QUEST_PROOF_DIR") {
                        fs::create_dir_all(&dir).unwrap();
                        let path =
                            Path::new(&dir).join(format!("quest-reward-{fixture_index}.d2s"));
                        use std::io::Write;
                        fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(path)
                            .unwrap()
                            .write_all(&output)
                            .unwrap();
                    }
                }
            }
        }
        assert_eq!(fixture(name), input);
    }
    assert!(
        canonical > 0 && noncanonical > 0,
        "both native starting-word shapes must be covered"
    );
}

#[test]
fn quest_batches_preserve_difficulties_and_apply_duplicate_keys_once() {
    for name in FIXTURES {
        let input = fixture(name);
        for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
            for completed in [false, true] {
                let expected = [(1, 0), (1, 1), (2, 0)]
                    .into_iter()
                    .map(|(act, index)| {
                        let at = offset(diff, act, index);
                        let value = if completed {
                            word(&input, at) | QUEST_BIT_COMPLETED | QUEST_BIT_CLOSED
                        } else {
                            QUEST_PRESET_UNSTARTED
                        };
                        (at, value)
                    })
                    .collect();
                exercise(
                    &input,
                    UiIntent::SetQuestsBatch {
                        difficulty,
                        keys: vec!["a1q1".into(), "a1q2".into(), "a2q1".into(), "a1q1".into()],
                        completed,
                    },
                    &expected,
                );
            }
        }
        assert_eq!(fixture(name), input);
    }
}

#[test]
fn quest_toggle_and_all_difficulty_edits_preserve_unselected_bytes() {
    for name in FIXTURES {
        let input = fixture(name);
        for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
            let at = offset(diff, 1, 0);
            let previous = word(&input, at);
            let expected = if previous & QUEST_BIT_COMPLETED == 0 {
                previous | QUEST_BIT_COMPLETED | QUEST_BIT_CLOSED
            } else {
                QUEST_PRESET_UNSTARTED
            };
            exercise(
                &input,
                UiIntent::ToggleQuest {
                    difficulty,
                    key: "a1q1".into(),
                },
                &BTreeMap::from([(at, expected)]),
            );
        }
        let max_act = if session(&input).project().progression.is_expansion {
            5
        } else {
            4
        };
        for completed in [false, true] {
            let expected = V105_QUESTS
                .iter()
                .filter(|q| q.act <= max_act)
                .map(|q| {
                    let previous = word(&input, q.v105_offset);
                    (
                        q.v105_offset,
                        if completed {
                            previous | QUEST_BIT_COMPLETED | QUEST_BIT_CLOSED
                        } else {
                            QUEST_PRESET_UNSTARTED
                        },
                    )
                })
                .collect();
            exercise(&input, UiIntent::SetAllDiffQuests { completed }, &expected);
        }
        assert_eq!(fixture(name), input);
    }
}

#[test]
fn quest_unknown_and_mixed_batches_reject_atomically() {
    for name in FIXTURES {
        let input = fixture(name);
        for difficulty in DIFFICULTIES {
            let mut cases = vec![(
                UiIntent::SetQuestSemanticStatus {
                    difficulty,
                    key: "unknown-quest".into(),
                    status: QuestSemanticStatusView::QuestCompleted,
                },
                "unknown_quest_key",
            )];
            for keys in [
                vec!["a1q1", "unknown-quest"],
                vec!["unknown-quest", "a1q1"],
                vec!["unknown-quest"],
                vec!["a1q1", "a1q1", "unknown-quest"],
            ] {
                cases.push((
                    UiIntent::SetQuestsBatch {
                        difficulty,
                        keys: keys.into_iter().map(str::to_string).collect(),
                        completed: true,
                    },
                    "unknown_quest_batch",
                ));
            }
            for (intent, code) in cases {
                let mut session = session(&input);
                let before = session.project();
                let rejected = session.apply_intent(intent);
                assert!(
                    !rejected.ok,
                    "every requested quest key must be admitted before a batch can succeed"
                );
                let rejection = rejected.rejection.unwrap();
                assert_eq!(rejection.raw_code, code);
                assert_eq!(rejection.target_id.as_deref(), Some("unknown-quest"));
                let after = session.project();
                assert_eq!(session.to_save_bytes().unwrap(), input);
                assert_eq!(after.can_undo, before.can_undo);
                assert_eq!(after.dirty, before.dirty);
                for diff in 0..3 {
                    assert_eq!(states(&after, diff), states(&before, diff));
                }
            }
            let mut empty = session(&input);
            apply(
                &mut empty,
                UiIntent::SetQuestsBatch {
                    difficulty,
                    keys: vec![],
                    completed: true,
                },
            );
            assert_eq!(empty.to_save_bytes().unwrap(), input);
            assert!(!empty.project().dirty);
            assert!(empty.project().can_undo);
            apply(&mut empty, UiIntent::Undo);
            assert_eq!(empty.to_save_bytes().unwrap(), input);
            assert!(!empty.project().can_undo);
            apply(&mut empty, UiIntent::Redo);
            assert_eq!(empty.to_save_bytes().unwrap(), input);
        }
        assert_eq!(fixture(name), input);
    }
}

#[test]
fn quest_anya_all_difficulties_bonus_and_roundtrip_symmetry() {
    let name = FIXTURES[0];
    let input = fixture(name);
    let mut sess = session(&input);
    let base_view = sess.project();
    assert_eq!(base_view.resistances.anya_bonus, 0);
    let base_fire = base_view.resistances.fire;
    let base_cold = base_view.resistances.cold;
    let base_light = base_view.resistances.light;
    let base_poison = base_view.resistances.poison;

    let mut expected = BTreeMap::new();
    let mut final_output = Vec::new();
    for (diff, difficulty) in DIFFICULTIES.into_iter().enumerate() {
        apply(
            &mut sess,
            UiIntent::SetQuestSemanticStatus {
                difficulty,
                key: "a5q3".into(),
                status: QuestSemanticStatusView::QuestCompleted,
            },
        );
        let expected_anya = ((diff + 1) * 10) as i32;
        expected.insert(offset(diff, 5, 2), QUEST_PRESET_COMPLETED);
        let live = sess.project();
        assert_eq!(live.resistances.anya_bonus, expected_anya);
        assert_eq!(
            live.resistances.fire,
            (base_fire + expected_anya).clamp(-100, live.resistances.fire_cap)
        );
        assert_eq!(
            live.resistances.cold,
            (base_cold + expected_anya).clamp(-100, live.resistances.cold_cap)
        );
        assert_eq!(
            live.resistances.light,
            (base_light + expected_anya).clamp(-100, live.resistances.light_cap)
        );
        assert_eq!(
            live.resistances.poison,
            (base_poison + expected_anya).clamp(-100, live.resistances.poison_cap)
        );
        let output = sess.to_save_bytes().unwrap();
        assert_frame(&input, &output, &expected);
        let reparsed = EditorSession::from_bytes(&output, "reparsed.d2s")
            .unwrap()
            .project();
        assert_eq!(reparsed.resistances.anya_bonus, expected_anya);
        if diff == 2 {
            final_output = output;
        }
    }

    if let Some(dir) = std::env::var_os("ORTHO_QUEST_PROOF_DIR") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            Path::new(&dir).join("01_quest_anya_all_diff_symmetry.d2s"),
            &final_output,
        )
        .unwrap();
    }

    for _ in 0..3 {
        apply(&mut sess, UiIntent::Undo);
    }
    assert_eq!(sess.to_save_bytes().unwrap(), input);
    assert_eq!(sess.project().resistances.anya_bonus, 0);
    for _ in 0..3 {
        apply(&mut sess, UiIntent::Redo);
    }
    assert_eq!(sess.to_save_bytes().unwrap(), final_output);
    assert_eq!(sess.project().resistances.anya_bonus, 30);

    let mut all_sess = session(&input);
    apply(
        &mut all_sess,
        UiIntent::SetAllDiffQuests { completed: true },
    );
    assert_eq!(all_sess.project().resistances.anya_bonus, 30);
    let all_out = all_sess.to_save_bytes().unwrap();
    let all_reparsed = EditorSession::from_bytes(&all_out, "all_reparsed.d2s")
        .unwrap()
        .project();
    assert_eq!(all_reparsed.resistances.anya_bonus, 30);

    apply(
        &mut all_sess,
        UiIntent::SetAllDiffQuests { completed: false },
    );
    assert_eq!(all_sess.project().resistances.anya_bonus, 0);
    let cleared_out = all_sess.to_save_bytes().unwrap();
    let cleared_reparsed = EditorSession::from_bytes(&cleared_out, "cleared_reparsed.d2s")
        .unwrap()
        .project();
    assert_eq!(cleared_reparsed.resistances.anya_bonus, 0);

    assert_eq!(fixture(name), input);
}
