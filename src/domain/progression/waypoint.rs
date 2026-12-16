use crate::data::waypoints::{WaypointEntry, WAYPOINTS};
use crate::domain::progression::quest::QuestSet;

/// Alpha v105 waypoint sections include a 10-byte header before the waypoint payload.
pub const V105_WAYPOINT_PAYLOAD_START: usize = 10;

/// Resolves a name in the legacy, unanchored waypoint layout used by ExpansionSection.
pub(crate) fn legacy_waypoint_bit(
    name: &str,
    difficulty: u8,
    is_expansion: bool,
) -> Option<(usize, u8)> {
    let entry = WAYPOINTS.iter().find(|entry| entry.name == name)?;
    let stride = VersionalWaypointAxiom::resolve(is_expansion).difficulty_stride_bits;
    let bit = V105_WAYPOINT_PAYLOAD_START * 8
        + usize::from(difficulty) * stride
        + usize::from(entry.ws_bit);
    Some((bit / 8, 1 << (bit % 8)))
}

/// Abstract the versional layout axiom for Waypoints.
/// Grounded in Axiom 2841 (Ordinal Correspondence).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionalWaypointAxiom {
    pub total_waypoints: usize,
    pub difficulty_stride_bits: usize,
}

impl VersionalWaypointAxiom {
    pub fn resolve(is_expansion: bool) -> Self {
        if is_expansion {
            Self {
                total_waypoints: 39,            // LOD (Acts 1-5)
                difficulty_stride_bits: 24 * 8, // Stride for LOD
            }
        } else {
            Self {
                total_waypoints: 30,            // Classic (Acts 1-4)
                difficulty_stride_bits: 18 * 8, // Stride for Classic
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Waypoint {
    entry: &'static WaypointEntry,
    active: bool,
}

impl PartialEq for Waypoint {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.entry, other.entry) && self.active == other.active
    }
}

impl Eq for Waypoint {}

impl std::fmt::Debug for Waypoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Waypoint")
            .field("act", &self.act())
            .field("index", &self.index())
            .field("name", &self.name())
            .field("active", &self.active)
            .field("ws_bit", &self.ws_bit())
            .finish()
    }
}

impl Waypoint {
    pub fn new(entry: &'static WaypointEntry, active: bool) -> Self {
        Self { entry, active }
    }

    pub fn act(&self) -> u8 {
        self.entry.act
    }

    pub fn index(&self) -> u8 {
        self.entry.index
    }

