# Recomp Achievements (`system/recomp-achievements`)

Native system mod that bridges Longshot's game flags to [RecompLauncher](https://recomplauncher.com)'s **Recomp
Achievements** channel (`SPEC.md` version 1, `source: "events"`).

## How it works

- **Dormant outside RecompLauncher:** If neither `RL_SESSION` nor `RL_ACH_TEST` is set in the environment, the mod does
  nothing and reads no flags.
- **Native Rust channel client (GPL-3.0-or-later):** Implements the documented JSON-lines channel protocol directly over
  Unix domain sockets (Linux/macOS) and Windows named pipes without pulling external C libraries into `third_party/`
  (permitted by Section 2 of the Recomp Achievements License).
- **Save-load & Ranked fairness:**
  - Transitioning from the title screen into play emits `save_loaded`.
  - Achievements already satisfied in the loaded save's initial baseline are reported with `earlier: true` (Casual,
    never Ranked). Achievements unlocked live during play omit `earlier`.
  - Leaderboard records only submit when improved after the initial save baseline.
  - Activating `system/cheats` or running non-system mods with `state.write` / `items.grant` / `memory.write` marks the
    session `casual`.
- **Quiet handoff:** When RecompLauncher sends `{"t":"quiet"}`, `sysmod_recomp_achievements::is_quiet()` becomes `true`
  so in-game achievement overlays can suppress duplicate toasts.

## Achievement set (`list.json`)

`list.json` contains an original 60-achievement set (50 main achievements for *Mastered*, including 14 story milestones
for *Beaten*, plus 10 single-save-friendly `bonus: true` achievements) and 6 leaderboards. Every trigger uses verified
flags from `game/modapi/flag-names.tsv` (checked by unit tests).

## Testing without RecompLauncher

Set `RL_ACH_TEST` to `list.json` (or `1`) before launching Longshot:

```sh
RL_ACH_TEST=game/mods/recomp-achievements/list.json ./Longshot
```

Every event, leaderboard submission, save load, casual mark, and rich presence update is logged to the game log and
`rl_achievements_test.log` (override with `RL_ACH_TEST_LOG`). Unknown event names or leaderboard IDs are flagged with
`PROBLEM`.
