// A small BYML (version 7, little-endian) writer for the tests: dictionaries, arrays and strings, enough for the
// made-up tables the tests serve the fake game (a pause-menu table with one slot). Nothing here is the game's.

export type Node = string | readonly Node[] | { readonly [key: string]: Node };

function collect(n: Node, keys: Set<string>, strings: Set<string>): void {
  if (typeof n === "string") strings.add(n);
  else if (Array.isArray(n)) for (const c of n) collect(c, keys, strings);
  else
    for (const [k, v] of Object.entries(n as { readonly [key: string]: Node })) {
      keys.add(k);
      collect(v, keys, strings);
    }
}

/** A string's UTF-8 bytes (the tests' tables are ASCII; anything else is refused rather than written wrong). */
const bytesOf = (s: string): number[] =>
  Array.from(s, (c) => {
    const b = c.charCodeAt(0);
    if (b > 0x7f) throw new Error(`byml.ts writes ASCII only: "${s}"`);
    return b;
  });
const order = (a: string, b: string): number => {
  const x = bytesOf(a),
    y = bytesOf(b);
  for (let i = 0; i < Math.min(x.length, y.length); i++) if (x[i] !== y[i]) return x[i] - y[i];
  return x.length - y.length;
};

export function byml(root: Node): Uint8Array {
  const keys = new Set<string>(),
    strings = new Set<string>();
  collect(root, keys, strings);
  const keyList = [...keys].sort(order),
    strList = [...strings].sort(order);
  const out: number[] = [];
  const u8 = (v: number) => out.push(v & 0xff);
  const u24 = (v: number) => {
    u8(v);
    u8(v >> 8);
    u8(v >> 16);
  };
  const u32 = (v: number) => {
    u24(v);
    u8(v >>> 24);
  };
  const set32 = (at: number, v: number) => {
    out[at] = v & 0xff;
    out[at + 1] = (v >> 8) & 0xff;
    out[at + 2] = (v >> 16) & 0xff;
    out[at + 3] = (v >>> 24) & 0xff;
  };
  const align = () => {
    while (out.length % 4) u8(0);
  };
  const table = (list: string[]): number => {
    align();
    const start = out.length;
    u8(0xc2);
    u24(list.length);
    const offs = out.length;
    for (let i = 0; i <= list.length; i++) u32(0);
    list.forEach((s, i) => {
      set32(offs + 4 * i, out.length - start);
      for (const b of bytesOf(s)) u8(b);
      u8(0);
    });
    set32(offs + 4 * list.length, out.length - start);
    return start;
  };
  // (the header, its offsets filled in below)
  u8(0x59);
  u8(0x42);
  u8(7);
  u8(0);
  u32(0);
  u32(0);
  u32(0);
  set32(4, table(keyList));
  set32(8, table(strList));
  const node = (n: Node): number => {
    // (containers after their children: each child's offset is known when its parent is written)
    if (Array.isArray(n)) {
      const kids = n.map((c) => (typeof c === "string" ? -1 : node(c)));
      align();
      const start = out.length;
      u8(0xc0);
      u24(n.length);
      for (const c of n) u8(typeof c === "string" ? 0xa0 : Array.isArray(c) ? 0xc0 : 0xc1);
      align();
      n.forEach((c, i) => u32(typeof c === "string" ? strList.indexOf(c) : kids[i]));
      return start;
    }
    const entries = Object.entries(n as { readonly [key: string]: Node }).sort((a, b) => order(a[0], b[0]));
    const kids = entries.map(([, c]) => (typeof c === "string" ? -1 : node(c)));
    align();
    const start = out.length;
    u8(0xc1);
    u24(entries.length);
    entries.forEach(([k, c], i) => {
      u24(keyList.indexOf(k));
      u8(typeof c === "string" ? 0xa0 : Array.isArray(c) ? 0xc0 : 0xc1);
      u32(typeof c === "string" ? strList.indexOf(c) : kids[i]);
    });
    return start;
  };
  if (typeof root === "string") throw new Error("a BYML root is a dictionary or an array");
  set32(12, node(root));
  return new Uint8Array(out);
}
