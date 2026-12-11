// A map's pit floor: what falls off its edges or into a hole with no floor of its own falls out, the game's way.

/** Metres under a map's lowest solid its pit floor lies, and how far past its solids it reaches each way. */
export const ABYSS_BELOW = 25;
export const ABYSS_PAST = 60;
/** The game's presets of a pit's floor: Link falling onto it falls out, as into the game's own pits (back where he
 *  last stood, a heart's quarter lost: the game's). */
export const ABYSS = ["Material_Stone", "Floor_Abyss"];

/** A map's pit floor, under all its solids (content.map's): what falls off its edges or into a hole with no floor of
 *  its own lands on it, and falls out the game's way. Left out of the navmesh. None for a map of no solid. */
export function abyssUnder(
  solids: readonly { position: readonly number[]; size: readonly number[] }[],
): { position: [number, number, number]; size: [number, number, number]; navmesh: false; presets: string[] } | null {
  if (!solids.length) return null;
  // (each solid's reach about its centre, whatever its turn: half its diagonal)
  const reach = (s: { size: readonly number[] }) => Math.hypot(s.size[0], s.size[2]) / 2;
  const x0 = Math.min(...solids.map((s) => s.position[0] - reach(s)));
  const x1 = Math.max(...solids.map((s) => s.position[0] + reach(s)));
  const z0 = Math.min(...solids.map((s) => s.position[2] - reach(s)));
  const z1 = Math.max(...solids.map((s) => s.position[2] + reach(s)));
  const y0 = Math.min(...solids.map((s) => s.position[1] - s.size[1] / 2));
  const r = (v: number) => Math.round(v * 100) / 100;
  return {
    position: [r((x0 + x1) / 2), r(y0 - ABYSS_BELOW), r((z0 + z1) / 2)],
    size: [r(x1 - x0 + 2 * ABYSS_PAST), 2, r(z1 - z0 + 2 * ABYSS_PAST)],
    navmesh: false,
    presets: [...ABYSS],
  };
}
