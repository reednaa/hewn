"""Fill one of our bodies with the anatomy of the BodyParts3D atlas.

blender -b --python Art/Body/whole.py -- <atlas dir> <fit.npz> <body.skin> <male|female> <out.tissue>

Both skeletons are measured the same way. Matched joints, bone landmarks and
points on both skins drive one smooth warp, run backwards from each of our
2 mm cells to the atlas, so tissue can neither overlap nor leave the skin.
Muscle keeps its thickness over the bone and fat takes up the rest.

The atlas has no lung tissue, spinal cord or nerves of the limbs. Lungs fill
the rib cage around its bronchi, the cord follows the openings of its
vertebrae, and the nerves follow the vessels and bones that textbooks trace
them by. See CREDITS.md.
"""
import json
import os
import pickle
import re
import struct
import sys
import time
from collections import defaultdict

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import atlas as arm  # noqa: E402
from parts import NAMES, TISSUES, tissue  # noqa: E402

STEP = 1.25  # Atlas voxel, mm.
arm.STEP = STEP
CELL = 0.002
T = {n: i for i, n in enumerate(TISSUES)}
SECTIONS = "head neck chest belly hips l_arm r_arm l_fore r_fore l_hand r_hand l_thigh r_thigh l_calf r_calf l_foot r_foot".split()
P = {n: i for i, n in enumerate(SECTIONS)}
# Later tissues are painted over earlier ones.
ORDER = ["fat", "tendon", "muscle", "bowel", "stomach", "liver", "spleen", "bladder", "left kidney", "right kidney", "airway", "left lung", "right lung", "heart",
         "brain", "vein", "artery", "left eye", "right eye", "nerve", "bone", "spinal"]
start = time.time()
unit, across = arm.unit, arm.across


def say(*a):
    print(f"WHOLE {time.time() - start:5.0f}s", *a, flush=True)


def solid(v, f, low, shape):
    """Fill a mesh by majority over three axes, so a hole in it cannot spill."""
    votes, box = None, None
    for turn in range(3):
        ax = [(i + turn) % 3 for i in range(3)]
        r = arm.solid(v[:, ax], f, low[ax], shape[ax])
        if r is None:
            return None
        lo, hi, m = r
        back = [ax.index(i) for i in range(3)]
        m, lo, hi = m.transpose(back), lo[back], hi[back]
        if votes is None:
            votes, box = m.astype(np.uint8), (lo, hi)
        else:
            a, b = np.maximum(lo, box[0]), np.minimum(hi, box[1])
            votes[tuple(slice(x, y) for x, y in zip(a - box[0], b - box[0]))] += m[tuple(slice(x, y) for x, y in zip(a - lo, b - lo))]
    return box[0], box[1], votes >= 2


def centre_of_ball(v):
    m = np.c_[2 * v, np.ones(len(v))]
    return np.linalg.lstsq(m, (v**2).sum(1), rcond=None)[0][:3]


def tube(line, radius):
    line = np.array(line, float)
    path = np.concatenate([a + (b - a) * np.linspace(0, 1, max(2, int(np.linalg.norm(b - a))))[:, None] for a, b in zip(line, line[1:])])
    r = int(np.ceil(radius / STEP))
    ball = (np.argwhere(np.ones((2 * r + 1,) * 3)) - r) * STEP
    ball = ball[(ball**2).sum(1) <= radius**2]
    return path, ball


class Figure:
    """Skin and bones of one body, in metres, measured alike for both."""

    def __init__(self, tree, skin, femur, tibia, fibula, talus, toes, hip, sacrum, coccyx, skull, cage, spine, eyes, scale):
        self.tree, self.skin = tree, skin
        top = femur[femur[:, 2] > femur[:, 2].max() - 0.06]
        self.hip = centre_of_ball(top[top[:, 0] > np.percentile(top[:, 0], 65)])
        low = femur[femur[:, 2] < femur[:, 2].min() + 0.03]
        outer, inner = low[np.argmin(low[:, 0])], low[np.argmax(low[:, 0])]
        self.hinge = outer - inner
        self.knee = (outer + inner) / 2
        self.ankle = np.r_[talus[:, :2].mean(0), talus[:, 2].max()]
        self.trochanter = femur[np.argmin(femur[:, 0] - 0.3 * femur[:, 2])]
        self.toes, self.scale = toes, scale
        self.pelvis, self.sacrum, self.coccyx, self.skull, self.cage, self.spine, self.eyes = hip, sacrum, coccyx, skull, cage, spine, eyes
        self.fibula, self.tibia = fibula, tibia

    def out(self, o, way, limit):
        h = self.tree.ray_cast(Vector(o), Vector(way), limit)[0]
        return None if h is None else np.array(h)

    def spine_at(self, z):
        s = np.array(sorted(self.spine.values(), key=lambda p: p[2]))
        return np.array([0, np.interp(z, s[:, 2], s[:, 1]), z])


def leg_rings(b):
    """Rays out from the leg's axis, by name: origin and direction."""
    out = {}
    thigh, shin = unit(b.knee - b.hip), unit(b.ankle - b.knee)

    def ring(name, o, axis, count, keep=lambda w: True):
        e1 = across(b.hinge, axis)
        e2 = np.cross(axis, e1)
        for i in range(count):
            a = 2 * np.pi * i / count
            w = e1 * np.cos(a) + e2 * np.sin(a)
            if keep(w):
                out[f"{name} {i}"] = (o, w)

    for t in (0.0, 0.1, 0.2, 0.32, 0.45, 0.58, 0.72, 0.86):
        # Above the crotch there is no inner side to reach.
        ring(f"thigh {t}", b.hip + (b.knee - b.hip) * t, thigh, 12, (lambda w: w[0] < 0.25) if t < 0.25 else (lambda w: True))
    ring("knee", b.knee, unit(thigh + shin), 12)
    for t in (0.1, 0.22, 0.35, 0.5, 0.65, 0.8, 0.93):
        ring(f"shin {t}", b.knee + (b.ankle - b.knee) * t, shin, 12)
    return out


LEVELS = ("c3", "c5", "c7", "t2", "t4", "t6", "t8", "t10", "t12", "l2", "l4", "s1", "s3")


def trunk_rings(b):
    out = {}
    pit = b.pit
    for n in LEVELS:
        z = b.level[n]
        back = b.spine_at(z)
        depth = 0.035 if n[0] == "c" else 0.055
        o = back + [0, -depth, 0]
        for i in range(24):
            a = 2 * np.pi * i / 24
            w = np.array([-np.sin(a), -np.cos(a), 0])
            if w[0] > 1e-6 or (n[0] in "t" and z > pit and abs(w[0]) > 0.72) or (n in ("c7",) and abs(w[0]) > 0.8):
                continue
            if n == "s3" and abs(w[0]) < 0.35 and w[1] < 0:
                continue
            out[f"trunk {n} {i}"] = (o, w)
    return out


def head_rays(b):
    c = b.head
    out = {}
    for j, up in enumerate((-50, -25, 0, 22, 45, 68, 90)):
        n = max(1, int(16 * np.cos(np.radians(up))))
        for i in range(n):
            a = 2 * np.pi * i / n
            w = np.array([-np.sin(a) * np.cos(np.radians(up)), -np.cos(a) * np.cos(np.radians(up)), np.sin(np.radians(up))])
            if w[0] < 1e-6 and not (up < -30 and w[1] > -0.2):
                out[f"head {j} {i}"] = (c, w)
    return out


def support(v, o, w, z=None, band=0.02):
    q = v if z is None else v[np.abs(v[:, 2] - z) < band]
    d = q - o
    near = np.linalg.norm(d - np.outer(d @ w, w), axis=1) < 0.03
    return (d[near] @ w).max() if near.any() else None


