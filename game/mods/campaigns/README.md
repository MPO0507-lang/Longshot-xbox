# Campaigns (`system/campaigns`)

A system mod.

At the title screen, when a campaign is installed, a window over the start prompt asks which story to play: the
original story, or one of the campaigns. Picking another story than the one played turns the campaigns' switches to
match and restarts the game. One story alone asks nothing. A campaign is a modpack: a mod with `[campaign]` in its
`mod.toml`, played in saves of its own, with only its own mods ([docs/modding/campaigns.md](../../../docs/modding/campaigns.md)).

## How

1. **The campaigns**: the Mods tab's rows (`mods.host`'s `tab()`) whose page has a `campaign`, in the list's order.
   The story played is the first of them that is on, else the original story.
2. **The window**: at the first frame in the title screen that is not loading, unless this start skips the title
   (`saves.titleSkip()` is `waiting`, `changed` or `picked`). Docked at the bottom, over the start prompt. Read only,
   with the reason, when the host cannot change mods now (`state()`'s `channel` is null).
3. **The choice**: `setMods` turns the chosen campaign on and every other campaign off (the player's other mods are left
   as they are), then `restartToApply()`. The story played again closes the window and changes nothing.

What a campaign holds back while it is played (the player's other mods) is the resolver's, not this mod's:
`game/crates/api/src/loader/resolve.rs`, reason `campaign`.

## Settings and keys

- `ask_at_title` (toggle, on; Gameplay tab, before Bug report). Off: no window, and the story played stays as it is
  (the Mods tab still switches campaigns). Kept in `longshot_options.ini`. No keys.

## API and permissions

- `longshot/mods-host` (**`mods.host`**, system mods only): `tab()`, `state()`, `setMods()`, `restartToApply()`.
- `longshot/ui` (**`ui.window`**) and its kit: the window.
- `longshot/game`'s `update` and `state()`, `longshot/storage`'s `saves.titleSkip()` (**`state.read`**).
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
- **Inline submods** (the mods a campaign holds in its own folder, `mods/`) are not loaded from it yet: each is
  installed beside the campaign, as an installed submod is. A campaign names both kinds in `dependencies`.
