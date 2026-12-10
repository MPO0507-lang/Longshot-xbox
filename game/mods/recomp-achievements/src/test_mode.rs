//! Standalone Test Mode (`RL_ACH_TEST` / `RL_ACH_TEST_LOG`) for checking achievements without RecompLauncher.
//!
//! Matches the behavior documented in `elripalda/RecompAchievements/docs/adding-it.md`:
//! - `RL_ACH_TEST=1`: logs every outgoing message without loading a list file.
//! - `RL_ACH_TEST=<path-to-list.json>`: loads the list, prints achievement titles and points, and flags any unknown
//!   event name or leaderboard id with `PROBLEM`.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::protocol::Outgoing;

/// Default test-mode log filename when `RL_ACH_TEST_LOG` is unset.
pub const DEFAULT_LOG_FILE: &str = "rl_achievements_test.log";

#[derive(Deserialize)]
struct TestListFile {
    #[serde(default)]
    achievements: Vec<TestAchievement>,
    #[serde(default)]
    leaderboards: Vec<TestLeaderboard>,
}

#[derive(Deserialize)]
struct TestAchievement {
    id: u32,
    title: String,
    points: u32,
    event: Option<String>,
    #[serde(default)]
    bonus: bool,
}

#[derive(Deserialize)]
struct TestLeaderboard {
    id: u32,
    title: String,
}

/// Logs Recomp Achievements messages locally when `RL_ACH_TEST` is set outside RecompLauncher.
pub struct TestLogger {
    log_path: PathBuf,
    events: Option<BTreeMap<String, (u32, String, u32, bool)>>,
    boards: Option<BTreeMap<u32, String>>,
    last_presence: Option<String>,
    lines: Vec<String>,
}

impl TestLogger {
    /// Initializes Test Mode from `spec` (`"1"` or a path to a JSON list) and `log_path`.
    #[must_use]
    pub fn new(spec: &str, log_path: PathBuf) -> Self {
        // Start each session with a fresh log file, matching rl_achievements.c (`fopen(..., "w")`).
        let _ = OpenOptions::new().create(true).write(true).truncate(true).open(&log_path);
        let mut logger = Self { log_path, events: None, boards: None, last_presence: None, lines: Vec::new() };
        if spec != "1" {
            logger.load_list(Path::new(spec));
        } else {
            logger.record("Recomp Achievements Test Mode active (no list file)");
        }
        logger
    }

    /// Logs that the session ended cleanly (`rl_achievements.c`).
    pub fn close(&mut self) {
        self.record("Test Mode: game closed");
    }

    fn load_list(&mut self, path: &Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                self.record(&format!("PROBLEM: could not read list {}: {e}", path.display()));
                return;
            }
        };
        let list: TestListFile = match serde_json::from_str(&text) {
            Ok(l) => l,
            Err(e) => {
                self.record(&format!("PROBLEM: invalid list JSON {}: {e}", path.display()));
                return;
            }
        };
        let mut events = BTreeMap::new();
        for a in list.achievements {
            if let Some(ev) = a.event {
                events.insert(ev, (a.id, a.title, a.points, a.bonus));
            }
        }
        let mut boards = BTreeMap::new();
        for b in list.leaderboards {
            boards.insert(b.id, b.title);
        }
        let ev_count = events.len();
        let bd_count = boards.len();
        self.events = Some(events);
        self.boards = Some(boards);
        self.record(&format!(
            "Recomp Achievements Test Mode loaded {} ({ev_count} events, {bd_count} leaderboards)",
            path.display()
        ));
    }

    /// Formats and logs an outgoing protocol message.
    pub fn log(&mut self, msg: &Outgoing) {
        let line = match msg {
            Outgoing::Hello { .. } | Outgoing::ListOk { .. } => return,
            Outgoing::Event { name, frame, earlier } => {
                let tag = if *earlier { "earlier (casual)" } else { "live" };
                match self.events.as_ref() {
                    Some(map) => match map.get(name) {
                        Some((id, title, pts, bonus)) => {
                            let kind = if *bonus { ", bonus" } else { "" };
                            format!("Event [{tag}] #{id} \"{title}\" ({pts} pts{kind}) <- {name} @ frame {frame}")
                        }
                        None => format!("PROBLEM: unknown event {name:?} ({tag}) @ frame {frame}"),
                    },
                    None => format!("Event [{tag}] {name} @ frame {frame}"),
                }
            }
            Outgoing::SaveLoaded { frame } => format!("Save loaded @ frame {frame}"),
            Outgoing::Casual { reason } => format!("Session marked Casual: {reason}"),
            Outgoing::Lboard { id, value, frame } => match self.boards.as_ref() {
                Some(map) => match map.get(id) {
                    Some(title) => format!("Leaderboard #{id}: {value} ({title}) @ frame {frame}"),
                    None => format!("PROBLEM: unknown leaderboard #{id}: {value} @ frame {frame}"),
                },
                None => format!("Leaderboard #{id}: {value} @ frame {frame}"),
            },
            Outgoing::Presence { text } => {
                if self.last_presence.as_deref() == Some(text.as_str()) {
                    return;
                }
                self.last_presence = Some(text.clone());
                format!("Presence: {text}")
            }
        };
        self.record(&line);
    }

    /// Lines recorded in this session (useful for unit tests).
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    fn record(&mut self, line: &str) {
        host_sys::log::info(&format!("recomp-achievements [test]: {line}"));
        self.lines.push(line.to_owned());
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&self.log_path) {
            let _ = writeln!(file, "{line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_unknown_events_and_formats_known_ones() {
        let dir = std::env::temp_dir().join(format!("longshot-rl-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let list_path = dir.join("list.json");
        let log_path = dir.join("out.log");
        let _ = std::fs::remove_file(&log_path);
        std::fs::write(
            &list_path,
            r#"{
              "format": 1,
              "achievements": [
                {"id": 1, "title": "Voice of the Forest", "points": 10, "event": "story_deku_tree"}
              ],
              "leaderboards": [
                {"id": 1, "title": "Horseback Archery High Score"}
              ]
            }"#,
        )
        .unwrap();

        let mut logger = TestLogger::new(list_path.to_str().unwrap(), log_path.clone());
        logger.log(&Outgoing::Event { name: "story_deku_tree".into(), frame: 50, earlier: false });
        logger.log(&Outgoing::Event { name: "typo_event".into(), frame: 51, earlier: false });
        logger.log(&Outgoing::Lboard { id: 1, value: 1650, frame: 52 });
        logger.log(&Outgoing::Lboard { id: 99, value: 10, frame: 53 });

        assert!(logger.lines().iter().any(|l| l.contains("Voice of the Forest") && l.contains("10 pts")));
        assert!(logger.lines().iter().any(|l| l.starts_with("PROBLEM: unknown event \"typo_event\"")));
        assert!(logger.lines().iter().any(|l| l.contains("Leaderboard #1: 1650")));
        assert!(logger.lines().iter().any(|l| l.starts_with("PROBLEM: unknown leaderboard #99")));

        let file_text = std::fs::read_to_string(&log_path).unwrap();
        assert!(file_text.contains("Voice of the Forest"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
