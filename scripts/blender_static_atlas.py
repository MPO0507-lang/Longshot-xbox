"""Combine evaluated static objects and explicit texture materials for LSMESH export.

Call prepare(objects, materials, output) from Blender Python. Each material entry
names basecolor and optional normal/roughness PNGs. normal_y is '+' (default) or
'-'; alpha_cutoff enables approximate geometry cutouts for the opaque template.
An omitted surface must have an explicit 'omit' reason. This is a texture atlas,
not a shader translator: bake procedural colours with blender_material_atlas.

preserve_rig=True reads bind geometry and keeps skin weights and relative shape
keys in a new armature. It refuses implicit decimation/non-armature modifiers.
Export the result as glTF for animation preparation; LSMESH1 remains static.
"""
import math
from pathlib import Path


def prepare(objects, materials, output, size=4096, padding=8, triangles=80000, preserve_rig=False):
    import bpy
    from mathutils import Vector
    from PIL import Image, ImageOps

    output = Path(output)
    if not objects or not 64 <= size <= 8192 or not 0 < triangles <= 200000:
        raise ValueError('objects, atlas size 64..8192 and triangles 1..200000 are required')
    # The animated path reads bind geometry, not the currently evaluated pose. Keep
    # provenance through UV clipping so newly created vertices inherit skin/morph data.
    # Topology-changing modifiers require a separate, explicit rig-aware bake.
    rig = None
    if preserve_rig:
        from blender_atlas_rig import AtlasRig
        rig = AtlasRig(objects)
    used = []
    for obj in objects:
        if obj.type != 'MESH' or not obj.data.uv_layers:
            raise ValueError(f'{obj.name}: expected a mesh with UVs')
        for polygon in obj.data.polygons:
            mat = obj.data.materials[polygon.material_index]
            if mat is None or mat.name not in materials:
                raise ValueError(f'{obj.name}: unmapped material {mat}')
            if not materials[mat.name].get('omit') and mat.name not in used:
                used.append(mat.name)
    if not used:
        raise ValueError('no exportable materials')
    grid = math.ceil(math.sqrt(len(used)))
    step = size // grid
    inner = step - 2 * padding
    if padding < 1 or inner < 4:
        raise ValueError('atlas tiles too small for padding')
    defaults = {'basecolor': (255, 255, 255, 255), 'normal': (128, 128, 255, 255),
                'roughness': (153, 153, 153, 255)}
    atlases = {k: Image.new('RGBA', (size, size), v) for k, v in defaults.items()}
    alphas, tiles = {}, {}
    for index, name in enumerate(used):
        spec = materials[name]
        if not spec.get('basecolor'):
            raise ValueError(f'{name}: basecolor texture required')
        if spec.get('normal_y', '+') not in ('+', '-'):
            raise ValueError(f'{name}: normal_y must be + or -')
        x, y = index % grid * step, index // grid * step
        tiles[name] = (x + padding, y + padding)
        for kind, default in defaults.items():
            path = spec.get(kind)
            im = Image.open(path).convert('RGBA') if path else Image.new('RGBA', (1, 1), default)
            if kind == 'basecolor' and 'alpha_cutoff' in spec:
                cutoff = spec['alpha_cutoff']
                if not 0 <= cutoff <= 1:
                    raise ValueError(f'{name}: alpha_cutoff must be 0..1')
                alpha = im.getchannel('A')
                if alpha.getextrema()[0] < cutoff * 255:
                    alphas[name] = (alpha, cutoff * 255)
            if kind == 'normal' and path and spec.get('normal_y') == '-':
                r, g, b, a = im.split()
                im = Image.merge('RGBA', (r, ImageOps.invert(g), b, a))
            im = im.resize((inner, inner), Image.Resampling.LANCZOS)
            # Extend all four edges AND corners into the gutter.
            tile = im.resize((step, step), Image.Resampling.NEAREST)
            tile.paste(im, (padding, padding))
            tile.paste(im.crop((0, 0, inner, 1)).resize((inner, padding)), (padding, 0))
            tile.paste(im.crop((0, inner-1, inner, inner)).resize((inner, padding)), (padding, step-padding))
            tile.paste(im.crop((0, 0, 1, inner)).resize((padding, inner)), (0, padding))
            tile.paste(im.crop((inner-1, 0, inner, inner)).resize((padding, inner)), (step-padding, padding))
            for cx, cy in ((0, 0), (0, inner-1), (inner-1, 0), (inner-1, inner-1)):
                tile.paste(im.getpixel((cx, cy)), (0 if cx == 0 else step-padding,
                           0 if cy == 0 else step-padding, padding if cx == 0 else step,
                           padding if cy == 0 else step))
            atlases[kind].paste(tile, (x, y))

    points, normals, coords, faces, seen, counts = [], [], [], [], {}, {}
    sources = []

    def mix(a, b, t):
        result = (a[0].lerp(b[0], t), a[1].lerp(b[1], t).normalized(), a[2].lerp(b[2], t))
        if rig:
            src = {k: w*(1-t) for k, w in a[3].items()}
            for k, w in b[3].items():
                src[k] = src.get(k, 0) + w*t
            result += ({k: w for k, w in src.items() if w > 1e-10},)
        return result

    def emit(v, name, depth=0):
        if name in alphas:
            alpha, cutoff = alphas[name]
            def sample(uv):
                return alpha.getpixel((min(alpha.width-1, max(0, int(uv.x*alpha.width))),
                                       min(alpha.height-1, max(0, int((1-uv.y)*alpha.height)))))
            mid = [mix(v[i], v[(i+1) % 3], .5) for i in range(3)]
            values = [sample(p[2]) for p in v + mid]
            values.append(sample(sum((p[2] for p in v), Vector((0, 0))) / 3))
            if max(values) < cutoff:
                return
            if min(values) < cutoff and depth < 2:
                for sub in ([v[0], mid[0], mid[2]], [mid[0], v[1], mid[1]],
                            [mid[2], mid[1], v[2]], [mid[0], mid[1], mid[2]]):
                    emit(sub, name, depth+1)
                return
            if sum(values)/len(values) < cutoff:
                return
        x, y = tiles[name]
        face = []
        for vertex in v:
            pos, norm, uv = vertex[:3]
            mapped = ((x + uv.x*inner)/size, 1-(y+(1-uv.y)*inner)/size)
            key = tuple(round(f, 7) for f in (*pos, *norm, *mapped))
            if rig:
                key += tuple(sorted((k, round(w, 10)) for k, w in vertex[3].items()))
            if key not in seen:
                seen[key] = len(points)
                points.append(pos); normals.append(norm); coords.append(mapped)
                if rig:
                    sources.append(vertex[3])
            face.append(seen[key])
        if len(set(face)) == 3:
            faces.append(face)
            counts[name] = counts.get(name, 0) + 1
        if len(faces) > 200000:
            raise ValueError('cutout geometry exceeds 200000 triangles; reduce source detail')

    def wrapped(v, name):
        # Clip at integer UV boundaries before placing each repeated tile in the atlas.
        # Modulo per vertex would stretch triangles crossing a wrap boundary.
        lo = [math.floor(min(p[2][axis] for p in v)) for axis in (0, 1)]
        hi = [math.ceil(max(p[2][axis] for p in v)) for axis in (0, 1)]
        if (max(1, hi[0]-lo[0]) * max(1, hi[1]-lo[1])) > 64:
            raise ValueError(f'{name}: triangle spans more than 64 UV tiles')
        for u in range(lo[0], max(lo[0]+1, hi[0])):
            for w in range(lo[1], max(lo[1]+1, hi[1])):
                poly = v
                for axis, bound, sign in ((0, u, 1), (0, u+1, -1), (1, w, 1), (1, w+1, -1)):
                    clipped = []
                    for i, a in enumerate(poly):
                        b = poly[(i+1) % len(poly)]
                        da, db = (a[2][axis]-bound)*sign, (b[2][axis]-bound)*sign
                        if da >= 0:
                            clipped.append(a)
                        if (da < 0) != (db < 0):
                            clipped.append(mix(a, b, da/(da-db)))
                    poly = clipped
                poly = [(p[0], p[1], p[2]-Vector((u, w)), *p[3:]) for p in poly]
                for i in range(1, len(poly)-1):
                    emit([poly[0], poly[i], poly[i+1]], name)

    total = sum(sum(len(p.vertices)-2 for p in o.data.polygons) for o in objects)
    if rig and total > triangles:
        raise ValueError('rig-preserving atlas cannot decimate; simplify the source rig explicitly or raise triangles')
    temporary = []
    try:
        for obj in objects:
            if total > triangles:
                modifier = obj.modifiers.new('Atlas detail', 'DECIMATE')
                modifier.ratio = triangles / total
                temporary.append((obj, modifier))
        bpy.context.view_layer.update()
        deps = bpy.context.evaluated_depsgraph_get()
        for oi, obj in enumerate(objects):
            ev = obj if rig else obj.evaluated_get(deps)
            mesh = obj.data if rig else ev.to_mesh()
            try:
                if ev.matrix_world.to_3x3().determinant() <= 0:
                    raise ValueError(f'{obj.name}: apply mirrored transforms before combining')
                matrix = ev.matrix_world.to_3x3().inverted().transposed()
                uv = mesh.uv_layers.active.data
                mesh.calc_loop_triangles()
                for tri in mesh.loop_triangles:
                    mat = mesh.materials[tri.material_index]
                    if mat is None or mat.name not in materials:
                        raise ValueError(f'{obj.name}: unmapped evaluated material')
                    if materials[mat.name].get('omit'):
                        continue
                    v = [(ev.matrix_world @ mesh.vertices[mesh.loops[i].vertex_index].co,
                          (matrix @ mesh.corner_normals[i].vector).normalized(), uv[i].uv.copy()) for i in tri.loops]
                    if not all(math.isfinite(f) for vertex in v for vector in vertex for f in vector):
                        raise ValueError(f'{obj.name}: non-finite geometry or UVs')
                    if rig:
                        v = [p + ({(oi, mesh.loops[i].vertex_index): 1.0},) for p, i in zip(v, tri.loops)]
                    wrapped(v, mat.name)
            finally:
                if not rig:
                    ev.to_mesh_clear()
    finally:
        for obj, modifier in temporary:
            obj.modifiers.remove(modifier)
    if not faces:
        raise ValueError('no triangles remain after material cutouts')
    mesh = bpy.data.meshes.new('LongshotAtlas')
    mesh.from_pydata(points, [], faces)
    mesh.update()
    mesh.normals_split_custom_set_from_vertices(normals)
    uv = mesh.uv_layers.new(name='Atlas')
    for loop in mesh.loops:
        uv.data[loop.index].uv = coords[loop.vertex_index]
    for polygon in mesh.polygons:
        polygon.use_smooth = True
    obj = bpy.data.objects.new('LongshotAtlas', mesh)
    bpy.context.collection.objects.link(obj)
    if rig:
        rig.apply(obj, sources)
    output.mkdir(parents=True, exist_ok=True)
    for kind, im in atlases.items():
        # A uniform map has no spatial detail. Avoid charging every actor for a full atlas.
        if all(low == high for low, high in im.getextrema()):
            im = im.resize((4, 4), Image.Resampling.NEAREST)
        im.save(output/(kind+'.png'))
    Image.new('RGBA', (4, 4), 'white').save(output/'ao.png')
    material = bpy.data.materials.new('LongshotAtlas')
    material.use_nodes = True
    tex = material.node_tree.nodes.new('ShaderNodeTexImage')
    tex.image = bpy.data.images.load(str(output/'basecolor.png'))
    material.node_tree.links.new(tex.outputs['Color'], material.node_tree.nodes.get('Principled BSDF').inputs['Base Color'])
    mesh.materials.append(material)
    return obj, counts
