export const LEAF_LEAVES = "LeafLeaves";
function within(b, p) {
    const t = (-b.turn * Math.PI) / 180;
    const dx = p[0] - b.position[0];
    const dz = p[2] - b.position[2];
    const x = Math.cos(t) * dx + Math.sin(t) * dz;
    const z = -Math.sin(t) * dx + Math.cos(t) * dz;
    return Math.abs(x) <= b.size[0] / 2 && Math.abs(p[1] - b.position[1]) <= b.size[1] / 2 && Math.abs(z) <= b.size[2] / 2;
}
export function leafLeaves(m) {
    return m.layout.actors.some((a) => {
        if (!a.actor.startsWith("Obj_Plant_MagicBeanLeaf_") || !a.rail?.length)
            return false;
        const r = a.rail[a.rail.length - 1];
        const top = [a.position[0] + r[0], a.position[1] + r[1], a.position[2] + r[2]];
        return m.layout.exits.some((x) => within(x, top));
    });
}
