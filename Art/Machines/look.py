"""Render stills of the written machines.

blender -b --python Art/Machines/look.py -- <folder> [name of a view ...]

The cut is made on copies, so the parts stay as they are.
"""
import math
import os
import sys

import bpy
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from build import MATERIALS, look  # noqa: E402
from check import Loaded, engine_at, winch_at  # noqa: E402
from shapes import Solid, Z, ground, unit  # noqa: E402

IN, OUT = math.radians(455), math.radians(255)
# Machines, crank angle, cut or not, eye, target and lens. All in game axes.
VIEWS = {
    "whole": ("engine", 0.6, False, (1.35, 1.15, 1.75), (0.03, 0.60, 0), 50),
    "back": ("engine", 0.6, False, (-1.45, 1.10, -1.60), (0.0, 0.60, 0), 50),
    "side": ("engine", 0.6, False, (-1.95, 0.75, 0.25), (0.0, 0.60, 0), 50),
    "front": ("engine", 0.6, False, (0.0, 0.62, 2.6), (0.0, 0.62, 0), 55),
    "right": ("engine", 0.6, False, (2.1, 0.80, 0.7), (0.0, 0.58, 0), 50),
    "top": ("engine", OUT, False, (0.42, 1.22, 0.45), (-0.02, 0.82, 0), 60),
    "cut-top": ("engine", 0, True, (0.12, 0.62, 1.9), (0.04, 0.55, 0), 60),
    "cut-intake": ("engine", IN, True, (0.10, 0.76, 0.95), (0.03, 0.74, 0), 60),
    "cut-exhaust": ("engine", OUT, True, (0.02, 0.78, 0.85), (-0.03, 0.75, 0), 60),
    "cut-chamber": ("engine", 0, True, (0.0, 0.74, 0.42), (-0.02, 0.728, 0), 60),
    "cut-crank": ("engine", 1.9, True, (-0.15, 0.50, 0.95), (-0.02, 0.37, 0), 60),
    "cut-carburettor": ("engine", IN, True, (0.25, 0.72, 0.75), (0.22, 0.66, 0), 60),
    "gears": ("engine", 0.3, False, (-0.62, 0.62, -0.42), (-0.08, 0.37, -0.12), 60),
    "clutch": ("engine", 0.3, False, (0.62, 0.62, -0.95), (0.03, 0.36, -0.28), 60),
    "plug": ("engine", 0.3, False, (-0.55, 0.85, 0.42), (-0.10, 0.70, 0.05), 60),
    "handle": ("engine", 0.3, False, (0.45, 0.60, 0.95), (-0.02, 0.32, 0.28), 60),
    "winch": ("winch", 0.3, False, (1.35, 0.95, 0.55), (0.18, 0.24, -0.60), 50),
    "winch-gears": ("winch", 0.3, False, (0.55, 0.75, 0.25), (0.17, 0.30, -0.43), 60),
    "winch-back": ("winch", 0.3, False, (1.25, 0.80, -1.75), (0.22, 0.24, -0.65), 50),
    "sheave": ("winch", 0.3, False, (0.95, 3.75, 0.10), (0.525, 4.06, -0.64), 60),
    "hook": ("winch", 0.3, False, (1.70, 0.95, -0.10), (1.35, 0.76, -0.64), 60),
    "both": ("both", 0.6, False, (2.6, 1.6, 1.9), (0.12, 0.45, -0.35), 45),
}


def blender(p):
    p = np.asarray(p, float)
    return np.stack([p[..., 0], -p[..., 2], p[..., 1]], -1)


def show(m, q, cut, skins):
    for p, joint in ((p, m.pose(q)[p["joint"]]) for p in m.parts):
        s = Solid(p["v"] @ joint[:3, :3].T + joint[:3, 3], p["t"], unit(p["n"] @ np.linalg.inv(joint[:3, :3])))
        face = None
        if cut and not p["whole"]:
            if s.low[2] >= -1e-6:
                continue
            if s.high[2] > 1e-6:
                s = ground(s, -5, 0, Z)
                face = (np.abs(s.v[s.t][..., 2]).max(1) < 1e-6).astype(int)
        mesh = bpy.data.meshes.new(p["name"])
        mesh.from_pydata(blender(s.v).tolist(), [], s.t.tolist())
        mesh.normals_split_custom_set(blender(s.n).reshape(-1, 3).tolist())
        for key in ((p["material"], p["paint"]), (p["material"], "cut")):
            if key not in skins:
                skins[key] = look(key[0], 0 if key[1] == "cut" else key[1])
                b = next(n for n in skins[key].node_tree.nodes if n.type == "BSDF_PRINCIPLED")
                if key[1] == "cut":
                    # A sawn face is dull, so that the section reads as a drawing.
                    b.inputs["Metallic"].default_value, b.inputs["Roughness"].default_value = 0.0, 0.75
            mesh.materials.append(skins[key])
        if face is not None:
            mesh.polygons.foreach_set("material_index", face)
        bpy.context.scene.collection.objects.link(bpy.data.objects.new(p["name"], mesh))


