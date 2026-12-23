"""Turn the BodyParts3D right arm into 2 mm tissue inside one of our bodies.

The atlas man stands with his palms forward; ours face inward. Matched joints,
limb frames and points on both skins drive one smooth warp, run backwards from
each of our voxels to the atlas. So tissue cannot overlap or leave the skin.

blender -b --python Art/Body/atlas.py -- <atlas dir> <fit.npz> <out.npz>
"""
import os
import re
import sys
from collections import defaultdict

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

SKIN = "FJ2810"
STEP = 1.0  # Atlas voxel, mm.
CELL = 0.002  # Our voxel, m.
# Every class is painted over the ones before it.
CLASSES = ["none", "skin", "fat", "muscle", "tendon", "membrane", "vein", "artery", "nerve", "bone"]
C = {n: i for i, n in enumerate(CLASSES)}
LONG = re.compile(r"flexor (carpi|digitorum|pollicis longus)|extensor|palmaris longus|abductor pollicis longus|brachioradialis|biceps|triceps|pronator teres")
BONES = re.compile(r"humerus|radius$|ulna$|scapula$|clavicle|metacarpal bone|phalanx|capitate|hamate|lunate|pisiform|scaphoid|trapezium|trapezoid|triquetral")


def edited():
    """Edited parts by element: the file, or None for a removed part, and the
    name, or None if it kept its own."""
    folder, found = os.path.join(os.path.dirname(os.path.abspath(__file__)), "Edits"), {}
    for f in sorted(os.listdir(folder)) if os.path.isdir(folder) else ():
        if f.endswith(".obj"):
            path = os.path.join(folder, f)
            head = open(path, encoding="utf-8").readline().strip()
            found[f[:-4]] = (None if head == "# removed" else path, head[7:] if head.startswith("# name ") else None)
    return found


class Atlas:
    def __init__(self, root):
        self.paths, names = {}, defaultdict(set)
        for kind in ("isa", "partof"):
            d = f"{root}/x/{kind}_BP3D_4.0_obj_99"
            for f in os.listdir(d):
                if f.endswith(".obj"):
                    self.paths.setdefault(f[:-4], f"{d}/{f}")
            for line in open(f"{root}/{kind}_element_parts.txt", encoding="utf-8", errors="replace").read().splitlines()[1:]:
                c = line.split("\t")
                if len(c) >= 3:
                    names[c[2]].add(c[1])
        used = defaultdict(int)
        for v in names.values():
            for n in v:
                used[n] += 1
        # The most specific name is the one shared by the fewest elements.
        self.name = {e: min(sorted(names[e]), key=lambda n: (used[n], -len(n))) for e in self.paths if names[e]}
        # Parts edited by hand stand in for the originals. See edits.py.
        self.renamed = {}
        for e, (path, name) in edited().items():
            if path is None:
                self.paths.pop(e, None), self.name.pop(e, None)
            else:
                self.paths[e] = path
                if name:
                    self.name[e] = self.renamed[e] = name

    def mesh(self, e):
        ids, remap, faces = {}, [], []
        for line in open(self.paths[e]):
            if line.startswith("v "):
                remap.append(ids.setdefault(tuple(round(float(x), 3) for x in line.split()[1:4]), len(ids)))
            elif line.startswith("f "):
                faces.append([remap[int(x.split("/")[0]) - 1] for x in line.split()[1:4]])
        f = np.array(faces)
        return np.array(list(ids)), f[(f[:, 0] != f[:, 1]) & (f[:, 1] != f[:, 2]) & (f[:, 0] != f[:, 2])]

    def bounds(self, e):
        for line in open(self.paths[e]):
            if line.startswith("# Bounds"):
                return np.array([float(x) for x in re.findall(r"-?\d+\.\d+", line)]).reshape(2, 3)


