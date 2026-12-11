import { load } from "longshot/mods";
import { there } from "./siblings.js";
export async function reach(id, feature) {
    if (!there(id, feature))
        return null;
    try {
        return (await load(id));
    }
    catch {
        return null;
    }
}
