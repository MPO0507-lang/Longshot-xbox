import { has } from "longshot";
import nav from "longshot/nav";
export async function onGround(spot, radius = 4, lift = 1) {
    if (!has("nav.closest"))
        return spot;
    try {
        const p = await nav.closest({ x: spot.x, y: spot.y + lift, z: spot.z }, { radius });
        return p ? p.position : spot;
    }
    catch {
        return spot;
    }
}
