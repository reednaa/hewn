"""Fit the CC0 skeleton inside a CC0 body. Limbs go joint to joint, using the
edge rings the sculptor left at every joint. Skull, ribs and pelvis have no
rings: the skull is set by crown, chin, brow and occiput, and the others are
solved against the depth of the skin over them.

blender -b -Y <bundle.blend> --python Art/Body/fit.py -- <male|female> <out.npz>
"""
import sys
from collections import defaultdict

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

PREFIX = "GEO-skeletion."  # As spelled in the bundle.
# Face sets on either side of each joint of the left limbs (+X). The right
# side is measured from its own rings, because the sculpts are not mirrored.
RINGS = {
    "L": dict(elbow=(12, 21), wrist=(9, 12), knee=(15, 24), ankle=(14, 15),
              thumb=[(9, 80), (80, 81), (81, 82), (82, 83)], index=[(9, 76), (76, 77), (77, 78), (78, 79)],
              middle=[(9, 72), (72, 73), (73, 74), (74, 75)], ring=[(9, 68), (68, 69), (69, 70), (70, 71)],
              little=[(9, 64), (64, 65), (65, 66), (66, 67)],
              toes=[[(25, 46), (46, 47)], [(25, 48), (48, 49), (49, 50), (50, 51)], [(25, 52), (52, 53), (53, 54), (54, 55)],
                    [(25, 56), (56, 57), (57, 58), (58, 59)], [(25, 60), (60, 61), (61, 62), (62, 63)]]),
    "R": dict(elbow=(11, 20), wrist=(10, 11), knee=(16, 23), ankle=(13, 16),
              thumb=[(10, 84), (84, 85), (85, 86), (86, 87)], index=[(10, 88), (88, 89), (89, 90), (90, 91)],
              middle=[(10, 92), (92, 93), (93, 94), (94, 95)], ring=[(10, 96), (96, 97), (97, 98), (98, 99)],
              little=[(10, 100), (100, 101), (101, 102), (102, 103)],
              toes=[[(31, 36), (36, 37)], [(26, 27), (27, 32), (32, 38), (38, 42)], [(26, 28), (28, 33), (33, 39), (39, 43)],
                    [(26, 29), (29, 34), (34, 40), (40, 44)], [(26, 30), (30, 35), (35, 41), (41, 45)]]),
}
EASE = 0.008  # More than this means the fit is wrong, so leave it to show.


def world(o):
    m = np.array(o.matrix_world)
    v = np.empty(len(o.data.vertices) * 3, "f4")
    o.data.vertices.foreach_get("co", v)
    return v.reshape(-1, 3) @ m[:3, :3].T + m[:3, 3]


class Skin:
    def __init__(self, name):
        o = bpy.data.objects[name]
        self.v = world(o) - [o.matrix_world.translation.x, 0, 0]
        self.faces = [tuple(p.vertices) for p in o.data.polygons]
        self.tree = BVHTree.FromPolygons([Vector(p) for p in self.v], self.faces)
        sets = [d.value for d in o.data.attributes[".sculpt_face_set"].data]
        edges = defaultdict(set)
        for f, s in zip(o.data.polygons, sets):
            for e in f.edge_keys:
                edges[e].add(s)
        self.rings = defaultdict(set)
        for e, s in edges.items():
            if len(s) == 2:
                self.rings[tuple(sorted(s))].update(e)

    @staticmethod
    def sculpted(name):
        """The sculpt one subdivision finer: the skin that ships."""
        o = bpy.data.objects[name]
        for m in o.modifiers:
            if m.type == "MULTIRES":
                m.levels = 1
        bpy.context.view_layer.update()
        whole = o.evaluated_get(bpy.context.evaluated_depsgraph_get())
        mesh = whole.to_mesh()
        v = np.empty(len(mesh.vertices) * 3, "f4")
        mesh.vertices.foreach_get("co", v)
        m = np.array(o.matrix_world)
        v = v.reshape(-1, 3) @ m[:3, :3].T + m[:3, 3] - [o.matrix_world.translation.x, 0, 0]
        f = np.array([(*p.vertices, -1)[:4] for p in mesh.polygons])
        whole.to_mesh_clear()
        return v, f

    def ring(self, key):
        p = self.v[list(self.rings[tuple(sorted(key))])]
        return (p.min(0) + p.max(0)) / 2

    def holds(self, q):
        votes = 0
        for way in ((0.13, 1, 0.09), (0.11, -1, 0.07), (1, 0.12, 0.05)):
            way, at, n = Vector(way).normalized(), q.copy(), 0
            while n < 20:
                hit = self.tree.ray_cast(at, way)[0]
                if hit is None:
                    break
                at, n = hit + way * 1e-5, n + 1
            votes += n % 2
        return votes >= 2

    def depth(self, points):
        """Signed depth below the skin and the outward normal there."""
        d, n = np.empty(len(points)), np.empty((len(points), 3))
        for i, p in enumerate(points):
            q = Vector(p)
            hit, normal, _, _ = self.tree.find_nearest(q)
            away = q - hit
            gap = away.length
            side = away.dot(normal) / gap if gap > 1e-6 else -1
            # Beside a crease the nearest point is an edge, and its face
            # normal cannot tell in from out. Count crossings there instead.
            inside = side < 0 if abs(side) > 0.95 else self.holds(q)
            d[i] = gap if inside else -gap
            n[i] = np.array(away / gap) * (-1 if inside else 1) if gap > 1e-6 else normal
        return d, n


