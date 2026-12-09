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
    readonly extras: {
        readonly [key: string]: unknown;
    };
    /** A mesh's bounds in its own space (its POSITION accessor's min and max), null for an empty. */
    readonly bounds: {
        readonly min: readonly number[];
        readonly max: readonly number[];
    } | null;
};
/** The JSON of a glb: its first chunk. Throws on a file that is not a glb. */
export declare function glbJson(bytes: ArrayBuffer): {
    [key: string]: unknown;
};
/** A glb's JSON chunk as text (`glbJson` is its parse): two steps, for a script that runs each in its own frame (a
 *  map's 80 KB, made text and parsed in one step, ran 3 to 8 ms of the 5 a callback may). */
export declare function glbText(bytes: ArrayBuffer): string;
/** Every object of the scene's first scene (or every root), its parents' transforms applied (a parent's scale only
 *  where it is uniform, as Blender's exports are). */
export declare function sceneNodes(gltf: {
    [key: string]: unknown;
}): SceneNode[];
