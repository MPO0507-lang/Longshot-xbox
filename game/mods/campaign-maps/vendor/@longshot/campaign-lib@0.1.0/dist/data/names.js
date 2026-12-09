// The campaign's names in the game: its word (the one Longshot's content plan gives a mod, "M" and the FNV-1a 32 of
// its id), which names its maps, flows and rows, and the game's MurmurHash3 x86 32, which names its flags and their
// values. Pure: the content module and the runtime both use it.
/** A mod's word: "M" and the FNV-1a 32 of its id (Longshot's content plan `word`). */
export function word(modId) {
    let h = 0x811c9dc5;
    for (let i = 0; i < modId.length; i += 1)
        h = Math.imul(h ^ modId.charCodeAt(i), 0x01000193) >>> 0;
    return `M${h.toString(16).padStart(8, "0")}`;
}
/** A text's UTF-8 bytes (the mods' engine has no TextEncoder). */
function utf8(s) {
    const out = [];
    for (const ch of s) {
        const c = ch.codePointAt(0);
        if (c < 0x80)
            out.push(c);
        else if (c < 0x800)
            out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
        else if (c < 0x10000)
            out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        else
            out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
    }
    return out;
}
/** The game's hash of a name (MurmurHash3 x86 32, seed 0, over its UTF-8 bytes): a flag's, or an enum value's, as
 *  `game.flags` reads and writes it. */
export function hash(name) {
    const b = utf8(name);
    const c1 = 0xcc9e2d51;
    const c2 = 0x1b873593;
    let h = 0;
    const blocks = b.length >> 2;
    for (let i = 0; i < blocks; i += 1) {
        let k = b[i * 4] | (b[i * 4 + 1] << 8) | (b[i * 4 + 2] << 16) | (b[i * 4 + 3] << 24);
        k = Math.imul(k, c1);
        k = (k << 15) | (k >>> 17);
        k = Math.imul(k, c2);
        h ^= k;
        h = (h << 13) | (h >>> 19);
        h = (Math.imul(h, 5) + 0xe6546b64) | 0;
    }
    let k = 0;
    const tail = blocks * 4;
    switch (b.length & 3) {
        case 3:
            k ^= b[tail + 2] << 16;
        // falls through
        case 2:
            k ^= b[tail + 1] << 8;
        // falls through
        case 1:
            k ^= b[tail];
            k = Math.imul(k, c1);
            k = (k << 15) | (k >>> 17);
            k = Math.imul(k, c2);
            h ^= k;
    }
    h ^= b.length;
    h ^= h >>> 16;
    h = Math.imul(h, 0x85ebca6b);
    h ^= h >>> 13;
    h = Math.imul(h, 0xc2b2ae35);
    h ^= h >>> 16;
    return h >>> 0;
}
