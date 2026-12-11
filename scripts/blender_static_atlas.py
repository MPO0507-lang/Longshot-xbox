"""Combine evaluated static objects and explicit texture materials for LSMESH export.

Call prepare(objects, materials, output) from Blender Python. Each material entry
names basecolor and optional normal/roughness PNGs. normal_y is '+' (default) or
'-'; alpha_cutoff enables approximate geometry cutouts for the opaque template.
An omitted surface must have an explicit 'omit' reason. This is a texture atlas,
not a shader translator: bake procedural colours with blender_material_atlas.
The atlas is at most 4096 pixels a side, the largest image the game's skins read.
"""
import math
from pathlib import Path


def slot_material(obj, index):
    """The material a face of obj uses: its object's slot, so an object-linked override counts."""
    slots = obj.material_slots
    return slots[index].material if index < len(slots) else None


def prepare(objects, materials, output, size=4096, padding=8, triangles=80000):
    import bpy
    from mathutils import Vector
    from PIL import Image, ImageOps

    output = Path(output)
    if not objects or not 64 <= size <= 4096 or not 0 < triangles <= 200000:
        raise ValueError('objects, atlas size 64..4096 and triangles 1..200000 are required')
    for obj in objects:
        if obj.type != 'MESH' or not obj.data.uv_layers:
            raise ValueError(f'{obj.name}: expected a mesh with UVs')
    # The evaluated triangles first (modifiers applied, decimated to the budget): the atlas's tiles are allocated
    # from the materials they use, as a modifier can add faces of a material the source faces lack.
    sources = []
    total = sum(sum(len(p.vertices)-2 for p in o.data.polygons) for o in objects)
    temporary = []
    try:
        for obj in objects:
            if total > triangles:
                modifier = obj.modifiers.new('Atlas detail', 'DECIMATE')
                modifier.ratio = triangles / total
                temporary.append((obj, modifier))
        bpy.context.view_layer.update()
        deps = bpy.context.evaluated_depsgraph_get()
        for obj in objects:
            ev = obj.evaluated_get(deps)
            mesh = ev.to_mesh()
            try:
                if ev.matrix_world.to_3x3().determinant() <= 0:
                    raise ValueError(f'{obj.name}: apply mirrored transforms before combining')
                matrix = ev.matrix_world.to_3x3().inverted().transposed()
                uv = mesh.uv_layers.active.data
                mesh.calc_loop_triangles()
                for tri in mesh.loop_triangles:
                    mat = slot_material(ev, tri.material_index)
                    if mat is None or mat.name not in materials:
                        raise ValueError(f'{obj.name}: unmapped material {mat}')
                    if materials[mat.name].get('omit'):
                        continue
                    v = [(ev.matrix_world @ mesh.vertices[mesh.loops[i].vertex_index].co,
                          (matrix @ mesh.corner_normals[i].vector).normalized(), uv[i].uv.copy()) for i in tri.loops]
                    if not all(math.isfinite(f) for vertex in v for vector in vertex for f in vector):
                        raise ValueError(f'{obj.name}: non-finite geometry or UVs')
                    sources.append((v, mat.name))
            finally:
                ev.to_mesh_clear()
    finally:
        for obj, modifier in temporary:
            obj.modifiers.remove(modifier)
    used = []
    for _, name in sources:
        if name not in used:
            used.append(name)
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

    def mix(a, b, t):
        return (a[0].lerp(b[0], t), a[1].lerp(b[1], t).normalized(), a[2].lerp(b[2], t))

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
            pos, norm, uv = vertex
            mapped = ((x + uv.x*inner)/size, 1-(y+(1-uv.y)*inner)/size)
            key = tuple(round(f, 7) for f in (*pos, *norm, *mapped))
            if key not in seen:
                seen[key] = len(points)
                points.append(pos); normals.append(norm); coords.append(mapped)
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
                poly = [(p[0], p[1], p[2]-Vector((u, w))) for p in poly]
                for i in range(1, len(poly)-1):
                    emit([poly[0], poly[i], poly[i+1]], name)

    for v, name in sources:
        wrapped(v, name)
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