def landmarks(b):
    """Points that both bodies have, on the right side and the midline."""
    p = {"hip": b.hip, "knee": b.knee, "ankle": b.ankle, "trochanter": b.trochanter, "eye": b.eyes}
    for n, v in b.spine.items():
        p[f"spine {n}"] = v * [0, 1, 1]
    r = b.pelvis[b.pelvis[:, 0] < 0.0]
    p["crest"] = r[np.argmax(r[:, 2])]
    p["asis"] = r[np.argmax(-r[:, 1] - 0.6 * r[:, 0] + 0.35 * r[:, 2])]
    p["sitting bone"] = r[np.argmin(r[:, 2])]
    front = r[r[:, 0] > -0.03]
    p["pubis"] = front[np.argmin(front[:, 1])] * [0, 1, 1]
    p["sacrum top"] = b.sacrum[b.sacrum[:, 2] > b.sacrum[:, 2].max() - 0.01].mean(0) * [0, 1, 1]
    p["tail"] = b.coccyx[np.argmin(b.coccyx[:, 2])] * [0, 1, 1]
    for d, way in dict(up=(0, 0, 1), back=(0, 1, 0), side=(-1, 0, 0), brow=(0, -1, 0.3), rear=(-0.6, 0.6, 0.4), top=(-0.5, 0, 0.8)).items():
        w = unit(np.array(way, float))
        q = b.skull[np.argmax((b.skull - b.head) @ w)]
        p[f"skull {d}"] = q * [0, 1, 1] if way[0] == 0 else q
    for lv in ("t2", "t4", "t6", "t8", "t10"):
        z = b.level[lv]
        o = b.spine_at(z) + [0, -0.055, 0]
        for i in range(0, 13, 2):
            a = np.pi * i / 12
            w = np.array([-np.sin(a), -np.cos(a), 0])
            s = support(b.cage, o, w, z)
            if s:
                p[f"cage {lv} {i}"] = o + w * s
    skin = b.skin
    face = skin[(np.abs(skin[:, 0]) < 0.012) & (skin[:, 2] < b.eyes[2]) & (skin[:, 2] > b.eyes[2] - 0.06)]
    p["nose"] = face[np.argmin(face[:, 1])] * [0, 1, 1]
    chin = skin[(np.abs(skin[:, 0]) < 0.012) & (skin[:, 2] < b.eyes[2] - 0.075) & (skin[:, 2] > b.eyes[2] - 0.135)]
    p["chin"] = chin[np.argmin(chin[:, 1] + 0.5 * chin[:, 2])] * [0, 1, 1]
    foot = skin[(skin[:, 2] < b.ankle[2]) & (skin[:, 0] < 0)]
    p["heel"] = foot[np.argmax(foot[:, 1])]
    under = b.toes[1][0] * 0.5 + b.ankle * 0.5
    for i, j in b.toes.items():
        for k, q in enumerate(j):
            p[f"toe {i} {k}"] = q
        axis = unit(j[-1] - j[-2])
        h = b.out(j[-1] - axis * 0.003, unit(axis * [1, 1, 0]), 0.03)
        if h is not None:
            p[f"toe {i} tip"] = h
        for n, w in dict(up=(0, 0, 1), down=(0, 0, -1)).items():
            for k in range(len(j) - 1):
                h = b.out(j[k], w, 0.05)
                if h is not None:
                    p[f"toe {i} {n} {k}"] = h
    ahead = unit((b.toes[3][0] - b.ankle) * [1, 1, 0])
    side = np.array([-ahead[1], ahead[0], 0])
    for k, t in enumerate((0.15, 0.5, 0.85)):
        o = b.ankle * (1 - t) + b.toes[3][0] * t - [0, 0, 0.012]
        for n, w in dict(up=(0, 0, 1.0), down=(0, 0, -1.0), left=side, right=-side).items():
            h = b.out(o, w, 0.09)
            if h is not None:
                p[f"foot {k} {n}"] = h
    h = b.out(b.ankle - [0, 0, 0.02], (0, 0, -1), 0.1)
    if h is not None:
        p["sole"] = h
    return p


def number(n):
    words = "first second third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth".split()
    m = re.match(r"(\w+) (cervical|thoracic|lumbar) vertebra$", n)
    return f"{m[2][0]}{words.index(m[1]) + 1}" if m else {"atlas": "c1", "axis": "c2"}.get(n)


def finish(b):
    s = b.spine
    zs = {n: v[2] for n, v in s.items()}
    order = [f"c{i}" for i in range(1, 8)] + [f"t{i}" for i in range(1, 13)] + [f"l{i}" for i in range(1, 6)]
    have = [i for i, n in enumerate(order) if n in zs]
    b.level = {n: float(np.interp(i, have, [zs[order[j]] for j in have])) for i, n in enumerate(order)}
    top, low = b.sacrum[:, 2].max(), b.coccyx[:, 2].min()
    b.level["s1"], b.level["s3"] = top * 0.9 + low * 0.1, top * 0.5 + low * 0.5
    b.head = np.array([0, (b.skull[:, 1].min() + b.skull[:, 1].max()) / 2, b.eyes[2] + 0.03])
    return b


def filled(v, f, low, shape, step):
    """Everything inside a skin, even one that is a hollow shell with openings.
    Each plane is flooded from its rim, and two of three directions decide."""
    half = (shape + 1) // 2
    wall = np.zeros(half, bool)
    t = (v[f] - low) / step / 2
    size = np.ceil(np.ptp(t, 1).max(1)).astype(int) + 1
    for n in np.unique(size):
        q = t[size == n]
        for a in np.linspace(0, 1, n * 2 + 1):
            for b in np.linspace(0, 1 - a, n * 2 + 1):
                wall[tuple(np.clip(np.floor(q[:, 0] * a + q[:, 1] * b + q[:, 2] * (1 - a - b)).astype(int), 0, half - 1).T)] = True
    votes = np.zeros(half, np.uint8)
    for still in range(3):
        out = np.zeros(half, bool)
        for ax in range(3):
            if ax != still:
                o = np.moveaxis(out, ax, 0)
                o[0] = o[-1] = True
        out &= ~wall
        while True:
            before = out.sum()
            for ax in range(3):
                if ax == still:
                    continue
                o, w = np.moveaxis(out, ax, 0), np.moveaxis(wall, ax, 0)
                for way in (slice(None), slice(None, None, -1)):
                    oo, ww = o[way], w[way]
                    for i in range(1, len(oo)):
                        oo[i] |= oo[i - 1] & ~ww[i]
            if out.sum() == before:
                break
        votes += ~out
    big = np.repeat(np.repeat(np.repeat(votes >= 2, 2, 0), 2, 1), 2, 2)
    return big[: shape[0], : shape[1], : shape[2]].copy()


def shapes(path):
    """Every mesh of a binary glTF file: its name, points and triangles."""
    raw = open(path, "rb").read()
    n = struct.unpack_from("<I", raw, 12)[0]
    j, data = json.loads(raw[20 : 20 + n]), 28 + n
    kinds = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}

    def read(i):
        a = j["accessors"][i]
        view = j["bufferViews"][a["bufferView"]]
        wide = {"SCALAR": 1, "VEC3": 3}[a["type"]]
        t = np.dtype(kinds[a["componentType"]])
        step = view.get("byteStride", wide * t.itemsize)
        at = data + view.get("byteOffset", 0) + a.get("byteOffset", 0)
        rows = np.lib.stride_tricks.as_strided(np.frombuffer(raw, "u1", step * (a["count"] - 1) + wide * t.itemsize, at), (a["count"], wide * t.itemsize), (step, 1))
        return np.frombuffer(rows.copy().tobytes(), t).reshape(-1, wide)

    for node in j["nodes"]:
        if "mesh" in node:
            assert not {"matrix", "translation", "rotation", "scale"} & set(node)
            for p in j["meshes"][node["mesh"]]["primitives"]:
                yield node["name"], read(p["attributes"]["POSITION"]).astype(float), read(p["indices"]).reshape(-1, 3).astype(np.int64)


