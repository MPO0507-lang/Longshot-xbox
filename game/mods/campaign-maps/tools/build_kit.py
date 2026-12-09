"""Buildings for a map's make script, in Blender (Z up, metres): meshes whose materials wear the game's own textures by
name. A material made by `game_material` carries a custom property `game_texture` (the name of a texture in the game's
`Tex/` folder, without `.bntx.zs`); export_map.py writes it into look.glb as an image `game:<name>`, which Longshot
reads from the player's own game when the map is drawn (docs/modding/world.md, "The game's own textures"). The
campaign ships the name, never the texture.

Every face gets texture coordinates in metres of the world, so a texture tiles at the same size on every wall: by the
face's main axis (a wall's along its width and height, a floor's across it), or along a roof's ridge and down its
slope (`roof`). Meshes made here are the look only (`solid = 0`): a building's collision is its own invisible boxes
(`wall = 1`), which keep Link out of the shapes the look has."""

import math

import bmesh
import bpy

# (each material's tile: the metres one copy of its texture covers)
_TILE = {}


def game_material(name, texture, tile=2.0, rgb=(1.0, 1.0, 1.0), look=None):
    """A material wearing the game's texture `texture`, `tile` metres a copy, tinted `rgb` (its base colour factor).
    `look`: another of the game's albedos (`..._Alb`) the material wears where the game draws the map as its own
    models (game/mods/campaign-maps/docs/map.md, The look as the game's models): the game's material takes no tint, so a set whose
    own colour is the tinted one's (a terracotta roof, a dark stone for a window's dark)."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*rgb, 1)
    m.diffuse_color = (*rgb, 1)
    m["game_texture"] = texture
    if look:
        m["game_look"] = look
    _TILE[name] = tile
    return m


def _uv_box(co, n, tile):
    """A point's coordinate on a face of normal `n`: its two other axes, in tiles (V up the world on walls)."""
    ax = max(range(3), key=lambda i: abs(n[i]))
    if ax == 2:
        return co.x / tile, co.y / tile
    if ax == 0:
        return (co.y if n[0] > 0 else -co.y) / tile, co.z / tile
    return (-co.x if n[1] > 0 else co.x) / tile, co.z / tile


