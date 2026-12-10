export const DEFAULT_PREFIX = "flame";
export const PREFIX = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const FORMAT = /^(?:([a-z][a-z0-9]*(?:-[a-z0-9]+)*)\.)?([a-z]+(?:-[a-z]+)*)\/([1-9][0-9]*)$/;
export function parseFormat(v) {
    const m = typeof v === "string" ? FORMAT.exec(v) : null;
    return m ? { prefix: m[1] ?? null, structure: m[2], version: Number(m[3]) } : null;
}
let own;
export function formatPrefix(prefix) {
    if (prefix !== null && !PREFIX.test(prefix))
        throw new Error(`"${prefix}" is not a format prefix (a lower-case word: "myth")`);
    own = prefix;
}
export const prefixKnown = () => own !== undefined;
export const ownPrefix = () => own ?? null;
export function forgetPrefix() {
    own = undefined;
}
export function written(structure, version) {
    const ways = [`"${structure}/${version}"`, `"${DEFAULT_PREFIX}.${structure}/${version}"`];
    if (own && own !== DEFAULT_PREFIX)
        ways.push(`"${own}.${structure}/${version}"`);
    return ways.join(" or ");
}
export function prefixRefused(f) {
    if (f.prefix === null || f.prefix === DEFAULT_PREFIX || own === undefined || f.prefix === own)
        return null;
    return `has the prefix "${f.prefix}", which is not this campaign's: write it ${written(f.structure, f.version)}${own === null ? ` (a campaign's own prefix is its data/campaign/campaign.json's "prefix")` : ""}`;
}
export function formatRefused(v, structure, version) {
    const f = parseFormat(v);
    if (!f || f.structure !== structure || f.version !== version)
        return `wants ${written(structure, version)}`;
    return prefixRefused(f);
}
