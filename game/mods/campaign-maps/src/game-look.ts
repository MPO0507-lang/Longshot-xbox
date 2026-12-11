// The maps' looks declared as the game's own models (the package's maps/look.ts): each piece a model of the campaign's,
// its glTF in a copy of SHAPE wearing the piece's game textures (its look set where its material names one), and an
// actor placed as the map's.
import { actor, model } from "longshot/content";

import type { Lamp } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/light.js";
import type { Vec3 } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { lookPieces } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/look.js";

/** The actor each piece is placed as: a static map piece of the game's (Kakariko's flagstone; no body of its own: the
 *  map's solids hold). Its model is the piece's own. */
const DONOR = "Land_Kakariko_FlagStone_A_05";

/** The game model each piece is drawn in: one rigid shape on one bone, one LOD, its material an albedo, a normal and a
 *  roughness map and the bake defaults (the flagstone's kind): a Lake Hylia rock. Its three maps are named the piece's
 *  set. Its material takes no tint (its vertex colour is not one: checked in the game), so a piece's colour is its
 *  set's own: a material whose tint changes it names a set of that colour (build_kit's game_material `look`). */
const SHAPE = "Land_LakeHrl_Rock_B.Land_LakeHrl_Rock_B_01";
const SHAPE_SET = "Land_LakeHrl_Rock_B";

/** Sets drawn in a game model that wears them already, its material the right kind: lava glows (the Fire Temple's
 *  molten lava, its material emissive with the set's _Emc, orange in its colour and its glow; its cooled lava's grey
 *  albedo read white at noon). */
const OWN_DONORS: Readonly<Record<string, string>> = {
  CmnTex_Lava_Heat_A: "Land_FireTemple_Etc_A.Land_FireTemple_26_Lava_A_01",
  CmnTex_Lava_Goron_Cool_A: "Land_FireTemple_Floor_A.Land_FireTemple_26_LavaFloor_A_01",
};

/** A map's pieces declared (a model and an actor each): where each stands in the map's own space (the caller places
 *  and turns it). */
export function lookActors(m: CampaignMap): { actor: string; position: Vec3 }[] {
  // (an id: letters and digits, at most 24: Look, the map's id in words, the piece's number)
  const word = m.data.id
    .split(/[^A-Za-z0-9]+/)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join("")
    .slice(0, 15);
  return lookPieces(m).map((p, k) => {
    // (the set it wears where the game draws it: its material's look set, else its own)
    const set = (p.look ?? p.texture).replace(/_Alb$/, "");
    const id = `Look${word}${k}`;
    const own = OWN_DONORS[set];
    const look = own
      ? model({ id, gltf: p.file, from: own })
      : model({
          id,
          gltf: p.file,
          from: SHAPE,
          gameTextures: {
            [`${SHAPE_SET}_Alb`]: `${set}_Alb`,
            [`${SHAPE_SET}_Nrm`]: `${set}_Nrm`,
            [`${SHAPE_SET}_Rgh`]: `${set}_Rgh`,
          },
        });
    return { actor: actor({ id, from: DONOR, model: look }), position: p.position };
  });
}

/** A lamp's strength and reach as the game's point light's intensity (the game's: a door's highlight 3, a lava pool's
 *  500); calibrated in the game against the world layer's lamps (docs/map.md, The look as the game's models). */
const LAMP_INTENSITY = 0.1;

/** A map's lamps as the game's own point lights, where each stands in the map's own space (the caller places it): a
 *  lamp shown by a flag is left out (the game's placement has no switch: it would burn before its flag); one with
 *  hours burns at every hour (the game's own lamps too: at noon the sun drowns it). */
export const lampLights = (
  lamps: readonly Lamp[],
): { position: Vec3; color: string; intensity: number; radius: number; flicker: boolean }[] =>
  lamps
    .filter((l) => !l.presence)
    .map((l) => ({
      position: [l.position[0], l.position[1], l.position[2]] as Vec3,
      color: l.color,
      intensity: Math.max(0.1, l.strength * l.range * l.range * LAMP_INTENSITY),
      // (the light's size: a lamp near a floor or a pool, as a hearth or lava's, lights it softly, not a blinding spot)
      radius: Math.min(2, Math.max(0.2, l.range / 8)),
      flicker: /fire|torch|hearth|lantern|brazier|lava/i.test(l.name),
    }));