    pub fn name(&self) -> &'static str {
        self.entry.name
    }

    pub fn ws_bit(&self) -> u8 {
        self.entry.ws_bit
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaypointSet {
    difficulty: u8,
    waypoints: Vec<Waypoint>,
    is_expansion: bool,
}

impl WaypointSet {
    pub fn new_empty(difficulty: u8, is_expansion: bool) -> Self {
        let axiom = VersionalWaypointAxiom::resolve(is_expansion);
        let waypoints = WAYPOINTS
            .iter()
            .take(axiom.total_waypoints)
            .map(|e| Waypoint::new(e, false))
            .collect();
        Self {
            difficulty,
            waypoints,
            is_expansion,
        }
    }

    /// Reads waypoints from a `WS`-anchored section slice (`ws_slice[0..] == b"WS"..`).
    pub fn from_section_bytes(ws_slice: &[u8], difficulty: u8, is_expansion: bool) -> Self {
        let axiom = VersionalWaypointAxiom::resolve(is_expansion);
        let waypoints = WAYPOINTS
            .iter()
            .take(axiom.total_waypoints)
            .map(|entry| {
                let difficulty_bits = difficulty as usize * axiom.difficulty_stride_bits;
                let relative_bit_idx =
                    (V105_WAYPOINT_PAYLOAD_START * 8) + difficulty_bits + entry.ws_bit as usize;
                let byte_idx = relative_bit_idx / 8;
                let bit_in_byte = relative_bit_idx % 8;

                let active = if byte_idx < ws_slice.len() {
                    (ws_slice[byte_idx] & (1 << bit_in_byte)) != 0
                } else {
                    false
                };
                Waypoint::new(entry, active)
            })
            .collect();
        Self {
            difficulty,
            waypoints,
            is_expansion,
        }
    }

    /// Writes waypoints into a `WS`-anchored section slice (`ws_slice[0..] == b"WS"..`).
    pub fn sync_to_section_bytes(&self, ws_slice: &mut [u8]) {
        let axiom = VersionalWaypointAxiom::resolve(self.is_expansion);
        for wp in &self.waypoints {
            let difficulty_bits = self.difficulty as usize * axiom.difficulty_stride_bits;
            let relative_bit_idx =
                (V105_WAYPOINT_PAYLOAD_START * 8) + difficulty_bits + wp.ws_bit() as usize;
            let byte_idx = relative_bit_idx / 8;
            let bit_in_byte = relative_bit_idx % 8;

            if byte_idx < ws_slice.len() {
                if wp.is_active() {
                    ws_slice[byte_idx] |= 1 << bit_in_byte;
                } else {
                    ws_slice[byte_idx] &= !(1 << bit_in_byte);
                }
            }
        }
    }

    pub fn from_bytes(bytes: &[u8], difficulty: u8, wp_anchor: usize, is_expansion: bool) -> Self {
        let axiom = VersionalWaypointAxiom::resolve(is_expansion);
        let waypoints = WAYPOINTS
            .iter()
            .take(axiom.total_waypoints)
            .map(|entry| {
                // Ground absolute file offset to the payload start
                // Discussion 0230 verified waypoint anchor at 0x126 (294) from progression base.
                // 295 + 294 = 589.
                // The waypoint section has a 10-byte header.
                let absolute_payload_start = wp_anchor + V105_WAYPOINT_PAYLOAD_START;

                // Waypoint bits are packed by difficulty.
                let difficulty_bits = difficulty as usize * axiom.difficulty_stride_bits;
                let global_bit_idx = (absolute_payload_start * 8) + difficulty_bits + entry.ws_bit as usize;

                // from_bytes is called with a slice starting at V105_WAYPOINT_OFFSET (701).
                let section_start_bits = crate::domain::progression::axiom::V105_WAYPOINT_OFFSET * 8;
                let relative_bit_idx = if global_bit_idx >= section_start_bits {
                    global_bit_idx - section_start_bits
                } else {
                    0
                };

                let byte_idx = relative_bit_idx / 8;
                let bit_in_byte = relative_bit_idx % 8;

                let active = if byte_idx < bytes.len() {
                    (bytes[byte_idx] & (1 << bit_in_byte)) != 0
                } else {
                    false
                };
                Waypoint::new(entry, active)
            })
            .collect();
        Self {
            difficulty,
            waypoints,
            is_expansion,
        }
    }

    pub fn sync_to_bytes(&self, bytes: &mut [u8], wp_anchor: usize) {
        let axiom = VersionalWaypointAxiom::resolve(self.is_expansion);
        for wp in &self.waypoints {
            let absolute_payload_start = wp_anchor + V105_WAYPOINT_PAYLOAD_START;
            let difficulty_bits = self.difficulty as usize * axiom.difficulty_stride_bits;
            let global_bit_idx = (absolute_payload_start * 8) + difficulty_bits + wp.ws_bit() as usize;

            let section_start_bits = crate::domain::progression::axiom::V105_WAYPOINT_OFFSET * 8;
            let relative_bit_idx = if global_bit_idx >= section_start_bits {
                global_bit_idx - section_start_bits
            } else {
                0
            };

            let byte_idx = relative_bit_idx / 8;
            let bit_in_byte = relative_bit_idx % 8;

            if byte_idx < bytes.len() {
                if wp.is_active() {
                    bytes[byte_idx] |= 1 << bit_in_byte;
                } else {
                    bytes[byte_idx] &= !(1 << bit_in_byte);
                }
            }
        }
    }

    pub fn difficulty(&self) -> u8 {
        self.difficulty
    }

    pub fn waypoints(&self) -> &[Waypoint] {
        &self.waypoints
    }

    pub fn waypoints_mut(&mut self) -> &mut [Waypoint] {
        &mut self.waypoints
    }

    pub fn is_expansion(&self) -> bool {
        self.is_expansion
    }

    pub fn find_by_name(&self, name: &str) -> Option<Waypoint> {
        self.waypoints.iter().find(|w| w.name() == name).copied()
    }

    pub fn filter_by_act(&self, act: u8) -> Vec<Waypoint> {
        self.waypoints
            .iter()
            .filter(|w| w.act() == act)
            .copied()
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct WaypointSection {
    pub raw_bytes: Vec<u8>,
    pub is_expansion: bool,
}

impl WaypointSection {
    pub fn from_slice(slice: &[u8]) -> Self {
        WaypointSection {
            raw_bytes: slice.to_vec(),
            is_expansion: true, // Default to LOD for Alpha v105
        }
    }

    pub fn with_expansion(mut self, is_expansion: bool) -> Self {
        self.is_expansion = is_expansion;
        self
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.raw_bytes
    }

    pub fn set_activated(&mut self, byte_idx: usize, bit_idx: usize, active: bool) {
        if byte_idx < self.raw_bytes.len() {
            if active {
                self.raw_bytes[byte_idx] |= 1 << bit_idx;
            } else {
                self.raw_bytes[byte_idx] &= !(1 << bit_idx);
            }
        }
    }

    pub fn is_activated_by_name(&self, name: &str, difficulty: u8, wp_anchor: usize) -> bool {
        let set = WaypointSet::from_bytes(&self.raw_bytes, difficulty, wp_anchor, self.is_expansion);
        set.find_by_name(name).map(|w| w.is_active()).unwrap_or(false)
    }

    pub fn set_activated_by_name(&mut self, name: &str, difficulty: u8, active: bool, wp_anchor: usize) -> bool {
        let mut set = WaypointSet::from_bytes(&self.raw_bytes, difficulty, wp_anchor, self.is_expansion);
        if let Some(wp) = set.waypoints_mut().iter_mut().find(|w: &&mut Waypoint| w.name() == name) {
            wp.set_active(active);
            set.sync_to_bytes(&mut self.raw_bytes, wp_anchor);
            return true;
        }
        false
    }
}

/// Verification mode for the waypoint domain invariant harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaypointHarnessMode {
    /// Enforce difficulty unlock, act progression, and mandatory town waypoint invariants.
    Strict,
    /// Ignore difficulty unlock and act progression gates, but still enforce town waypoint invariants.
    Free,
}

/// Classification of waypoint domain invariant violations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaypointInvariantKind {
    /// Non-baseline waypoint activated in a difficulty not yet unlocked.
    DifficultyLocked,
    /// Waypoint activated in an act not yet reached in that difficulty.
    ActGateMismatch,
    /// Required town waypoint is inactive for an active or reached act.
    MissingTownWaypoint,
}

/// A single domain invariant violation reported by [`verify_waypoint_invariants`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaypointInvariantViolation {
    pub difficulty: u8,
    pub act: u8,
    pub kind: WaypointInvariantKind,
    pub message: String,
}