def solid(v, f, low, shape):
    """Fill a closed mesh by the parity of its crossings along z."""
    a = (v - low) / STEP + [0.0137, 0.0071, 0]
    lo = np.maximum(np.floor(a.min(0)).astype(int) - 1, 0)
    hi = np.minimum(np.ceil(a.max(0)).astype(int) + 2, shape)
    if (hi <= lo).any():
        return None
    size = hi - lo
    t = a[f] - lo
    flips = np.zeros((size[0], size[1], size[2] + 1), np.uint8)
    base = np.ceil(t[:, :, :2].min(1) - 0.5).astype(int)
    span = (np.floor(t[:, :, :2].max(1) - 0.5).astype(int) - base + 1).max(1)
    for k in np.unique(span[span > 0]):
        q = t[span == k]
        g = np.stack(np.meshgrid(np.arange(k), np.arange(k), indexing="ij"), -1).reshape(-1, 2)
        cell = base[span == k][:, None] + g[None]
        p = cell + 0.5
        d1, d2, d = q[:, 1] - q[:, 0], q[:, 2] - q[:, 0], p - q[:, None, 0, :2]
        det = d1[:, 0] * d2[:, 1] - d1[:, 1] * d2[:, 0]
        ok = np.abs(det) > 1e-12
        det = np.where(ok, det, 1)[:, None]
        u = (d[..., 0] * d2[:, None, 1] - d[..., 1] * d2[:, None, 0]) / det
        w = (d1[:, None, 0] * d[..., 1] - d1[:, None, 1] * d[..., 0]) / det
        hit = ok[:, None] & (u >= 0) & (w >= 0) & (u + w < 1)
        hit &= ((cell >= 0) & (cell < size[:2])).all(-1)
        z = q[:, None, 0, 2] + u * d1[:, None, 2] + w * d2[:, None, 2]
        c = cell[hit]
        np.add.at(flips, (c[:, 0], c[:, 1], np.clip(np.ceil(z[hit] - 0.5), 0, size[2]).astype(int)), 1)
    return lo, hi, np.cumsum(flips, 2)[:, :, :-1] % 2 == 1


def unit(v):
    return v / np.linalg.norm(v)


def across(v, axis):
    return unit(v - axis * (v @ axis))


# Skin and fat over the muscle of a lean arm, mm. Skinfolds count both layers.
COVER = {"male": 4.5, "female": 7.0}


class Limb:
    """Skin, joints and frames of one right arm, in metres."""

    def __init__(self, tree, arm, digits, side, hinge, extra):
        self.tree, self.arm, self.digits, self.extra = tree, arm, digits, extra
        self.side, self.hinge = side, hinge  # Index side of the hand; outer side of the elbow.

    def out(self, o, way, limit):
        hit = self.tree.ray_cast(Vector(o), Vector(way), limit)[0]
        return None if hit is None else np.array(hit)

    def middle(self, o, axis, limit, count=24):
        """Centre of the skin's outline around o. Both limbs measure it the
        same way, so bone keeps its true distance from the skin."""
        for _ in range(4):
            e1 = across(np.array([0.3, 0.5, 0.8]), axis)
            e2 = np.cross(axis, e1)
            hits = [self.out(o, e1 * np.cos(a) + e2 * np.sin(a), limit) for a in np.linspace(0, 2 * np.pi, count, False)]
            if any(h is None for h in hits):
                return o
            h = np.array(hits)
            o = (h.min(0) + h.max(0)) / 2
        return o

    def controls(self):
        """Named points. Two limbs are matched on the names both have."""
        p = {f"extra {k}": v for k, v in self.extra.items()}
        shoulder, elbow, wrist = self.arm
        fold = unit(unit(elbow - shoulder) + unit(wrist - elbow))
        elbow, wrist = self.middle(elbow, fold, 0.08), self.middle(wrist, unit(wrist - elbow), 0.05)
        upper, fore = unit(elbow - shoulder), unit(wrist - elbow)
        palm = np.mean([self.digits[d][0] for d in ("index", "middle", "ring", "little")], 0)
        hand = unit(palm - wrist)

        def ring(name, o, axis, ref, limit, count=12, keep=lambda way: True):
            e1 = across(ref, axis)
            e2 = np.cross(axis, e1)
            if name.startswith(("fore", "upper")) and keep(np.array([1, 0, 0])):
                o = self.middle(o, axis, limit)
            for i in range(count):
                a = 2 * np.pi * i / count
                way = e1 * np.cos(a) + e2 * np.sin(a)
                if keep(way):
                    h = self.out(o, way, limit)
                    if h is not None:
                        p[f"{name} {i}"] = h

        outward = np.array([-1, 0, 0])
        for t in (0.12, 0.24, 0.36, 0.5, 0.64, 0.78, 0.9):
            keep = (lambda way: way @ outward > 0.1) if t < 0.4 else (lambda way: True)
            if t < 0.4:
                # The armpit has no outline of its own, so hold the bone.
                o, e1 = shoulder + (elbow - shoulder) * t, across(self.hinge, upper)
                for i, w in enumerate((e1, np.cross(upper, e1), -e1, -np.cross(upper, e1))):
                    p[f"shaft {t} {i}"] = o + w * 0.012
            ring(f"upper {t}", shoulder + (elbow - shoulder) * t, upper, self.hinge, 0.085, keep=keep)
        bend = unit(upper + fore)
        ring("elbow", elbow, bend, self.hinge, 0.07)
        # The forearm frame turns steadily from the elbow hinge to the hand.
        r0 = across(self.hinge, fore)
        r1 = across(self.side, fore)
        turn = np.arctan2(np.cross(r0, r1) @ fore, r0 @ r1)
        self.turn = np.degrees(turn)
        for t in (0.1, 0.22, 0.35, 0.5, 0.65, 0.8, 0.93):
            a = turn * t
            ring(f"fore {t}", elbow + (wrist - elbow) * t, fore, r0 * np.cos(a) + np.cross(fore, r0) * np.sin(a), 0.065)
        for t in (0.35, 0.7):
            thumb = across(self.digits["thumb"][1] - wrist, hand)
            ring(f"palm {t}", wrist + (palm - wrist) * t, hand, self.side, 0.06, keep=lambda way: way @ thumb < 0.6)
        for d, joints in self.digits.items():
            for i in range(len(joints) - 1):
                a, b = joints[i], joints[i + 1]
                axis = unit(b - a)
                last = i == len(joints) - 2
                for t in (0.55,) if last else (0.6, 1.0):
                    if d == "thumb" and i == 0 and t < 1:
                        continue
                    ring(f"{d} {i} {t}", a + (b - a) * t, axis, self.side if d != "thumb" else np.cross(self.side, hand), 0.02, 8)
                if last:
                    p[f"{d} end"] = b
                    h = self.out(b - axis * 0.004, axis, 0.02)
                    if h is not None:
                        p[f"{d} tip"] = h
        for name, way in dict(up=(0, 0, 1), out=(-1, 0, 0), front=(0, -1, 0), back=(0, 1, 0), a=(-1, 0, 1), b=(-1, -1, 0),
                              c=(-1, 1, 0), d=(0, -1, 1), e=(0, 1, 1)).items():
            h = self.out(shoulder, unit(np.array(way, float)), 0.11)
            if h is not None:
                p[f"cap {name}"] = h
        return p