def womb(folder, b, scale, lo, dims, grid, tk, named):
    """Womb, tubes and ovaries of another woman, placed by her pelvis in ours."""
    hers = [(n, np.stack([v[:, 0], -v[:, 2], v[:, 1]], 1), f) for file in sorted(os.listdir(folder)) if file.endswith(".glb") for n, v, f in shapes(os.path.join(folder, file))]
    pick = lambda w: np.concatenate([v for n, v, _ in hers if re.search(w, n)])
    sacrum, hips = pick("sacrum"), pick("pubis|ilium|ischium|acetab|sacrum")

    def frame(hip, sac):
        # Middle and width, height of the sacrum, and depth from its hollow to
        # the front of the pubis.
        mid = (hip[:, 0].min() + hip[:, 0].max()) / 2
        front = hip[np.abs(hip[:, 0] - mid) < 0.02][:, 1].min()
        return np.array([mid, front, hip[:, 2].min()]), np.array([np.ptp(hip[:, 0]), sac[:, 1].max() - front, sac[:, 2].max() - hip[:, 2].min()])

    (o1, s1), (o2, s2) = frame(hips, sacrum), frame(b.pelvis, b.sacrum)
    print("WOMB pelvis hers and ours, mm", (s1 * 1000).round(), (s2 * 1000).round())
    for name, words in (("uterus", r"uter(us|ine_seg)|cornua|cervi"), ("left ovary", "left_ovary"), ("right ovary", "right_ovary"),
                        ("left uterine tube", r"tube.*_L$"), ("right uterine tube", r"tube.*_R$")):
        full = np.zeros(dims, bool)
        for n, v, f in hers:
            if not re.search(words, n):
                continue
            # The womb of a woman of 59 has shrunk. Give ours its usual size.
            whole = pick(words)
            middle = (whole.min(0) + whole.max(0)) / 2
            v = middle + (v - middle) * (1.35 if name == "uterus" else 1)
            q = (o2 + (v - o1) * s2 / s1) * scale
            q = np.stack([-q[:, 0], q[:, 2], q[:, 1]], 1) * 1000
            x, y, m = arm.solid(q, f, lo * 2.0, dims)
            full[tuple(slice(a, c) for a, c in zip(x, y))] |= m
            t = np.floor(q / 2.0 - lo).astype(int)
            full[tuple(t.T)] = True
        full &= np.isin(tk[grid], [T["fat"], T["bowel"], T["muscle"], T["vein"], T["artery"]])
        grid[full] = named(name)
        print("WOMB", name, round(float(full.sum() * 0.008), 1), "ml")


def build_missing(vol, kind, named, bone, order, skin_v, skin_f, low, shape, at, names):
    """Muscles the atlas does not have, laid into the space it leaves between
    their neighbours, from the attachments that textbooks give. Every one only
    takes cells that are still empty."""
    body = filled(skin_v, skin_f, low, shape, STEP)
    print("BODY litres in the atlas", round(float(body.sum() * STEP**3 / 1e6), 1))
    X = low[0] + (np.arange(shape[0]) + 0.5) * STEP
    Y = low[1] + (np.arange(shape[1]) + 0.5) * STEP
    Z = low[2] + (np.arange(shape[2]) + 0.5) * STEP
    zi = lambda z: int(np.clip((z - low[2]) / STEP, 0, shape[2] - 1))
    ids = lambda pat: [i for i, n in enumerate(names) if re.search(pat, n)]
    part = lambda n: np.concatenate([v for t in order for _, k, v, _ in order[t] if k == n])

    def depth(z0, z1, most):
        """Layers under the skin, in cells, up to `most`."""
        b = body[:, :, z0:z1]
        d = np.zeros(b.shape, np.uint8)
        c = b.copy()
        for _ in range(most):
            d += c
            e = c.copy()
            for ax in (0, 1):
                e &= np.roll(c, 1, ax) & np.roll(c, -1, ax)
            c = e
        return d

    def near(mask, n):
        for _ in range(n):
            g = mask.copy()
            for ax in range(3):
                g |= np.roll(mask, 1, ax) | np.roll(mask, -1, ax)
            mask = g
        return mask

    def lay(z0, mask, n):
        view = vol[:, :, z0 : z0 + mask.shape[2]]
        mask = mask & (view == 0) & body[:, :, z0 : z0 + mask.shape[2]]
        for s, on in (("left", X > 0), ("right", X < 0)):
            k = mask & on[:, None, None]
            i = named(f"{s} {n}", "muscle")
            view[k] = i
            print("BUILT", s, n, round(float(k.sum() * STEP**3 / 1000), 1), "ml")

    # Rectus abdominis: beside the linea alba, from the pubis to the ribs.
    alba = part("linea alba ligament")
    hipbone = bone["right hip bone"] * 1000
    xiph = bone["xiphoid"] * 1000
    pubis = hipbone[hipbone[:, 0] > -30]
    z0, z1 = zi(pubis[:, 2].max() - 8), zi(xiph[:, 2].mean() + 10)
    b = body[:, :, z0:z1]
    first = np.where(b.any(1), b.argmax(1), shape[1])  # Front of the skin.
    mid = np.argmin(np.abs(X))
    mask = np.zeros(b.shape, bool)
    for k in range(b.shape[2]):
        q = alba[np.abs(alba[:, 2] - Z[z0 + k]) < 8]
        a = (np.median(q[:, 1]) - low[1]) / STEP - first[mid, k] if len(q) else 8
        a = np.clip(a, 4, 24)
        t = k / b.shape[2]
        wide = 28 + 47 * min(1, t * 1.6)  # Narrow at the pubis.
        for i in np.flatnonzero((np.abs(X) > 5) & (np.abs(X) < wide)):
            top = int(first[i, k] + a - 2)
            mask[i, top : top + 9, k] = True
    lay(z0, mask, "rectus abdominis")

    # Two sheets inside the external oblique, front and side of the belly.
    z0, z1 = zi(hipbone[:, 2].max() - 45), zi(bone["left tenth rib"][:, 2].mean() * 1000 + 25)
    outer = np.isin(vol[:, :, z0:z1], ids(r"external oblique$"))
    done = near(outer, 1)
    d = depth(z0, z1, 40)
    for n, steps in (("internal oblique", 5), ("transversus abdominis", 3)):
        grown = near(done, steps)
        # Inwards only: deeper under the skin than the sheet outside it.
        shell = grown & ~done & (d >= 6)
        c = near(outer, 1) & (d > 0)
        lay(z0, shell & (d >= np.where(c.any(1), np.where(c, d, 255).min(1), 6)[:, None, :]), n)
        done = grown

    # Latissimus dorsi: the outer sheet of the back, from the lower spine and
    # the crest of the hip up to the armpit.
    z0, z1 = zi(hipbone[:, 2].max() - 5), zi(bone["seventh thoracic vertebra"][:, 2].mean() * 1000)
    arm_z = bone["right humerus"][:, 2].max() * 1000 - 70
    ztop = zi(arm_z)
    d = depth(z0, ztop, 14)
    cage = np.concatenate([v for n, v in bone.items() if n.endswith(" rib")]) * 1000
    middle = (cage[:, 1].min() + cage[:, 1].max()) / 2
    zz = Z[z0:ztop]
    inner = np.where(zz < Z[z1], 12, 12 + (zz - Z[z1]) * 1.6)  # Its upper edge climbs outwards.
    mask = (d >= 4) & (d <= 9) & (Y[None, :, None] > middle - 15) & (np.abs(X)[:, None, None] > inner[None, None, :]) & (np.abs(X)[:, None, None] < 175)
    lay(z0, mask, "latissimus dorsi")

    # Multifidus: the gutter beside the spines of the lower back.
    z0, z1 = zi(bone["sacrum"][:, 2].mean() * 1000), zi(bone["twelfth thoracic vertebra"][:, 2].mean() * 1000)
    b = np.isin(vol[:, :, z0:z1], ids(r"lumbar vertebra$|^sacrum$|twelfth thoracic vertebra$"))
    canal = np.median([v[:, 1].mean() * 1000 for n, v in bone.items() if "lumbar vertebra" in n])
    lay(z0, near(b, 11) & (Y[None, :, None] > canal + 12) & (np.abs(X)[:, None, None] < 32), "multifidus")

    # The chewing muscles, from the jaw and the temple.
    jaw, temple = bone["mandible"] * 1000, np.concatenate([v for n, v in bone.items() if re.search(r"temporal bone|parietal bone", n)]) * 1000
    cheek = np.concatenate([v for n, v in bone.items() if "zygomatic bone" in n]) * 1000
    ramus = jaw[jaw[:, 1] > np.percentile(jaw[:, 1], 60)]
    arch = np.percentile(cheek[:, 2], 25)
    z0, z1 = zi(ramus[:, 2].min()), zi(arch + 58)
    v = vol[:, :, z0:z1]
    jawbone = np.isin(v, ids(r"^mandible$"))
    ax = np.abs(X)[:, None, None]
    rx = np.percentile(np.abs(ramus[:, 0]), 50)
    yy, zz = Y[None, :, None], Z[z0:z1][None, None, :]
    y0, y1 = np.percentile(ramus[:, 1], 5), ramus[:, 1].max()
    d = depth(z0, z1, 14)
    lay(z0, near(jawbone, 9) & (ax > rx - 1) & (yy > y0 - 8) & (yy < y1 - 6) & (zz < arch + 2) & (d >= 5), "masseter")
    lay(z0, near(jawbone, 8) & (ax < rx + 1) & (ax > 16) & (yy > y0 - 4) & (yy < y1 - 4) & (zz < arch), "medial and lateral pterygoid")
    side_bone = np.isin(v, ids(r"temporal bone|parietal bone|frontal bone"))
    yt = np.median(temple[:, 1])
    lay(z0, near(side_bone, 7) & (zz > arch) & (ax > 48) & (yy < yt + 25) & (yy > yt - 62) & (d >= 3), "temporalis")


