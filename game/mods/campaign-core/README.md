# Mapmaking toolbox: Core (system/campaign-core)

What a campaign made of the campaign systems would otherwise need code of its own for. A campaign that depends on
`system/campaign-core` and the systems it uses holds data only (its `data/` folder, read by every system through its
anchor).

- **Content module** (`src/content.ts`): reads every system's data and checks them against each other (the NPCs
  against the shops, minigames and seeks; the scenes against the NPCs and maps), and says in the log what the campaign
  has. It declares nothing: each system's content is its own mod's.
- **Entry** (`src/main.tsx`): reads the systems' data once more for its cross-checks and mounts a debug page with the
  campaign's own flags. It is no glue between the systems: each tells the others what they need itself (the NPCs tell
  the scenes who is where Link is, the pickups tell the items what lies in a tier's look).
- **Settings:** none. **Sites:** none. **Permissions:** `content.add` and `state.read` for the reads, `storage` for
  the readers it shares with the systems, `ui.settings` for the debug page.
- **Works alone / with:** every system is optional to it (`"? <id> >= 0.1.0"` in `mod.toml`). It reads and checks
  only the systems that are in the game, and its debug page lists only their flags; a campaign names the systems it
  uses in its own manifest.
- **With no campaign played** it reads nothing and says so once in its log.

`Longshot.exe mod test game/mods/campaign-core` runs it with no other system in the game (`test/alone.test.ts`: each
cross-check said off once, no fault). With the systems, test it through a campaign's own tests
(`Longshot.exe mod test <campaign>`): the fake game runs this checkout's system mods beside the campaign.
