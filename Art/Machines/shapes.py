"""Closed solids that any machine can use, in metres and in the axes of the game.

A solid has points, triangles and one normal for each corner. Blender joins and
cuts them, and the exact normals of every surface survive it.
"""
import math
from functools import lru_cache

import bmesh
import bpy
import numpy as np
from mathutils import geometry

X, Y, Z = np.eye(3)
TAU = 2 * math.pi
# Edges sharper than this stay sharp. A plain chamfer is still shaded as a round edge.
CREASE = math.cos(math.radians(50))


class Solid:
    __slots__ = ("v", "t", "n")

    def __init__(self, v, t, n=None):
        self.v, self.t = np.asarray(v, float), np.asarray(t, int)
        if n is None:
            if volume(self.v, self.t) < 0:
                self.t = self.t[:, ::-1]
            n = shade(self.v, self.t)
        self.n = n

    volume = property(lambda s: volume(s.v, s.t))
    low = property(lambda s: s.v.min(0))
    high = property(lambda s: s.v.max(0))

    def moved(self, x=0.0, y=0.0, z=0.0):
        return Solid(self.v + (x, y, z), self.t, self.n)

    def turned(self, angle, axis=Y, at=(0, 0, 0)):
        m = rotation(axis, angle)
        return Solid((self.v - at) @ m.T + at, self.t, self.n @ m.T)

    def laid(self, at, axis, start=None):
        """Take a shape that stands on the origin along Y to a place and a direction."""
        i, j, k = frame(axis, start)
        m = np.array([i, k, -j])
        return Solid(self.v @ m + at, self.t, self.n @ m)

    def mirrored(self, axis):
        m = 1 - 2 * np.asarray(axis, float)
        return Solid(self.v * m, self.t[:, ::-1], self.n[:, ::-1] * m)

    def __add__(self, other):
        return combine("UNION", self, other)

    def __sub__(self, other):
        return combine("DIFFERENCE", self, other)

    def __and__(self, other):
        return combine("INTERSECT", self, other)


# Vectors


def unit(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v, axis=-1, keepdims=True)


def frame(axis, start=None):
    """Two directions across an axis, and the axis."""
    k = unit(axis)
    s = np.asarray(start if start is not None else (Y if abs(k[0]) > 0.7 else X), float)
    i = unit(s - k * s.dot(k))
    return i, np.cross(k, i), k


def rotation(axis, angle):
    k, c, s = unit(axis), math.cos(angle), math.sin(angle)
    cross = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) * c + s * cross + (1 - c) * np.outer(k, k)


def volume(v, t):
    a, b, c = (v[t] - v[t[0, 0]]).transpose(1, 0, 2)
    return float((a * np.cross(b, c)).sum() / 6)


def flats(points, t, face, area):
    """The area of the whole flat face that each triangle belongs to."""
    a, b = t.ravel(), np.roll(t, -1, 1).ravel()
    key = np.minimum(a, b) * points + np.maximum(a, b)
    order = np.argsort(key, kind="stable")
    same = key[order][1:] == key[order][:-1]
    one, two = order[:-1][same] // 3, order[1:][same] // 3
    level = (face[one] * face[two]).sum(1) > 1 - 1e-7
    one, two, name = one[level], two[level], np.arange(len(t))
    while True:
        low = np.minimum(name[one], name[two])
        new = name.copy()
        np.minimum.at(new, one, low)
        np.minimum.at(new, two, low)
        np.minimum.at(new, name[one], low)
        np.minimum.at(new, name[two], low)
        new = new[new]
        if (new == name).all():
            return np.bincount(name, area, len(t))[name]
        name = new