def ends(v, a, b):
    """Centres of the near and far ends of a bone lying from a to b."""
    s = (v - a) @ unit(b - a)
    lo, hi = s.min(), s.max()
    return v[s < lo + 0.12 * (hi - lo)].mean(0), v[s > hi - 0.12 * (hi - lo)].mean(0)


def landmarks(scapula, clavicle):
    return dict(acromion=scapula[np.argmin(scapula[:, 0])], low=scapula[np.argmin(scapula[:, 2])],
                inner=scapula[np.argmax(scapula[:, 0] + 0.4 * scapula[:, 2])],
                clav_out=clavicle[clavicle[:, 0] < clavicle[:, 0].min() + 0.01].mean(0),
                clav_in=clavicle[clavicle[:, 0] > clavicle[:, 0].max() - 0.01].mean(0))


def atlas_limb(atlas, bone):
    v, f = atlas.mesh(SKIN)
    tree = BVHTree.FromPolygons([Vector(p) for p in v / 1000], f.tolist())
    hum = bone["right humerus"]
    top = hum[hum[:, 2] > hum[:, 2].max() - 0.035]
    head = top[top[:, 0] > np.median(top[:, 0])]
    # Least squares sphere through the ball of the joint.
    m = np.c_[2 * head, np.ones(len(head))]
    shoulder = np.linalg.lstsq(m, (head**2).sum(1), rcond=None)[0][:3]
    low = hum[hum[:, 2] < hum[:, 2].min() + 0.03]
    outer, inner = low[np.argmin(low[:, 0])], low[np.argmax(low[:, 0])]
    elbow = (outer + inner) / 2
    wrist = (bone["right radius"][bone["right radius"][:, 2] < bone["right radius"][:, 2].min() + 0.006].mean(0)
             + bone["right ulna"][bone["right ulna"][:, 2] < bone["right ulna"][:, 2].min() + 0.006].mean(0)) / 2
    digits = {}
    for d, nth in dict(index="second", middle="third", ring="fourth", little="fifth", thumb="first").items():
        full = "thumb" if d == "thumb" else f"{d} finger"
        chain = [bone[f"right {nth} metacarpal bone"]]
        chain += [bone[f"{k} phalanx of right {full}"] for k in (("proximal", "distal") if d == "thumb" else ("proximal", "middle", "distal"))]
        e, at = [], wrist
        for b in chain:
            e.append(ends(b, at, b.mean(0)))
            at = e[-1][1]
        joints = [(e[i][1] + e[i + 1][0]) / 2 for i in range(len(e) - 1)] + [e[-1][1]]
        digits[d] = np.array(([e[0][0]] if d == "thumb" else []) + joints)
    side = digits["index"][0] - digits["little"][0]
    return Limb(tree, np.array([shoulder, elbow, wrist]), digits, side, outer - inner,
                landmarks(bone["right scapula"], bone["right clavicle"]))


