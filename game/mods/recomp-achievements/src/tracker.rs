//! Session tracker: detects save loads, separates pre-existing save progress (`earlier: true`) from live unlocks,
//! tracks leaderboard improvements, reports `casual` reasons, and formats rich presence.

use std::collections::{BTreeMap, BTreeSet};

use api::bindings::{Age, GameMode};

use crate::catalog::{ACHIEVEMENTS, FlagReader, LEADERBOARDS};
use crate::protocol::Outgoing;

/// Poll interval in frames while in play (~1 second at 60 fps, matching `docs/modding/flag-names.md`).
pub const POLL_INTERVAL_FRAMES: u64 = 60;

/// Snapshot of high-level game state passed into [`Tracker::poll`].
#[derive(Debug, Clone)]
pub struct PlaySnapshot {
    /// Current acquire-phase frame number.
    pub frame: u64,
    /// Current game mode.
    pub mode: GameMode,
    /// Current map name, if any.
    pub map: Option<String>,
    /// Link's current age, if known.
    pub age: Option<Age>,
    /// Whether any cheat or debug tool is active (`game_core::debug`).
    pub cheats_active: bool,
    /// Whether any non-system mod with state/item/memory write permissions is running.
    pub gameplay_mod_active: bool,
}

/// Pure, deterministic tracker that emits [`Outgoing`] protocol messages.
#[derive(Debug, Default)]
pub struct Tracker {
    in_session: bool,
    baseline_done: bool,
    data_list_baseline_done: bool,
    last_poll_frame: Option<u64>,
    reported_events: BTreeSet<&'static str>,
    best_boards: BTreeMap<u32, i32>,
    casual_sent: BTreeSet<&'static str>,
}

impl Tracker {
    /// Creates an empty tracker before any save is loaded.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Evaluates one frame snapshot and returns outgoing messages plus an optional rich presence string.
    pub fn step(&mut self, snap: &PlaySnapshot, flags: &dyn FlagReader) -> (Vec<Outgoing>, Option<String>) {
        let mut out = Vec::new();

        if snap.cheats_active {
            self.mark_casual("cheats", &mut out);
        }
        if snap.gameplay_mod_active {
            self.mark_casual("mods", &mut out);
        }

        if snap.mode == GameMode::Title {
            if self.in_session {
                self.reset_session();
            }
            return (out, Some("Title Screen".to_owned()));
        }

        if snap.mode == GameMode::Loading {
            return (out, None);
        }

        // First active frame outside Title/Loading: treat as a save load.
        if !self.in_session {
            self.in_session = true;
            self.baseline_done = false;
            self.data_list_baseline_done = false;
            self.last_poll_frame = None;
            out.push(Outgoing::SaveLoaded { frame: snap.frame });
        }

        if let Some(last) = self.last_poll_frame
            && snap.frame.saturating_sub(last) < POLL_INTERVAL_FRAMES
        {
            return (out, None);
        }
        self.last_poll_frame = Some(snap.frame);

        // Evaluate non-GameDataList rules first; once GameDataList finishes loading, baseline its rules once with
        // `earlier: true` so pre-existing enum/boolexp achievements never count as live Ranked unlocks.
        let mut saw_any_data_list = false;
        for rule in ACHIEVEMENTS {
            if self.reported_events.contains(rule.event) {
                continue;
            }
            let Some(satisfied) = (rule.check)(flags) else {
                continue;
            };
            if rule.needs_data_list {
                saw_any_data_list = true;
            }
            if !satisfied {
                continue;
            }
            let earlier = if rule.needs_data_list { !self.data_list_baseline_done } else { !self.baseline_done };
            self.reported_events.insert(rule.event);
            out.push(Outgoing::Event { name: rule.event.to_owned(), frame: snap.frame, earlier });
        }

        // Baseline leaderboards on the first poll of a loaded save without submitting stale records as live runs;
        // only submit when a record improves during active play.
        for board in LEADERBOARDS {
            let Some(val) = (board.read)(flags) else {
                continue;
            };
            if !self.baseline_done {
                self.best_boards.insert(board.id, val);
                continue;
            }
            let improved = match self.best_boards.get(&board.id).copied() {
                None => true,
                Some(prev) if board.lower_is_better => val < prev,
                Some(prev) => val > prev,
            };
            if improved {
                self.best_boards.insert(board.id, val);
                out.push(Outgoing::Lboard { id: board.id, value: val, frame: snap.frame });
            }
        }

        self.baseline_done = true;
        if saw_any_data_list {
            self.data_list_baseline_done = true;
        }

        let presence = format_presence(snap, flags);
        (out, presence)
    }

    fn mark_casual(&mut self, reason: &'static str, out: &mut Vec<Outgoing>) {
        if self.casual_sent.insert(reason) {
            out.push(Outgoing::Casual { reason: reason.to_owned() });
        }
    }

    fn reset_session(&mut self) {
        self.in_session = false;
        self.baseline_done = false;
        self.data_list_baseline_done = false;
        self.last_poll_frame = None;
        self.reported_events.clear();
        self.best_boards.clear();
    }
}

