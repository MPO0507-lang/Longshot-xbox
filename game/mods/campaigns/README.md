# Campaigns (`system/campaigns`)

A system mod, on with the player's mods (`system = { enabled = "with-mods" }`): a campaign is a mod of the player's, so a
game with no mods starts nothing of it.

With a campaign installed, the title screen's list gets an entry of its own: the story played, by its name ("Original
Story" for the game's own). Pressed, it becomes a choice (`< Hero's Journey >`): left and right change the story, A
switches to it and starts the game again, B (or the focus moving away) leaves it as it was. The same choice is the
Insert menu's command "Choose your story", for a start that skips the title.

A campaign is a modpack: a mod with `[campaign]` in its `mod.toml`, played in saves of its own, with only its own mods
([docs/modding/campaigns.md](../../../docs/modding/campaigns.md)). It need not tell a story: a named set of mods with
saves of its own (a modpack), or a set of mods being developed with saves that can be thrown away (a mod workspace), is
a campaign too ([a campaign as a modpack, or as a mod workspace](../../../docs/modding/campaigns.md#a-campaign-as-a-modpack-or-as-a-mod-workspace)).

## How

1. **The campaigns**: the Mods tab's rows (`mods.host`'s `tab()`) whose page has a `campaign`, in the list's order.
   The tab is read once it lists any mod (tried each frame from the mod's start, in any mode, at most 600 frames), then
   again on the Mods tab's `stateChanged` and `profileChanged`: a switch made in the Mods tab is seen at once. The
   story played is the one this start plays: the first campaign on at the first read, else the original story. None
   installed: nothing is added.
2. **The entry**: `game.titleMenu`'s `setEntry` (its label, at most 60 characters: a longer title is cut with `…`),
   `setCapture` while choosing (left and right are the entry's), and its `entryPressed` and `entryFocusChanged`
   events. Any other mod holding the title screen (an entry, a logo, a video or music of its own, set first) leaves no
   room for it: no story entry, said in the log; the Insert menu's command still switches the story.
3. **The choice**: `setMods` turns the chosen campaign on and every other campaign off, as the list is now (the
   player's other mods are left as they are), then `restartToApply()` when the chosen story is not the one this start
   plays. The story played chosen again undoes a switch made in the Mods tab since the start, and restarts nothing.
   When the host cannot change mods now (`state()`'s `channel` is false), the choice is refused with the reason, in the
   log. A switch refused, or a restart that does not come within 10 seconds, gives the entry back as it was.
4. **The look**: a played campaign with a title screen of its own (its logo, video and music) has it shown in place of
   the game's (`showCampaign`).

What a campaign holds back while it is played (the player's other mods; not Longshot's own nor development mods) is
the resolver's, not this mod's: `game/crates/api/src/loader/resolve.rs`, reason `campaign`.

## Settings and keys

- `ask_at_title` (toggle, on; Gameplay tab, before Bug report): **Story entry at the title screen**. Off, the entry is
  gone at once and the story played stays as it is (the Mods tab and the Insert menu still switch campaigns). Kept in
  `longshot_options.ini`. No keys.

## Texts

`strings/<lang>.json`, keyed by the English text: the entry's "Original Story" in the game's language (`tGame`: the
title's font draws it), the command's label, help and argument in the Insert menu's (`t`). English and French.

## API and permissions

- `longshot/mods-host` (**`mods.host`**, system mods only): `tab()`, `state()`, `setMods()`, `restartToApply()`,
  `stateChanged`, `profileChanged`.
- `game.titleMenu` (**`ui.titlemenu`**): `setEntry`, `removeEntry`, `setCapture`, `entryPressed`, `entryFocusChanged`,
  `showCampaign` (which needs `mods.host` too).
- `longshot/mods`' `command` (the Insert menu's).
- `longshot/game`'s `update` (**`state.read`**), `longshot/i18n`, `longshot/settings`, `longshot/log`.

## Testing

```sh
Longshot.exe mod test game/mods/campaigns
Longshot.exe mod check --types game/mods/campaigns
Longshot.exe mod format --check game/mods/campaigns
```

The fake game's `game.titleMenu` is the title's list; `game.modsTab.put` gives the tab and `game.modsTab.edits()` is
what a choice asked of the loader. The rules of what loads during a campaign have their own tests: the shared vectors
`game/crates/api/vectors/manifest.json` and `resolve.json` (`cargo test -p api`).

## Known gaps

- **The launcher** reads manifests and resolves mods on its own (C#): it does not know `[campaign]` yet, so it can show
  a list the game then holds back.