fn boss_quest_completed(quests: &QuestSet, difficulty: u8, act: u8, index: u8) -> bool {
    quests
        .quests()
        .iter()
        .any(|q| q.difficulty() == difficulty && q.act() == act && q.index() == index && q.is_completed())
}

fn max_unlocked_difficulty(quests: &QuestSet, current_difficulty: u8, is_expansion: bool) -> u8 {
    let final_act = if is_expansion { 5 } else { 4 };
    let final_idx = if is_expansion { 5 } else { 2 };

    let nm_unlocked = current_difficulty >= 1 || boss_quest_completed(quests, 0, final_act, final_idx);
    let hell_unlocked =
        current_difficulty >= 2 || (nm_unlocked && boss_quest_completed(quests, 1, final_act, final_idx));

    if hell_unlocked {
        2
    } else if nm_unlocked {
        1
    } else {
        0
    }
}

fn max_reached_act_for_difficulty(
    quests: &QuestSet,
    difficulty: u8,
    current_difficulty: u8,
    current_act: u8,
    max_unlocked_diff: u8,
    is_expansion: bool,
) -> u8 {
    let max_acts = if is_expansion { 5 } else { 4 };
    if difficulty < max_unlocked_diff {
        return max_acts;
    }

    let mut max_act = if difficulty == current_difficulty {
        (current_act + 1).clamp(1, max_acts)
    } else {
        1
    };

    if boss_quest_completed(quests, difficulty, 1, 5) {
        max_act = max_act.max(2);
    }
    if boss_quest_completed(quests, difficulty, 2, 5) {
        max_act = max_act.max(3);
    }
    if boss_quest_completed(quests, difficulty, 3, 5) {
        max_act = max_act.max(4);
    }
    if is_expansion && boss_quest_completed(quests, difficulty, 4, 2) {
        max_act = max_act.max(5);
    }
    max_act.min(max_acts)
}

