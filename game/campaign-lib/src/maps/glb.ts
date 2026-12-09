// A map's scene (map.glb, glTF 2.0 binary as Blender exports it): its objects, each with where it is, its custom
// properties (glTF `extras`) and, for a mesh, its bounds. Only what the maps system needs: no mesh data is decoded.

/** One object of the scene, its transform the whole of its parents' and its own. */
export type SceneNode = {
  readonly name: string;
  /** Metres, +Y up (the game's axes). */
  readonly position: readonly [number, number, number];
  /** Rotation in radians about X, Y and Z (applied Z, then Y, then X: the game's order). */
  readonly rotate: readonly [number, number, number];
  /** Its heading about the up axis (radians): where its forward (+Z) points, 0 along +Z. */
  readonly turn: number;
  /** Where an empty faces (radians, as turn): along its arrow (a Blender empty's +Z, glTF's local +Y) when the arrow
   *  lies near the ground, as the map kit's arrival points are made; else as turn (Blender's front, -Y). */
  readonly facing: number;
  readonly scale: readonly [number, number, number];
  /** Its custom properties. */
  readonly extras: { readonly [key: string]: unknown };
  /** A mesh's bounds in its own space (its POSITION accessor's min and max), null for an empty. */
  readonly bounds: { readonly min: readonly number[]; readonly max: readonly number[] } | null;
};

type Vec3 = [number, number, number];
type Quat = [number, number, number, number];

const GLB = 0x46546c67; // "glTF"
const JSON_CHUNK = 0x4e4f534a; // "JSON"

/** The JSON of a glb: its first chunk. Throws on a file that is not a glb. */
export function glbJson(bytes: ArrayBuffer): { [key: string]: unknown } {
  return JSON.parse(glbText(bytes)) as { [key: string]: unknown };
}

/** A glb's JSON chunk as text (`glbJson` is its parse): two steps, for a script that runs each in its own frame (a
 *  map's 80 KB, made text and parsed in one step, ran 3 to 8 ms of the 5 a callback may). */
export function glbText(bytes: ArrayBuffer): string {
  const v = new DataView(bytes);
  if (bytes.byteLength < 20 || v.getUint32(0, true) !== GLB) throw new Error("not a glb (glTF binary) file");
  const length = v.getUint32(12, true);
  if (v.getUint32(16, true) !== JSON_CHUNK || 20 + length > bytes.byteLength) throw new Error("a glb without its JSON");
  const b = new Uint8Array(bytes, 20, length);
  // (the bytes made text a slice at a time, by the engine: a character at a time, a map's 40 KB took 7 ms of the 5 a
  // callback may run. Each slice handed to fromCharCode as it is, no Array.from copy: timed in QuickJS on 45 KB, the
  // decode went from 3.5 to 5 ms (over the limit alone, when 13 mods start at once) to 1.4, UTF-8 pass included)
  const parts: string[] = [];
  for (let i = 0; i < b.length; i += 8192) parts.push(String.fromCharCode.apply(null, b.subarray(i, i + 8192) as unknown as number[]));
  return decodeURIComponent(escape(parts.join("")));
}

const qmul = (a: Quat, b: Quat): Quat => [
  a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
  a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
  a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
  a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
];

function qrotate(q: Quat, v: Vec3): Vec3 {
  const p = qmul(qmul(q, [v[0], v[1], v[2], 0]), [-q[0], -q[1], -q[2], q[3]]);
  return [p[0], p[1], p[2]];
}

/** A quaternion as X, Y, Z angles (radians), for a rotation applied Z, then Y, then X. */
function euler(q: Quat): Vec3 {
  const [x, y, z, w] = q;
  const sy = Math.max(-1, Math.min(1, 2 * (w * y - z * x)));
  return [Math.atan2(2 * (w * x + y * z), 1 - 2 * (x * x + y * y)), Math.asin(sy), Math.atan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z))];
}

/** Every object of the scene's first scene (or every root), its parents' transforms applied (a parent's scale only
 *  where it is uniform, as Blender's exports are). */
export function sceneNodes(gltf: { [key: string]: unknown }): SceneNode[] {
  type N = { name?: string; translation?: Vec3; rotation?: Quat; scale?: Vec3; children?: number[]; mesh?: number; extras?: { [key: string]: unknown } };
  const nodes = (gltf.nodes ?? []) as N[];
  const meshes = (gltf.meshes ?? []) as { primitives: { attributes: { POSITION?: number } }[] }[];
  const accessors = (gltf.accessors ?? []) as { min?: number[]; max?: number[] }[];
  const scenes = (gltf.scenes ?? []) as { nodes?: number[] }[];
  const roots = scenes[(gltf.scene as number | undefined) ?? 0]?.nodes ?? nodes.map((_, i) => i);
  const out: SceneNode[] = [];
  const walk = (i: number, pos: Vec3, rot: Quat, scl: number) => {
    const n = nodes[i];
    if (!n) return;
    const t = n.translation ?? [0, 0, 0];
    const r = n.rotation ?? [0, 0, 0, 1];
    const s = n.scale ?? [1, 1, 1];
    const at = qrotate(rot, [t[0] * scl, t[1] * scl, t[2] * scl]);
    const position: Vec3 = [pos[0] + at[0], pos[1] + at[1], pos[2] + at[2]];
    const rotation = qmul(rot, r);
    let bounds: SceneNode["bounds"] = null;
    if (n.mesh !== undefined) {
      const acc = meshes[n.mesh]?.primitives.map((p) => accessors[p.attributes.POSITION ?? -1]).filter((a) => a?.min && a?.max) ?? [];
      if (acc.length) {
        bounds = {
          min: [0, 1, 2].map((k) => Math.min(...acc.map((a) => a!.min![k]))),
          max: [0, 1, 2].map((k) => Math.max(...acc.map((a) => a!.max![k]))),
        };
      }
    }
    const fwd = qrotate(rotation, [0, 0, 1]);
    const arrow = qrotate(rotation, [0, 1, 0]);
    const flat = Math.hypot(arrow[0], arrow[2]) > 0.7;
    out.push({ name: n.name ?? `node ${i}`, position, rotate: euler(rotation), turn: Math.atan2(fwd[0], fwd[2]), facing: flat ? Math.atan2(arrow[0], arrow[2]) : Math.atan2(fwd[0], fwd[2]), scale: [s[0] * scl, s[1] * scl, s[2] * scl], extras: n.extras ?? {}, bounds });
    const childScale = Math.abs(s[0] - s[1]) < 1e-6 && Math.abs(s[1] - s[2]) < 1e-6 ? scl * s[0] : scl;
    for (const c of n.children ?? []) walk(c, position, rotation, childScale);
  };
  for (const r of roots) walk(r, [0, 0, 0], [0, 0, 0, 1], 1);
  return out;
}
