"""Check the written machines without the code that built them.

blender -b --python Art/Machines/check.py -- engine winch

1. Reads each .machine and compares every part with the .blend.
2. Looks for a surface that crosses itself, and for two parts in the same place.
3. Moves the machine through its whole cycle and looks for parts that run into
   each other.
"""
import math
import os
import pickle
import struct
import sys
import time
import warnings

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "..", "Assets", "Machines")
DENSITY = {"cast iron": 7200, "steel": 7850, "bronze": 8800, "ceramic": 2400, "copper": 8960, "petrol": 740, "wood": 700, "leather": 950, "rubber": 1200}
KINDS = ("fixed", "turn", "slide", "link", "stretch", "free")
DEEP = 0.0003  # As far as two parts may run into each other.
FINE = 0.005  # Distance between the points that are tried on a surface.
TAU = 2 * math.pi


class Loaded:
    """A .machine, read as README.md describes it."""

    def __init__(self, name):
        self.name, self.b, self.o = name, open(os.path.join(ASSETS, name + ".machine"), "rb").read(), 0
        assert self.take(4) == b"HMCH" and self.number() == 1
        self.sizes = {self.text(): self.floats(1)[0] for _ in range(self.number())}
        self.joints, self.parts = [], []
        for _ in range(self.number()):
            joint = dict(zip(("name", "kind", "parent", "from", "to"), (self.text(), *self.take(4))))
            joint.update(zip(("at", "axis", "end"), self.floats(9).reshape(3, 3)))
            self.joints.append(joint)
        for _ in range(self.number()):
            name, material, joint, flags = self.text(), self.text(), *self.take(2)
            paint, points, count = self.number(), self.number(), self.number()
            v = self.floats(points * 3).reshape(-1, 3)
            t = np.frombuffer(self.take(count * 24), "<u4").reshape(-1, 6)
            n = np.stack([(t[:, 3:] >> s & 255) for s in (0, 8, 16)], -1) / 127.0 - 127.5 / 127
            self.parts.append(dict(name=name, material=material, joint=joint, whole=bool(flags & 1), drawn=bool(flags & 2), paint=paint, v=v, t=t[:, :3].astype(int), n=n))
        assert self.o == len(self.b), "The file is longer than its contents"
        self.of = {j["name"]: i for i, j in enumerate(self.joints)}

    def take(self, n):
        self.o += n
        assert self.o <= len(self.b), "The file ends early"
        return self.b[self.o - n : self.o]

    def number(self):
        return struct.unpack("<I", self.take(4))[0]

    def floats(self, n):
        v = np.frombuffer(self.take(4 * n), "<f4").astype(float)
        assert np.isfinite(v).all()
        return v

    def text(self):
        return self.take(self.take(1)[0]).decode()

    def pose(self, q):
        """A 4 by 4 matrix for each joint. `q` names the angles and distances that aren't zero."""
        out = []
        for j in self.joints:
            m, a = np.eye(4) if j["parent"] == 255 else out[j["parent"]], q.get(j["name"], 0.0)
            kind, own = KINDS[j["kind"]], np.eye(4)
            if kind == "turn":
                own[:3, :3] = turn(j["axis"], a)
                own[:3, 3] = j["at"] - own[:3, :3] @ j["at"]
            elif kind == "slide":
                own[:3, 3] = j["axis"] * a
            elif kind in ("link", "stretch"):
                p, r = out[j["from"]] @ [*j["at"], 1], out[j["to"]] @ [*j["end"], 1]
                was, now = j["end"] - j["at"], (r - p)[:3]
                own[:3, :3] = between(was, now)
                if kind == "stretch":
                    d = was / np.linalg.norm(was)
                    own[:3, :3] = own[:3, :3] @ (np.eye(3) + (np.linalg.norm(now) / np.linalg.norm(was) - 1) * np.outer(d, d))
                own[:3, 3] = p[:3] - own[:3, :3] @ j["at"]
            out.append(m @ own)
        return out