def shade(v, t):
    """Weighted corner normals. Large faces win, so flat faces look flat beside a bevel."""
    p = v[t]
    e = [p[:, (i + 1) % 3] - p[:, i] for i in range(3)]
    cross = np.cross(e[0], -e[2])
    area = np.linalg.norm(cross, axis=1)
    face = cross / np.maximum(area, 1e-30)[:, None]
    long = [np.linalg.norm(x, axis=1) for x in e]
    cos = np.stack([-(e[i] * e[i - 1]).sum(1) / np.maximum(long[i] * long[i - 1], 1e-30) for i in range(3)], 1)
    weight = (np.arccos(np.clip(cos, -1, 1)) * flats(len(v), t, face, area)[:, None]).ravel()
    at, order = t.ravel(), np.argsort(t.ravel(), kind="stable")
    count = np.bincount(at, minlength=len(v))
    first = np.cumsum(count) - count
    # Every pair of corners that share a point.
    many = count[at[order]]
    one = np.repeat(order, many)
    step = np.arange(len(one)) - np.repeat(np.cumsum(many) - many, many)
    two = order[np.repeat(first[at[order]], many) + step]
    near = (face[one // 3] * face[two // 3]).sum(1) > CREASE
    out = np.zeros((len(at), 3))
    np.add.at(out, one[near], face[two[near] // 3] * weight[two[near], None])
    return unit(np.where(np.linalg.norm(out, axis=1)[:, None] > 0, out, np.repeat(face, 3, 0) + 1e-30)).reshape(-1, 3, 3)


# Outlines


def rounded(points, closed=True, step=None):
    """Turn corners (a, b, radius) into arcs. Small arcs get few pieces unless `step` says how many degrees each has."""
    p = [np.array(q[:2], float) for q in points]
    r = [q[2] if len(q) > 2 else 0 for q in points]
    out = []
    for i, b in enumerate(p):
        ends = not closed and i in (0, len(p) - 1)
        out += [b] if ends else arc(p[i - 1], b, p[(i + 1) % len(p)], r[i], step)
    return distinct(np.array(out), closed)


def bend(points, radius, step=15):
    """An open path in space with rounded corners."""
    p = [np.array(q, float) for q in points]
    out = [p[0]]
    for a, b, c in zip(p, p[1:], p[2:]):
        out += arc(a, b, c, radius, step)
    return distinct(np.array(out + [p[-1]]), False)


def arc(a, b, c, r, step):
    u, w = unit(a - b), unit(c - b)
    turn = math.pi - math.acos(np.clip(u.dot(w), -1, 1))
    if r <= 0 or turn < 1e-3:
        return [b]
    step = step or (90 if r < 0.0009 else 45 if r < 0.004 else 30 if r < 0.015 else 15)
    t = min(r * math.tan(turn / 2), np.linalg.norm(a - b) / 2, np.linalg.norm(c - b) / 2)
    centre = b + unit(u + w) * t / math.sin(turn / 2)
    s, e = b + u * t - centre, b + w * t - centre
    n = max(1, round(math.degrees(turn) / step))
    return [centre + (s * math.sin(turn * (1 - k / n)) + e * math.sin(turn * k / n)) / math.sin(turn) for k in range(n + 1)]


def distinct(p, closed=True):
    keep = np.linalg.norm(p - np.roll(p, 1, 0), axis=1) > 2e-6
    if not closed:
        keep[0] = True
    return p[keep]


def curve(points, each=8):
    """A smooth path through all points."""
    p = np.array(points, float)
    p = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    t = np.arange(each)[:, None] / each
    out = [0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t**2 + (3 * b - a - 3 * c + d) * t**3) for a, b, c, d in zip(p, p[1:], p[2:], p[3:])]
    return np.vstack(out + [p[-2:-1]])


def circle(r, n=32, at=(0, 0), phase=0.0):
    a = np.arange(n) * TAU / n + phase
    return np.stack([at[0] + r * np.cos(a), at[1] + r * np.sin(a)], 1)


def oblong(x0, x1, y0, y1, r, steps=4):
    """A rectangle with round corners and always the same number of points."""
    r = min(max(r, 1e-4), (x1 - x0) / 2 - 1e-5, (y1 - y0) / 2 - 1e-5)
    a = np.linspace(0, math.pi / 2, steps + 1)
    corners = [(x1 - r, y1 - r), (x0 + r, y1 - r), (x0 + r, y0 + r), (x1 - r, y0 + r)]
    return np.vstack([np.stack([x + r * np.cos(a + i * math.pi / 2), y + r * np.sin(a + i * math.pi / 2)], 1) for i, (x, y) in enumerate(corners)])


def ellipse(a, b, n=16):
    return circle(1, n) * (a, b)


def turns(a, b, c):
    return (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])


def hull(circles, step=12):
    """A belt around circles (x, y, radius)."""
    p = np.vstack([circle(r, round(360 / step), (x, y)) for x, y, r in circles])
    p = p[np.lexsort((p[:, 1], p[:, 0]))]

    def half(points):
        out = []
        for q in points:
            while len(out) > 1 and turns(out[-2], out[-1], q) <= 1e-12:
                out.pop()
            out.append(q)
        return out[:-1]

    return distinct(np.array(half(p) + half(p[::-1])))


def signed_area(p):
    return float((p[:, 0] * np.roll(p[:, 1], -1) - np.roll(p[:, 0], -1) * p[:, 1]).sum() / 2)


def inset(p, d):
    """Move an outline to its left, which is into the material."""
    e = unit(np.roll(p, -1, 0) - p)
    b = np.stack([-e[:, 1], e[:, 0]], 1)
    a = np.roll(b, 1, 0)
    out = p + (a + b) * d / (1 + (a * b).sum(1))[:, None]
    turned = ((np.roll(out, -1, 0) - out) * e).sum(1) <= 0
    if turned.any():
        raise ValueError(f"The outline is too fine at {p[turned][0].round(4).tolist()} to move by {d}")
    return out


def fill(loops):
    """Triangles between closed outlines. The points count through all loops."""
    p = np.vstack(loops)
    edges, o = [], 0
    for q in loops:
        edges += [(o + i, o + (i + 1) % len(q)) for i in range(len(q))]
        o += len(q)
    size = np.ptp(p, axis=0).max()
    q = (p - p.min(0)) / size
    _, _, faces, origin, _, _ = geometry.delaunay_2d_cdt([tuple(x) for x in q], edges, [], 0, 1e-7)
    if not all(origin):
        raise ValueError(f"An outline crosses itself near {p[edges[0][0]].round(4).tolist()}")
    t = np.array([[origin[i][0] for i in f] for f in faces])
    m = q[t].mean(1)
    a, b = q[np.array(edges)].transpose(1, 0, 2)
    y = m[:, 1, None]
    with np.errstate(divide="ignore", invalid="ignore"):
        side = m[:, 0, None] < a[:, 0] + (y - a[:, 1]) * (b[:, 0] - a[:, 0]) / (b[:, 1] - a[:, 1])
    inside = (((a[:, 1] > y) != (b[:, 1] > y)) & side).sum(1) % 2 == 1
    return t[inside]


# Solids


def around(r):
    """Pieces that make a circle look round, a multiple of four so that it is widest on both axes."""
    return 4 * max(2, math.ceil(math.pi / math.acos(1 - 0.0002 / max(r, 0.001)) / 4))


def lathe(profile, at=(0, 0, 0), axis=Y, n=None, step=None, start=None):
    """Turn a closed outline of (radius, distance along the axis, corner radius)."""
    p = rounded(profile, True, step)
    n = n or around(p[:, 0].max())
    i, j, k = frame(axis, start)
    a = np.arange(n) * TAU / n
    ring = np.cos(a)[:, None] * i + np.sin(a)[:, None] * j
    v, first, pole = [], [], []
    for r, h in p:
        first.append(sum(map(len, v)))
        pole.append(r < 1e-9)
        v.append(np.asarray(at + k * h)[None] if pole[-1] else at + k * h + ring * r)
    t, s = [], np.arange(n)
    e = (s + 1) % n
    for q in range(len(p)):
        w = (q + 1) % len(p)
        a0, b0 = first[q], first[w]
        if not pole[q]:
            t.append(np.stack([a0 + s, a0 + e, (np.full(n, b0) if pole[w] else b0 + e)], 1))
        if not pole[w]:
            t.append(np.stack([(np.full(n, a0) if pole[q] else a0 + s), b0 + e, b0 + s], 1))
    return Solid(np.vstack(v), np.vstack(t))


def rod(r, lo, hi, at=(0, 0, 0), axis=Y, n=None, edge=0.0, hole=0.0):
    """A round bar or, with a hole, a bush."""
    if hole:
        return lathe([(hole, lo, 0), (r, lo, 0), (r, hi, 0), (hole, hi, 0)] if not edge else [(hole, lo), (r - edge, lo), (r, lo + edge), (r, hi - edge), (r - edge, hi), (hole, hi)], at, axis, n)
    return lathe([(0, lo), (r, lo), (r, hi), (0, hi)] if not edge else [(0, lo), (r - edge, lo), (r, lo + edge), (r, hi - edge), (r - edge, hi), (0, hi)], at, axis, n)


def boss(r, wall, top, root=0.006, edge=0.001, sink=0.004, at=(0, 0, 0), axis=Y, n=None):
    """A round pad that grows out of a wall with a cast fillet."""
    s = 1 if top > wall else -1
    # The fillet dips a little into the wall, so that both surfaces really cross.
    foot = wall - s * root * 0.04
    return lathe([(0, wall - s * sink), (r + root, wall - s * sink), (r + root, foot), (r, foot, root), (r, top, edge), (0, top)], at, axis, n)


def loft(loops, closed=False):
    """Join outlines with equally many points into a skin."""
    loops = np.asarray(loops, float)
    k, n = loops.shape[:2]
    v, i, t = loops.reshape(-1, 3), np.arange(n), []
    j = (i + 1) % n
    for a in range(k if closed else k - 1):
        b = (a + 1) % k
        a0, a1, b0, b1 = a * n + i, a * n + j, b * n + i, b * n + j
        flip = (np.linalg.norm(v[a0] - v[b1], axis=1) > np.linalg.norm(v[a1] - v[b0], axis=1) + 1e-9)[:, None]
        t.append(np.where(flip, np.stack([a0, a1, b0], 1), np.stack([a0, a1, b1], 1)))
        t.append(np.where(flip, np.stack([a1, b1, b0], 1), np.stack([a0, b1, b0], 1)))
    if not closed:
        for a, turn in ((0, -1), (k - 1, 1)):
            q = loops[a]
            normal = np.cross(q, np.roll(q, -1, 0)).sum(0)
            x, y, _ = frame(normal)
            t.append(a * n + fill([np.stack([(q - q[0]) @ x, (q - q[0]) @ y], 1)])[:, ::turn])
    return Solid(v, np.vstack(t))


def molding(box, profile, corner, steps=4, step=None, closed=False, axis=Y):
    """Lead a profile of (distance outwards, height, corner radius) around a rectangle (x0, x1, z0, z1)."""
    x0, x1, z0, z1 = box
    loops = [place(oblong(x0 - d, x1 + d, z0 - d, z1 + d, corner + d, steps), h, axis) for d, h in rounded(profile, closed, step)]
    return loft(loops, closed)


def place(p, h, axis):
    """Points of an outline in space. Along Y an outline is (x, z), along X it is (y, z)."""
    p = np.asarray(p, float)
    return np.insert(p, int(np.argmax(np.abs(axis))), h, 1)


def prism(outline, lo, hi, axis=Z, holes=(), edge=0.0, steps=1):
    """Give an outline with holes a thickness and broken or rounded edges."""
    loops = [np.asarray(q, float) for q in (outline, *holes)]
    loops = [q[::-1] if (signed_area(q) < 0) == (i == 0) else q for i, q in enumerate(loops)]
    if edge:
        a = np.linspace(0, math.pi / 2, steps + 1)
        low = [(edge * (1 - math.sin(x)), lo + edge * (1 - math.cos(x))) for x in a]
        levels = low + [(d, lo + hi - h) for d, h in low[::-1]]
    else:
        levels = [(0, lo), (0, hi)]
    total = sum(map(len, loops))
    v = np.vstack([place(np.vstack([inset(q, d) if d else q for q in loops]), h, axis) for d, h in levels])
    t, o = [], 0
    for q in loops:
        i = o + np.arange(len(q))
        j = np.roll(i, -1)
        o += len(q)
        for k in range(len(levels) - 1):
            a, b = k * total, (k + 1) * total
            t += [np.stack([a + i, a + j, b + j], 1), np.stack([a + i, b + j, b + i], 1)]
    d = levels[0][0]
    cap = fill([inset(q, d) if d else q for q in loops])
    return Solid(v, np.vstack(t + [cap[:, ::-1], cap + total * (len(levels) - 1)]))


def block(lo, hi, corner=0.004, edge=0.001, axis=Y, steps=3):
    """A box with round corners along one axis and broken edges."""
    k = int(np.argmax(np.abs(axis)))
    a, b = (np.delete(np.asarray(q, float), k) for q in (lo, hi))
    return prism(oblong(a[0], b[0], a[1], b[1], corner, steps), lo[k], hi[k], axis, edge=edge)


def frames(path, start=None):
    """Directions along and across a path that never twist."""
    path = np.asarray(path, float)
    d = unit(np.diff(path, axis=0))
    t = unit(np.vstack([d[:1], d[:-1] + d[1:], d[-1:]]))
    side = [frame(t[0], start)[0]]
    for q in t[1:]:
        side.append(unit(side[-1] - q * side[-1].dot(q)))
    side = np.array(side)
    # The section is square to each piece of the path, so it grows a little in a bend.
    grow = 1 / np.maximum(0.5, (np.vstack([d[:1], d]) * t).sum(1))
    out = unit(np.vstack([[0, 0, 0], d[1:] - d[:-1], [0, 0, 0]]) + 1e-12 * side)
    return path, side, np.cross(t, side), out, grow


def sweep(path, section, start=None):
    """Lead an outline along a path. It may change on the way."""
    path, i, j, out, grow = frames(path, start)
    section = np.asarray(section, float)
    if section.ndim == 2:
        section = np.repeat(section[None], len(path), 0)
    p = section[..., :1] * i[:, None] + section[..., 1:] * j[:, None]
    p += out[:, None] * ((p * out[:, None]).sum(-1, keepdims=True) * (grow - 1)[:, None, None])
    return path[:, None] + p


def tube(path, r, hole=0.0, n=16, start=None):
    """A pipe, or a wire without a hole, along a path."""
    path = np.asarray(path, float)
    r = np.broadcast_to(np.asarray(r, float), len(path))[:, None, None]
    skin = sweep(path, circle(1, n) * r, start)
    if not np.any(hole):
        return loft(skin)
    hole = np.broadcast_to(np.asarray(hole, float), len(path))[:, None, None]
    return loft(np.concatenate([skin, sweep(path, circle(1, n) * hole, start)[::-1]]), True)


def ground(solid, lo, hi, axis=Y):
    """Grind both ends flat."""
    size = np.full(3, 10.0)
    k = int(np.argmax(np.abs(axis)))
    a, b = -size, size.copy()
    a[k], b[k] = lo, hi
    return solid & box(a, b)


def box(lo, hi):
    (a, b, c), (d, e, f) = lo, hi
    return prism(np.array([(a, b), (d, b), (d, e), (a, e)], float), c, f)


# Machine elements


def gear(teeth, module, shift=0.0, play=0.0, flank=4, angle=20):
    """Outline of a gear with involute teeth. One tooth points along the first axis."""
    a = math.radians(angle)
    pitch = module * teeth / 2
    base, tip, root = pitch * math.cos(a), pitch + module * (1 + shift), pitch - module * (1.25 - shift)
    involute = lambda r: math.tan(math.acos(min(1, base / r))) - math.acos(min(1, base / r))
    half = (module * (math.pi / 2 + 2 * shift * math.tan(a)) - play / 2) / (2 * pitch) + involute(pitch)
    foot = max(base, root)
    r = foot + (tip - foot) * np.linspace(0, 1, flank) ** 1.5
    side = [(q, half - involute(q)) for q in r]
    if root < base - 1e-6:
        side = [(root, side[0][1])] + side
    points = []
    for k in range(teeth):
        c = TAU * k / teeth
        tooth = [(q, c - w) for q, w in side] + [(q, c + w) for q, w in side[::-1]]
        for i, (q, w) in enumerate(tooth):
            points.append((q * math.cos(w), q * math.sin(w), 0.3 * module if i in (0, len(tooth) - 1) else 0))
    return rounded(points, True, 90)


def turned_outline(p, angle, at=(0, 0)):
    c, s = math.cos(angle), math.sin(angle)
    return np.asarray(p, float) @ np.array([[c, s], [-s, c]]) + at


def spring(r, wire, lo, hi, turns, at=(0, 0), n=16, m=8, closed=1.0):
    """A coil spring along Y. Its last turns lie close and are ground flat."""
    k = round(turns * n)
    t = np.arange(k + 1) / n
    dead, rise = 2.12 * wire, 0.3 * wire
    active = np.clip((np.minimum(t, turns - t) - closed) / 0.35, 0, 1)
    mid = (active[1:] + active[:-1]) / (2 * n)
    free = (hi - lo - 2 * rise - dead * turns) / mid.sum()
    y = lo + rise + np.concatenate([[0], np.cumsum(dead / n + free * mid)])
    a = t * TAU
    out = np.stack([np.cos(a), 0 * a, np.sin(a)], 1)
    path = out * r + np.stack([0 * y + at[0], y, 0 * y + at[1]], 1)
    along = unit(np.stack([-r * np.sin(a), np.gradient(y, a), r * np.cos(a)], 1))
    c = circle(wire, m, phase=math.pi / m)
    loops = path[:, None] + c[None, :, :1] * out[:, None] + c[None, :, 1:] * np.cross(along, out)[:, None]
    return ground(loft(loops), lo, hi)


@lru_cache(None)
def nut(flat, height, hole=0.0):
    """A hexagon with chamfered corners on the origin along Y. `flat` is the width of the spanner."""
    a = np.arange(12) * TAU / 12
    r = np.where(np.arange(12) % 2, flat / 2, flat / math.sqrt(3))
    drop = np.where(np.arange(12) % 2, 0.02, 0.22) * (flat / math.sqrt(3) - flat / 2) * 2.4
    ring = lambda q, y: np.stack([q * np.cos(a), np.broadcast_to(y, 12), q * np.sin(a)], 1)
    s = loft([ring(flat * 0.47, 0), ring(r, drop), ring(r, height - drop), ring(flat * 0.47, height)])
    return s - rod(hole, -0.01, height + 0.01) if hole else s


@lru_cache(None)
def stud(r, length, thread=0.0, foot=0.0, pitch=0.003, n=None):
    """A round bar on the origin along Y with turned grooves for the thread at the top and the foot."""
    p, d = [(0, 0)], 0.62 * pitch
    grooves = lambda a, b: [q for k in range(max(0, int((b - a) / pitch))) for q in ((r - d, a + pitch * (k + 0.5)), (r, a + pitch * (k + 1)))]
    p += [(r - d, 0), (r, d)]
    p += grooves(d, foot)
    p += grooves(length - thread, length - d * 1.2)
    p += [(r, length - d), (r - d, length), (0, length)]
    q = [p[0]]
    for a in p[1:]:
        if abs(a[0] - q[-1][0]) + abs(a[1] - q[-1][1]) > 1e-6 and (a[1] >= q[-1][1]):
            q.append(a)
    return lathe(q, n=n)


def hexagons(rows):
    """Skin over rows of (radius or spanner width, height, chamfer). A row with a chamfer is a hexagon."""
    a, odd = np.arange(12) * TAU / 12, np.arange(12) % 2
    loops = []
    for r, y, *c in rows:
        q = np.where(odd, r / 2, r / math.sqrt(3)) if c else np.full(12, r)
        h = y + c[0] * r * np.where(odd, 0.004, 0.041) if c else np.full(12, y)
        loops.append(np.stack([q * np.cos(a), h, q * np.sin(a)], 1))
    return loft(loops)


def threads(r, lo, hi, pitch=0.003):
    """Rows of a turned bar whose grooves pass for a thread."""
    n = int((hi - lo) / pitch)
    return [q for k in range(n) for q in ((r * 0.84, hi - pitch * (n - k - 0.4)), (r, hi - pitch * (n - k - 1)))]


@lru_cache(None)
def bolt(r, length, flat, head=None, thread=0.0, nut_at=None):
    """A hexagon bolt along Y with its head above the origin and its shank below. A nut may sit at the depth `nut_at`."""
    top, rows = head or r * 1.4, [(r * 0.75, -length), (r, r * 0.25 - length)]
    rows += threads(r, r * 0.25 - length, r * 0.25 - length + thread)
    if nut_at:
        rows += [(r, -nut_at - r * 1.6), (flat * 0.47, -nut_at - r * 1.6), (flat, -nut_at - r * 1.6, 1), (flat, -nut_at, 0), (r, -nut_at)]
    return hexagons(rows + [(r, 0), (flat, 0, 0), (flat, top, -1), (flat * 0.47, top)])


@lru_cache(None)
def nutted(r, below, above, flat, washer=0.0, thread=True):
    """A stud along Y with its nut on the origin, over a washer."""
    w, high = washer * 0.2, r * 1.7
    rows = [(r * 0.8, -below), (r, r * 0.2 - below), (r, 0)]
    if washer:
        rows += [(washer, 0), (washer, w)]
    rows += [(flat * 0.47, w), (flat, w, 1), (flat, w + high, -1), (flat * 0.47, w + high), (r, w + high)]
    rows += threads(r, w + high, above - r * 0.25) if thread else []
    return hexagons(rows + [(r, above - r * 0.2), (r * 0.8, above)])


# Joining, and the tidying that a triangle mesh needs


def combine(how, a, *others):
    scene = bpy.context.scene.collection
    made = []
    for s in (a, *others):
        mesh = bpy.data.meshes.new("operand")
        mesh.from_pydata(s.v.tolist(), [], s.t.tolist())
        mesh.attributes.new("n", "FLOAT_VECTOR", "CORNER").data.foreach_set("vector", s.n.astype("f4").ravel())
        o = bpy.data.objects.new("operand", mesh)
        scene.objects.link(o)
        made.append(o)
    for o in made[1:]:
        m = made[0].modifiers.new("join", "BOOLEAN")
        m.operation, m.solver, m.object = how, "MANIFOLD", o
    whole = made[0].evaluated_get(bpy.context.evaluated_depsgraph_get())
    mesh = whole.to_mesh()
    if not len(mesh.polygons):
        raise ValueError(f"Nothing is left after {how}")
    out = read(mesh)
    whole.to_mesh_clear()
    for o in made:
        mesh = o.data
        bpy.data.objects.remove(o)
        bpy.data.meshes.remove(mesh)
    return out


def read(mesh):
    """A solid from a Blender mesh whose corners carry their normals."""
    faces, corners = len(mesh.polygons), len(mesh.loops)
    v, n, f = np.empty(len(mesh.vertices) * 3, "f4"), np.empty(corners * 3, "f4"), np.empty(faces * 3, "f4")
    at, first, count = np.empty(corners, "i4"), np.empty(faces, "i4"), np.empty(faces, "i4")
    mesh.vertices.foreach_get("co", v)
    mesh.attributes["n"].data.foreach_get("vector", n)
    mesh.polygons.foreach_get("normal", f)
    mesh.polygons.foreach_get("loop_start", first)
    mesh.polygons.foreach_get("loop_total", count)
    mesh.loops.foreach_get("vertex_index", at)
    mesh.calc_loop_triangles()
    plain, home = np.empty(len(mesh.loop_triangles) * 3, "i4"), np.empty(len(mesh.loop_triangles), "i4")
    mesh.loop_triangles.foreach_get("loops", plain)
    mesh.loop_triangles.foreach_get("polygon_index", home)
    v, n, f = v.reshape(-1, 3).astype(float), unit(n.reshape(-1, 3).astype(float)), f.reshape(-1, 3).astype(float)
    c, of = split(v[at], first, count, f, plain.reshape(-1, 3), home)
    normal = n[c]
    # A tool leaves its own surface behind, seen from the other side.
    normal = np.where(((normal * f[of][:, None]).sum(-1) < 0)[..., None], -normal, normal)
    return Solid(v, at[c], normal)


def light(s, angle=1.0):
    """The same shape with as few triangles as its flat faces need."""
    mesh = bpy.data.meshes.new("light")
    mesh.from_pydata(s.v.tolist(), [], s.t.tolist())
    mesh.attributes.new("n", "FLOAT_VECTOR", "CORNER").data.foreach_set("vector", s.n.astype("f4").ravel())
    b = bmesh.new()
    b.from_mesh(mesh)
    bmesh.ops.dissolve_limit(b, angle_limit=math.radians(angle), use_dissolve_boundaries=False, verts=b.verts, edges=b.edges, delimit={"NORMAL"})
    b.to_mesh(mesh)
    b.free()
    out = read(mesh)
    bpy.data.meshes.remove(mesh)
    return out


def split(p, first, count, normal, plain, home):
    """Cut flat faces with any number of corners into triangles without slivers."""
    three, four = first[count == 3], first[count == 4]
    out, of = [three[:, None] + (0, 1, 2)], [np.nonzero(count == 3)[0]]
    if len(four):
        height = lambda a, b, c: np.linalg.norm(np.cross(p[b] - p[a], p[c] - p[a]), axis=1) * ((np.cross(p[b] - p[a], p[c] - p[a]) * normal[count == 4]).sum(1) > 0)
        q = four[:, None] + np.arange(4)
        one = np.minimum(height(*q[:, [0, 1, 2]].T), height(*q[:, [0, 2, 3]].T))
        two = np.minimum(height(*q[:, [0, 1, 3]].T), height(*q[:, [1, 2, 3]].T))
        best = (one >= two)[:, None]
        out += [np.where(best, q[:, [0, 1, 2]], q[:, [0, 1, 3]]), np.where(best, q[:, [0, 2, 3]], q[:, [1, 2, 3]])]
        of += [np.nonzero(count == 4)[0]] * 2
    for k in np.nonzero(count > 4)[0]:
        x, y, _ = frame(normal[k])
        q = p[first[k] : first[k] + count[k]]
        try:
            t = first[k] + fill([np.stack([(q - q[0]) @ x, (q - q[0]) @ y], 1)])
        except ValueError:
            t = np.zeros((0, 3), int)
        rim = first[k] + np.arange(count[k])
        used = {(a, b) for f in t.tolist() for a, b in zip(f, f[1:] + f[:1])}
        # A face thinner than the rounding stays as Blender cut it.
        if len(t) != count[k] - 2 or not used.issuperset(zip(rim.tolist(), np.roll(rim, -1).tolist())):
            t = plain[np.searchsorted(home, k) : np.searchsorted(home, k, "right")]
        out.append(t)
        of.append(np.full(len(t), k))
    return np.vstack(out), np.concatenate(of)


def join(first, *rest):
    return combine("UNION", first, *rest) if rest else first


def cut(solid, *tools):
    return combine("DIFFERENCE", solid, *tools) if tools else solid


def together(*solids):
    """Separate solids as one part. They must not touch."""
    o = np.cumsum([0] + [len(s.v) for s in solids])
    return Solid(np.vstack([s.v for s in solids]), np.vstack([s.t + k for s, k in zip(solids, o)]), np.vstack([s.n for s in solids]))


def tidy(s, short=1.5e-5, thin=1.5e-6):
    """Round to the numbers that are written, share equal points and remove triangles
    too thin to have an area, without opening the skin."""
    v = s.v.astype("f4")
    v[v == 0] = 0
    v, back = np.unique(v, axis=0, return_inverse=True)
    v, t, n = v.astype(float), [list(q) for q in back.ravel()[s.t].tolist()], [list(q) for q in s.n]
    uses = {}
    for k, q in enumerate(t):
        for i in q:
            uses.setdefault(i, set()).add(k)

    def drop(k):
        for i in t[k]:
            uses[i].discard(k)
        t[k] = None

    def put(k, q, c):
        t[k], n[k] = q, c
        for i in q:
            uses[i].add(k)

    def height(q):
        a, b, c = v[q[0]], v[q[1]], v[q[2]]
        long = max(np.linalg.norm(b - a), np.linalg.norm(c - b), np.linalg.norm(a - c))
        return np.linalg.norm(np.cross(b - a, c - a)) / max(long, 1e-30)

    def around(i):
        return {j for k in uses[i] for j in t[k]} - {i}

    # Triangles that lost a corner when equal points met.
    for k, q in enumerate(t):
        if len(set(q)) < 3:
            drop(k)
    p = v[np.array([q for q in t if q])]
    e = np.stack([np.linalg.norm(p[:, (i + 1) % 3] - p[:, i], axis=1) for i in range(3)], 1)
    live = [k for k, q in enumerate(t) if q]
    work = [live[k] for k in np.nonzero((e.min(1) < short) | (np.linalg.norm(np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0]), axis=1) / np.maximum(e.max(1), 1e-30) < thin))[0]]
    for _ in range(12):
        again = []
        for k in work:
            q = t[k]
            if not q:
                continue
            length = [np.linalg.norm(v[q[(i + 1) % 3]] - v[q[i]]) for i in range(3)]
            i = int(np.argmin(length))
            if length[i] < short:
                a, b = q[i], q[(i + 1) % 3]
                shared = uses[a] & uses[b]
                # Only two triangles may vanish, or the skin would pinch.
                if len(shared) == 2 and len(around(a) & around(b)) == 2:
                    for m in shared:
                        drop(m)
                    for m in list(uses[b]):
                        r, c = t[m], n[m]
                        drop(m)
                        put(m, [a if x == b else x for x in r], c)
                        again.append(m)
                    continue
            if height(q) >= thin:
                continue
            i = int(np.argmax(length))
            a, b, c = q[i], q[(i + 1) % 3], q[(i + 2) % 3]
            other = [m for m in uses[a] & uses[b] if m != k]
            if len(other) != 1:
                continue
            m = other[0]
            r = t[m]
            j = next(j for j in range(3) if r[j] not in (a, b))
            d = r[j]
            if uses[c] & uses[d]:
                # A point with three triangles around it can simply go.
                for x, y in ((a, b), (b, a)):
                    if len(uses[x]) == 3:
                        ring = [k, m, *(uses[x] - {k, m})]
                        base = next(z for z in ring if z not in (k,) and y in t[z] or z == ring[2])
                        flat = [w if w != x else (set(around(x)) - set(t[base])).pop() for w in t[base]]
                        c0 = n[base]
                        for z in ring:
                            drop(z)
                        put(base, flat, c0)
                        again.append(base)
                        break
                continue
            na, nb, nd = (n[m][r.index(x)] for x in (a, b, d))
            w = np.linalg.norm(v[c] - v[a]) / max(length[i], 1e-30)
            nc = unit(na * (1 - w) + nb * w)
            drop(k), drop(m)
            put(k, [a, d, c], [na, nd, nc])
            put(m, [d, b, c], [nd, nb, nc])
            again += [k, m]
        if not again:
            break
        work = again
    keep = [k for k, q in enumerate(t) if q]
    t, n = np.array([t[k] for k in keep]), np.array([n[k] for k in keep])
    used, back = np.unique(t, return_inverse=True)
    return Solid(v[used], back.reshape(-1, 3), n)


