import { MODS } from "../data/mods.js";
import { hash, word } from "../data/names.js";
export const challengeName = (q) => `${word(MODS.quests)}_${q.id.replace(/-/g, "_")}`;
export const challengeFlag = (q) => `Step_${challengeName(q)}`;
export const stepValue = (s) => s.id.replace(/-/g, "_");
export const NOT_READY = "NotReady";
export const READY = "Ready";
export const COMPLETE = "Complete";
export const logged = (q) => q.steps.every((s) => s.log !== undefined);
export const challengeValues = (q) => [NOT_READY, READY, ...q.steps.map(stepValue), COMPLETE];
export function challengeValue(q, done) {
    if (done <= 0)
        return READY;
    if (done >= q.steps.length)
        return COMPLETE;
    return stepValue(q.steps[done - 1]);
}
export function wanted(q, done) {
    const value = challengeValue(q, done);
    return { value, hash: hash(value) };
}
export function behind(q, now, value) {
    const values = challengeValues(q);
    return values.findIndex((v) => hash(v) === now) < values.indexOf(value);
}
