//! Recomp Achievements channel protocol (version 1): JSON-lines messages between the game and RecompLauncher.
//!
//! Implemented from the public specification (`docs/SPEC.md` in `elripalda/RecompAchievements`) under GPL-3.0-or-later.

use serde::{Deserialize, Serialize};

/// Protocol / SDK version sent in `hello`.
pub const SDK_VERSION: u32 = 1;

/// Default RecompLauncher game identifier for Longshot.
pub const GAME_ID: &str = "longshot";

/// Console identifier sent in `hello` for an events-only recomp (no memory rules).
pub const CONSOLE_ID: &str = "";

/// A message sent from Longshot to RecompLauncher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Outgoing {
    /// Sent once on every (re-)connect.
    Hello {
        /// SDK / channel version (`1`).
        sdk: u32,
        /// Console identifier (`""` for events-only).
        console: String,
        /// Always `false` for events-only integration.
        memory: bool,
        /// Optional recomp identifier (`"longshot"`).
        #[serde(skip_serializing_if = "Option::is_none")]
        game: Option<String>,
        /// Optional build/game version string.
        #[serde(skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    /// A named achievement event fired by the tracker.
    Event {
        /// Stable event name matching the RecompLauncher list.
        name: String,
        /// Acquire-phase frame number.
        frame: u64,
        /// `true` when already satisfied on a loaded save (counted as Casual, never Ranked).
        #[serde(skip_serializing_if = "is_false")]
        earlier: bool,
    },
    /// Sent whenever a save file is loaded from the title screen or file select.
    SaveLoaded {
        /// Acquire-phase frame number.
        frame: u64,
    },
    /// Marks subsequent unlocks in this session as Casual rather than Ranked.
    Casual {
        /// Short machine-readable reason (e.g. `"cheats"`, `"mods"`).
        reason: String,
    },
    /// Submits a leaderboard value (32-bit integer in the board's declared format).
    Lboard {
        /// Board number from the RecompLauncher list (`1..=N`).
        id: u32,
        /// Whole-number value (score, milliseconds, count, etc.).
        value: i32,
        /// Acquire-phase frame number.
        frame: u64,
    },
    /// Updates the player's "now playing" rich presence text (live-only, rate-limited).
    Presence {
        /// Human-readable status text.
        text: String,
    },
    /// Acknowledges an incoming `list` message from RecompLauncher (events-only clients report 0 memory rules).
    ListOk {
        /// Active memory rules (always `0` for events-only clients).
        rules: u32,
        /// Active memory leaderboards (always `0` for events-only clients).
        boards: u32,
        /// Whether a memory rich-presence script is active (always `false` for events-only clients).
        presence: bool,
    },
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Outgoing {
    /// Whether this message must be queued and retried across transient disconnects (`SPEC.md` channel rules).
    #[must_use]
    pub fn is_durable(&self) -> bool {
        !matches!(self, Self::Hello { .. } | Self::Presence { .. } | Self::ListOk { .. })
    }

    /// Serializes the message as a single UTF-8 JSON line terminated with `\n`.
    #[must_use]
    pub fn to_json_line(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec(self).expect("Outgoing JSON serialization never fails");
        bytes.push(b'\n');
        bytes
    }
}

/// A message received from RecompLauncher over the channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Launcher renders unlock toasts itself; the game should hide its own pop-ups.
    Quiet,
    /// Launcher pushed its achievement list; respond with `list_ok` (`rules: 0, boards: 0, presence: false`).
    List,
    /// Any other recognized or future launcher message (ignored by events-only clients).
    Other(String),
}

#[derive(Deserialize)]
struct RawIncoming {
    t: String,
}

/// Parses a single JSON line received from RecompLauncher.
#[must_use]
pub fn parse_incoming(line: &str) -> Option<Incoming> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw: RawIncoming = serde_json::from_str(trimmed).ok()?;
    match raw.t.as_str() {
        "quiet" => Some(Incoming::Quiet),
        "list" => Some(Incoming::List),
        other => Some(Incoming::Other(other.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_serializes_with_expected_fields() {
        let msg = Outgoing::Hello {
            sdk: SDK_VERSION,
            console: CONSOLE_ID.to_owned(),
            memory: false,
            game: Some(GAME_ID.to_owned()),
            version: Some("4.1.0".to_owned()),
        };
        let line = String::from_utf8(msg.to_json_line()).unwrap();
        assert!(line.ends_with('\n'));
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["t"], "hello");
        assert_eq!(v["sdk"], 1);
        assert_eq!(v["console"], "");
        assert_eq!(v["memory"], false);
        assert_eq!(v["game"], "longshot");
        assert_eq!(v["version"], "4.1.0");
    }

    #[test]
    fn live_event_omits_earlier_and_save_event_includes_it() {
        let live = Outgoing::Event { name: "story_deku_tree".into(), frame: 42, earlier: false };
        let v: serde_json::Value = serde_json::from_slice(&live.to_json_line()).unwrap();
        assert_eq!(v["t"], "event");
        assert_eq!(v["name"], "story_deku_tree");
        assert_eq!(v["frame"], 42);
        assert!(v.get("earlier").is_none());

        let old = Outgoing::Event { name: "story_deku_tree".into(), frame: 42, earlier: true };
        let v: serde_json::Value = serde_json::from_slice(&old.to_json_line()).unwrap();
        assert_eq!(v["earlier"], true);
    }

    #[test]
    fn durability_matches_spec() {
        assert!(!Outgoing::Presence { text: "Kokiri Forest".into() }.is_durable());
        assert!(!Outgoing::ListOk { rules: 0, boards: 0, presence: false }.is_durable());
        assert!(Outgoing::Event { name: "x".into(), frame: 1, earlier: false }.is_durable());
        assert!(Outgoing::SaveLoaded { frame: 1 }.is_durable());
        assert!(Outgoing::Casual { reason: "cheats".into() }.is_durable());
        assert!(Outgoing::Lboard { id: 1, value: 1500, frame: 1 }.is_durable());
    }

    #[test]
    fn parses_quiet_list_and_ignores_garbage() {
        assert_eq!(parse_incoming("{\"t\":\"quiet\"}\n"), Some(Incoming::Quiet));
        assert_eq!(parse_incoming("{\"t\":\"list\",\"achievements\":[]}"), Some(Incoming::List));
        assert_eq!(
            parse_incoming("{\"t\":\"peek\",\"address\":0,\"size\":4,\"seq\":1}"),
            Some(Incoming::Other("peek".into()))
        );
        assert_eq!(parse_incoming("not json"), None);
        assert_eq!(parse_incoming("   "), None);
    }
}
