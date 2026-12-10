import { word } from "../data/names.js";
import { MODS } from "../data/mods.js";
export const NPCS_MOD = MODS.npcs;
export const BASE = "Npc_Hylia_001_Adult";
export const copyGameName = (copy) => `${BASE.split("_")[0]}_${word(NPCS_MOD)}_${copy}`;
export const copyRef = (copy) => `${NPCS_MOD}:${copy}`;
export const TALKS_MOD = MODS.dialogs;
export const talkRow = (npc) => `${word(TALKS_MOD)}_Talk_${npc.replace(/-/g, "_")}`;
export const showRow = (npc) => `${word(TALKS_MOD)}_Show_${npc.replace(/-/g, "_")}`;
export const SHOW_DONOR = "Npc_Hylia_Soldier_003";
export const showParams = (npc) => ({
    ShowItemReplaceEventParam: { from: SHOW_DONOR, set: { "ShowItemReplaceEventParamList/0/EventName": `Work/Event/EventSetting/${showRow(npc)}.engine__event__EventSettingParam.gyml` } },
});
export const SHARED_SCHEDULES = [
    ["Npc_Kokiri_001_Shop_Child", "Npc_Kokiri_001_Shop_Child_ShortStock"],
    ["Npc_Kokiri_Saria_Child", "Npc_Kokiri_Saria_Child_OcarinaHolder"],
    ["Npc_Kokiri_011_Child", "Npc_Kokiri_011_Child_NoThroughGround"],
];
export const sharingSchedule = (actor) => {
    const g = SHARED_SCHEDULES.find((s) => s.includes(actor));
    return g ? [actor, ...g.filter((a) => a !== actor)] : [actor];
};
