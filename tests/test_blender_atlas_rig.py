"""Game-free deformation regression: UV split vertices must deform with the source."""
RUN_ALL_SKIP = {'windows': 'requires Blender/bpy; run explicitly with Blender Python',
                'linux': 'requires Blender/bpy; run explicitly with Blender Python'}
import sys
import tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))


def main():
    import bpy
    from PIL import Image
    from blender_static_atlas import prepare
    bpy.ops.wm.read_factory_settings(use_empty=True)
    arm = bpy.data.objects.new('Rig', bpy.data.armatures.new('Rig'))
    bpy.context.collection.objects.link(arm)
    bpy.context.view_layer.objects.active = arm
    arm.select_set(True)
    bpy.ops.object.mode_set(mode='EDIT')
    for name, x in [('Root', 0), ('Tip', 2)]:
        b = arm.data.edit_bones.new(name)
        b.head = (x, 0, 0)
        b.tail = (x, 1, 0)
    arm.data.edit_bones['Tip'].parent = arm.data.edit_bones['Root']
    bpy.ops.object.mode_set(mode='OBJECT')
    mesh = bpy.data.meshes.new('Surface')
    mesh.from_pydata([(0,0,0), (2,0,0), (0,2,0)], [], [(0,1,2)])
    uv = mesh.uv_layers.new()
    for loop, coord in zip(uv.data, [(.5,.5),(1.5,.5),(.5,1.5)]):
        loop.uv = coord
    mat = bpy.data.materials.new('Skin')
    mesh.materials.append(mat)
    obj = bpy.data.objects.new('Surface', mesh)
    bpy.context.collection.objects.link(obj)
    obj.vertex_groups.new(name='Root').add([0,2], 1, 'REPLACE')
    obj.vertex_groups.new(name='Tip').add([1], 1, 'REPLACE')
    obj.modifiers.new('Skin', 'ARMATURE').object = arm
    obj.shape_key_add(name='Basis')
    shape = obj.shape_key_add(name='Expression')
    shape.data[1].co.z = 2
    second = obj.shape_key_add(name='Second', from_mix=False)
    second.data[2].co.z = 1
    # Current pose/shape values must not leak into bind geometry.
    shape.value = .7
    arm.pose.bones['Tip'].location.z = 3
    with tempfile.TemporaryDirectory(prefix='rig-atlas-') as tmp:
        root = Path(tmp)
        Image.new('RGBA', (4,4), 'white').save(root/'skin.png')
        specs = {'Skin': {'basecolor': str(root/'skin.png')}}
        atlas, counts = prepare([obj], specs, root/'out', size=64, padding=2, preserve_rig=True)
        assert counts['Skin'] > 1
        assert abs(sum(p.area for p in atlas.data.polygons)-2) < 1e-6
        assert shape.value == .7 or abs(shape.value-.7) < 1e-6
        assert arm.pose.bones['Tip'].location.z == 3
        for v in atlas.data.vertices:
            assert abs(v.co.z) < 1e-6, 'evaluated pose leaked into bind geometry'
            weights = {atlas.vertex_groups[g.group].name: g.weight for g in v.groups}
            assert abs(sum(weights.values())-1) < 1e-6
            assert abs(weights.get('Tip',0)-v.co.x/2) < 1e-6, 'UV clipping lost skin interpolation'
            delta = atlas.data.shape_keys.key_blocks['Expression'].data[v.index].co - v.co
            assert abs(delta.z-v.co.x) < 1e-6, 'UV clipping lost morph interpolation'
            second_delta = atlas.data.shape_keys.key_blocks['Second'].data[v.index].co - v.co
            assert abs(second_delta.z - v.co.y/2) < 1e-6, 'an earlier face shape leaked into the next shape'
        result_arm = atlas.modifiers[0].object
        result_arm.pose.bones['Tip'].location.z = 4
        atlas.data.shape_keys.key_blocks['Expression'].value = .5
        bpy.context.view_layer.update()
        ev = atlas.evaluated_get(bpy.context.evaluated_depsgraph_get())
        posed = ev.to_mesh()
        try:
            for v, p in zip(atlas.data.vertices, posed.vertices):
                assert abs(p.co.z - 2.5*v.co.x) < 1e-5, ('combined skin and morph do not match the source deformation', tuple(v.co), tuple(p.co), list(result_arm.data.bones['Tip'].matrix_local))
        finally:
            ev.to_mesh_clear()
        try:
            prepare([obj], specs, root/'bad', size=64, triangles=0.5, preserve_rig=True)
        except ValueError as e:
            assert 'decimate' in str(e) or 'triangles' in str(e)
        else:
            raise AssertionError('silently decimated a rig')
    print('PASS: bind geometry, split weights, split morphs, combined deformation, source preservation, decimation rejection')


if __name__ == '__main__':
    main()
