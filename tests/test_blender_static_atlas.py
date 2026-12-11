"""Game-free integration fixture; run explicitly with Blender's Python and Pillow."""
RUN_ALL_SKIP = {'windows': 'requires Blender/bpy; run explicitly with Blender Python',
                'linux': 'requires Blender/bpy; run explicitly with Blender Python'}
import sys
import tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))


def main():
    import bpy
    from PIL import Image
    from mathutils import Vector
    from blender_static_atlas import prepare
    bpy.ops.wm.read_factory_settings(use_empty=True)
    mesh = bpy.data.meshes.new('Two materials')
    mesh.from_pydata([(0,0,0),(2,0,0),(0,2,0),(3,0,0),(5,0,0),(3,2,0)], [], [(0,1,2),(3,4,5)])
    uv = mesh.uv_layers.new()
    for loop, coord in zip(uv.data, [(.5,.5),(1.5,.5),(.5,1.5),(0,0),(1,0),(0,1)]):
        loop.uv = coord
    for name in ('Red', 'Blue'):
        mesh.materials.append(bpy.data.materials.new(name))
    mesh.polygons[1].material_index = 1
    obj = bpy.data.objects.new('Fixture', mesh)
    bpy.context.collection.objects.link(obj)
    with tempfile.TemporaryDirectory(prefix='static-atlas-') as tmp:
        root = Path(tmp)
        for name, color in [('Red',(255,0,0,255)),('Blue',(0,0,255,255)),('normal',(128,64,240,255))]:
            Image.new('RGBA',(4,4),color).save(root/(name+'.png'))
        specs = {n: {'basecolor': str(root/(n+'.png')), 'normal': str(root/'normal.png'), 'normal_y':'-'} for n in ('Red','Blue')}
        atlas, counts = prepare([obj], specs, root/'out', size=64, padding=2)
        assert counts['Red'] > 1, 'repeated UVs must split at tile boundaries'
        assert abs(sum(p.area for p in atlas.data.polygons)-4) < 1e-5, 'UV clipping lost geometry'
        with Image.open(root/'out/basecolor.png') as source:
            colors = source.copy()
        with Image.open(root/'out/normal.png') as source:
            normals = source.copy()
        for polygon in atlas.data.polygons:
            centroid = sum((atlas.data.uv_layers.active.data[i].uv for i in polygon.loop_indices), Vector((0, 0))) / len(polygon.loop_indices)
            xy = (int(centroid.x*64), int((1-centroid.y)*64))
            expected = (255,0,0) if polygon.center.x < 2 else (0,0,255)
            assert colors.getpixel(xy)[:3] == expected, 'material leaked into another tile'
            normal_xy = (int(centroid.x*normals.width), int((1-centroid.y)*normals.height))
            assert normals.getpixel(normal_xy)[1] == 191, 'DirectX normal Y not converted'
        with Image.open(root/'out/roughness.png') as roughness:
            assert roughness.size == (4, 4), 'uniform roughness needlessly consumes a full atlas'
        assert all(0 <= f <= 1 for v in atlas.data.uv_layers.active.data for f in v.uv)
        # Missing maps fail before emitting a partial model; exclusions are explicit.
        try:
            prepare([obj], {'Red':specs['Red']}, root/'bad', size=64)
        except ValueError as e:
            assert 'unmapped material' in str(e)
        else:
            raise AssertionError('missing material silently dropped')
        Image.new('RGBA',(4,4),(0,0,255,0)).save(root/'Blue.png')
        specs['Blue']['alpha_cutoff'] = .5
        cutout, counts = prepare([obj], specs, root/'cutout', size=64)
        assert 'Blue' not in counts and abs(sum(p.area for p in cutout.data.polygons)-2) < 1e-5
        Image.new('RGBA',(4,4),(0,0,255,255)).save(root/'Blue.png')
        del specs['Blue']['alpha_cutoff']
        # The runtime's skins read at most 4096 pixels a side.
        try:
            prepare([obj], specs, root/'huge', size=8192)
        except ValueError as e:
            assert '64..4096' in str(e)
        else:
            raise AssertionError('an atlas larger than the runtime reads was accepted')
        # An object-linked material overrides the mesh's: a second object sharing the mesh draws Blue everywhere.
        shared = bpy.data.objects.new('Override', mesh)
        bpy.context.collection.objects.link(shared)
        for slot in shared.material_slots:
            slot.link = 'OBJECT'
            slot.material = bpy.data.materials['Blue']
        _, counts = prepare([shared], specs, root/'override', size=64)
        assert set(counts) == {'Blue'}, counts
        # A modifier's faces can use a material the source faces do not (Solidify's material offset): its tile is made.
        single = bpy.data.meshes.new('One material')
        single.from_pydata([(0,0,0),(1,0,0),(0,1,0)], [], [(0,1,2)])
        layer = single.uv_layers.new()
        for loop, coord in zip(layer.data, [(.1,.1),(.9,.1),(.1,.9)]):
            loop.uv = coord
        single.materials.append(bpy.data.materials['Red'])
        single.materials.append(bpy.data.materials['Blue'])
        solid = bpy.data.objects.new('Solid', single)
        bpy.context.collection.objects.link(solid)
        modifier = solid.modifiers.new('Shell', 'SOLIDIFY')
        modifier.thickness = .1
        modifier.material_offset = 1
        _, counts = prepare([solid], specs, root/'solid', size=64)
        assert counts.get('Red') and counts.get('Blue'), counts
    print('PASS: material isolation, repeat UV clipping, area preservation, normal convention, missing maps, cutouts, '
          'the size limit, object-linked materials and modifier materials')


if __name__ == '__main__':
    main()