def between(a, b):
    """The smallest rotation taking direction a to direction b."""
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b)
    return np.array(Vector(a).rotation_difference(Vector(b)).to_matrix())


class Bones:
    def __init__(self):
        # Midline bones are modelled as halves and completed by a modifier.
        # Subdivision only rounds them, so it waits until the final bake.
        for b in bpy.data.objects:
            if b.name.startswith(PREFIX):
                for m in b.modifiers:
                    if m.type == "SUBSURF":
                        m.show_viewport = False
        bpy.context.view_layer.update()
        graph = bpy.context.evaluated_depsgraph_get()
        o = {b.name[len(PREFIX):]: b for b in bpy.data.objects if b.name.startswith(PREFIX)}
        self.v, self.faces = {}, {}
        for n, b in o.items():
            whole = b.evaluated_get(graph)
            mesh = whole.to_mesh()
            v = np.empty(len(mesh.vertices) * 3, "f4")
            mesh.vertices.foreach_get("co", v)
            m = np.array(b.matrix_world)
            self.v[n] = v.reshape(-1, 3) @ m[:3, :3].T + m[:3, 3]
            self.faces[n] = [tuple(p.vertices) for p in mesh.polygons]
            whole.to_mesh_clear()
        middle = self.v["sacral"][:, 0]
        self.shift = np.array([(middle.min() + middle.max()) / 2, 0, 0])
        self.v = {n: v - self.shift for n, v in self.v.items()}
        self.pivot = {n: np.array(b.matrix_world.translation) - self.shift for n, b in o.items()}
        self.out, self.map = {}, {}

    def place(self, name, matrix, a, b):
        """x -> matrix (x - a) + b"""
        self.map[name] = (matrix, b - matrix @ a)
        self.out[name] = (self.v[name] - a) @ matrix.T + b

    def follow(self, skin, names, parent, least):
        """Carry a group of bones with its parent, then slide it, whole and by
        no more than 20 mm, to where the skin covers it best."""
        m, t = self.map[parent]
        p = np.concatenate([self.v[n] for n in names]) @ m.T + t
        shift = np.zeros(3)
        for _ in range(15):
            d, n = skin.depth(p + shift)
            live = d < least
            if not live.any():
                break
            j, r, w = -n[live], (d - least)[live], 0.002 * len(p)
            shift -= 0.7 * np.linalg.solve(j.T @ j + w * np.eye(3), j.T @ r + w * shift)
            shift *= min(1, 0.02 / max(np.linalg.norm(shift), 1e-9))
        for n in names:
            self.place(n, m, np.zeros(3), t + shift)
        return shift.round(3).tolist()

    def shift_y(self, name, by):
        m, t = self.map[name]
        self.map[name] = (m, t + [0, by, 0])
        self.out[name] = self.out[name] + [0, by, 0]

    def segment(self, names, a, b, p, q, girth):
        """Move the span a-b onto p-q. Length follows the joints, girth does not."""
        turn = between(b - a, q - p)
        axis = (q - p) / np.linalg.norm(q - p)
        stretch = np.linalg.norm(q - p) / np.linalg.norm(b - a)
        m = (np.eye(3) * girth + np.outer(axis, axis) * (stretch - girth)) @ turn
        for n in names:
            self.place(n, m, a, p)
        return m