fn format_presence(snap: &PlaySnapshot, flags: &dyn FlagReader) -> Option<String> {
    let map = snap.map.as_deref().filter(|m| !m.is_empty())?;
    let age = match snap.age {
        Some(Age::Child) => "Child",
        Some(Age::Adult) => "Adult",
        None => return Some(map.to_owned()),
    };
    let hearts = flags.get("PlayerStatus.MaxLife").filter(|&v| v > 0).map(|q| q / 4);
    match hearts {
        Some(h) => Some(format!("{map} ({age}) · {h} Hearts")),
        None => Some(format!("{map} ({age})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct TestFlags {
        nums: BTreeMap<String, i64>,
        exps: BTreeMap<String, bool>,
        enums: BTreeMap<String, String>,
    }

    impl FlagReader for TestFlags {
        fn get(&self, name: &str) -> Option<i64> {
            self.nums.get(name).copied()
        }
        fn evaluate(&self, name: &str) -> Option<bool> {
            self.exps.get(name).copied()
        }
        fn enum_value(&self, name: &str) -> Option<String> {
            self.enums.get(name).cloned()
        }
    }

    fn play_snap(frame: u64) -> PlaySnapshot {
        PlaySnapshot {
            frame,
            mode: GameMode::Play,
            map: Some("KokiriForest".into()),
            age: Some(Age::Child),
            cheats_active: false,
            gameplay_mod_active: false,
        }
    }

    #[test]
    fn loaded_save_progress_reports_earlier_and_new_progress_reports_live() {
        let mut tracker = Tracker::new();
        let mut flags = TestFlags::default();
        flags.nums.insert("IsGet.Armor_Adult_HeavyBoot".into(), 1);
        flags.enums.insert("Step_Get_StoneOfForest".into(), "Complete".into());
        flags.enums.insert("Step_Get_StoneOfFire".into(), "Ready".into());
        flags.nums.insert("MiniGame_HorsebackArchery_BestScore".into(), 1200);
        flags.nums.insert("PlayerStatus.MaxLife".into(), 24);

        // First play poll: save_loaded + earlier events, no stale leaderboard submission.
        let (msgs, presence) = tracker.step(&play_snap(100), &flags);
        assert_eq!(msgs[0], Outgoing::SaveLoaded { frame: 100 });
        assert!(msgs.contains(&Outgoing::Event { name: "story_deku_tree".into(), frame: 100, earlier: true }));
        assert!(msgs.contains(&Outgoing::Event { name: "story_ice_cavern".into(), frame: 100, earlier: true }));
        assert!(!msgs.iter().any(|m| matches!(m, Outgoing::Lboard { .. })));
        assert_eq!(presence.as_deref(), Some("KokiriForest (Child) · 6 Hearts"));

        // Live unlock + improved archery score after poll interval.
        flags.enums.insert("Step_Get_StoneOfFire".into(), "Complete".into());
        flags.nums.insert("MiniGame_HorsebackArchery_BestScore".into(), 1650);
        let (msgs, _) = tracker.step(&play_snap(100 + POLL_INTERVAL_FRAMES), &flags);
        assert!(msgs.contains(&Outgoing::Event { name: "story_dodongo".into(), frame: 160, earlier: false }));
        assert!(msgs.contains(&Outgoing::Event {
            name: "minigame_horseback_archery".into(),
            frame: 160,
            earlier: false,
        }));
        assert!(msgs.contains(&Outgoing::Lboard { id: 1, value: 1650, frame: 160 }));

        // No duplicate unlock on next poll.
        let (msgs, _) = tracker.step(&play_snap(100 + POLL_INTERVAL_FRAMES * 2), &flags);
        assert!(msgs.is_empty());
    }

    #[test]
    fn cheats_and_mods_mark_session_casual_once() {
        let mut tracker = Tracker::new();
        let flags = TestFlags::default();
        let mut snap = play_snap(10);
        snap.cheats_active = true;
        snap.gameplay_mod_active = true;

        let (msgs, _) = tracker.step(&snap, &flags);
        assert!(msgs.contains(&Outgoing::Casual { reason: "cheats".into() }));
        assert!(msgs.contains(&Outgoing::Casual { reason: "mods".into() }));

        snap.frame = 10 + POLL_INTERVAL_FRAMES;
        let (msgs, _) = tracker.step(&snap, &flags);
        assert!(!msgs.iter().any(|m| matches!(m, Outgoing::Casual { .. })));
    }

    #[test]
    fn returning_to_title_resets_session_for_next_save_load() {
        let mut tracker = Tracker::new();
        let mut flags = TestFlags::default();
        flags.nums.insert("IsGet.Item_Token_Gerudo".into(), 1);

        let (msgs, _) = tracker.step(&play_snap(10), &flags);
        assert!(msgs.contains(&Outgoing::SaveLoaded { frame: 10 }));

        let title = PlaySnapshot {
            frame: 20,
            mode: GameMode::Title,
            map: None,
            age: None,
            cheats_active: false,
            gameplay_mod_active: false,
        };
        let (_, presence) = tracker.step(&title, &flags);
        assert_eq!(presence.as_deref(), Some("Title Screen"));

        let (msgs, _) = tracker.step(&play_snap(100), &flags);
        assert!(msgs.contains(&Outgoing::SaveLoaded { frame: 100 }));
        assert!(msgs.contains(&Outgoing::Event { name: "quest_gerudo_card".into(), frame: 100, earlier: true }));
    }
}
