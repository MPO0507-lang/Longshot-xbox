"""Bake the evaluated colour of every material into an author's prepared UV atlas.

Run in Blender, after preparing an atlas UV layer on the selected meshes. Existing render UVs
remain the source coordinates, including explicit UV nodes, vertex colours and node groups.
Lighting is excluded. Unsupported/missing material slots fail instead of silently dropping faces.
The caller owns geometry selection, transparency and normal/roughness baking; this bakes colour only.
"""
from pathlib import Path


def bake_basecolor(objects, uv_layer, output, size=4096, margin=6):
    import bpy
    if not objects or not 1 <= size <= 4096:
        raise ValueError('Select meshes and an atlas size from 1 to 4096')
    materials = {}
    for obj in objects:
        if obj.type != 'MESH' or uv_layer not in obj.data.uv_layers:
            raise ValueError(f'{obj.name}: missing mesh or atlas UV layer {uv_layer}')
        for face in obj.data.polygons:
            # (the object's slot: an object-linked material overrides the mesh's own)
            slots = obj.material_slots
            mat = slots[face.material_index].material if face.material_index < len(slots) else None
            if mat is None or not mat.use_nodes:
                raise ValueError(f'{obj.name}: face {face.index} has no node material')
            materials[mat.name] = mat
    scene = bpy.context.scene
    image = bpy.data.images.new('Longshot baked base colour', width=size, height=size, alpha=True)
    image.colorspace_settings.name = 'sRGB'
    selected, active = list(bpy.context.selected_objects), bpy.context.view_layer.objects.active
    engine = scene.render.engine
    device, samples = scene.cycles.device, scene.cycles.samples
    nodes = []
    try:
        scene.render.engine = 'CYCLES'
        scene.cycles.device = 'CPU'
        scene.cycles.samples = 1
        for obj in selected: obj.select_set(False)
        for obj in objects: obj.select_set(True)
        bpy.context.view_layer.objects.active = objects[0]
        for mat in materials.values():
            tree = mat.node_tree
            old = tree.nodes.active
            node = tree.nodes.new('ShaderNodeTexImage')
            node.image = image
            tree.nodes.active = node
            nodes.append((tree, node, old))
        bpy.ops.object.bake(type='DIFFUSE', pass_filter={'COLOR'}, use_clear=True,
                            use_selected_to_active=False, uv_layer=uv_layer, margin=margin)
        image.filepath_raw = str(Path(output).resolve())
        image.file_format = 'PNG'
        Path(output).parent.mkdir(parents=True, exist_ok=True)
        image.save()
        return image
    finally:
        for tree, node, old in nodes:
            tree.nodes.remove(node)
            tree.nodes.active = old
        for obj in bpy.context.selected_objects: obj.select_set(False)
        for obj in selected: obj.select_set(True)
        bpy.context.view_layer.objects.active = active
        scene.render.engine = engine
        scene.cycles.device, scene.cycles.samples = device, samples