def body_limb(fit):
    faces = [tuple(i for i in f if i >= 0) for f in fit["skin_faces"].tolist()]
    tree = BVHTree.FromPolygons([Vector(p) for p in fit["skin"]], faces)
    digits = {}
    for d in ("index", "middle", "ring", "little", "thumb"):
        first = "metacarpal" if d == "thumb" else "proximal"
        j = fit[f"j:{first}.{d}.R"].copy()
        v = fit[f"v:distal.{d}.R"]
        axis = unit(j[-1] - j[-2])
        j[-1] = v[np.argsort((v - j[-2]) @ axis)[-6:]].mean(0)
        digits[d] = j
    hum = fit["v:arm_humerus.R"]
    arm = fit["j:arm.R"]
    axis = unit(arm[1] - arm[0])
    low = hum[(hum - arm[0]) @ axis > ((hum - arm[0]) @ axis).max() - 0.03]
    # Widest direction of the lower end, pointing to the side of the radius.
    flat = low - low.mean(0)
    flat -= np.outer(flat @ axis, axis)
    hinge = np.linalg.svd(flat, full_matrices=False)[2][0]
    hinge *= np.sign(hinge @ [-1, 0, 0])
    side = digits["index"][0] - digits["little"][0]
    return tree, Limb(tree, arm, digits, side, hinge, landmarks(fit["v:shoulder_scapula.R"], fit["v:clavicle.R"]))


class Warp:
    """Thin plate spline through matched points."""

    def __init__(self, src, dst, soft=1e-4):
        self.src, n = src, len(src)
        k = np.linalg.norm(src[:, None] - src[None], axis=2) + soft * np.eye(n)
        q = np.c_[np.ones(n), src]
        m = np.block([[k, q], [q.T, np.zeros((4, 4))]])
        self.w = np.linalg.solve(m, np.r_[dst, np.zeros((4, 3))])

    def __call__(self, x):
        out = np.empty_like(x)
        for i in range(0, len(x), 20000):
            c = x[i : i + 20000]
            d = np.sqrt(np.maximum((c**2).sum(1)[:, None] + (self.src**2).sum(1)[None] - 2 * c @ self.src.T, 0))
            out[i : i + 20000] = d @ self.w[:-4] + np.c_[np.ones(len(c)), c] @ self.w[-4:]
        return out


def nerves(order, bone):
    """The atlas has no arm nerves. These follow the vessels and landmarks that
    textbooks trace them by, and are ours, not measured. Points in atlas mm."""
    v = defaultdict(list)
    for c in order.values():
        for _, n, p, _ in c:
            v[n].append(p)
    v = {n: np.concatenate(p) for n, p in v.items()}

    def along(name, heights, by):
        p, out = v[name], []
        for z in heights:
            q = p[np.abs(p[:, 2] - z) < 9]
            if len(q):
                out.append(np.r_[(q[:, :2].min(0) + q[:, :2].max(0)) / 2, z] + by)
        return out

    hum = bone["right humerus"] * 1000
    low = hum[hum[:, 2] < hum[:, 2].min() + 30]
    inner, outer = low[np.argmax(low[:, 0])], low[np.argmin(low[:, 0])]
    deep, shallow = "right flexor digitorum profundus", "right flexor digitorum superficialis"
    between = [(a + b) / 2 for a, b in zip(along(deep, (990, 950, 910, 870), 0), along(shallow, (990, 950, 910, 870), 0))]
    tunnel = along(shallow, (825, 800, 780), [0, -2, 0])
    return {
        "right median nerve": (2.5, along("right brachial artery", range(1260, 1030, -20), [4, 0, 0]) + between + tunnel),
        "right ulnar nerve": (2.2, along("right brachial artery", range(1260, 1160, -20), [7, 5, 0])
                              + [inner + [-4, 9, 28], inner + [-4, 10, 4], inner + [-7, 4, -25]]
                              + along("ulnar artery", range(940, 790, -20), [4, 1, 0])),
        "right radial nerve": (2.2, along("right brachial artery", (1262, 1235), [1, 8, 0])
                               + along("right deep brachial artery", range(1180, 1120, -15), [0, 3, 0])
                               + [outer + [4, 2, 50], outer + [8, -15, 18], outer + [6, -22, -10]]
                               + along("radial artery", range(980, 850, -20), [-4, 0, 0])),
    }