def prepare(root):
    """The atlas as labelled voxels, the same for both bodies."""
    store = arm.Atlas(root)
    store.name.update(NAMES)
    # Twins that share one name get their side.
    for e, n in store.name.items():
        if not re.search(r"\b(left|right)\b", n):
            lo, hi = store.bounds(e)
            if hi[0] < -4 or lo[0] > 4:
                store.name[e] = f"{'right' if hi[0] < 0 else 'left'} {n}"
    meshes, kinds = {}, {}
    for e, n in store.name.items():
        k = tissue(n)
        if k is None:
            continue
        meshes[e], kinds[e] = store.mesh(e), k
    skin_v, skin_f = store.mesh(arm.SKIN)
    low = np.min([v.min(0) for v, _ in meshes.values()] + [skin_v.min(0)], 0) - 4
    high = np.max([v.max(0) for v, _ in meshes.values()] + [skin_v.max(0)], 0) + 4
    shape = np.ceil((high - low) / STEP).astype(int)
    say("atlas", len(meshes), "elements, voxels", shape.tolist(), "skin", skin_v.min(0).round().tolist(), skin_v.max(0).round().tolist())
    bone, all_bone, order = defaultdict(list), [], defaultdict(list)
    for e in meshes:
        n = store.name[e]
        if kinds[e] == "bone":
            bone[n].append(meshes[e][0] / 1000)
        c = "bone" if kinds[e] == "bone" else kinds[e]
        order[c].append((e, n, *meshes[e]))
    bone = {n: np.concatenate(v) for n, v in bone.items()}

    names, table = ["none", "skin", "fat"], [T["air"], T["skin"], T["fat"]]

    def named(n, t):
        if n not in names:
            names.append(n), table.append(T[t])
        return names.index(n)

    vol = np.zeros(shape, np.uint16)
    lost = []
    for t in ORDER:
        for e, n, v, f in sorted(order.get(t, ()), key=lambda x: (x[1], x[0])):
            box = solid(v, f, low, shape)
            if box is None or not box[2].any():
                lost.append(n)
                continue
            i = named(n, t)
            view = vol[tuple(slice(a, b) for a, b in zip(box[0], box[1]))]
            m = box[2]
            if t == "muscle" and arm.LONG.search(n) or re.search(r"tibialis|fibularis|digitorum longus|hallucis longus|plantaris|semitendin|gracilis|sartorius", n) and t == "muscle":
                area = m.sum((0, 1))
                thin = area < 0.2 * area.max()
                j = named(n + " tendon", "tendon")
                view[m & thin[None, None]] = j
                m = m & ~thin[None, None]
            view[m] = i
        say("painted", t)
    print("LOST", len(lost), sorted(set(lost))[:40])
    kind = lambda a: np.array(table, np.uint8)[a]
    at = lambda q: np.clip(np.floor((np.asarray(q) - low) / STEP).astype(int), 0, shape - 1)

    # The cord runs through the opening of each vertebra.
    cord = []
    for n, v in bone.items():
        if not number(n):
            continue
        k = number(n)
        c = v.mean(0) * 1000
        gaps = []
        for z in np.arange(v[:, 2].min() * 1000 + 3, v[:, 2].max() * 1000 - 3, 2):
            a = at([0, c[1] - 45, z])
            b = at([0, c[1] + 55, z])
            mid = at([0, 0, z])[0]
            row = (kind(vol[mid - 2 : mid + 3, a[1] : b[1], a[2]]) == T["bone"]).any(0)
            on = np.flatnonzero(row)
            if len(on) < 2:
                continue
            d = np.diff(on)
            g = int(np.argmax(d))
            if 7 <= d[g] * STEP <= 32:
                gaps.append([0, low[1] + (a[1] + (on[g] + on[g + 1]) / 2 + 0.5) * STEP, z])
        if gaps:
            cord.append((k, np.median(gaps, 0)))
    cord.sort(key=lambda x: -x[1][2])
    print("CORD", [(k, p.round().tolist()[1:]) for k, p in cord])
    line = [p for _, p in cord]
    sacrum = bone["sacrum"] * 1000
    line = [line[0] + [0, 2, 22]] + line + [np.array([0, sacrum[:, 1].max() - 22, sacrum[:, 2].max() - 35])]
    split = next(p[2] for k, p in cord if k == "l1")
    path, ball = tube(line, 5.5)
    for n, on, r in (("spinal cord", path[:, 2] > split, 5.5), ("cauda equina", path[:, 2] <= split, 4.5)):
        cells = np.unique(at((path[on][:, None] + ball[(ball**2).sum(1) <= r * r][None]).reshape(-1, 3)), axis=0)
        cells = cells[~np.isin(kind(vol[tuple(cells.T)]), [T["brain"]])]
        vol[tuple(cells.T)] = named(n, "spinal")

    # Nerves of the limbs, on the right, then mirrored.
    by = defaultdict(list)
    for c in ("artery", "vein", "muscle"):
        for e, n, v, f in order[c]:
            by[c].append((e, n, v, f))
            if n in ("right ulnar artery", "right radial artery"):
                by[c].append((e, n[6:], v, f))
    legs = {}
    pts = lambda pat: np.concatenate([v[v[:, 0] < 0] for n in order for _, m, v, _ in order[n] if re.search(pat, m)] or [np.zeros((0, 3))])

    def along(pat, zs, by):
        v, r = pts(pat), []
        for z in zs:
            q = v[np.abs(v[:, 2] - z) < 9]
            if len(q):
                r.append(np.r_[(q[:, :2].min(0) + q[:, :2].max(0)) / 2, z] + by)
        return r

    fem = bone["right femur"] * 1000
    fib = bone["right fibula"] * 1000
    side = bone["right hip bone"] * 1000
    sit, tro = side[np.argmin(side[:, 2])], fem[np.argmin(fem[:, 0] - 0.3 * fem[:, 2])]
    shaft = lambda z: np.r_[(lambda q: (q[:, :2].min(0) + q[:, :2].max(0)) / 2)(fem[np.abs(fem[:, 2] - z) < 9]), z]
    ztop, zlow = fem[:, 2].max(), fem[:, 2].min()
    hollow = along(r"^right popliteal (artery|vein)", (zlow + 40, zlow + 5), [0, 12, 0]) or [shaft(zlow + 40) + [0, 32, 0]]
    legs["right sciatic nerve"] = (5, [np.array([-38, sacrum[:, 1].max() - 25, ztop + 45]), (sit + tro) / 2 + [0, 12, 25]]
                                   + [shaft(z) + [6, 28, 0] for z in np.linspace(ztop - 90, zlow + 90, 5)] + hollow)
    legs["right tibial nerve"] = (3, hollow[-1:] + along(r"^right posterior tibial artery", range(int(zlow) - 60, 30, -30), [-4, 2, 0]))
    head = fib[np.argmax(fib[:, 2])]
    legs["right common fibular nerve"] = (2.5, hollow[:1] + [head + [0, 9, -12], head + [-7, 0, -30]] + along(r"^right anterior tibial artery", range(int(head[2]) - 60, 40, -30), [-4, 0, 0]))
    legs["right femoral nerve"] = (3, along(r"^right (femoral|external iliac) artery", range(int(ztop) + 60, int(ztop) - 80, -20), [-10, 1, 0]))
    traced = dict(arm.nerves(by, bone), **legs)
    keepers = [T["artery"], T["vein"], T["bone"]]
    for n, (radius, ln) in traced.items():
        if len(ln) < 2:
            print("NERVE missing", n)
            continue
        for flip in (False, True):
            path, ball = tube(np.array(ln) * ([-1, 1, 1] if flip else [1, 1, 1]), radius)
            cells = np.unique(at((path[:, None] + ball[None]).reshape(-1, 3)), axis=0)
            cells = cells[~np.isin(kind(vol[tuple(cells.T)]), keepers)]
            vol[tuple(cells.T)] = named(n.replace("right", "left") if flip else n, "nerve")

    # The atlas breaks off the great vessels of the neck. Join their ends.
    tip = lambda name, top: (lambda v: v[np.abs(v[:, 2] - (v[:, 2].max() if top else v[:, 2].min())) < 4].mean(0))(np.concatenate([v for c in ("artery", "vein") for _, m, v, _ in order[c] if m == name]))
    for s, out in (("right", -1), ("left", 1)):
        low_end, high_end = tip(f"{s} common carotid artery", True), tip(f"{s} internal carotid artery", False)
        fork = low_end * 0.15 + high_end * 0.85
        vein = tip(f"{s} internal jugular vein", True)
        for n, c, r, ln in ((f"{s} common carotid artery", "artery", 3.4, [low_end - [0, 0, 6], (low_end + fork) / 2 + [out * 2, 1, 0], fork]),
                            (f"{s} internal carotid artery", "artery", 2.6, [fork, high_end + [0, 0, 6]]),
                            (f"{s} external carotid artery", "artery", 2.2, [fork, fork + [out * 5, -5, 14], fork + [out * 14, 0, 45]]),
                            (f"{s} internal jugular vein", "vein", 4.6, [vein - [0, 0, 6], (vein + fork) / 2 + [out * 9, 2, 0], fork + [out * 9, 3, 0], high_end + [out * 8, 8, 35]])):
            print("JOINED", n, [q.round().tolist() for q in ln])
            path, ball = tube(np.array(ln), r)
            cells = np.unique(at((path[:, None] + ball[None]).reshape(-1, 3)), axis=0)
            cells = cells[~np.isin(kind(vol[tuple(cells.T)]), keepers)]
            vol[tuple(cells.T)] = named(n, c)

    build_missing(vol, kind, named, bone, order, skin_v, skin_f, low, shape, at, names)
    say("built the muscles the atlas lacks")

    # Lungs: free space inside the ribs, above the diaphragm, near a bronchus.
    ribs = np.concatenate([v for n, v in bone.items() if re.search(r" rib$|sternum|manubri", n)] + [v / 1000 for e, n, v, f in order["tendon"] if "costal cartilage" in n]) * 1000
    dia = next(named(n, "muscle") for n in names if n == "diaphragm")
    zmin, zmax = at([0, 0, ribs[:, 2].min()])[2], at([0, 0, ribs[:, 2].max()])[2]
    roof = np.zeros(shape[:2], int)
    d = vol[:, :, zmin - 40 : zmax] == dia
    roof = np.where(d.any(2), d.shape[2] - 1 - np.argmax(d[:, :, ::-1], 2) + zmin - 40, 0)
    # Past the dome's rim, the edge of the diaphragm meets the ribs.
    rim = int(np.percentile(roof[roof > 0], 25))
    del d
    trees = {}
    for s in ("left", "right"):
        v = np.concatenate([v for e, n, v, f in order[f"{s} lung"]] + [v for c in ("artery", "vein") for e, n, v, f in order[c] if "pulmon" in n and s in n])[::6]
        t = KDTree(len(v))
        for i, q in enumerate(v):
            t.insert(Vector(q), i)
        t.balance()
        trees[s] = t
    gx, gy = np.meshgrid(low[0] + (np.arange(shape[0]) + 0.5) * STEP, low[1] + (np.arange(shape[1]) + 0.5) * STEP, indexing="ij")
    cage = kind(vol[:, :, zmin:zmax])
    yc = (ribs[:, 1].min() + ribs[:, 1].max()) / 2
    count = {}
    for z in range(rim, zmax - 4):
        q = ribs[np.abs(ribs[:, 2] - (low[2] + (z + 0.5) * STEP)) < 14] - [0, yc, 0]
        if len(q) < 30:
            continue
        a = ((np.arctan2(q[:, 1], q[:, 0]) + np.pi) / (2 * np.pi) * 48).astype(int) % 48
        r = np.hypot(q[:, 0], q[:, 1])
        inner = np.array([np.percentile(r[a == i], 5) if (a == i).any() else np.nan for i in range(48)])
        bad = np.isnan(inner)
        if bad.mean() > 0.6:
            continue
        inner[bad] = np.interp(np.flatnonzero(bad), np.flatnonzero(~bad), inner[~bad], period=48)
        ang = (np.arctan2(gy - yc, gx) + np.pi) / (2 * np.pi) * 48 - 0.5
        i0 = np.floor(ang).astype(int)
        lim = inner[i0 % 48] * (1 - (ang - i0)) + inner[(i0 + 1) % 48] * (ang - i0)
        free = (np.hypot(gx, gy - yc) < lim - 2.5) & (vol[:, :, z] == 0) & (z > roof + 1)
        cells = np.argwhere(free)
        if not len(cells):
            continue
        # Judge on every fourth cell, and give its neighbours the same answer.
        key, back = np.unique(cells // 4, axis=0, return_inverse=True)
        zz = low[2] + (z + 0.5) * STEP
        near = np.array([[trees[s].find(Vector((low[0] + (k[0] * 4 + 2) * STEP, low[1] + (k[1] * 4 + 2) * STEP, zz)))[2] for s in ("left", "right")] for k in key])
        pick = np.where(near.min(1) > 38, -1, near.argmin(1))[back.ravel()]
        for j, s in enumerate(("left", "right")):
            c = cells[pick == j]
            vol[c[:, 0], c[:, 1], z] = named(f"{s} lung", f"{s} lung")
            count[s] = count.get(s, 0) + len(c) * STEP**3 / 1e6
    print("LUNGS litres", {k: round(v, 2) for k, v in count.items()})

    return store, vol, names, table, bone, dict(order), low, shape, sacrum, side, ribs, skin_v, skin_f


def main(root, fit_path, skin_path, sex, out):
    fit = np.load(fit_path)
    keep = os.environ.get("ATLAS_CACHE")
    if keep and os.path.exists(keep):
        made = pickle.load(open(keep, "rb"))
    else:
        made = prepare(root)
        if keep:
            pickle.dump(made, open(keep, "wb"), protocol=5)
    store, vol, names, table, bone, order, low, shape, sacrum, side, ribs, skin_v, skin_f = made
    order = defaultdict(list, order)
    kind = lambda a: np.array(table, np.uint8)[a]
    at = lambda q: np.clip(np.floor((np.asarray(q) - low) / STEP).astype(int), 0, shape - 1)
    if sex == "female":
        vol[np.isin(vol, [i for i, n in enumerate(names) if re.search(r"seminal vesicle|deferent duct|prostate", n)])] = 0
    say("the atlas is ready")

    # Measure both figures.
    tree = BVHTree.FromPolygons([Vector(p) for p in skin_v / 1000], skin_f.tolist())
    nth = dict(zip((2, 3, 4, 5), ("second", "third", "fourth", "fifth")))
    toes = {}
    for i in range(1, 6):
        toe = "big toe" if i == 1 else "little toe" if i == 5 else f"{nth[i]} toe"
        chain = [bone[n] for n in (f"proximal phalanx of right {toe}", f"middle phalanx of right {toe}", f"distal phalanx of right {toe}") if n in bone]
        e, at0 = [], bone[f"right {'first' if i == 1 else nth[i]} metatarsal bone"].mean(0)
        for v in chain:
            e.append(arm.ends(v, at0, v.mean(0)))
            at0 = e[-1][1]
        toes[i] = np.array([e[0][0], (e[0][1] + (e[1][0] if len(e) > 1 else e[0][1])) / 2, e[-1][1]])
    skull = np.concatenate([v for n, v in bone.items() if re.search(r"basicranium|frontal bone|parietal|occipital bone|temporal bone|zygomatic", n)])
    eye = np.concatenate([v for e, n, v, f in order["right eye"] if n == "right lens"]) / 1000 + [0, 0.009, 0]
    spine = {number(n): v.mean(0) for n, v in bone.items() if number(n)}
    coccyx = sacrum[sacrum[:, 2] < sacrum[:, 2].min() + 25] / 1000
    a = finish(Figure(tree, skin_v / 1000, bone["right femur"], bone["right tibia"], bone["right fibula"], bone["right talus"], toes, np.concatenate([bone["right hip bone"], bone["left hip bone"]]),
                      sacrum / 1000, coccyx, skull, ribs / 1000, spine, (eye.min(0) + eye.max(0)) / 2, 1))
    ours_tree, ours_arm = arm.body_limb(fit)
    theirs_arm = arm.atlas_limb(store, bone)
    of = {}
    for k in fit["names"]:
        m = re.match(r"spine_(cervical|thoracic|lumbar)_[ctl]?(\d+)$", str(k))
        if m:
            of[f"{m[1][0]}{m[2]}"] = fit[f"v:{k}"].mean(0)
    # Vertebrae are named by hand in that skeleton, so trust only the order.
    z = {n: p[2] for n, p in of.items()}
    print("SPINE ours", {n: round(v, 3) for n, v in sorted(z.items(), key=lambda x: -x[1])})
    eye = np.array([-0.033, -0.122, 1.574]) if sex == "male" else np.array([-0.033, -0.120, 1.534])
    ftoes = {i: (lambda j: np.array([j[0], j[1], j[-1]]))(fit[f"j:proximal.{i}.R"]) for i in range(1, 6)}
    b = finish(Figure(ours_tree, fit["skin"], fit["v:leg_femur.R"], fit["v:leg_tibula.R"], fit["v:leg_fibula.R"], fit["v:foot_talus.R"], ftoes, fit["v:hip"], fit["v:sacral"], fit["v:coccygeal"],
                      fit["v:skull"], fit["v:ripcage"], of, eye, 1))
    a.pit, b.pit = theirs_arm.arm[0][2] - 0.075, ours_arm.arm[0][2] - 0.075
    for f, n in ((a, "atlas"), (b, "ours")):
        print("FIGURE", n, "hip", f.hip.round(3), "knee", f.knee.round(3), "ankle", f.ankle.round(3), "eye", f.eyes.round(3), "levels", {k: round(v, 3) for k, v in f.level.items() if k in LEVELS})

    # That skeleton lies too deep in the back. Bring the spine as near to the
    # skin as the atlas has it, and let the ribs open to match.
    rear = lambda f, z: (lambda h: h[1] - f.spine_at(z)[1])(f.out(f.spine_at(z), (0, 1, 0), 0.2))
    shift = {}
    for n in b.spine:
        if n[0] in "tl":
            shift[n] = float(np.clip(rear(b, b.level[n]) - rear(a, a.level[n]), 0, 0.022))
    print("SPINE moved back mm", {n: round(v * 1000, 1) for n, v in shift.items()})
    zs = np.array(sorted((b.level[n], v) for n, v in shift.items()))
    move = np.interp(b.cage[:, 2], zs[:, 0], zs[:, 1])
    front, back = b.cage[:, 1].min(), b.cage[:, 1].max()
    b.cage = b.cage + np.c_[np.zeros(len(move)), move * np.clip((b.cage[:, 1] - front) / (back - front), 0, 1), np.zeros(len(move))]
    b.spine = {n: v + [0, shift.get(n, 0), 0] for n, v in b.spine.items()}
    pa, pb = landmarks(a), landmarks(b)
    pairs = {k: (pb[k], pa[k]) for k in set(pa) & set(pb)}
    # The arm keeps the match of its own that the prototype proved.
    aa, ab = theirs_arm.controls(), ours_arm.controls()
    firm = lambda q: np.isin(kind(vol[tuple(at(np.asarray(q) * 1000).T)]), [T["muscle"], T["tendon"], T["bone"]])
    cover = arm.COVER[sex]
    groups = defaultdict(list)
    for k in set(aa) & set(ab):
        pairs[f"arm {k}"] = (ab[k], aa[k])
        groups[k.rsplit(" ", 1)[0]].append(k)
    for g, ks in groups.items():
        if g.startswith(("upper", "fore", "elbow", "cap")):
            mid = np.mean([aa[k] for k in ks], 0) if g != "cap" else aa["cap out"] + [0.03, 0, 0]
            for k in ks:
                w = unit(mid - aa[k])
                hit = np.flatnonzero(firm(aa[k] + np.arange(0, 0.045, 0.0005)[:, None] * w))
                gap = hit[0] * 0.5 if len(hit) else 12
                pairs[f"arm {k}"] = (ab[k], aa[k] + w * max(0, min(gap, 20) - cover) / 1000)
    # Trunk, legs and head: muscle keeps its thickness and fat the rest.
    # Fat and skin over the muscle, mm, and how much muscle may grow to it.
    fat = dict(thigh=(8, 14), knee=(5, 8), shin=(5, 8), trunk=(11, 15), head=(4, 4.5))
    most = dict(thigh=1.45, knee=1.15, shin=1.3, trunk=1.1 if sex == "female" else 1.2, head=1.0)
    thick = defaultdict(list)
    for rays, least in ((leg_rings, cover), (trunk_rings, cover), (head_rays, 1.5)):
        ra, rb = rays(a), rays(b)
        for k in set(ra) & set(rb):
            (oa, wa), (ob, wb) = ra[k], rb[k]
            if k.startswith("head"):  # Past the mouth and the sockets.
                ha, hb = (f.tree.ray_cast(Vector(o + w * 0.3), Vector(-w), 0.3)[0] for f, o, w in ((a, oa, wa), (b, ob, wb)))
            else:
                ha, hb = a.out(oa, wa, 0.3), b.out(ob, wb, 0.3)
            if ha is None or hb is None:
                continue
            ha, hb = np.array(ha), np.array(hb)
            la, lb = np.linalg.norm(ha - oa), np.linalg.norm(hb - ob)
            steps = np.arange(la, 0.01, -0.0006)
            hit = np.flatnonzero(firm(oa + steps[:, None] * wa))
            m = steps[hit[0]] if len(hit) else la - 0.004
            m = max(m, la - 0.03) if not k.startswith("trunk") else max(m, la - 0.05)
            g = k.split()[0]
            grow = 1.0
            if g == "trunk":
                sa, sb = support(a.cage, oa, wa, oa[2]), support(b.cage, ob, wb, ob[2])
                grow = np.clip(sb / sa, 0.8, 1.1) if sa and sb and k.split()[1][0] == "t" else 0.97
            elif g == "head":
                grow = lb / la
            room = 1.35 if g == "trunk" and wb[1] > 0.4 else most[g]
            ours_m = min(m * grow * room, lb - fat[g][sex == "female"] / 1000) if g != "head" else min(m * grow, lb - least / 1000)
            thick[g].append((lb - ours_m) * 1000)
            if g != "head" and lb - ours_m > 0.006:
                pairs[f"{k} flesh"] = (ob + wb * ours_m, oa + wa * m)
            pairs[k] = (hb, oa + wa * (m + (lb - ours_m) / max(grow, 0.5)))
    print("FAT mm, median", {k: round(float(np.median(v)), 1) for k, v in thick.items()})
    src, dst = [], []
    for k, (p, q) in sorted(pairs.items()):
        for flip in (1, -1):
            if flip < 0 and abs(p[0]) < 0.002:
                continue
            p1 = p * [flip, 1, 1]
            if src and np.min(np.linalg.norm(np.array(src) - p1, axis=1)) < 0.004:
                continue
            src.append(p1), dst.append(q * [flip, 1, 1])
    src, dst = np.array(src), np.array(dst)
    warp = arm.Warp(src, dst, 2e-3)
    miss = np.linalg.norm(warp(src) - dst, axis=1) * 1000
    # A point that its neighbours contradict was a ray that hit something else.
    # Leave each out in turn, exactly, and drop the worst of a neighbourhood.
    gone = 0
    for _ in range(12):
        n = len(src)
        k = np.linalg.norm(src[:, None] - src[None], axis=2)
        q = np.c_[np.ones(n), src]
        inv = np.linalg.inv(np.block([[k + 2e-3 * np.eye(n), q], [q.T, np.zeros((4, 4))]]))
        lone = np.linalg.norm(inv[:n, :n] @ dst / np.diag(inv)[:n, None], axis=1) * 1000
        near_worst = np.where(k < 0.06, lone[None], 0).max(1)
        bad = (lone > 22) & (lone >= near_worst - 0.5)
        if not bad.any():
            break
        gone += int(bad.sum())
        src, dst = src[~bad], dst[~bad]
    print("OUTLIERS dropped", gone, "worst left mm", round(float(lone.max()), 1))
    # Our chests are shallower than the atlas's. The heart and the roots of its
    # vessels keep their shape and size there, and the lungs give way.
    heart = np.concatenate([v for _, _, v, _ in order["heart"]]) / 1000
    middle = (heart.min(0) + heart.max(0)) / 2
    ours_middle = arm.Warp(dst, src, 2e-3)(middle[None])[0]
    size = 0.88 if sex == "female" else 0.95
    ball = np.array([w for w in np.stack(np.meshgrid(*[[-1, 0, 1]] * 3), -1).reshape(-1, 3)], float)
    ball /= np.maximum(np.linalg.norm(ball, axis=1), 1)[:, None]
    ball = np.r_[ball * 0.042, [[0, 0, 0.065], [0.02, 0.01, 0.06], [-0.02, 0.01, 0.06]]]
    far = np.linalg.norm(src - ours_middle, axis=1) > 0.05
    print("HEART middle, atlas and ours", middle.round(3), ours_middle.round(3), "controls replaced", int((~far).sum()))
    src, dst = np.r_[src[far], ours_middle + ball * size], np.r_[dst[far], middle + ball]
    warp = arm.Warp(src, dst, 2e-3)
    miss = np.linalg.norm(warp(src) - dst, axis=1) * 1000
    say("controls", len(src), "missed by mm, median", round(float(np.median(miss)), 2), "worst", round(float(miss.max()), 1))

    # Our grid, in the game's axes and scale.
    raw = open(skin_path, "rb").read()
    bones = struct.unpack_from("<I", raw, 8)[0]
    o = 12 + bones * 24
    levels, n = struct.unpack_from("<II", raw, o)
    pt = np.frombuffer(raw, np.dtype([("p", "<f4", 3), ("n", "<u4"), ("c", "<u4"), ("b", "u1", 4), ("w", "u1", 4)]), n, o + 8)
    # Bones of the skin, as in Game/skin.rs, to sections.
    part = np.array([P[x] for x in ("hips", "belly", "chest", "neck", "head")] + [
        [P["chest"], P[f"{s}_arm"], P[f"{s}_fore"], P[f"{s}_fore"]][i] if i < 4 else P[f"{s}_hand"] if i < 20 else P[f"{s}_{('thigh', 'calf', 'foot')[i - 20]}"]
        for s in "lr" for i in range(23)])
    of_skin = part[pt["b"][:, 0]]
    body = (pt["c"] >> 24) < 200
    v = pt["p"][body].astype(float)
    scale = 1.58 / eye[2]
    model = fit["skin"] * [-1, 1, 1]
    ours = np.stack([model[:, 0], model[:, 2], model[:, 1]], 1) * scale
    print("SKIN agrees with the fit to mm", round(float(np.abs(ours.min(0) - v.min(0)).max() * 1000), 2), round(float(np.abs(ours.max(0) - v.max(0)).max() * 1000), 2))
    faces = np.array([t for f in fit["skin_faces"].tolist() for t in ([f[0], f[1], f[2]], [f[0], f[2], f[3]]) if t[2] >= 0])
    lo = np.floor(v.min(0) / CELL).astype(int) - 2
    dims = np.ceil(v.max(0) / CELL).astype(int) + 2 - lo
    arm.STEP = 2.0
    box = arm.solid(ours * 1000, faces, lo * 2.0, dims)
    arm.STEP = STEP
    inside = np.zeros(dims, bool)
    inside[tuple(slice(x, y) for x, y in zip(box[0], box[1]))] = box[2]
    # The mouth and sockets of the model are pockets of its skin.
    neck = int(1.40 / CELL) - lo[1]
    whole_head = filled(ours * 1000, faces, lo * 2.0, dims, 2.0)[:, neck:]
    pocket = whole_head & ~inside[:, neck:]
    for ax in range(3):  # Its walls are coarse. Stay clear of the outside.
        pocket &= np.roll(pocket, 1, ax) & np.roll(pocket, -1, ax)
    grown = pocket
    for _ in range(3):
        g = grown.copy()
        for ax in range(3):
            g |= np.roll(grown, 1, ax) | np.roll(grown, -1, ax)
        grown = g & whole_head
    print("POCKETS filled ml", round(float((grown & ~inside[:, neck:]).sum() * 0.008), 1))
    inside[:, neck:] |= grown
    # Eyeballs are models of their own.
    for x in (1, -1):
        c = np.array([x * 0.033, 1.58, eye[1] * scale]) / CELL - lo
        g = np.stack(np.meshgrid(*[np.arange(int(q) - 8, int(q) + 9) for q in c], indexing="ij"), -1).reshape(-1, 3)
        g = g[np.linalg.norm(g + 0.5 - c, axis=1) * CELL < 0.0124 * scale]
        inside[tuple(g.T)] = True
    cells = np.argwhere(inside)
    p = (lo + cells + 0.5) * CELL
    q = np.stack([-p[:, 0], p[:, 2], p[:, 1]], 1) / scale
    say("cells", len(cells), "grid", dims.tolist())
    to = np.empty_like(q)
    # The warp is smooth. Work it out every 6 mm and blend between.
    wide = 0.006
    base = np.floor(q.min(0) / wide).astype(int) - 1
    f = q / wide - base
    i0 = np.floor(f).astype(int)
    f -= i0
    size = i0.max(0) + 2
    used = np.zeros(size, bool)
    corners = np.stack(np.meshgrid([0, 1], [0, 1], [0, 1], indexing="ij"), -1).reshape(-1, 3)
    for k in corners:
        used[tuple((i0 + k).T)] = True
    nodes = np.argwhere(used)
    index = np.zeros(size, np.int64)
    index[used] = np.arange(len(nodes))
    value = warp((nodes + base) * wide)
    to[:] = 0
    for k in corners:
        to += np.prod(np.where(k, f, 1 - f), 1)[:, None] * value[index[tuple((i0 + k).T)]]
    test = np.linspace(0, len(q) - 1, 20000).astype(int)
    off = np.linalg.norm(warp(q[test]) - to[test], axis=1) * 1000
    print("BLEND off by mm, 99% and worst", np.percentile(off, 99).round(2), off.max().round(2))
    c = np.floor((to * 1000 - low) / STEP).astype(int)
    ok = ((c >= 0) & (c < shape)).all(1)
    who = np.zeros(len(p), np.uint16)
    who[ok] = vol[tuple(c[ok].T)]
    who[who == 0] = 2
    grid = np.zeros(dims, np.uint16)
    grid[inside] = who
    say("warped")
    if sex == "female":
        def extra(name):
            names.append(name), table.append(T["womb"])
            return len(names) - 1
        arm.STEP = 2.0
        # Room for the new names in the table that says what is what.
        womb(os.environ["HRA_FEMALE"], b, scale, lo, dims, grid, np.array(table + [T["womb"]] * 8, np.uint8), extra)
        arm.STEP = STEP
        who = grid[inside]
    # One cell of skin all round, and fat between it and muscle.
    edge = np.zeros(dims, bool)
    for ax in range(3):
        for s in (1, -1):
            edge |= ~np.roll(inside, s, ax)
    edge &= inside
    grid[edge] = 1
    beside = np.zeros(dims, bool)
    for ax in range(3):
        for s in (1, -1):
            beside |= np.roll(edge, s, ax)
    tk = np.array(table, np.uint8)
    # Only the head's muscles of expression reach the skin.
    beside &= np.isin(tk[grid], [T["muscle"], T["artery"], T["vein"], T["liver"], T["bowel"], T["left lung"], T["right lung"], T["heart"]])
    grid[beside] = 2

    # Which section each cell moves with: that of the nearest skin on the
    # limbs, the height on the trunk. Bones and organs stay whole.
    tree = KDTree(len(v))
    for i, x in enumerate(v):
        tree.insert(Vector(x), i)
    tree.balance()
    coarse, back = np.unique(cells // 3, axis=0, return_inverse=True)
    near = np.array([tree.find(Vector((lo + (k + 0.5) * 3) * CELL))[1] for k in coarse])
    own = of_skin[body][near][back.ravel()]
    y = p[:, 1]
    # Midway between the section origins of Human::place, below eyes at 1.58.
    trunk = np.select([y > 1.58 - 0.095, y > 1.58 - 0.165, y > 1.58 - 0.405, y > 1.58 - 0.60], [P["head"], P["neck"], P["chest"], P["belly"]], P["hips"])
    central = own <= P["hips"]
    # Head and neck part along the jaw, as the skin does.
    own = np.where(central & ~np.isin(own, (P["head"], P["neck"])), np.maximum(trunk, P["chest"]), own)
    who = grid[inside]
    t = tk[who]
    whole = {}
    for i, n in enumerate(names):
        k = TISSUES[table[i]]
        if k in ("brain", "left eye", "right eye"):
            whole[i] = P["head"]
        elif k in ("heart", "left lung", "right lung"):
            whole[i] = P["chest"]
        elif k in ("liver", "stomach", "spleen", "left kidney", "right kidney", "bowel") and n != "esophagus":
            whole[i] = P["belly"]
        elif k in ("bladder", "womb"):
            whole[i] = P["hips"]
        elif k == "bone" and not re.search("hyoid|intervertebral", n):
            s = "l" if "left" in n else "r"
            whole[i] = (P[f"{s}_arm"] if "humerus" in n else P[f"{s}_fore"] if re.search(r"radius$|ulna$", n) else P[f"{s}_thigh"] if "femur" in n else P[f"{s}_calf"] if "patella" in n
                        else P[f"{s}_calf"] if re.search(r"tibia|fibula", n) else P[f"{s}_foot"] if re.search(r"foot|toe|tars|talus|calcaneus|cuboid|cuneiform|navicular", n)
                        else P[f"{s}_hand"] if re.search(r"finger|thumb|metacarp|capitate|hamate|lunate|pisiform|scaphoid|trapez|triquetral", n)
                        else P["chest"] if re.search(r" rib$|stern|manubri|xiphoid|clavicle|scapula|thoracic", n) else P["neck"] if re.search(r"cervical|^atlas$|^axis$", n)
                        else P["belly"] if "lumbar" in n else P["hips"] if re.search(r"pelvis|sacr|coccy|hip|ilium|ischi|pubis", n) else P["head"])
    fixed = np.array([whole.get(i, 255) for i in range(len(names))])[who]
    # A thigh ends at its joint. What lies above belongs to the pelvis, and a
    # wound's address reaches 25 cm from the middle of its section.
    joint = b.hip[2] * scale + 0.03
    thigh = np.isin(own, (P["l_thigh"], P["r_thigh"]))
    own = np.where(thigh & ((y > joint) | (p[:, 0] * np.where(own == P["l_thigh"], -1, 1) < -0.004)), P["hips"], own)
    own = np.where(fixed < 255, fixed, own).astype(np.uint16)
    for n, drop in (("chest", 0.288), ("belly", 0.509), ("hips", 0.688)):
        own = np.where((own == P[n]) & (np.abs(y - (1.58 - drop)) > 0.245), np.maximum(trunk, P["chest"]), own).astype(np.uint16)
    print("LOOSE bones given to the head", sorted({n for i, n in enumerate(names) if whole.get(i) == P["head"] and table[i] == T["bone"]}))
    origin = {}
    for i, n in enumerate(SECTIONS):
        m = own == i
        origin[n] = (p[m].min(0).round(3).tolist(), p[m].max(0).round(3).tolist(), int(m.sum()))
    print("SECTIONS", origin)

    np.savez_compressed(out + ".npz", atlas_x=kind(vol[:, :, ::2])[::2, ::2], ours=tk[grid], lo=lo, low=low, own=own, cells=cells.astype(np.int16))
    for lv in ("t2", "t6", "t10"):
        o1, o2 = a.spine_at(a.level[lv]) + [0, -0.055, 0], b.spine_at(b.level[lv]) + [0, -0.055, 0]
        print("CAGE", lv, [(d, *(round(float(support(f.cage, o, np.array(w, float), o[2]) or 0), 3) for f, o in ((a, o1), (b, o2)))) for d, w in (("front", (0, -1, 0)), ("side", (-1, 0, 0)), ("back", (0, 1, 0)))], "spine y", round(float(o1[1]), 3), round(float(o2[1]), 3))
    # Only structures that survived are written.
    used = np.unique(who)
    new = np.zeros(len(names), np.uint16)
    new[used] = np.arange(1, len(used) + 1)
    assert len(used) < 2047, len(used)
    full = np.zeros(dims, np.uint16)
    full[inside] = new[who] | own << 11
    flat = full.ravel()
    e = np.flatnonzero(np.r_[True, flat[1:] != flat[:-1]])
    run, value = np.diff(np.r_[e, len(flat)]), flat[e]
    n = -(-run // 65535)
    value = np.repeat(value, n)
    length = np.full(len(value), 65535)
    length[np.cumsum(n) - 1] = run - (n - 1) * 65535
    f = bytearray(b"HTIS" + struct.pack("<II", 1, len(used)))
    for i in used:
        s = names[i].encode()
        f += bytes([table[i], len(s)]) + s
    f += np.asarray(lo, "<i4").tobytes() + np.asarray(dims, "<u4").tobytes() + struct.pack("<I", len(value))
    f += length.astype("<u2").tobytes() + value.astype("<u2").tobytes()
    open(out, "wb").write(f)
    say("wrote", out, len(f) >> 10, "KB", len(value), "runs", len(used), "structures")
    ml = CELL**3 * 1e6
    for i, k in enumerate(TISSUES):
        print("VOLUME", k, round(float((t == i).sum() * ml)), "ml")
    before = np.bincount(vol.ravel(), minlength=len(names)) * STEP**3 / 1000
    after = np.bincount(who, minlength=len(names)) * ml
    gone = [names[i] for i in range(3, len(names)) if after[i] == 0]
    print("GONE", len(gone), [n for n in gone if "right" not in n][:80])
    big = [(round(after[i] / before[i], 2), names[i]) for i in range(3, len(names)) if before[i] > 4]
    big.sort()
    print("SHRUNK", big[:25])
    print("GROWN", big[-25:])


main(*sys.argv[sys.argv.index("--") + 1 :][:5])
