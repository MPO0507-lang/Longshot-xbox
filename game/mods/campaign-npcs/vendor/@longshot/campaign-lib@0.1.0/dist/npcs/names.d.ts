/** The NPCs submod: its id names the copies. */
export declare const NPCS_MOD: "system/campaign-npcs";
/** The game's plain character every NPC's copy is made from (the NPCs submod's content, declare.ts): its behaviour (a
 *  character who stands, walks its schedule and talks), its schedule (one entry, its talk: the NPC's own takes its
 *  place). Nothing of a story of the game's. */
export declare const BASE = "Npc_Hylia_001_Adult";
/** A copy's game name (`Npc_M<word>_Smith0`: the first part its base's, as the content plan names a copy): what the
 *  game lists as its actor file. */
export declare const copyGameName: (copy: string) => string;
/** A copy named for the API from any mod: `system/campaign-npcs:Smith0`. */
export declare const copyRef: (copy: string) => string;
/** The mod that makes the NPCs' talks (their dialogs, data/npcs/<id>/dialog.json): the dialogs submod (game/mods/campaign-dialogs,
 *  its content module). Its word names each talk's flow and EventSetting row. */
export declare const TALKS_MOD: "system/campaign-dialogs";
/** The EventSetting row an NPC's copies talk through (content's `talk`): its dialog's talk, `<word>_Talk_<npc>` (its
 *  id's `-` as `_`), made by the talks' mod with this same name. */
export declare const talkRow: (npc: string) => string;
/** The EventSetting row an NPC's copies play when Link shows them an item it answers (its dialog's `when.shown`
 *  triggers): `<word>_Show_<npc>`, made by the talks' mod beside its talk; the copies' ShowItemReplaceEventParam
 *  names it. */
export declare const showRow: (npc: string) => string;
/** The game's character whose ShowItemReplaceEventParam an NPC that answers an item shown copies: the guard's
 *  (`Npc_Hylia_Soldier_003`), who wants Zelda's Letter (its ShowItemType the letter's: a campaign item shown is built
 *  on Item_ZeldaLetter, a still item: the Wake-Up Cucco's actor moves its model with the cucco's own animations). */
export declare const SHOW_DONOR = "Npc_Hylia_Soldier_003";
/** What an NPC that answers an item shown is given (content's `gameParams`): the donor's ShowItemReplaceEventParam, its
 *  event the NPC's show row (`showRow`). A new character's copies get it from the NPCs mod; a character of the game's
 *  taken (`takes`) from the dialogs mod, with its talk: its own show, the game's, is replaced. */
export declare const showParams: (npc: string) => {
    ShowItemReplaceEventParam: {
        from: string;
        set: {
            [path: string]: string;
        };
    };
};
/** The game's variant actors that share one schedule file (their `AIScheduleParam`): a day or a talk set on one is set
 *  on every one of them, so one NPC takes them. Seen in the game's files of Kokiri Forest and Kakariko (2026-12-10):
 *  the shop keeper and his `_ShortStock`, Saria and her `_OcarinaHolder`, the Kokiri 011 and his `_NoThroughGround`.
 *  `mod catalog --maps` writes the actors that share each character's file (`game/characters/<actor>.json`,
 *  `shares`). */
export declare const SHARED_SCHEDULES: readonly (readonly string[])[];
/** The actors whose schedule file is `actor`'s (itself first, then its variants that share it). */
export declare const sharingSchedule: (actor: string) => readonly string[];
