"""Run inside Blender: blender -b --python prepare_tree.py -- input.gltf output.glb"""
import bpy
import sys
from mathutils import Vector

source, output = sys.argv[sys.argv.index("--") + 1:]
bpy.ops.object.select_all(action="SELECT")
bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.gltf(filepath=source)
meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
if not meshes:
    raise RuntimeError("Model has no mesh")
# Collapse world transforms, keep material slots and UV coordinates.
for obj in meshes:
    matrix = obj.matrix_world.copy()
    obj.parent = None
    obj.matrix_world.identity()
    obj.data = obj.data.copy()
    obj.data.transform(matrix)
    obj.data.update()
bpy.ops.object.select_all(action="DESELECT")
for obj in meshes:
    obj.select_set(True)
bpy.context.view_layer.objects.active = meshes[0]
bpy.ops.object.join()
obj = bpy.context.object
# Normalize height to six metres and plant origin at ground centre.
lo = Vector(tuple(min(v.co[i] for v in obj.data.vertices) for i in range(3)))
hi = Vector(tuple(max(v.co[i] for v in obj.data.vertices) for i in range(3)))
height = hi.z - lo.z
if height <= 0.01:
    raise RuntimeError("Invalid tree height")
center = Vector(((lo.x + hi.x) / 2, (lo.y + hi.y) / 2, lo.z))
for v in obj.data.vertices:
    v.co = (v.co - center) * (6.0 / height)
obj.data.update()
obj.data.calc_loop_triangles()
triangles = len(obj.data.loop_triangles)
if triangles > 12000:
    decimate = obj.modifiers.new("UrbanThat vegetation LOD", "DECIMATE")
    decimate.ratio = min(1.0, 12000 / triangles)
    bpy.ops.object.modifier_apply(modifier=decimate.name)
bpy.ops.export_scene.gltf(filepath=output, export_format="GLB", use_selection=True)
