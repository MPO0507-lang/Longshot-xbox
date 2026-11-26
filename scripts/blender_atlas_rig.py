"""Preserve bind-pose skinning and relative shape keys through atlas triangulation.

Used by blender_static_atlas.prepare(..., preserve_rig=True). Matching bone names
across parts must describe the same rest frame and parent. No animation retargeting,
physics simulation or engine export is implied by this preparation step.
"""
import math


class AtlasRig:
    def __init__(self, objects):
        import bpy
        self.objects = list(objects)
        self.bones = {}
        self.weights = []
        self.shapes = {}
        for oi, obj in enumerate(objects):
            arms = [m.object for m in obj.modifiers if m.type == 'ARMATURE' and m.show_viewport]
            if len(arms) != 1 or arms[0] is None:
                raise ValueError(f'{obj.name}: rig preservation requires exactly one armature')
            if any(m.show_viewport and m.type != 'ARMATURE' for m in obj.modifiers):
                raise ValueError(f'{obj.name}: bake non-armature modifiers before preserving the rig')
            arm = arms[0]
            for bone in arm.data.bones:
                world = arm.matrix_world @ bone.matrix_local
                if not all(math.isfinite(v) for row in world for v in row):
                    raise ValueError(f'{bone.name}: non-finite bind matrix')
                scale = world.to_scale()
                # An exported rig's bind matrices carry rounding noise of a few parts in 100,000.
                if min(scale) <= 0 or max(scale)-min(scale) > 1e-4 or world.determinant() <= 0:
                    raise ValueError(f'{bone.name}: apply non-uniform or mirrored rig transforms before combining')
                parent = bone.parent.name if bone.parent else None
                if bone.name in self.bones:
                    old_parent, old_world, _ = self.bones[bone.name]
                    if parent != old_parent or max(abs(a-b) for ra, rb in zip(world, old_world) for a, b in zip(ra, rb)) > 1e-5:
                        raise ValueError(f'{bone.name}: conflicting bind frames between mesh parts')
                else:
                    self.bones[bone.name] = (parent, world.copy(), bone.length)
            groups = {g.index: g.name for g in obj.vertex_groups if g.name in arm.data.bones}
            weights = []
            for vertex in obj.data.vertices:
                row = {groups[g.group]: g.weight for g in vertex.groups if g.group in groups and g.weight > 0}
                total = sum(row.values())
                if not math.isfinite(total) or total <= 0:
                    raise ValueError(f'{obj.name}: vertex {vertex.index} has no finite skin weights')
                weights.append({k: w/total for k, w in row.items()})
            self.weights.append(weights)
            keys = obj.data.shape_keys
            if not keys:
                continue
            if not keys.use_relative:
                raise ValueError(f'{obj.name}: absolute shape keys require an explicit bake')
            for key in list(keys.key_blocks)[1:]:
                if key.relative_key != keys.reference_key or key.vertex_group:
                    raise ValueError(f'{obj.name}/{key.name}: relative-key chains and vertex masks require a bake')
                self.shapes.setdefault(key.name, {})[oi] = key

    def apply(self, obj, sources):
        import bpy
        from mathutils import Vector
        # A new armature owns the combined world-space bind geometry. Input rigs and
        # their poses are never edited, allowing the caller to keep source animations.
        arm_data = bpy.data.armatures.new('LongshotAtlasRig')
        arm = bpy.data.objects.new('LongshotAtlasRig', arm_data)
        bpy.context.collection.objects.link(arm)
        old_active = bpy.context.view_layer.objects.active
        selected = list(bpy.context.selected_objects)
        try:
            bpy.ops.object.select_all(action='DESELECT')
            arm.select_set(True)
            bpy.context.view_layer.objects.active = arm
            bpy.ops.object.mode_set(mode='EDIT')
            for name, (_, world, length) in self.bones.items():
                bone = arm_data.edit_bones.new(name)
                bone.length = max(length, .001)
                bone.matrix = world
            for name, (parent, _, _) in self.bones.items():
                if parent:
                    arm_data.edit_bones[name].parent = arm_data.edit_bones[parent]
        finally:
            if arm.mode != 'OBJECT':
                bpy.ops.object.mode_set(mode='OBJECT')
            arm.select_set(False)
            for item in selected:
                item.select_set(True)
            bpy.context.view_layer.objects.active = old_active
        groups = {name: obj.vertex_groups.new(name=name) for name in self.bones}
        for vi, src in enumerate(sources):
            weights = {}
            for (oi, si), share in src.items():
                for bone, weight in self.weights[oi][si].items():
                    weights[bone] = weights.get(bone, 0) + weight*share
            for bone, weight in weights.items():
                groups[bone].add([vi], weight, 'REPLACE')
        modifier = obj.modifiers.new('Longshot skin', 'ARMATURE')
        modifier.object = arm
        obj.parent = arm
        if self.shapes:
            obj.shape_key_add(name='Basis')
        for name, parts in self.shapes.items():
            key = obj.shape_key_add(name=name, from_mix=False)
            key.slider_min = min(shape.slider_min for shape in parts.values())
            key.slider_max = max(shape.slider_max for shape in parts.values())
            key.value = 0.0
            for vi, src in enumerate(sources):
                delta = Vector((0, 0, 0))
                for (oi, si), share in src.items():
                    if oi in parts:
                        source = self.objects[oi]
                        shape = parts[oi]
                        delta += (source.matrix_world.to_3x3() @ (shape.data[si].co - shape.relative_key.data[si].co)) * share
                if not all(math.isfinite(v) for v in delta):
                    raise ValueError(f'{name}: non-finite shape delta')
                key.data[vi].co = obj.data.shape_keys.reference_key.data[vi].co + delta
        return arm
