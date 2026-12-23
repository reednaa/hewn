"""Build the first `people.blend`: both bodies with eyes, joints, skin weights
and the fitted skeleton, ready to edit.

blender -b -Y <human base meshes bundle.blend> --python Art/Body/people.py -- <fit_male.npz> <fit_female.npz> <people.blend>

This is a starting point. Once `people.blend` has been edited by hand, it is
the source, and running this again would lose that work.
"""
import math
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector

DIGITS = ("thumb", "index", "middle", "ring", "little")
SKIN = (0.565, 0.275, 0.175)


def material(name, color, rough, sheen=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.diffuse_color = (*color, 1)
    p = m.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*color, 1)
    p.inputs["Roughness"].default_value = rough
    if sheen:
        p.inputs["Subsurface Weight"].default_value = sheen
        p.inputs["Subsurface Radius"].default_value = (0.010, 0.004, 0.002)
        p.inputs["Subsurface Scale"].default_value = 1
        c = m.node_tree.nodes.new("ShaderNodeVertexColor")
        c.layer_name = "tone"
        m.node_tree.links.new(c.outputs[0], p.inputs["Base Color"])
    return m


def joints(fit, k):
    """Every bone as (name, parent, head, tail). `k` scales the height of the
    trunk's joints, which the fitted bones do not name one by one."""
    out = [("hips", None, (0, -0.015, 0.93 * k), (0, -0.015, 0.985 * k)),
           ("belly", "hips", (0, -0.015, 0.985 * k), (0, -0.015, 1.165 * k)),
           ("chest", "belly", (0, -0.015, 1.165 * k), (0, 0.0, 1.395 * k)),
           ("neck", "chest", (0, 0.0, 1.395 * k), (0, -0.035, 1.49 * k)),
           ("head", "neck", (0, -0.035, 1.49 * k), (0, -0.045, 1.66 * k))]
    for s, x in (("L", 1), ("R", -1)):
        sh, el, wr = fit[f"j:arm.{s}"]
        digit = {d: fit[f"j:{'metacarpal' if d == 'thumb' else 'proximal'}.{d}.{s}"] for d in DIGITS}
        palm = (digit["middle"][0] + digit["ring"][0]) / 2
        out += [(f"shoulder.{s}", "chest", (x * 0.03, -0.045, 1.385 * k), sh), (f"upper_arm.{s}", f"shoulder.{s}", sh, el),
                (f"forearm.{s}", f"upper_arm.{s}", el, wr), (f"hand.{s}", f"forearm.{s}", wr, palm)]
        for d, j in digit.items():
            for i in range(3):
                out.append((f"{d}.{i + 1}.{s}", f"hand.{s}" if i == 0 else f"{d}.{i}.{s}", j[i], j[i + 1]))
        hip, knee, ankle = fit[f"j:leg.{s}"]
        toe = fit[f"j:proximal.2.{s}"][1]
        out += [(f"thigh.{s}", "hips", hip, knee), (f"shin.{s}", f"thigh.{s}", knee, ankle), (f"foot.{s}", f"shin.{s}", ankle, toe)]
    return out


