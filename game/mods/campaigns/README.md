# Campaigns (`system/campaigns`)

A system mod.

With a campaign installed, the title screen's list gets an entry of its own: the story played, by its name ("Original
Story" for the game's own). Pressed, it becomes a choice (`< Zerim's Campaign >`): left and right change the story, A
switches to it and starts the game again, B (or the focus moving away) leaves it as it was. The same choice is the
Insert menu's command "Choose your story", for a start that skips the title. A campaign is a modpack: a mod with
`[campaign]` in its `mod.toml`, played in saves of its own, with only its own mods
([docs/modding/campaigns.md](../../../docs/modding/campaigns.md)).

## How

1. **The campaigns**: the Mods tab's rows (`mods.host`'s `tab()`) whose page has a `campaign`, in the list's order,
   read at the title once the tab lists any mod. The story played is the first of them that is on, else the original
   story. None installed: nothing is added.
2. **The entry**: `game.titleMenu`'s `setEntry` (its label), `setCapture` while choosing (left and right are
   the entry's), and its `entryPressed` and `entryFocusChanged` events. Another mod's entry in that place: no story entry, said
   in the log.
3. **The choice**: `setMods` turns the chosen campaign on and every other campaign off (the player's other mods are left
   as they are), then `restartToApply()`. The story played again changes nothing. When the host cannot change mods now
   (`state()`'s `channel` is null), the choice is refused with the reason, in the log.
4. **The look**: a played campaign with a title screen of its own (its logo, video and music) has it shown in place of
   the game's (`showCampaign`).

What a campaign holds back while it is played (the player's other mods) is the resolver's, not this mod's:
`game/crates/api/src/loader/resolve.rs`, reason `campaign`.

## Settings and keys

- `ask_at_title` (toggle, on; Gameplay tab, before Bug report). Off: no entry in the title list, and the story played
  stays as it is (the Mods tab and the Insert menu still switch campaigns). Kept in `longshot_options.ini`. No keys.

## API and permissions

- `longshot/mods-host` (**`mods.host`**, system mods only): `tab()`, `state()`, `setMods()`, `restartToApply()`.
- `game.titleMenu` (**`ui.titlemenu`**): `setEntry`, `setCapture`, `entryPressed`, `entryFocusChanged`, `showCampaign`.
- `longshot/mods`' `command` (the Insert menu's).
- `longshot/game`'s `update` and `state()` (**`state.read`**).
- `longshot/settings`, `longshot/log`.

## Testing

```sh
Longshot.exe mod test game/mods/campaigns
Longshot.exe mod check --types game/mods/campaigns
```

The rules of what loads during a campaign have their own tests: the shared vectors
`game/crates/api/vectors/manifest.json` and `resolve.json` (`cargo test -p api`).

## Known gaps

- **The launcher** reads manifests and resolves mods on its own (C#): it does not know `[campaign]` yet.
