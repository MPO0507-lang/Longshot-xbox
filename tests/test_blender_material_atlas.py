"""Blender-only, game-free colour bake: node colours, every material, separate source and target UVs.

Run with a Python containing bpy, or blender --background --python tests/test_blender_material_atlas.py.
"""
RUN_ALL_SKIP = {'windows': 'requires Blender/bpy; run explicitly with Blender Python',
                'linux': 'requires Blender/bpy; run explicitly with Blender Python'}
import sys
import tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))

def main():
    import bpy
    from blender_material_atlas import bake_basecolor
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.mesh.primitive_plane_add()
    obj=bpy.context.object
    source=obj.data.uv_layers.active
    atlas=obj.data.uv_layers.new(name='Atlas')
    for a,s in zip(atlas.data,source.data): a.uv=(s.uv.x*.45+.025,s.uv.y*.9+.05)
    source.active_render=True
    mat=bpy.data.materials.new('Layered colour'); mat.use_nodes=True
    mix=mat.node_tree.nodes.new('ShaderNodeMixRGB'); mix.blend_type='MULTIPLY'
    mix.inputs[0].default_value=1
    mix.inputs[1].default_value=(.4,.6,.8,1); mix.inputs[2].default_value=(.5,.25,.125,1)
    mat.node_tree.links.new(mix.outputs[0],mat.node_tree.nodes.get('Principled BSDF').inputs['Base Color'])
    obj.data.materials.append(mat)
    other=obj.copy(); other.data=obj.data.copy(); other.location.x=3; bpy.context.collection.objects.link(other)
    second=mat.copy(); second.name='Additional material'
    second.node_tree.nodes[mix.name].inputs[1].default_value=(.8,.4,.2,1)
    other.data.materials[0]=second
    for uv in other.data.uv_layers['Atlas'].data:uv.uv.x+=.5
    scene=bpy.context.scene; scene.render.threads_mode='FIXED'; scene.render.threads=4
    with tempfile.TemporaryDirectory(prefix='bake-material-') as tmp:
        image=bake_basecolor([obj,other],'Atlas',Path(tmp)/'atlas.png',64,1)
        pixels=list(image.pixels)
        for x,expected in [(16,(.2,.15,.1)),(48,(.4,.1,.025))]:
            got=pixels[(32*64+x)*4:(32*64+x)*4+3]
            linear=[v/12.92 if v <= .04045 else ((v+.055)/1.055)**2.4 for v in got]
            assert max(abs(a-b) for a,b in zip(linear,expected))<.02,(linear,expected)
        # Implicit texture coordinates must still use the original render UVs, not the atlas destination.
        coords=mat.node_tree.nodes.new('ShaderNodeTexCoord')
        separate=mat.node_tree.nodes.new('ShaderNodeSeparateXYZ')
        mat.node_tree.links.new(coords.outputs['UV'],separate.inputs[0])
        mat.node_tree.links.new(separate.outputs['X'],mat.node_tree.nodes.get('Principled BSDF').inputs['Base Color'])
        image=bake_basecolor([obj],'Atlas',Path(tmp)/'uv.png',64,1)
        v=image.pixels[(32*64+16)*4]
        linear=v/12.92 if v <= .04045 else ((v+.055)/1.055)**2.4
        assert .45 < linear < .55, ('Source UVs changed to atlas UVs',linear)
        assert source.active_render
        # An object-linked material overrides the mesh's: an object sharing obj's mesh bakes its own colour.
        mat.node_tree.links.new(mix.outputs[0],mat.node_tree.nodes.get('Principled BSDF').inputs['Base Color'])
        third=obj.copy(); bpy.context.collection.objects.link(third)
        override=mat.copy(); override.name='Object override'
        override.node_tree.nodes[mix.name].inputs[1].default_value=(.8,.4,.2,1)
        third.material_slots[0].link='OBJECT'; third.material_slots[0].material=override
        image=bake_basecolor([third],'Atlas',Path(tmp)/'override.png',64,1)
        got=image.pixels[(32*64+16)*4:(32*64+16)*4+3]
        linear=[v/12.92 if v <= .04045 else ((v+.055)/1.055)**2.4 for v in got]
        assert max(abs(a-b) for a,b in zip(linear,(.4,.1,.025)))<.02,('the mesh material was baked, not the override',linear)
        other.data.materials.clear()
        try:bake_basecolor([other],'Atlas',Path(tmp)/'bad.png',64)
        except ValueError:pass
        else:raise AssertionError('Silently accepted faces without a material')
    print('PASS: evaluated material colours baked without lighting; all materials included; missing material refused',flush=True)

if __name__=='__main__':main()
