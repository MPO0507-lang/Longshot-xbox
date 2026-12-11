"""Export an author's static mesh to Longshot's game-independent LSMESH1 format.

Run with Blender's Python (or a Python with bpy installed). No game files are read.
Example: blender --background --python scripts/blender_static_mesh.py -- table.blend
    --object Table --out models/table.lsmesh --height 0.8 --triangles 20000 --yaw 90

Output: metres, Y up, +Z forward; position, normal, tangent xyzw, UV, triangle indices.
The source is never saved. A rig must be posed before export; only its evaluated static geometry is exported.
"""
import argparse
import math
from pathlib import Path
import struct
import sys


def main():
    import bpy
    from mathutils import Matrix, Vector

    args = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else sys.argv[1:]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('--object', required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--height', type=float, default=1.7)
    parser.add_argument('--triangles', type=int, default=20000)
    parser.add_argument('--yaw', type=float, default=0)
    a = parser.parse_args(args)
    if not math.isfinite(a.height) or not 0 < a.height <= 100 or not 1 <= a.triangles <= 200000 or not math.isfinite(a.yaw):
        parser.error('height must be 0..100 metres, triangles 1..200000, yaw finite')
    if a.source.suffix.lower() == '.blend':
        bpy.ops.wm.open_mainfile(filepath=str(a.source.resolve()), load_ui=False)
    elif a.source.suffix.lower() in ('.gltf', '.glb'):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(a.source.resolve()))
    elif a.source.suffix.lower() == '.obj':
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.wm.obj_import(filepath=str(a.source.resolve()))
    elif a.source.suffix.lower() == '.fbx':
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.fbx(filepath=str(a.source.resolve()))
    else:
        parser.error('source must be .blend, .glb, .gltf, .obj or .fbx')
    obj = bpy.data.objects.get(a.object)
    if obj is None or obj.type != 'MESH':
        parser.error('the selected object is not a mesh')
    if len(obj.data.materials) > 1:
        parser.error('this static importer supports one material; combine and bake the materials first')
    bpy.context.view_layer.update()
    original = sum(len(p.vertices) - 2 for p in obj.data.polygons)
    if original > a.triangles:
        decimate = obj.modifiers.new('Longshot export detail', 'DECIMATE')
        decimate.ratio = a.triangles / original
    evaluated = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    mesh = evaluated.to_mesh()
    try:
        if not mesh.uv_layers:
            parser.error('the mesh needs a UV map')
        mesh.calc_loop_triangles()
        mesh.calc_tangents(uvmap=mesh.uv_layers.active.name)
        game_axes = Matrix(((1, 0, 0), (0, 0, 1), (0, -1, 0)))
        turn = Matrix.Rotation(math.radians(a.yaw), 3, 'Y')
        linear = turn @ game_axes @ evaluated.matrix_world.to_3x3()
        if linear.determinant() <= 0:
            parser.error('apply mirrored transforms before exporting')
        normal_matrix = linear.inverted().transposed()
        positions = [turn @ game_axes @ (evaluated.matrix_world @ v.co) for v in mesh.vertices]
        low = Vector(tuple(min(p[c] for p in positions) for c in range(3)))
        high = Vector(tuple(max(p[c] for p in positions) for c in range(3)))
        if high.y - low.y <= 1e-6:
            parser.error('the mesh has no height')
        origin = Vector(((low.x + high.x) / 2, low.y, (low.z + high.z) / 2))
        scale = a.height / (high.y - low.y)
        # The runtime refuses a position past 10000 m on any axis: a wide, flat mesh scaled to --height can reach it.
        for axis, c in (('X', 0), ('Z', 2)):
            half = (high[c] - low[c]) / 2 * scale
            if half > 10000:
                parser.error(f'the mesh reaches {half:.0f} m along {axis} at --height {a.height:g}; the runtime '
                             'limit is 10000 m: lower --height or check the source scale')
        vertices, indices, seen = [], [], {}
        uv = mesh.uv_layers.active.data
        for tri in mesh.loop_triangles:
            for li in tri.loops:
                loop = mesh.loops[li]
                pos = (positions[loop.vertex_index] - origin) * scale
                norm = (normal_matrix @ mesh.corner_normals[li].vector).normalized()
                tangent = (linear @ loop.tangent).normalized()
                # PNG rows and the game's UV origin run from the top; Blender's UV origin is at the bottom.
                values = (*pos, *norm, *tangent, -loop.bitangent_sign, uv[li].uv.x, 1 - uv[li].uv.y)
                if not all(math.isfinite(v) for v in values):
                    parser.error('mesh contains non-finite data')
                if any(v < 0 or v > 1 for v in values[10:]):
                    parser.error('UVs must be in 0..1 for the template normalized UV layout')
                packed = struct.pack('<12f', *values)
                if packed not in seen:
                    seen[packed] = len(vertices)
                    vertices.append(packed)
                indices.append(seen[packed])
        if len(vertices) > 200000 or len(indices) > 600000:
            parser.error('export exceeds the runtime limit; reduce --triangles')
        a.out.parent.mkdir(parents=True, exist_ok=True)
        with a.out.open('wb') as out:
            out.write(struct.pack('<8sII', b'LSMESH1\0', len(vertices), len(indices)))
            out.writelines(vertices)
            out.write(struct.pack(f'<{len(indices)}I', *indices))
        print(f'Exported {len(vertices)} vertices, {len(indices) // 3} triangles, {a.height:g} m: {a.out}', flush=True)
    finally:
        evaluated.to_mesh_clear()


if __name__ == '__main__':
    main()
