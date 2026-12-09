"""The collision of the game's actors placed in a map, drawn in Blender to check it before a run: each game actor's
static body as the game will have it in the map (Longshot bakes it into the map's compound: `content`'s
phive/shapes), a red wireframe at each actor's empty, in the collection "Game bodies (check)".

    import sys; sys.path.insert(0, "<Longshot>/game/mods/campaign-maps/tools"); import bodies; bodies.show()      # draw them
    bodies.clear()                                                                       # take them away

The shapes come from the player's own game through their Longshot (`mod bodies`: the program named by the LONGSHOT
environment variable, else `longshot` on the PATH): written to a temporary folder, read, and the folder deleted. They
are the game's data, so they never leave this PC: export_map leaves them out (each is marked `game_body`), and they are
taken out of the scene before the .blend is saved.

An actor with no static body is listed in the console: a box, a pot, a chest, a rock to break make their own body in
the game (they collide without one here); an anchor or a Gold Skulltula has none. An actor named nowhere in the game
is the builder's error."""

import os
import shutil
import subprocess
import tempfile

import bpy

COLLECTION = "Game bodies (check)"
MARK = "game_body"


def _builder():
    return os.environ.get("LONGSHOT") or shutil.which("longshot") or "longshot"


def clear(*_):
    """Take every body drawn away (the objects and their meshes)."""
    for ob in [o for o in bpy.data.objects if MARK in o.keys()]:
        bpy.data.objects.remove(ob, do_unlink=True)
    for me in [m for m in bpy.data.meshes if m.get(MARK) and m.users == 0]:
        bpy.data.meshes.remove(me)
    coll = bpy.data.collections.get(COLLECTION)
    if coll is not None and not coll.objects:
        bpy.data.collections.remove(coll)


def _game_matrix(ob):
    """The empty's placement as the export writes it, as a Blender matrix: its yaw (the arrow's heading about Z: the
    game's turn about Y), or its whole `rotate` (degrees about the game's X, Y, Z, as the game applies them: X, then
    Y, then Z), its uniform scale, its place."""
    from mathutils import Euler, Matrix

    s = ob.scale.x
    if "rotate" in ob.keys():
        x, y, z = (float(a) for a in ob["rotate"])
        game = Euler((x * 3.141592653589793 / 180, y * 3.141592653589793 / 180, z * 3.141592653589793 / 180), "XYZ")
        # (the game's axes in Blender's: x is x, the game's y is Blender's z, its z is Blender's -y)
        axes = Matrix(((1, 0, 0), (0, 0, -1), (0, 1, 0)))
        rot = axes @ game.to_matrix() @ axes.transposed()
    else:
        rot = Euler((0, 0, ob.rotation_euler.z), "XYZ").to_matrix()
    return Matrix.Translation(ob.matrix_world.translation) @ rot.to_4x4() @ Matrix.Scale(s, 4)


def show(scene=None):
    """Draw the body of every game actor placed in the scene; the actors of none listed. Returns {actor: quads}."""
    scene = scene or bpy.context.scene
    clear()
    placed = [ob for ob in scene.objects if "actor" in ob.keys() and MARK not in ob.keys()]
    actors = sorted({str(ob["actor"]) for ob in placed})
    if not actors:
        print("bodies: no game actor in the scene")
        return {}
    folder = tempfile.mkdtemp(prefix="longshot-bodies-")
    counts, meshes = {}, {}
    try:
        run = subprocess.run([_builder(), "mod", "bodies", "--out", folder, *actors], capture_output=True, text=True)
        if run.returncode != 0:
            raise RuntimeError(f"mod bodies failed: {run.stderr.strip() or run.stdout.strip()}")
        for actor in actors:
            path = os.path.join(folder, f"{actor}.obj")
            if not os.path.isfile(path):
                counts[actor] = 0
                continue
            before = set(bpy.data.objects)
            # (the file is y up, as the game: Blender's import turns it z up, the export's own turn undone)
            bpy.ops.wm.obj_import(filepath=path, forward_axis="NEGATIVE_Z", up_axis="Y")
            for ob in set(bpy.data.objects) - before:
                me = ob.data
                # (the importer's turn is on its object: kept in the mesh, which alone is used)
                me.transform(ob.matrix_basis)
                me.name = f"body:{actor}"
                me[MARK] = 1
                meshes[actor] = me
                counts[actor] = len(me.polygons)
                bpy.data.objects.remove(ob, do_unlink=True)
    finally:
        shutil.rmtree(folder, ignore_errors=True)
    coll = bpy.data.collections.get(COLLECTION) or bpy.data.collections.new(COLLECTION)
    if coll.name not in scene.collection.children:
        scene.collection.children.link(coll)
    for ob in placed:
        me = meshes.get(str(ob["actor"]))
        if me is None:
            continue
        body = bpy.data.objects.new(f"{ob.name} body", me)
        body[MARK] = 1
        body.matrix_world = _game_matrix(ob)
        body.display_type = "WIRE"
        body.show_in_front = True
        body.color = (1.0, 0.1, 0.1, 1.0)
        body.hide_render = True
        body.hide_select = True
        coll.objects.link(body)
    none = [a for a in actors if counts.get(a, 0) == 0]
    print(f"bodies: {len(actors) - len(none)} of {len(actors)} actors have a static body drawn")
    if none:
        print("bodies: no static body (they make their own in the game, or have none): " + ", ".join(none))
    return counts


# (never saved: the shapes are the player's game's)
if clear not in bpy.app.handlers.save_pre:
    bpy.app.handlers.save_pre.append(clear)