def mesh(name, verts, faces, mat, uv=None, **props):
    """An object of `verts` (world metres) and `faces` (vertex indices, counter-clockwise seen from outside), wearing
    `mat`, its texture coordinates by `uv(co, normal, tile) -> (u, v)` (else by the face's main axis)."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    vs = [bm.verts.new(v) for v in verts]
    for f in faces:
        bm.faces.new([vs[i] for i in f])
    bm.normal_update()
    layer = bm.loops.layers.uv.new("UVMap")
    tile = _TILE.get(mat.name, 2.0)
    for f in bm.faces:
        for loop in f.loops:
            loop[layer].uv = (uv or _uv_box)(loop.vert.co, f.normal, tile)
    bm.to_mesh(me)
    bm.free()
    for p in me.polygons:
        p.use_smooth = False
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    ob["solid"] = 0
    for k, v in props.items():
        ob[k] = v
    return ob


def cuboid(name, lo, hi, mat, **props):
    """A box from corner `lo` to corner `hi`."""
    (x0, y0, z0), (x1, y1, z1) = lo, hi
    v = [(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0), (x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)]
    f = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    return mesh(name, v, f, mat, **props)


def beam(name, a, b, size, mat, **props):
    """A square beam `size` metres thick from point `a` to point `b` (a diagonal brace, a rafter)."""
    a, b = [float(c) for c in a], [float(c) for c in b]
    d = [b[i] - a[i] for i in range(3)]
    length = math.sqrt(sum(c * c for c in d))
    t = [c / length for c in d]
    up = (0.0, 0.0, 1.0) if abs(t[2]) < 0.9 else (1.0, 0.0, 0.0)
    s = _norm(_cross(t, up))
    u = _cross(s, t)
    h = size / 2
    corners = [(-h, -h), (h, -h), (h, h), (-h, h)]
    v = [tuple(p[i] + s[i] * cx + u[i] * cy for i in range(3)) for p in (a, b) for cx, cy in corners]
    f = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    return mesh(name, v, f, mat, **props)


def cylinder(name, c, r, z0, z1, mat, n=16, r1=None, cap=True, turn=0.0, **props):
    """A round tower (or a cone's frustum: `r1` its top radius) about (c.x, c.y) from z0 to z1, `n` sides, its first
    corner `turn` degrees round from +x."""
    r1 = r if r1 is None else r1
    t0 = math.radians(turn)
    v = []
    for k in range(n):
        a = t0 + 2 * math.pi * k / n
        v.append((c[0] + r * math.cos(a), c[1] + r * math.sin(a), z0))
    for k in range(n):
        a = t0 + 2 * math.pi * k / n
        v.append((c[0] + r1 * math.cos(a), c[1] + r1 * math.sin(a), z1))
    f = [(k, (k + 1) % n, n + (k + 1) % n, n + k) for k in range(n)]
    if cap and r1 > 1e-4:
        f.append(tuple(n + k for k in range(n)))
    if cap and r > 1e-4:
        f.append(tuple(reversed(range(n))))
    if r1 <= 1e-4:
        # (a cone's tip: one point)
        v = v[:n] + [(c[0], c[1], z1)]
        f = [(k, (k + 1) % n, n) for k in range(n)] + ([tuple(reversed(range(n)))] if cap else [])
    return mesh(name, v, f, mat, uv=_uv_round(c), **props)


def _uv_round(c):
    """Round shapes: around (the arc length on a 1 m radius) and up; caps from above."""

    def uv(co, n, tile):
        if abs(n[2]) > 0.8:
            return co.x / tile, co.y / tile
        a = math.atan2(co.y - c[1], co.x - c[0])
        r = math.hypot(co.x - c[0], co.y - c[1])
        return a * max(r, 0.5) / tile, co.z / tile

    return uv


def roof(name, x0, x1, y0, y1, z_eave, z_ridge, thick, mat, **props):
    """A gable roof over x0..x1 (its ridge along y, at the middle of x), from its eaves at `z_eave` to its ridge at
    `z_ridge`, `thick` metres of slab; its tiles run along the ridge and down the slope."""
    xm = (x0 + x1) / 2
    run = xm - x0
    rise = z_ridge - z_eave
    slope = math.hypot(run, rise)

    def uv(co, n, tile):
        if abs(n[1]) > 0.9:
            return _uv_box(co, n, tile)
        down = math.hypot(abs(co.x - xm), z_ridge - co.z)
        return co.y / tile, (slope - down) / tile

    t = thick
    # each slope a slab: its top face, its underside lower by t
    v = []
    f = []
    for side in (-1, 1):
        xe = xm + side * run
        b = len(v)
        v += [(xe, y0, z_eave), (xe, y1, z_eave), (xm, y1, z_ridge), (xm, y0, z_ridge)]
        v += [(xe, y0, z_eave - t), (xe, y1, z_eave - t), (xm, y1, z_ridge - t), (xm, y0, z_ridge - t)]
        top = (b, b + 1, b + 2, b + 3) if side < 0 else (b, b + 3, b + 2, b + 1)
        f.append(top)
        f.append(tuple(reversed([i + 4 for i in top])))
        # (its edges: the eave's, the gable ends')
        f.append((b, b + 4, b + 5, b + 1) if side < 0 else (b, b + 1, b + 5, b + 4))
        f.append((b, b + 3, b + 7, b + 4) if side < 0 else (b, b + 4, b + 7, b + 3))
        f.append((b + 1, b + 5, b + 6, b + 2) if side < 0 else (b + 1, b + 2, b + 6, b + 5))
    return mesh(name, v, f, mat, uv=uv, **props)


def gable(name, x0, x1, y, z0, z1, mat, depth=0.2, facing=-1, **props):
    """The triangle of wall under a gable roof: across x0..x1 at y, from z0 up to its peak at z1, `depth` thick, its
    face toward -y (`facing` -1) or +y (1)."""
    xm = (x0 + x1) / 2
    yb = y - facing * depth
    v = [(x0, y, z0), (x1, y, z0), (xm, y, z1), (x0, yb, z0), (x1, yb, z0), (xm, yb, z1)]
    f = [(0, 1, 2), (3, 5, 4), (0, 3, 4, 1), (1, 4, 5, 2), (2, 5, 3, 0)]
    if facing > 0:
        f = [tuple(reversed(p)) for p in f]
    return mesh(name, v, f, mat, **props)


def arch(name, cx, y, z0, w, h, mat, frame=0.35, depth=0.5, n=10, facing=-1, **props):
    """A round-topped doorway's surround on a wall at y (its face toward -y, or +y with `facing` 1): the opening `w`
    wide and `h` high from z0 (its top a half circle), `frame` metres of stone round it, `depth` deep."""
    r = w / 2
    zc = z0 + h - r
    inner, outer = [], []
    pts = [(cx - r, z0)] + [(cx - r * math.cos(math.pi * k / n), zc + r * math.sin(math.pi * k / n)) for k in range(n + 1)]
    pts.append((cx + r, z0))
    for (px, pz) in pts:
        inner.append((px, pz))
        dx, dz = px - cx, pz - zc
        if pz <= zc + 1e-6:
            outer.append((px + (frame if dx > 0 else -frame), pz))
        else:
            d = math.hypot(dx, dz)
            outer.append((cx + dx * (r + frame) / d, zc + dz * (r + frame) / d))
    yb = y - facing * depth
    v = [(px, y, pz) for px, pz in inner] + [(px, y, pz) for px, pz in outer]
    v += [(px, yb, pz) for px, pz in inner] + [(px, yb, pz) for px, pz in outer]
    m = len(inner)
    f = []
    for k in range(m - 1):
        f.append((k, m + k, m + k + 1, k + 1))                     # its front
        f.append((2 * m + k + 1, 3 * m + k + 1, 3 * m + k, 2 * m + k))  # its back
        f.append((m + k, 3 * m + k, 3 * m + k + 1, m + k + 1))      # its outside
        f.append((k + 1, 2 * m + k + 1, 2 * m + k, k))              # its inside (the opening's)
    f.append((0, 2 * m, 3 * m, m))
    f.append((m - 1, 2 * m - 1, 4 * m - 1, 3 * m - 1))
    if facing > 0:
        f = [tuple(reversed(p)) for p in f]
    return mesh(name, v, f, mat, **props)


def _cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def _norm(a):
    d = math.sqrt(sum(c * c for c in a)) or 1.0
    return tuple(c / d for c in a)