/// Verifies domain invariants across all three difficulty waypoint sets.
///
/// In [`WaypointHarnessMode::Strict`], un-unlocked difficulties allow only the
/// game-initialized `Act 1 - Town` (`ws_bit == 0`) baseline bit, and unlocked
/// difficulties enforce both act-progression gates and mandatory town waypoints.
/// In [`WaypointHarnessMode::Free`], difficulty and act-progression gates are
/// relaxed while mandatory town waypoints remain enforced for any active act.
pub fn verify_waypoint_invariants(
    waypoints_by_diff: &[WaypointSet; 3],
    quests: &QuestSet,
    current_difficulty: u8,
    current_act: u8,
    is_expansion: bool,
    mode: WaypointHarnessMode,
) -> Vec<WaypointInvariantViolation> {
    let mut violations = Vec::new();
    let max_acts = if is_expansion { 5 } else { 4 };
    let bounded_diff = current_difficulty.min(2);
    let bounded_act = current_act.saturating_add(1).clamp(1, max_acts);
    let max_unlocked_diff = max_unlocked_difficulty(quests, bounded_diff, is_expansion);

    for (diff_idx, wp_set) in waypoints_by_diff.iter().enumerate() {
        let diff = diff_idx as u8;
        let diff_unlocked = diff <= max_unlocked_diff;
        let max_reached_act = max_reached_act_for_difficulty(
            quests,
            diff,
            bounded_diff,
            current_act,
            max_unlocked_diff,
            is_expansion,
        );

        if mode == WaypointHarnessMode::Strict {
            if !diff_unlocked {
                for wp in wp_set.waypoints().iter().filter(|w| w.is_active()) {
                    // Game initializes Act 1 Town (ws_bit 0) to 1 across all difficulties.
                    if wp.ws_bit() != 0 {
                        violations.push(WaypointInvariantViolation {
                            difficulty: diff,
                            act: wp.act(),
                            kind: WaypointInvariantKind::DifficultyLocked,
                            message: format!(
                                "Difficulty {} is locked (max unlocked {}), but waypoint '{}' (Act {}) is active.",
                                diff, max_unlocked_diff, wp.name(), wp.act()
                            ),
                        });
                    }
                }
            } else {
                for wp in wp_set.waypoints().iter().filter(|w| w.is_active()) {
                    if wp.act() > max_reached_act {
                        violations.push(WaypointInvariantViolation {
                            difficulty: diff,
                            act: wp.act(),
                            kind: WaypointInvariantKind::ActGateMismatch,
                            message: format!(
                                "Difficulty {} waypoint '{}' (Act {}) is active, but character only reached Act {}.",
                                diff, wp.name(), wp.act(), max_reached_act
                            ),
                        });
                    }
                }
            }
        }

        for act in 1..=max_acts {
            let act_wps: Vec<&Waypoint> = wp_set.waypoints().iter().filter(|w| w.act() == act).collect();
            let town_active = act_wps.iter().any(|w| w.index() == 0 && w.is_active());
            let any_active = act_wps.iter().any(|w| w.is_active());
            let is_current_loc = diff == bounded_diff && act == bounded_act;

            let town_required = match mode {
                WaypointHarnessMode::Strict => {
                    (diff_unlocked && act <= max_reached_act) || any_active || is_current_loc
                }
                WaypointHarnessMode::Free => any_active || is_current_loc,
            };

            if town_required && !town_active {
                violations.push(WaypointInvariantViolation {
                    difficulty: diff,
                    act,
                    kind: WaypointInvariantKind::MissingTownWaypoint,
                    message: format!(
                        "Difficulty {} Act {} is missing its mandatory Town waypoint.",
                        diff, act
                    ),
                });
            }
        }
    }

    violations
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_waypoint_set_initialization() {
        let waypoint_set = WaypointSet::new_empty(0, true);
        assert!(!waypoint_set.waypoints().is_empty());

        let act1_town = waypoint_set.find_by_name("Act 1 - Town").expect("Should find Act 1 - Town");
        assert_eq!(act1_town.act(), 1);
        assert_eq!(act1_town.ws_bit(), 0);
        assert!(!act1_town.is_active());
    }

    #[test]
    fn test_waypoint_parsing() {
        let bytes = vec![0u8; 100];
        // Test with a dummy anchor (e.g., 295)
        let _ = WaypointSet::from_bytes(&bytes, 0, 295, true);
    }

    fn activate_wp_by_act_idx(set: &mut WaypointSet, act: u8, index: u8) {
        let wp = set
            .waypoints_mut()
            .iter_mut()
            .find(|w| w.act() == act && w.index() == index)
            .expect("waypoint must exist");
        wp.set_active(true);
    }

    #[test]
    fn test_waypoint_harness_strict_and_free_modes() {
        let quests = QuestSet::new_v105_empty();

        // Normal Act 1 character with game-initialized Act 1 Town (ws_bit 0) in all 3 difficulties
        let mut normal = WaypointSet::new_empty(0, true);
        let mut nm = WaypointSet::new_empty(1, true);
        let mut hell = WaypointSet::new_empty(2, true);
        activate_wp_by_act_idx(&mut normal, 1, 0);
        activate_wp_by_act_idx(&mut nm, 1, 0);
        activate_wp_by_act_idx(&mut hell, 1, 0);

        let by_diff = [normal, nm, hell];
        assert!(
            verify_waypoint_invariants(&by_diff, &quests, 0, 0, true, WaypointHarnessMode::Strict).is_empty(),
            "Baseline Act 1 Town in locked difficulties must be allowed as game exception"
        );
        assert!(
            verify_waypoint_invariants(&by_diff, &quests, 0, 0, true, WaypointHarnessMode::Free).is_empty()
        );

        // Activating a non-baseline Nightmare waypoint on a Normal character fails Strict, passes Free (when NM Act 1 Town is active)
        let mut locked_violation = by_diff.clone();
        activate_wp_by_act_idx(&mut locked_violation[1], 1, 1);
        let strict_res = verify_waypoint_invariants(&locked_violation, &quests, 0, 0, true, WaypointHarnessMode::Strict);
        assert!(strict_res.iter().any(|v| v.kind == WaypointInvariantKind::DifficultyLocked));
        assert!(
            verify_waypoint_invariants(&locked_violation, &quests, 0, 0, true, WaypointHarnessMode::Free).is_empty()
        );

        // Activating a Normal Act 2 field waypoint without Act 2 Town fails MissingTownWaypoint in BOTH Strict and Free
        let mut missing_town = by_diff.clone();
        activate_wp_by_act_idx(&mut missing_town[0], 2, 1);
        let strict_town = verify_waypoint_invariants(&missing_town, &quests, 0, 0, true, WaypointHarnessMode::Strict);
        assert!(strict_town.iter().any(|v| v.kind == WaypointInvariantKind::ActGateMismatch));
        assert!(strict_town.iter().any(|v| v.kind == WaypointInvariantKind::MissingTownWaypoint));
        let free_town = verify_waypoint_invariants(&missing_town, &quests, 0, 0, true, WaypointHarnessMode::Free);
        assert_eq!(free_town.len(), 1);
        assert_eq!(free_town[0].kind, WaypointInvariantKind::MissingTownWaypoint);
    }

    #[test]
    fn test_waypoint_harness_real_v105_fixtures() {
        let fresh = include_bytes!("../../../tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_FreshStart.d2s");
        assert!(crate::domain::header::axiom::is_expansion_save(fresh));
        let prog = crate::domain::progression::Progression::from_bytes(fresh, true).value.unwrap();
        let wp_bytes = &fresh[crate::domain::progression::axiom::V105_WAYPOINT_OFFSET..];
        let wp_anchor = crate::domain::progression::axiom::PROG_START_FILE
            + crate::domain::progression::axiom::V105WaypointAxiom::start_offset();
        let by_diff = [
            WaypointSet::from_bytes(wp_bytes, 0, wp_anchor, true),
            WaypointSet::from_bytes(wp_bytes, 1, wp_anchor, true),
            WaypointSet::from_bytes(wp_bytes, 2, wp_anchor, true),
        ];
        assert!(
            verify_waypoint_invariants(&by_diff, &prog.quests, prog.difficulty, fresh[21] & 0x07, true, WaypointHarnessMode::Strict).is_empty()
        );

        let nm_entered = include_bytes!("../../../tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Start_NightmareEntered.d2s");
        assert!(crate::domain::header::axiom::is_expansion_save(nm_entered));
        let prog_nm = crate::domain::progression::Progression::from_bytes(nm_entered, true).value.unwrap();
        let wp_bytes_nm = &nm_entered[crate::domain::progression::axiom::V105_WAYPOINT_OFFSET..];
        let by_diff_nm = [
            WaypointSet::from_bytes(wp_bytes_nm, 0, wp_anchor, true),
            WaypointSet::from_bytes(wp_bytes_nm, 1, wp_anchor, true),
            WaypointSet::from_bytes(wp_bytes_nm, 2, wp_anchor, true),
        ];
        assert!(
            verify_waypoint_invariants(&by_diff_nm, &prog_nm.quests, prog_nm.difficulty, nm_entered[21] & 0x07, true, WaypointHarnessMode::Strict).is_empty()
        );
    }
}