def turn(axis, a):
    k = np.array([[0, -axis[2], axis[1]], [axis[2], 0, -axis[0]], [-axis[1], axis[0], 0]])
    return np.eye(3) + math.sin(a) * k + (1 - math.cos(a)) * k @ k


def between(a, b):
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b)
    c = np.cross(a, b)
    s = np.linalg.norm(c)
    return np.eye(3) if s < 1e-12 else turn(c / s, math.atan2(s, a.dot(b)))


def volume(v, t):
    a, b, c = v[t].transpose(1, 0, 2)
    return float((a * np.cross(b, c)).sum() / 6)


def engine_at(m, q):
    """Every joint of the engine for one angle of the crank."""
    z, r, l = m.sizes, m.sizes["stroke"] / 2, m.sizes["rod length"]
    out = {"crank": q, "cam": q / 2, "output": q, "clutch plate": q, "piston": r * math.cos(q) + math.sqrt(l * l - (r * math.sin(q)) ** 2) - r - l}
    for name in ("intake", "exhaust"):
        opens, closes = z[f"{name} opens"], z[f"{name} closes"]
        d = (q % (2 * TAU) - (opens + closes) / 2) / (closes - opens)
        lift = z[f"{name} tappet lift"] * math.cos(math.pi * d) ** 2 if abs(d) < 0.5 else 0.0
        a = math.asin(lift / z["rocker arm"])
        out.update({f"{name} tappet": lift, f"{name} rocker": a, f"{name} valve": math.sin(a) * (z[f"{name} valve x"] - z["rocker shaft x"])})
    return out


def winch_at(m, q):
    z = m.sizes
    counter = q * z["first pinion teeth"] / z["first wheel teeth"]
    drum = counter * z["second pinion teeth"] / z["second wheel teeth"]
    # Rope that winds onto the drum turns both sheaves the other way round.
    return {"input": q, "counter": counter, "drum": drum, "near sheave": -drum, "far sheave": -drum}


def cycles(name, m):
    """Named series of poses."""
    if name == "engine":
        out, lever = m.sizes["handle travel"], m.sizes["clutch travel"]
        arm = m.joints[m.of["crank"]]["at"][1] - m.joints[m.of["clutch lever"]]["at"][1]
        yield "two turns of the crank", [engine_at(m, q) | {"handle reach": out} for q in np.radians(np.arange(0, 720, 5))]
        yield "starting handle comes out", [{"handle reach": out * k / 10} for k in range(11)]
        yield "started by hand", [engine_at(m, q) | {"handle": q} for q in np.radians(np.arange(0, 360, 15))]
        yield "clutch lets go", [{"clutch reach": -lever * k / 5, "clutch lever": -math.asin(lever * k / 5 / arm)} for k in range(6)]
        yield "clutch slips", [engine_at(m, q) | {"handle reach": out, "clutch reach": -lever, "clutch lever": -math.asin(lever / arm), "output": 0, "clutch plate": 0} for q in np.radians(np.arange(0, 90, 10))]
        yield "throttle opens", [{"throttle": k * math.pi / 20} for k in range(11)]
    else:
        # One tooth of the slow pair is four times as long as one of the fast pair.
        last = TAU / m.sizes["second pinion teeth"] * m.sizes["first wheel teeth"] / m.sizes["first pinion teeth"]
        yield "one tooth of the slow gears", [winch_at(m, q) for q in np.linspace(0, last, 97)]
        yield "brake lets go", [{"brake": -m.sizes["brake travel"] * k / 5} for k in range(6)]


def surface(v, t):
    """Points spread over a surface, no further apart than FINE."""
    p = v[t]
    n = np.ceil(np.linalg.norm(p - np.roll(p, 1, 1), axis=2).max(1) / FINE).astype(int).clip(1, 200)
    out = [v[:1]]
    for k in np.unique(n[n > 1]):
        q = p[n == k]
        i, j = np.meshgrid(np.arange(k + 1), np.arange(k + 1))
        i, j = i[i + j <= k] / k, j[i + j <= k] / k
        # Long thin triangles would give far too many points.
        out.append((q[:, None, 0] * (1 - i - j)[:, None] + q[:, None, 1] * i[:, None] + q[:, None, 2] * j[:, None]).reshape(-1, 3))
    x = np.vstack(out)
    return np.vstack([v, x[np.unique(np.floor(x / (FINE / 2)).astype(np.int64), axis=0, return_index=True)[1]]])