def flaws(v, t):
    """Everything that keeps a part from being a closed solid, as text."""
    out, v = [], np.asarray(v, "f4").astype(float)
    if not np.isfinite(v).all():
        return ["a point that isn't finite"]
    a, b = t.ravel(), np.roll(t, -1, 1).ravel()
    key, back = a * len(v) + b, b * len(v) + a
    name, count = np.unique(key, return_counts=True)
    if (count > 1).any():
        out.append(f"{(count > 1).sum()} edges used twice in one direction")
    open_ = ~np.isin(back, name)
    if open_.any():
        out.append(f"{open_.sum()} open edges, one at {v[a[open_][0]].round(4).tolist()}")
    if volume(v, t) <= 0:
        out.append("no positive volume")
    # Points in neighbouring cells of a grid.
    cell = np.floor(v / 2e-6).astype(np.int64)
    near = 0
    for shift in np.stack(np.meshgrid(*[[0, 1]] * 3), -1).reshape(-1, 3):
        c = (cell + shift) // 2
        order = np.lexsort(c.T)
        same = (c[order][1:] == c[order][:-1]).all(1) & (np.linalg.norm(v[order][1:] - v[order][:-1], axis=1) < 1e-6)
        near = max(near, int(same.sum()))
    if near:
        out.append(f"{near} points closer than 1e-6 that aren't shared")
    p = v[t]
    e = np.stack([np.linalg.norm(p[:, (i + 1) % 3] - p[:, i], axis=1) for i in range(3)], 1)
    h = np.linalg.norm(np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0]), axis=1) / np.maximum(e.max(1), 1e-30)
    if (h < 1e-7).any():
        out.append(f"{(h < 1e-7).sum()} triangles without area, one at {p[np.argmin(h), 0].round(4).tolist()}")
    return out