def studio(eye, target, lens, size):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    gpu = bpy.context.preferences.addons["cycles"].preferences
    gpu.compute_device_type = "METAL"
    gpu.get_devices()
    for d in gpu.devices:
        d.use = True
    scene.cycles.device, scene.cycles.samples, scene.cycles.use_denoising = "GPU", 48, True
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.view_settings.view_transform = "AgX"
    world = bpy.data.worlds.new("sky")
    scene.world = world
    world.use_nodes = True
    n, link = world.node_tree.nodes, world.node_tree.links
    sky, ramp, where = n.new("ShaderNodeTexGradient"), n.new("ShaderNodeValToRGB"), n.new("ShaderNodeTexCoord")
    turn_ = n.new("ShaderNodeMapping")
    turn_.inputs["Rotation"].default_value = (0, math.pi / 2, 0)
    ramp.color_ramp.elements[0].color, ramp.color_ramp.elements[1].color = (0.10, 0.10, 0.11, 1), (0.95, 0.97, 1.0, 1)
    link.new(where.outputs["Generated"], turn_.inputs["Vector"])
    link.new(turn_.outputs["Vector"], sky.inputs["Vector"])
    link.new(sky.outputs["Color"], ramp.inputs["Fac"])
    link.new(ramp.outputs["Color"], n["Background"].inputs["Color"])
    n["Background"].inputs["Strength"].default_value = 0.8
    eye, target = blender(eye), blender(target)
    from mathutils import Vector

    aim = lambda o, to: setattr(o, "rotation_euler", (Vector(to) - o.location).to_track_quat("-Z", "Y").to_euler())
    for at, power, wide in (((1.8, -2.4, 3.0), 110, 1.6), ((-2.6, -1.4, 1.8), 45, 1.4), ((-0.8, 2.6, 2.6), 90, 1.8)):
        light = bpy.data.lights.new("light", "AREA")
        light.energy, light.size = power, wide
        o = bpy.data.objects.new("light", light)
        o.location = Vector(at) + Vector((0, 0, target[2] - 0.5))
        scene.collection.objects.link(o)
        aim(o, target)
    floor = bpy.data.meshes.new("floor")
    floor.from_pydata([(-9, -9, 0), (9, -9, 0), (9, 9, 0), (-9, 9, 0)], [], [(0, 1, 2, 3)])
    stone = bpy.data.materials.new("floor")
    stone.use_nodes = True
    b = next(q for q in stone.node_tree.nodes if q.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value, b.inputs["Roughness"].default_value = (0.32, 0.30, 0.28, 1), 0.9
    floor.materials.append(stone)
    scene.collection.objects.link(bpy.data.objects.new("floor", floor))
    camera = bpy.data.cameras.new("camera")
    camera.lens, camera.clip_start = lens, 0.02
    o = bpy.data.objects.new("camera", camera)
    o.location = Vector(eye)
    aim(o, target)
    scene.collection.objects.link(o)
    scene.camera = o


def main(folder, names):
    os.makedirs(folder, exist_ok=True)
    machines = {}
    for name in names or VIEWS:
        which, q, cut, eye, target, lens = VIEWS[name]
        bpy.ops.wm.read_factory_settings(use_empty=True)
        skins = {}
        for w in ("engine", "winch") if which == "both" else (which,):
            m = machines.setdefault(w, None) or Loaded(w)
            machines[w] = m
            show(m, engine_at(m, q) if w == "engine" else winch_at(m, q), cut, skins)
        studio(eye, target, lens, (1400, 1050))
        bpy.context.scene.render.filepath = os.path.join(folder, name + ".png")
        bpy.ops.render.render(write_still=True)
        print("rendered", bpy.context.scene.render.filepath)


if __name__ == "__main__":
    a = sys.argv[sys.argv.index("--") + 1 :]
    main(a[0], a[1:])