CELL = 0.0025


def near_matter(p, x):
    """Leave out the points that lie clear of a part. It learns where that is as it is asked."""
    c = np.floor((x - p["low"]) / CELL).astype(int)
    known = p["grid"][tuple(c.T)]
    new = np.unique(c[known == 0], axis=0)
    for q, at in zip(new.tolist(), (p["low"] + (new + 0.5) * CELL).tolist()):
        near, normal, _, d = p["tree"].find_nearest(at)
        clear = d > 0.87 * CELL and (Vector(at) - near).dot(normal) > 0
        p["grid"][tuple(q)] = 1 if clear and not inside(p["tree"], at, 1) else 2
    return p["grid"][tuple(c.T)] == 2


def clash(parts, series, joints):
    """Share the poses between a few processes and keep the worst of each pair."""
    for p in parts:
        if "tree" not in p:
            p["tree"] = BVHTree.FromPolygons(p["v"].tolist(), p["t"].tolist())
            p["points"] = surface(p["v"], p["t"])
            p["low"], p["high"] = p["v"].min(0) + DEEP, p["v"].max(0) - DEEP
            p["grid"] = np.zeros(np.ceil(np.maximum(p["high"] - p["low"], 0) / CELL).astype(int) + 1, "i1")
    tasks, seen = [], set()
    group = [[p for p in parts if p["joint"] == j] for j in range(len(joints))]
    for step, pose in enumerate(series):
        back = [np.linalg.inv(m) for m in pose]
        for a, b in ((a, b) for a in range(len(joints)) for b in range(len(joints)) if a != b and group[a] and group[b]):
            # Two parts that have stood like this before have nothing new to tell.
            m = back[b] @ pose[a]
            key = (a, b, (np.round(m, 8) + 0.0).tobytes())
            if key not in seen:
                seen.add(key)
                tasks.append((step, a, b, m, pose[b]))
    share, tried, worst, pipes = max(1, min(3, len(series) // 8)), 0, {}, []
    warnings.simplefilter("ignore", DeprecationWarning)  # The children start no threads of their own.
    for k in range(share):
        read, write = os.pipe()
        if os.fork() == 0:
            code = 1
            try:
                with os.fdopen(write, "wb") as f:
                    pickle.dump(meet(group, tasks[k::share]), f)
                code = 0
            finally:
                os._exit(code)
        os.close(write)
        pipes.append(read)
    for read in pipes:
        with os.fdopen(read, "rb") as f:
            found, count = pickle.load(f)
        tried += count
        for n, w in found.items():
            worst[n] = max(worst.get(n, (0,)), w)
    for _ in pipes:
        assert os.wait()[1] == 0
    return worst, tried


def meet(group, tasks):
    """The deepest place where parts on different joints share the same space."""
    points = [np.vstack([p["points"] for p in q]) if q else None for q in group]
    owner = [np.repeat(np.arange(len(q)), [len(p["points"]) for p in q]) for q in group]
    size = [(np.min([p["low"] for p in q], 0), np.max([p["high"] for p in q], 0)) if q else None for q in group]
    worst, tried = {}, 0
    for step, a, b, m, place in tasks:
        # First the box around everything on the other joint, seen from this one.
        k, w = np.linalg.inv(m), size[b]
        corner = np.array([[w[i & 1][0], w[i >> 1 & 1][1], w[i >> 2][2]] for i in range(8)]) @ k[:3, :3].T + k[:3, 3]
        some = np.nonzero(((points[a] > corner.min(0)) & (points[a] < corner.max(0))).all(1))[0]
        x = points[a][some] @ m[:3, :3].T + m[:3, 3]
        for p in group[b]:
            hit = np.nonzero(((x > p["low"]) & (x < p["high"])).all(1))[0]
            if not len(hit):
                continue
            hit = hit[near_matter(p, x[hit])]
            tried += len(hit)
            nearest = p["tree"].find_nearest
            for i, at in zip(hit.tolist(), x[hit].tolist()):
                near, normal, _, d = nearest(at)
                if d <= DEEP or (near - Vector(at)).dot(normal) <= 0 or not inside(p["tree"], at):
                    continue
                name = (group[a][owner[a][some[i]]]["name"], p["name"])
                if d > worst.get(name, (0,))[0]:
                    worst[name] = (d, step, (place @ [*at, 1])[:3].round(4).tolist())
    return worst, tried


def inside(tree, x, lines=3):
    """Count how often a line leaves the solid. Two of three lines decide."""
    votes = 0
    for d in ((0.5377, 0.2712, 0.7983), (-0.3121, 0.8517, -0.4209), (0.1713, -0.6119, -0.7721))[:lines]:
        at, d, hits = Vector(x), Vector(d), 0
        while hits < 200:
            hit = tree.ray_cast(at, d)[0]
            if hit is None:
                break
            hits, at = hits + 1, hit + d * 1e-6
        votes += hits % 2
    return 2 * votes > lines


def compare(name, m):
    """The .blend holds the same parts. Its numbers come from Blender, not from the builder."""
    import bmesh

    bpy.ops.wm.open_mainfile(filepath=os.path.join(HERE, name + ".blend"))
    seen, off = {o.name: o for o in bpy.data.objects if o.type == "MESH"}, 0.0
    faults = [f"{p['name']} is not in the .blend" for p in m.parts if p["name"] not in seen] + [f"{n} is not in the .machine" for n in seen.keys() - {p["name"] for p in m.parts}]
    total = 0
    for p in m.parts:
        if p["name"] not in seen:
            continue
        o, b = seen[p["name"]], bmesh.new()
        b.from_mesh(o.data)
        other = b.calc_volume(signed=True)
        closed = all(e.is_manifold and e.is_contiguous for e in b.edges)
        b.free()
        v = np.array([(q.co.x, q.co.z, -q.co.y) for q in o.data.vertices])
        own, kg = volume(p["v"], p["t"]), volume(p["v"], p["t"]) * DENSITY[p["material"]]
        total += kg
        box = max(np.abs(v.min(0) - p["v"].min(0)).max(), np.abs(v.max(0) - p["v"].max(0)).max())
        off = max(off, abs(own - other) / own)
        # Both store f32, so only the summing differs.
        if abs(own - other) > 1e-4 * own + 1e-12 or box > 1e-6 or not closed or own <= 0:
            faults.append(f"{p['name']}: {own * 1e6:.4f} and {other * 1e6:.4f} cm3, bounds differ by {box:.2e} m, closed {closed}")
        if o["material"] != p["material"] or o["joint"] != m.joints[p["joint"]]["name"] or bool(o["whole"]) != p["whole"]:
            faults.append(f"{p['name']} has another material, joint or flag in the .blend")
        smooth = np.linalg.norm(p["n"], axis=-1)
        a, b_, c = p["v"][p["t"]].transpose(1, 0, 2)
        face = np.cross(b_ - a, c - a)
        if np.abs(smooth - 1).max() > 0.02 or ((p["n"] * face[:, None]).sum(-1) < 0).any():
            faults.append(f"{p['name']} has a normal that isn't one long or points inwards")
        p["kg"] = kg
    print(f"{name}: {len(m.parts)} parts, {sum(len(p['t']) for p in m.parts)} triangles, {total:.2f} kg. Volumes differ from the .blend by at most {off:.1e}")
    return faults


def crossing(v, t):
    """Where a surface crosses itself. A closed skin can still do that, and then it has no true inside."""
    tree = BVHTree.FromPolygons(v.tolist(), t.tolist())
    pairs = np.array([p for p in tree.overlap(tree) if p[0] < p[1]] or np.zeros((0, 2)), int)
    a, b = t[pairs[:, 0]], t[pairs[:, 1]]
    apart = ~(a[:, :, None] == b[:, None]).any((1, 2))
    worst = (0.0, None)
    for p, q in ((a[apart], b[apart]), (b[apart], a[apart])):
        o, e, f = v[q[:, 0]], v[q[:, 1]] - v[q[:, 0]], v[q[:, 2]] - v[q[:, 0]]
        n = np.cross(e, f)
        size = (n * n).sum(1)
        for i in range(3):
            # An edge of one triangle that goes through the other.
            one, two = v[p[:, i]], v[p[:, (i + 1) % 3]]
            h, k = ((one - o) * n).sum(1), ((two - o) * n).sum(1)
            with np.errstate(divide="ignore", invalid="ignore"):
                x = one + (h / (h - k))[:, None] * (two - one)
                u, w = (np.cross(x - o, f) * n).sum(1) / size, (np.cross(e, x - o) * n).sum(1) / size
                deep = np.where((h * k < 0) & (u > 1e-6) & (w > 1e-6) & (u + w < 1 - 1e-6), np.minimum(abs(h), abs(k)) / np.sqrt(size), 0)
            if len(deep) and deep.max() > worst[0]:
                worst = (deep.max(), x[deep.argmax()].round(4).tolist())
    return worst


def main(names):
    bad = []
    machines = {}
    for name in names:
        m = machines[name] = Loaded(name)
        bad += compare(name, m)
        for joint in dict.fromkeys(p["joint"] for p in m.parts):
            print(f"  {m.joints[joint]['name']}: {sum(p['kg'] for p in m.parts if p['joint'] == joint):.3f} kg")
        for p in m.parts:
            if p["kg"] > 5 or p["name"] in ("piston", "connecting rod"):
                print(f"    {p['name']}: {p['kg']:.2f} kg")
    if "engine" in machines:
        m = machines["engine"]
        for side in ("front", "rear"):
            print(f"  {side} flywheel with rim: {sum(p['kg'] for p in m.parts if p['name'] in (f'{side} flywheel', f'{side} flywheel rim')):.2f} kg")
    for name, m in machines.items():
        found = [(p["name"], *crossing(p["v"], p["t"])) for p in m.parts]
        bad += [f"{part} crosses itself by {deep * 1000:.3f} mm at {at}" for part, deep, at in found if deep > 1e-6]
        print(f"{name}: {sum(deep > 1e-6 for _, deep, _ in found)} of {len(found)} parts cross themselves")
        # At rest every part is tried against every other, also those on the same joint.
        start, alone = time.time(), [p | {"joint": k} for k, p in enumerate(m.parts)]
        bad += told(f"{name} at rest, every part on its own", 1, *clash(alone, [[np.eye(4)] * len(alone)], alone), start)
        for what, series in cycles(name, m):
            start = time.time()
            bad += told(what, len(series), *clash(m.parts, [m.pose(q) for q in series], m.joints), start)
    if len(machines) == 2:
        # Both stand on one origin, so they may not meet either.
        a, b = machines["engine"], machines["winch"]
        parts = [p | {"joint": 0} for p in a.parts] + [p | {"joint": 1} for p in b.parts]
        start = time.time()
        bad += told("engine beside winch", 1, *clash(parts, [[np.eye(4)] * 2], [0, 1]), start)
    print("FAULTS\n  " + "\n  ".join(bad) if bad else "Everything fits")
    sys.exit(bool(bad))


def told(what, steps, worst, tried, start):
    print(f"{what}: {steps} poses, {tried} points tried in {time.time() - start:.0f} s, {len(worst)} pairs meet", flush=True)
    return [f"{what}: {a} is {d * 1000:.2f} mm inside {b} at {at}, pose {step}" for (a, b), (d, step, at) in sorted(worst.items(), key=lambda w: -w[1][0])]


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else ["engine", "winch"])