def solve(skin, points, least, exact, center, start, prior, steps=14):
    """Scale xyz, pitch and shift of one block of bone. `least` is the thinnest
    cover allowed, `exact` marks points where that cover is also the target."""
    x = np.array(start, float)
    base = x.copy()
    pick = np.arange(len(points)) if len(points) < 1500 else np.linspace(0, len(points) - 1, 1500).astype(int)
    p, exact = points[pick] - center, exact[pick]

    def move(x):
        c, s = np.cos(x[3]), np.sin(x[3])
        return (p * x[:3]) @ np.array([[1, 0, 0], [0, c, -s], [0, s, c]]).T + center + [0, x[4], x[5]]

    for _ in range(steps):
        q = move(x)
        d, n = skin.depth(q)
        live = (d < least) | exact
        r = np.where(live, d - least, 0)
        j = np.empty((len(p), 6))
        for k in range(6):
            h = np.zeros(6)
            h[k] = 1e-4
            j[:, k] = -((move(x + h) - q) / 1e-4 * n).sum(1) * live
        w = np.array(prior) * len(p)
        x -= np.linalg.solve(j.T @ j + np.diag(w) + 1e-9 * np.eye(6), j.T @ r + w * (x - base))
    return x


def matrix(x, center):
    c, s = np.cos(x[3]), np.sin(x[3])
    return np.array([[1, 0, 0], [0, c, -s], [0, s, c]]) @ np.diag(x[:3]), center, center + [0, x[4], x[5]]


def ray(tree, origin, way):
    hit = tree.ray_cast(Vector(origin), Vector(way))[0]
    return None if hit is None else np.array(hit)


def profile(tree, top):
    """Crown, chin, brow and occiput of a head seen from the side, and its
    greatest width above the ears. The chin is where the front falls away."""
    z = np.arange(top - 0.004, top - 0.30, -0.001)
    front = [ray(tree, (0.0005, -1, h), (0, 1, 0)) for h in z]
    y = np.array([9 if h is None else h[1] for h in front])
    low = np.where((z < top - 0.19) & (z > top - 0.27))[0]
    chin = next(i for i in low if (y[i + 1 : i + 6] - y[max(i - 25, 0) : i + 1].min()).min() > 0.012)
    brow = y[(z < top - 0.07) & (z > top - 0.10)].min()
    back = max(h[1] for h in (ray(tree, (0.0005, 1, h), (0, -1, 0)) for h in z[40:110]) if h is not None)
    wide = 0
    for h in z[35:75:4]:
        for d in np.arange(brow + 0.05, back - 0.02, 0.01):
            hit = ray(tree, (1, d, h), (-1, 0, 0))
            wide = max(wide, 0 if hit is None else hit[0])
    return dict(crown=top, chin=z[chin], brow=brow, back=back, wide=wide)


def skull(skin, b):
    v = b.v["skull"]
    bone = profile(BVHTree.FromPolygons([Vector(p) for p in v], b.faces["skull"]), v[:, 2].max())
    head = profile(skin.tree, skin.v[:, 2].max())
    # Mean adult soft tissue depths, in metres.
    z1, z0 = head["crown"] - 0.005, head["chin"] + 0.007
    y0, y1 = head["brow"] + 0.0055, head["back"] - 0.0065
    scale = np.array([(head["wide"] - 0.006) / bone["wide"], (y1 - y0) / (bone["back"] - bone["brow"]),
                      (z1 - z0) / (bone["crown"] - bone["chin"])])
    b.place("skull", np.diag(scale), np.array([0, bone["brow"], bone["crown"]]), np.array([0, y0, z1]))
    return dict(scale=scale.round(3).tolist(), bone={k: round(float(x), 3) for k, x in bone.items()},
                head={k: round(float(x), 3) for k, x in head.items()})


