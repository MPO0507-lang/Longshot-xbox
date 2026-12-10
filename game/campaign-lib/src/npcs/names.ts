// The NPCs' copies' names: the NPCs submod makes them (its content part), so they are its own: the content id
// `<GameId><k>` (`Smith0`, the k-th map of the NPC's day: catalog.ts `copies`), the game name
// `Npc_M<word of system/campaign-npcs>_<GameId><k>` (the first part the copied character's), and from another mod `system/campaign-npcs:<id>` where
// the API takes a mod's actor (actors.list's `file`, spawn's `type`). And the talk each copy talks through: the row its
// dialog's talk is made as, by the mod that makes the dialogs.

import { word } from "../data/names.ts";
import { MODS } from "../data/mods.ts";

/** The NPCs submod: its id names the copies. */
export const NPCS_MOD = MODS.npcs;

/** The game's plain character every NPC's copy is made from (the NPCs submod's content, declare.ts): its behaviour (a
 *  character who stands, walks its schedule and talks), its schedule (one entry, its talk: the NPC's own takes its
 *  place). Nothing of a story of the game's. */
export const BASE = "Npc_Hylia_001_Adult";

/** A copy's game name (`Npc_M<word>_Smith0`: the first part its base's, as the content plan names a copy): what the
 *  game lists as its actor file. */
export const copyGameName = (copy: string): string => `${BASE.split("_")[0]}_${word(NPCS_MOD)}_${copy}`;

/** A copy named for the API from any mod: `system/campaign-npcs:Smith0`. */
export const copyRef = (copy: string): string => `${NPCS_MOD}:${copy}`;

/** The mod that makes the NPCs' talks (their dialogs, data/npcs/<id>/dialog.json): the dialogs submod (game/mods/campaign-dialogs,
 *  its content module). Its word names each talk's flow and EventSetting row. */
export const TALKS_MOD = MODS.dialogs;

/** The EventSetting row an NPC's copies talk through (content's `talk`): its dialog's talk, `<word>_Talk_<npc>` (its
 *  id's `-` as `_`), made by the talks' mod with this same name. */
export const talkRow = (npc: string): string => `${word(TALKS_MOD)}_Talk_${npc.replace(/-/g, "_")}`;

/** The EventSetting row an NPC's copies play when Link shows them an item it answers (its dialog's `when.shown`
 *  triggers): `<word>_Show_<npc>`, made by the talks' mod beside its talk; the copies' ShowItemReplaceEventParam
 *  names it. */
export const showRow = (npc: string): string => `${word(TALKS_MOD)}_Show_${npc.replace(/-/g, "_")}`;

/** The game's character whose ShowItemReplaceEventParam an NPC that answers an item shown copies: the guard's
 *  (`Npc_Hylia_Soldier_003`), who wants Zelda's Letter (its ShowItemType the letter's: a campaign item shown is built
 *  on Item_ZeldaLetter, a still item: the Wake-Up Cucco's actor moves its model with the cucco's own animations). */
export const SHOW_DONOR = "Npc_Hylia_Soldier_003";

/** What an NPC that answers an item shown is given (content's `gameParams`): the donor's ShowItemReplaceEventParam, its
 *  event the NPC's show row (`showRow`). A new character's copies get it from the NPCs mod; a character of the game's
 *  taken (`takes`) from the dialogs mod, with its talk: its own show, the game's, is replaced. */
export const showParams = (npc: string): { ShowItemReplaceEventParam: { from: string; set: { [path: string]: string } } } => ({
  ShowItemReplaceEventParam: { from: SHOW_DONOR, set: { "ShowItemReplaceEventParamList/0/EventName": `Work/Event/EventSetting/${showRow(npc)}.engine__event__EventSettingParam.gyml` } },
});

/** The game's variant actors that share one schedule file (their `AIScheduleParam`): a day or a talk set on one is set
 *  on every one of them, so one NPC takes them. Seen in the game's files of Kokiri Forest and Kakariko (2026-12-10):
 *  the shop keeper and his `_ShortStock`, Saria and her `_OcarinaHolder`, the Kokiri 011 and his `_NoThroughGround`.
 *  `mod catalog --maps` writes the actors that share each character's file (`game/characters/<actor>.json`,
 *  `shares`). */
export const SHARED_SCHEDULES: readonly (readonly string[])[] = [
  ["Npc_Kokiri_001_Shop_Child", "Npc_Kokiri_001_Shop_Child_ShortStock"],
  ["Npc_Kokiri_Saria_Child", "Npc_Kokiri_Saria_Child_OcarinaHolder"],
  ["Npc_Kokiri_011_Child", "Npc_Kokiri_011_Child_NoThroughGround"],
];

/** The actors whose schedule file is `actor`'s (itself first, then its variants that share it). */
export const sharingSchedule = (actor: string): readonly string[] => {
  const g = SHARED_SCHEDULES.find((s) => s.includes(actor));
  return g ? [actor, ...g.filter((a) => a !== actor)] : [actor];
};