def person(name, sex, fit, at):
    src = bpy.data.objects[f"GEO-body_{sex}_realistic"]
    eyes = [bpy.data.objects[f"GEO-body_{sex}_realistic.eye.{s}"] for s in "LR"]
    shift = Matrix.Translation((-src.matrix_world.translation.x, 0, 0))
    home = bpy.data.collections.new(name)
    bpy.context.scene.collection.children.link(home)
    world = {o: shift @ o.matrix_world for o in (src, *eyes)}
    for o, m in world.items():
        for c in list(o.users_collection):
            c.objects.unlink(o)
        home.objects.link(o)
        o.parent = None
        o.matrix_world = m
        o.hide_set(False), o.hide_select, o.hide_viewport
        o.hide_viewport = o.hide_render = False
    src.name = src.data.name = f"{name} skin"
    for o, s in zip(eyes, "LR"):
        o.name = o.data.name = f"{name} eye.{s}"
    bpy.context.view_layer.update()

    # Skin tone, painted per vertex so that it can be repainted by hand. Blood
    # lies closer to the surface at the joints and tips.
    mesh = src.data
    p = np.empty(len(mesh.vertices) * 3)
    mesh.vertices.foreach_get("co", p)
    m = np.array(src.matrix_world)
    p = p.reshape(-1, 3) @ m[:3, :3].T + m[:3, 3]
    red = np.zeros(len(p))
    near = lambda q, r: np.exp(-((p - np.asarray(q)) ** 2).sum(1) / r**2)
    for s in "LR":
        red += 0.45 * near(fit[f"j:arm.{s}"][1] + [0, 0.03, 0], 0.03) + 0.3 * near(fit[f"j:leg.{s}"][1] + [0, -0.05, 0], 0.045)
        for d in DIGITS:
            j = fit[f"j:{'metacarpal' if d == 'thumb' else 'proximal'}.{d}.{s}"]
            red += 0.5 * near(j[3], 0.011) + sum(0.2 * near(q, 0.011) for q in j[:3])
        for d in "12345":
            red += 0.35 * near(fit[f"j:proximal.{d}.{s}"][-1], 0.016)
    red = np.clip(red, 0, 1)[:, None] * 0.45
    tone = np.array(SKIN) * (1 - red) + np.array([0.48, 0.12, 0.075]) * red
    for a in list(mesh.color_attributes):
        mesh.color_attributes.remove(a)
    a = mesh.color_attributes.new("tone", "FLOAT_COLOR", "POINT")
    a.data.foreach_set("color", np.c_[tone, np.ones(len(p))].astype("f4").ravel())
    mesh.materials.clear()
    mesh.materials.append(bpy.data.materials["skin"])

    # Eyes: the white, an iris 11.7 mm wide and a pupil.
    for o in eyes:
        e = o.data
        e.materials.clear()
        for n in ("eye white", "iris", "pupil"):
            e.materials.append(bpy.data.materials[n])
        q = np.array([o.matrix_world.to_3x3() @ f.center for f in e.polygons])
        turn = np.degrees(np.arccos(np.clip(-q[:, 1] / np.linalg.norm(q, axis=1), -1, 1)))
        for f, t in zip(e.polygons, turn):
            f.material_index = 2 if t < 12 else 1 if t < 29 else 0
            f.use_smooth = True

    # The rig, and weights by Blender's bone heat.
    rig = bpy.data.objects.new(f"{name} rig", bpy.data.armatures.new(f"{name} rig"))
    home.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    k = eyes[0].matrix_world.translation.z / 1.574
    for bone, parent, head, tail in joints(fit, k):
        b = rig.data.edit_bones.new(bone)
        b.head, b.tail = head, tail
        b.parent = rig.data.edit_bones[parent] if parent else None
    bpy.ops.object.mode_set(mode="OBJECT")
    rig.show_in_front = True
    rig.data.display_type = "STICK"
    multires = [m for m in src.modifiers if m.type == "MULTIRES"][0]
    for m in list(src.modifiers):
        if m.type != "MULTIRES":
            src.modifiers.remove(m)
    src.vertex_groups.clear()
    bpy.ops.object.select_all(action="DESELECT")
    src.select_set(True), rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.parent_set(type="ARMATURE_AUTO")
    groups = {g.index: g.name for g in src.vertex_groups}
    bare = [v.index for v in mesh.vertices if sum(g.weight for g in v.groups) < 0.05]
    print("WEIGHTS", name, len(groups), "groups,", len(bare), "of", len(mesh.vertices), "vertices without weight")
    if bare:
        bones = [(b.name, np.array(b.head_local), np.array(b.tail_local)) for b in rig.data.bones]
        for i in bare:
            reach = []
            for n, h, t in bones:
                u = np.clip((p[i] - h) @ (t - h) / ((t - h) @ (t - h)), 0, 1)
                reach.append((np.linalg.norm(p[i] - h - u * (t - h)), n))
            src.vertex_groups[min(reach)[1]].add([i], 1.0, "REPLACE")
    for o in eyes:
        g = o.vertex_groups.new(name="head")
        g.add(range(len(o.data.vertices)), 1.0, "REPLACE")
        w = o.matrix_world.copy()
        o.parent = rig
        o.matrix_world = w
        o.modifiers.new("rig", "ARMATURE").object = rig
    multires.levels, multires.sculpt_levels, multires.render_levels = 1, multires.total_levels, multires.total_levels
    print("SCULPT", name, "detail levels", multires.total_levels)

    # The fitted bones, for reference and for the tissue bake.
    bones = bpy.data.collections.new(f"{name} skeleton")
    home.children.link(bones)
    for n in fit["names"]:
        n = str(n)
        e = bpy.data.meshes.new(f"{name} {n}")
        e.from_pydata(fit[f"v:{n}"].tolist(), [], [tuple(int(i) for i in f if i >= 0) for f in fit[f"f:{n}"]])
        e.materials.append(bpy.data.materials["bone"])
        e.polygons.foreach_set("use_smooth", [True] * len(e.polygons))
        bones.objects.link(bpy.data.objects.new(f"{name} {n}", e))
    # Stand the two side by side. Export reads each in its own rig's space.
    rig.location.x = at
    for o in bones.objects:
        o.parent = rig
    bpy.context.view_layer.layer_collection.children[name].children[f"{name} skeleton"].hide_viewport = True


def main(male, female, out):
    scene = bpy.data.scenes.new("People")
    bpy.context.window.scene = scene
    material("skin", SKIN, 0.5, 0.12), material("eye white", (0.70, 0.66, 0.61), 0.12), material("iris", (0.10, 0.05, 0.025), 0.1)
    material("pupil", (0.006, 0.005, 0.005), 0.05), material("bone", (0.72, 0.64, 0.47), 0.6)
    person("man", "male", np.load(male), -0.55), person("woman", "female", np.load(female), 0.55)
    for s in list(bpy.data.scenes):
        if s != scene:
            bpy.data.scenes.remove(s)
    keep = set(scene.collection.all_objects)
    for o in list(bpy.data.objects):
        if o not in keep:
            o.asset_clear()
            bpy.data.objects.remove(o)
    for c in list(bpy.data.collections):
        if not any(c in list(p.children_recursive) for p in (scene.collection,)):
            c.asset_clear()
            bpy.data.collections.remove(c)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    bpy.ops.wm.save_as_mainfile(filepath=out, compress=True)


main(*sys.argv[sys.argv.index("--") + 1 :])
