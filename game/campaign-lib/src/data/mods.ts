// The campaign systems' mod ids, in one place: each is one of Longshot's system mods (game/mods/campaign-<name>,
// `system/campaign-<name>`). Every mod names another by these (a `load`, an event it hears, a content name of another
// mod's), so renaming the systems is this file alone. No campaign is named: the systems read whichever is played.

const system = <N extends string>(name: N): `system/campaign-${N}` => `system/campaign-${name}`;

/** Each system mod's id, by its name (`game/mods/campaign-<name>`). */
export const MODS = {
  battles: system("battles"),
  cinematics: system("cinematics"),
  dialogs: system("dialogs"),
  finale: system("finale"),
  flags: system("flags"),
  hud: system("hud"),
  items: system("items"),
  maps: system("maps"),
  minigames: system("minigames"),
  npcs: system("npcs"),
  pickups: system("pickups"),
  "quest-log": system("quest-log"),
  quests: system("quests"),
  scenes: system("scenes"),
  shops: system("shops"),
  start: system("start"),
  core: system("core"),
} as const;
