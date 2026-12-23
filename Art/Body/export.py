"""Write the skins the game wears from `people.blend`.

blender -b Art/Body/people.blend --python Art/Body/export.py -- [Assets/Body]

Run it after any edit to a body, its eyes, its colours, joints or weights.
Axes become the game's: X right, Y up, -Z ahead. Eyes are brought to the
game's eye height of 1.58 m.
"""
import struct
import sys

import bpy
import numpy as np

EYE = 1.58
DIGITS = ("thumb", "index", "middle", "ring", "little")
# The game's order. `twist` is not in the rig: it is the far end of the
# forearm, which turns with the hand while the elbow stays.
SIDE = ("shoulder", "upper_arm", "forearm", "twist", "hand") + tuple(f"{d}.{i}" for d in DIGITS for i in (1, 2, 3)) + ("thigh", "shin", "foot")
BONES = ["hips", "belly", "chest", "neck", "head"] + [f"{b}.{s}" for s in "LR" for b in SIDE]
ARM = {b for b in SIDE if b not in ("shoulder", "thigh", "shin", "foot")}
LEVELS = (1, 0)


def game(v):
    return np.stack([v[:, 0], v[:, 2], v[:, 1]], 1)


def region(bone):
    name, _, side = bone.rpartition(".")
    if name in ARM:
        return 1 if side == "L" else 2
    return 3 if bone in ("neck", "head") else 0


def person(name, folder):
    rig = bpy.data.objects[f"{name} rig"]
    skin = bpy.data.objects[f"{name} skin"]
    eyes = [bpy.data.objects[f"{name} eye.{s}"] for s in "LR"]
    home = rig.matrix_world.inverted()
    place = lambda o: np.array(home @ o.matrix_world)
    scale = EYE / float(np.mean([place(e)[2, 3] for e in eyes]))
    head = {b.name: (np.array(b.head_local), np.array(b.tail_local)) for b in rig.data.bones}
    for s in "LR":
        head[f"twist.{s}"] = head[f"forearm.{s}"]
    out = bytearray(b"HSKN" + struct.pack("<II", 1, len(BONES)))
    # The person's left is +X here and -X in the game.
    mirror = np.array([-1, 1, 1])
    for b in BONES:
        out += (game(np.array(head[b])) * mirror * scale).astype("<f4").tobytes()
    out += struct.pack("<I", len(LEVELS))
    multires = next(m for m in skin.modifiers if m.type == "MULTIRES")
    for m in skin.modifiers:
        m.show_viewport = m.type == "MULTIRES"
    group = {g.index: BONES.index(g.name) for g in skin.vertex_groups if g.name in BONES}
    for level in LEVELS:
        multires.levels = level
        bpy.context.view_layer.update()
        whole = skin.evaluated_get(bpy.context.evaluated_depsgraph_get())
        mesh = whole.to_mesh()
        n = len(mesh.vertices)
        read = lambda items, what, k: (lambda a: (items.foreach_get(what, a), a.reshape(-1, k))[1])(np.empty(len(items) * k, "f4"))
        m = place(skin)
        p = read(mesh.vertices, "co", 3) @ m[:3, :3].T + m[:3, 3]
        normal = read(mesh.vertex_normals, "vector", 3) @ np.linalg.inv(m[:3, :3])
        tone = read(mesh.color_attributes["tone"].data, "color", 4)[:, :3]
        weight = np.zeros((n, len(BONES)), "f4")
        for i, v in enumerate(mesh.vertices):
            for g in v.groups:
                if g.group in group:
                    weight[i, group[g.group]] += g.weight
        for s in "LR":
            a, b = head[f"forearm.{s}"]
            t = np.clip((p - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1)
            f, w = BONES.index(f"forearm.{s}"), BONES.index(f"twist.{s}")
            weight[:, w] = weight[:, f] * t
            weight[:, f] *= 1 - t
        mesh.calc_loop_triangles()
        tri = np.empty(len(mesh.loop_triangles) * 3, "i4")
        mesh.loop_triangles.foreach_get("vertices", tri)
        tri = tri.reshape(-1, 3)
        whole.to_mesh_clear()
        wet = np.full(n, 40)
        for e in eyes:
            m, d = place(e), e.data
            q = np.array([v.co for v in d.vertices]) @ m[:3, :3].T + m[:3, 3]
            c = m[:3, 3]
            colour = [np.array(x.diffuse_color)[:3] for x in d.materials]
            at, faces = {}, []
            d.calc_loop_triangles()
            for t in d.loop_triangles:
                faces.append([at.setdefault((v, t.material_index), len(at)) for v in t.vertices])
            keys = list(at)
            v = q[[k[0] for k in keys]]
            tri = np.r_[tri, np.array(faces) + len(p)]
            w = np.zeros((len(v), len(BONES)), "f4")
            w[:, BONES.index("head")] = 1
            p, weight = np.r_[p, v], np.r_[weight, w]
            normal = np.r_[normal, (v - c) / np.linalg.norm(v - c, axis=1)[:, None]]
            tone = np.r_[tone, [colour[k[1]] for k in keys]]
            wet = np.r_[wet, np.full(len(v), 250)]
        order = np.argsort(-weight, axis=1)[:, :4]
        w = np.take_along_axis(weight, order, 1)
        w = np.floor(w / w.sum(1, keepdims=True) * 255 + 0.5).astype(int)
        w[:, 0] += 255 - w.sum(1)
        # Colours are linear here and gamma-encoded bytes in the game.
        tone = np.where(tone <= 0.0031308, tone * 12.92, 1.055 * np.clip(tone, 0.0031308, 1) ** (1 / 2.4) - 0.055)
        rgb = (np.clip(tone, 0, 1) * 255 + 0.5).astype("u4")
        normal = game(normal / np.linalg.norm(normal, axis=1)[:, None]) * mirror
        p = game(p) * mirror * scale
        byte = (127.5 + 127 * normal).astype("u4")
        kind = np.dtype([("p", "<f4", 3), ("n", "<u4"), ("c", "<u4"), ("b", "u1", 4), ("w", "u1", 4)])
        v = np.zeros(len(p), kind)
        v["p"], v["b"], v["w"] = p, order, w
        v["n"] = byte[:, 0] | byte[:, 1] << 8 | byte[:, 2] << 16
        v["c"] = rgb[:, 0] << 16 | rgb[:, 1] << 8 | rgb[:, 2] | wet.astype("u4") << 24
        where = np.array([region(b) for b in BONES])[order[:, 0]][tri]
        where = np.where(where[:, 1] == where[:, 2], where[:, 1], where[:, 0])
        # Two axes were swapped and one mirrored, so the faces keep their turn.
        out += struct.pack("<I", len(v)) + v.tobytes()
        for r in range(4):
            t = tri[where == r].astype("<u4")
            out += struct.pack("<I", len(t)) + t.tobytes()
        print("LEVEL", name, level, len(v), "vertices", [int((where == r).sum()) for r in range(4)], "triangles, height", round(float(p[:, 1].max()), 3), "scale", round(scale, 4))
    path = f"{folder}/{name}.skin"
    open(path, "wb").write(out)
    print("EXPORT", path, len(out) >> 10, "KB")


folder = (sys.argv[sys.argv.index("--") + 1 :] or ["Assets/Body"])[0] if "--" in sys.argv else "Assets/Body"
for who in ("man", "woman"):
    person(who, folder)
