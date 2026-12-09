import { update } from "longshot/game";
import items from "longshot/items";
import * as log from "longshot/log";
import player from "longshot/player";
import { offerItem, own } from "./catalog.js";
export const holds = (campaign, item) => items.held(offerItem(campaign, item)) ?? 0;
export function holdsOrBetter(campaign, item) {
    const it = campaign.find((i) => i.tiers.some((t) => t.id === item));
    if (!it)
        return holds(campaign, item);
    const k = it.tiers.findIndex((t) => t.id === item);
    return it.tiers.slice(k).reduce((n, t) => n + (items.held(own(t)) ?? 0), 0);
}
export function giveItem(campaign, item, count) {
    void items.grant(offerItem(campaign, item), { count });
}
const pending = [];
let retrying = null;
const tryRemove = (item, count) => {
    try {
        return items.remove(item, { count });
    }
    catch (e) {
        log.warn(`purse: ${item} could not be taken: ${String(e)}`);
        return true;
    }
};
export function takeItem(campaign, item, count) {
    const name = offerItem(campaign, item);
    if (tryRemove(name, count))
        return;
    pending.push({ item: name, count });
    retrying ??= update.on(() => {
        while (pending.length && tryRemove(pending[0].item, pending[0].count))
            pending.shift();
        if (pending.length)
            return;
        retrying?.off();
        retrying = null;
    });
}
export const rupees = () => player.state()?.rupees ?? null;
export function addRupees(n) {
    const s = player.state();
    if (s?.rupees == null)
        return false;
    const to = Math.max(0, s.rupees + n);
    return player.set({ rupees: s.maxRupees ? Math.min(s.maxRupees, to) : to });
}