def main(root, fit_path, out):
    atlas, fit = Atlas(root), np.load(fit_path)
    region = {}
    for e, n in atlas.name.items():
        lo, hi = atlas.bounds(e)
        # The right side only, from the fingertips to the shoulder.
        if e != SKIN and lo[2] > 640 and hi[0] < 6 and (lo[0] < -125 or "clavicle" in n) and "left" not in n:
            region[e] = n
    low, high = np.array([-340.0, -235, 640]), np.array([8.0, 50, 1400])
    shape = np.ceil((high - low) / STEP).astype(int)
    kind, owner = np.zeros(shape, np.uint8), np.zeros(shape, np.uint8)
    names, bone, meshes, order = ["none"], {}, {}, defaultdict(list)
    for e, n in sorted(region.items(), key=lambda x: (x[1], x[0])):
        v, f = atlas.mesh(e)
        c = ("bone" if BONES.search(n) else "artery" if re.search(r"arter|digital branch|deltoid branch|carpal branch", n) else
             "vein" if re.search(r"vein|venous|venule", n) else "membrane" if "membrane" in n else "muscle")
        order[c].append((e, n, v, f))
        if c == "bone":
            bone[n] = v / 1000
    volumes = {}
    traced = nerves(order, bone)
    for c in ("membrane", "muscle", "vein", "artery", "nerve", "bone"):
        for n, (radius, line) in traced.items() if c == "nerve" else ():
            names.append(n)
            line = np.array(line)
            path = np.concatenate([a + (b - a) * np.linspace(0, 1, max(2, int(np.linalg.norm(b - a) * 2)))[:, None] for a, b in zip(line, line[1:])])
            r = int(np.ceil(radius))
            ball = np.argwhere(np.ones((2 * r + 1,) * 3)) - r
            ball = ball[(ball**2).sum(1) <= radius**2]
            cells = np.unique((np.floor((path - low) / STEP).astype(int)[:, None] + ball).reshape(-1, 3), axis=0)
            cells = cells[~np.isin(kind[tuple(cells.T)], (C["artery"], C["vein"]))]
            kind[tuple(cells.T)], owner[tuple(cells.T)] = C["nerve"], names.index(n)
            volumes[n] = len(cells) * STEP**3 / 1000
        for e, n, v, f in order[c]:
            box = solid(v, f, low, shape)
            if box is None or not box[2].any():
                print("ATLAS empty", n)
                continue
            if n not in names:
                names.append(n)
            i = names.index(n)
            lo, hi, mask = box
            view = tuple(slice(a, b) for a, b in zip(lo, hi))
            what = np.full(mask.shape, C[c], np.uint8)
            if c == "muscle" and LONG.search(n):
                area = mask.sum((0, 1))
                # A muscle this thin compared with its belly is its tendon.
                what[:, :, area < 0.2 * area.max()] = C["tendon"]
            if c == "membrane":
                mask &= kind[view] == 0
            kind[view][mask], owner[view][mask] = what[mask], i
            volumes[n] = volumes.get(n, 0) + mask.sum() * STEP**3 / 1000
    print("ATLAS", len(region), "elements,", len(names) - 1, "structures")

    limb = atlas_limb(atlas, bone)
    tree, ours = body_limb(fit)
    a, b = limb.controls(), ours.controls()
    both = sorted(set(a) & set(b))
    src, dst = np.array([b[k] for k in both]), np.array([a[k] for k in both])
    print("FRAME forearm turn, atlas", round(limb.turn), "ours", round(ours.turn), "controls", len(both), "of", len(a), len(b))
    # Thin the atlas man's fat to suit our build: a point on our skin goes to
    # the point that lies one cover above his muscle, not to his skin.
    sex = str(fit["sex"])
    solidish = (kind == C["muscle"]) | (kind == C["tendon"]) | (kind == C["bone"])
    centre, gaps = defaultdict(list), {}
    for i, k in enumerate(both):
        centre[k.rsplit(" ", 1)[0]].append(i)
    for g, idx in centre.items():
        if not g.startswith(("upper", "fore", "elbow", "cap")):
            continue
        mid = dst[idx].mean(0) if g != "cap" else a["cap out"] + [0.03, 0, 0]
        found = []
        for i in idx:
            way = unit(mid - dst[i])
            steps = dst[i] * 1000 + np.arange(0, 45, 0.5)[:, None] * way
            c = np.clip(np.floor((steps - low) / STEP).astype(int), 0, shape - 1)
            hit = np.flatnonzero(solidish[tuple(c.T)])
            found.append((i, way, hit[0] * 0.5 if len(hit) else 45))
        for n, (i, way, gap) in enumerate(found):
            # A ray down a groove between muscles is not all fat. The atlas is
            # loose behind the ulna, though, where a real one is nearly bare.
            beside = min(found[n - 1][2], found[(n + 1) % len(found)][2]) if g != "cap" else gap
            cut = max(0, min(gap, beside + 8) - COVER[sex])
            dst[i] = dst[i] + way * cut / 1000
            gaps[both[i]] = gap
    print("COVER in the atlas, mm, median", np.median(list(gaps.values())), "becomes about", COVER[sex])
    warp = Warp(src, dst)

    # Our grid: everything lateral of the armpit and the whole arm below it.
    lo = np.floor((src.min(0) - 0.02) / CELL) * CELL
    hi = src.max(0) + 0.02
    dims = np.ceil((hi - lo) / CELL).astype(int)
    v = fit["skin"]
    faces = np.array([t for f in fit["skin_faces"].tolist() for t in ([f[0], f[1], f[2]], [f[0], f[2], f[3]]) if t[2] >= 0])
    box = solid((v - lo) * 1000 / (CELL * 1000), faces, np.zeros(3), dims)
    inside = np.zeros(dims, bool)
    inside[tuple(slice(x, y) for x, y in zip(box[0], box[1]))] = box[2]
    at = np.argwhere(inside)
    p = lo + (at + 0.5) * CELL
    q = warp(p) * 1000
    cell = np.floor((q - low) / STEP).astype(int)
    ok = ((cell >= 0) & (cell < shape)).all(1)
    k, o = np.zeros(len(p), np.uint8), np.zeros(len(p), np.uint8)
    k[ok], o[ok] = kind[tuple(cell[ok].T)], owner[tuple(cell[ok].T)]
    k[k == 0] = C["fat"]
    depth = np.array([tree.find_nearest(Vector(x), 0.004)[3] or 0.004 for x in p])
    cover = (depth < 0.0018) & (k != C["bone"])
    k[cover], o[cover] = C["skin"], 0
    volume, holder = np.zeros(dims, np.uint8), np.zeros(dims, np.uint8)
    volume[inside], holder[inside] = k, o

    # Anatomy that must hold: the ulna's back edge and the elbow lie just under
    # the skin, and the deep structures do not.
    def nearest(n):
        d = depth_of(p[o == names.index(n)][::3])
        return round(float(np.percentile(d, 2)) * 1000, 1)

    depth_of = lambda x: np.array([tree.find_nearest(Vector(c))[3] for c in x])
    for n in ("right ulna", "right radius", "right humerus", "right brachial artery", "ulnar artery", "radial artery", "right clavicle"):
        print("DEPTH", n, nearest(n), "mm")
    ratio = [(round(float((o == i).sum() * CELL**3 * 1e6) / volumes[n], 2), n) for i, n in enumerate(names) if n in bone and volumes[n] > 0.3 and "rib" not in n]
    print("BONE size against the atlas", sorted(ratio)[:5], sorted(ratio)[-7:])
    bare = p[(k == C["bone"]) & (depth < 0.0012)]
    print("BARE bone voxels at the surface", len(bare))
    for c in CLASSES[1:]:
        print("VOLUME", c, round(float((k == C[c]).sum() * CELL**3 * 1e6), 1), "ml")
    for i, n in enumerate(names[1:], 1):
        print("PART", n, round(float(volumes[n]), 2), "->", round(float((o == i).sum() * CELL**3 * 1e6), 2))
    np.savez_compressed(out, arm=ours.arm, hinge=ours.hinge, side=ours.side, **{f"digit:{d}": j for d, j in ours.digits.items()}, kind=volume, owner=holder, low=lo, cell=CELL, names=np.array(names), classes=np.array(CLASSES), controls=src, targets=dst, keys=np.array(both))


if __name__ == "__main__":
    main(*sys.argv[sys.argv.index("--") + 1 :])