def main(sex, out):
    skin, b = Skin(f"GEO-body_{sex}_realistic"), Bones()
    piv = b.pivot
    top, tall = max(v[:, 2].max() for v in b.v.values()), skin.v[:, 2].max() - 0.006
    size = tall / top
    report, joints = {}, {}

    def block(names, least, exact, prior, start):
        points = np.concatenate([b.v[n] for n in names])
        center = (points.min(0) + points.max(0)) / 2
        x = solve(skin, points, least, exact(points), center, start(center), prior)
        m, a, c = matrix(x, center)
        for n in names:
            b.place(n, m, a, c)
        report[names[0]] = x.round(3).tolist()

    never = lambda p: np.zeros(len(p), bool)
    lifted = lambda c: [size, size, size, 0, 0, c[2] * (size - 1)]
    # Weights per point: scale xyz, pitch, shift yz. A centimetre of shift is
    # cheap, a tenth of extra width is not.
    stiff = [0.004, 0.004, 0.004, 0.001, 0.0005, 0.002]
    report["skull"] = skull(skin, b)
    block(["hip", "sacral", "coccygeal"], 0.012, never, stiff, lifted)
    block(["ripcage"], 0.008, never, stiff, lifted)

    def carried(name, p):
        m, t = b.map[name]
        return m @ p + t

    # The spine is a curve from the pelvis through the ribs to the skull.
    knots = [(piv["sacral"][2], "sacral"), (1.10, "sacral"), (piv["spine_thoracic_t12"][2], "ripcage"),
             (piv["spine_thoracic_t1"][2], "ripcage"), (piv["spine_cervical_c1"][2] + 0.01, "skull")]
    knots = [k for i, k in enumerate(knots) if i != 1]
    for n in [n for n in b.v if n.startswith("spine")]:
        c = (b.v[n].min(0) + b.v[n].max(0)) / 2
        for (z0, lower), (z1, upper) in zip(knots, knots[1:]):
            if c[2] <= z1 or upper == "skull":
                t = np.clip((c[2] - z0) / (z1 - z0), 0, 1)
                t = t * t * (3 - 2 * t)
                m = b.map[lower][0] * (1 - t) + b.map[upper][0] * t
                b.place(n, m, c, carried(lower, c) * (1 - t) + carried(upper, c) * t)
                break

    # Bend the column to this body's posture: every spinous process ends 5 mm
    # under the skin of the back. The ribs bend with it, less toward the front.
    column = sorted((n for n in b.out if n.startswith("spine")), key=lambda n: b.out[n][:, 2].mean())
    height = np.array([b.out[n][:, 2].mean() for n in column])
    need = np.zeros(len(column))
    for i, n in enumerate(column):
        tip = b.out[n][np.argmax(b.out[n][:, 1])]
        back = ray(skin.tree, (0.0005, 1, tip[2]), (0, -1, 0))
        need[i] = min(0, back[1] - 0.005 - tip[1])
    near = np.exp(-((height[:, None] - height[None]) ** 2) / 0.05**2)
    smooth = (near * need).sum(1) / near.sum(1)
    bend = lambda z: np.interp(z, height, smooth)
    for n in column:
        b.shift_y(n, bend(b.out[n][:, 2].mean()))
    ribs = b.out["ripcage"]
    y0, y1 = ribs[:, 1].min(), ribs[:, 1].max()
    ribs[:, 1] += bend(ribs[:, 2]) * np.clip((ribs[:, 1] - y0) / (y1 - y0) * 1.4, 0, 1)
    report["bend"] = dict(least=round(float(smooth.min()), 3), at=round(float(height[smooth.argmin()]), 2))

    for s in "LR":
        r = RINGS[s]
        at = lambda k: skin.ring(k)
        elbow, wrist, knee, ankle = (at(r[k]) for k in ("elbow", "wrist", "knee", "ankle"))
        report["shoulder." + s] = b.follow(skin, [f"{n}.{s}" for n in ("shoulder_scapula", "clavicle")], "ripcage", 0.006)
        shoulder = carried(f"shoulder_scapula.{s}", piv[f"arm_humerus.{s}"])
        hip = carried("hip", piv[f"leg_femur.{s}"])
        b.segment([f"arm_humerus.{s}"], piv[f"arm_humerus.{s}"], piv[f"arm_ulna.{s}"], shoulder, elbow, size)
        b.segment([f"arm_ulna.{s}", f"arm_radius.{s}"], piv[f"arm_ulna.{s}"], piv[f"hand_center.{s}"], elbow, wrist, size)
        b.segment([f"leg_femur.{s}"], piv[f"leg_femur.{s}"], piv[f"leg_tibula.{s}"], hip, knee, size)
        b.segment([f"leg_tibula.{s}", f"leg_fibula.{s}", f"leg_patella.{s}"], piv[f"leg_tibula.{s}"], piv[f"foot_talus.{s}"], knee, ankle, size)

        # Finger and toe rings start at the web, partway along the first
        # phalanx. The knuckle is a full bone length back from the next joint.
        def back(digit, ring, bones, web=None):
            joint = at(r[digit][ring] if isinstance(digit, str) else digit[ring])
            web = at(r[digit][ring - 1] if isinstance(digit, str) else digit[ring - 1]) if web is None else web
            length = np.linalg.norm(piv[bones[0]] - piv[bones[1]]) * size
            return joint + (web - joint) / np.linalg.norm(web - joint) * length

        knuckle = {d: back(d, 1, (f"proximal.{d}.{s}", f"middle.{d}.{s}")) for d in ("index", "middle", "ring", "little")}
        ball = {i: back(r["toes"][i - 1], 1, (f"proximal.{i}.{s}", f"middle.{i}.{s}")) for i in range(2, 6)}
        big = skin.ring((26, 31)) * ([-1, 1, 1] if s == "L" else [1, 1, 1])
        ball[1] = back(r["toes"][0], 0, (f"proximal.1.{s}", f"distal.1.{s}"), big)

        # Palm and foot turn as a whole, on the knuckles at their two sides.
        def plate(names, root, sides, target, ends):
            def frame(o, p, q):
                y = (p + q) / 2 - o
                n = np.cross(p - q, y)
                z = n / np.linalg.norm(n)
                y1 = y / np.linalg.norm(y)
                return np.stack([np.cross(y1, z), y1, z], 1), np.linalg.norm(y), np.linalg.norm(p - q)
            f0, l0, w0 = frame(root, *sides)
            f1, l1, w1 = frame(target, *ends)
            m = f1 @ np.diag([w1 / w0, l1 / l0, size]) @ f0.T
            for n in names:
                b.place(n, m, root, target)
            return m
        digits = ("index", "middle", "ring", "little")
        palm = plate([f"hand_center.{s}"] + [f"metacarpal.{d}.{s}" for d in digits], piv[f"hand_center.{s}"],
              (piv[f"proximal.index.{s}"], piv[f"proximal.little.{s}"]), wrist, (knuckle["index"], knuckle["little"]))
        plate([f"{n}.{s}" for n in ("foot_talus", "foot_calcaneus", "foot_center")] + [f"metatarsal.{k}.{s}" for k in range(1, 6)],
              piv[f"foot_talus.{s}"], (piv[f"proximal.1.{s}"], piv[f"proximal.5.{s}"]), ankle, (ball[1], ball[5]))
        thumb = palm @ (piv[f"metacarpal.thumb.{s}"] - piv[f"hand_center.{s}"]) + wrist
        chains = [([f"{k}.{d}.{s}" for k in ("proximal", "middle", "distal")], [knuckle[d]] + [at(k) for k in r[d][1:]]) for d in digits]
        chains += [([f"{k}.thumb.{s}" for k in ("metacarpal", "proximal", "distal")], [thumb] + [at(k) for k in r["thumb"][1:]])]
        chains += [([f"{k}.{i}.{s}" for k in ("proximal", "middle", "distal")], [ball[i]] + [at(k) for k in r["toes"][i - 1][1:]]) for i in range(2, 6)]
        chains += [([f"proximal.1.{s}", f"distal.1.{s}"], [ball[1]] + [at(k) for k in r["toes"][0]])]
        joints[f"arm.{s}"] = np.array([shoulder, elbow, wrist])
        joints[f"leg.{s}"] = np.array([hip, knee, ankle])
        for names, places in chains:
            joints[names[0]] = np.array(places)
            for i, n in enumerate(names):
                a = piv[n]
                v = b.v[n]
                tip = piv[names[i + 1]] if i + 1 < len(names) else a + (v - a)[np.argmax(((v - a) ** 2).sum(1))]
                p = places[i]
                q = places[i + 1] if i + 1 < len(places) else p + (p - places[i - 1]) * 0.8
                if i + 1 == len(names):
                    q = p + (q - p) * 0.86  # The tuft ends under the nail.
                b.segment([n], a, tip, p, q, size)

    # What is left is a few millimetres at crests and tufts. Ease each bone
    # in where the skin is too close, falling off over 15 mm of bone.
    # Teeth and palate face the open mouth, so the skull is left as placed.
    raw, moved = {}, {}
    loose = ("foot", "leg_fibula", "hand", "metatarsal", "middle", "proximal", "distal")
    for n, v in b.out.items():
        if n == "skull":
            continue
        least = 0.0015 if n.split(".")[0] in ("distal", "middle", "proximal") else 0.003
        if n.startswith(loose):
            shift = np.zeros(3)
            for _ in range(10):
                d, normal = skin.depth(v + shift)
                live = d < least
                if not live.any():
                    break
                j, w = -normal[live], 0.002 * len(v)
                shift -= 0.7 * np.linalg.solve(j.T @ j + w * np.eye(3), j.T @ (d - least)[live] + w * shift)
                shift *= min(1, 0.012 / max(np.linalg.norm(shift), 1e-9))
            v = v + shift
            m, t = b.map[n]
            b.map[n], moved[n] = (m, t + shift), round(float(np.linalg.norm(shift)) * 1000, 1)
        first = v
        for _ in range(8):
            d, normal = skin.depth(v)
            short = np.maximum(0, least - d)
            if short.max() < 2e-4:
                break
            bad = np.where(short > 0)[0][:2000]
            near = np.exp(-((v[:, None] - v[None, bad]) ** 2).sum(2) / 0.015**2)
            push = -(near * short[bad]) @ normal[bad] / np.maximum(near.sum(1), 1)[:, None]
            step = v + push - first
            far = np.linalg.norm(step, axis=1, keepdims=True)
            v = first + step * np.minimum(1, EASE / np.maximum(far, 1e-9))
        raw[n] = float(np.linalg.norm(v - first, axis=1).max())
        b.out[n] = v
    print("NUDGED", sex, sorted(((x, n) for n, x in moved.items() if x > 2), reverse=True)[:16])
    print("EASED", sex, sorted(((round(x * 1000, 1), n) for n, x in raw.items()), reverse=True)[:14])

    worst = []
    for n, v in b.out.items():
        d, _ = skin.depth(v)
        if n == "skull":
            q = v[d < -0.001]
            print("SKULL", sex, len(q), "of", len(v), "outside, z", np.percentile(q[:, 2], [0, 10, 50, 90, 100]).round(3), "y", np.percentile(q[:, 1], [0, 10, 50, 90, 100]).round(3))
            continue
        worst.append((round(float(d.min()) * 1000, 1), round(float((d < 0).mean()), 2), n))
    worst.sort()
    print("FIT", sex, "size", round(size, 3), report)
    print("OUTSIDE", sex, sum(w[0] < 0 for w in worst), "of", len(worst), worst[:32])
    v, f = Skin.sculpted(f"GEO-body_{sex}_realistic")
    print("SKIN", sex, len(v), "vertices", len(f), "faces, moved by the sculpt, mm", round(float(np.linalg.norm(v[: len(skin.v)] - skin.v, axis=1).max()) * 1000, 1))
    np.savez(out, sex=sex, names=np.array(list(b.out)), skin=v, skin_faces=f,
             **{f"j:{n}": v for n, v in joints.items()}, **{f"v:{n}": v for n, v in b.out.items()},
             **{f"f:{n}": np.array([(*f, -1)[:4] for f in b.faces[n]]) for n in b.out}, **{f"m:{n}": np.c_[m, t] for n, (m, t) in b.map.items()})


main(*sys.argv[sys.argv.index("--") + 1:])
