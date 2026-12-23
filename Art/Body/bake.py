"""Write one fitted arm as a game asset, in game axes: X right, Y up, -Z ahead.

blender -b --python Art/Body/bake.py -- <fit.npz> <arm.npz> <out.body>
"""
import struct
import sys

import numpy as np

DIGITS = ("thumb", "index", "middle", "ring", "little")
MAGIC, VERSION = b"HBDY", 1


def game(v):
    v = np.asarray(v, float)
    return np.stack([-v[..., 0], v[..., 2], v[..., 1]], -1)


def unit(v):
    return v / np.linalg.norm(v)


def main(fit, arm, out):
    fit, arm = np.load(fit), np.load(arm)
    o = bytearray(MAGIC + struct.pack("<I", VERSION))
    put = lambda a, t: o.extend(np.asarray(a, t).tobytes())
    count = lambda n: o.extend(struct.pack("<I", n))

    # Joints, near to far, and the axis each one closes around. A positive
    # turn bends the elbow up and forward and closes the fingers on the palm.
    shoulder, elbow, wrist = game(arm["arm"])
    knuckles = {d: game(arm[f"digit:{d}"]) for d in DIGITS}
    palm = np.mean([knuckles[d][0] for d in DIGITS[1:]], 0)
    side = game(arm["side"])
    down = unit(palm - wrist)
    inward = np.cross(side, down)
    inward = unit(inward * np.sign(inward @ [-1, 0, 0]))
    joints = []
    fore = unit(wrist - elbow)
    hinge = game(arm["hinge"])
    hinge = unit(hinge - fore * (hinge @ fore))
    hinge *= np.sign(np.cross(hinge, fore) @ [0, 0, -1])
    joints.append((shoulder, unit(np.cross(unit(elbow - shoulder), [0, 0, -1]))))
    joints.append((elbow, hinge))
    joints.append((wrist, unit(np.cross(down, inward))))
    for d in DIGITS:
        for k in range(3):
            a, b = knuckles[d][k], knuckles[d][k + 1]
            along = unit(b - a)
            toward = inward if d != "thumb" else unit(palm - a + 0.6 * inward)
            joints.append((a, unit(np.cross(along, toward - along * (toward @ along)))))
    count(len(joints))
    for at, axis in joints:
        put(at, "<f4"), put(axis, "<f4")
    put([knuckles[d][3] for d in DIGITS], "<f4")

    kind, owner = arm["kind"], arm["owner"]
    cell = float(arm["cell"])
    low = arm["low"]
    # Skin never lies straight on muscle. Where the fit left no room, the
    # outermost cell of the muscle becomes the thin fat that parts them.
    skin = np.pad(kind == 1, 1)
    beside = np.zeros(kind.shape, bool)
    for axis in range(3):
        for way in (-1, 1):
            beside |= np.roll(skin, way, axis)[1:-1, 1:-1, 1:-1]
    bare = beside & (kind == 3)
    print("PARTED", int(bare.sum()), "of", int((kind == 3).sum()), "muscle cells")
    kind, owner = np.where(bare, 2, kind), np.where(bare, 0, owner)
    # Blender (x, y, z) becomes (-x, z, y): flip the first axis, swap the rest.
    turn = lambda a: np.flip(a, 0).transpose(0, 2, 1)
    kind, owner = turn(kind), turn(owner)
    corner = np.array([-(low[0] + cell * kind.shape[0]), low[2], low[1]])
    # Only the arm and shoulder. The torso waits for the full body.
    keep = int(max(0, np.floor((0.095 - corner[0]) / cell)))
    kind, owner = kind[keep:], owner[keep:]
    corner[0] += keep * cell
    used = np.unique(owner)
    names = [str(n) for n in arm["names"]]
    table = np.zeros(256, np.uint8)
    table[used] = np.arange(len(used))
    owner = table[owner]
    count(len(used))
    klass = [int(np.bincount(kind[owner == i]).argmax()) if i else 0 for i in range(len(used))]
    for i, u in enumerate(used):
        n = names[u].encode()
        o.append(klass[i]), o.append(len(n)), o.extend(n)
    put(corner, "<f4"), put([cell], "<f4"), put(kind.shape, "<u4")
    flat = kind.astype(np.uint16).ravel() | owner.astype(np.uint16).ravel() << 8
    edge = np.flatnonzero(np.r_[True, flat[1:] != flat[:-1]])
    run, value = np.diff(np.r_[edge, len(flat)]), flat[edge]
    n = -(-run // 65535)
    value = np.repeat(value, n)
    length = np.full(len(value), 65535)
    length[np.cumsum(n) - 1] = run - (n - 1) * 65535
    count(len(value)), put(length, "<u2"), put(value, "<u2")

    v = game(fit["skin"])
    tri = np.array([t for f in fit["skin_faces"].tolist() for t in ([f[0], f[1], f[2]], [f[0], f[2], f[3]]) if t[2] >= 0])
    count(len(v)), put(v, "<f4"), count(len(tri)), put(tri, "<u4")
    open(out, "wb").write(o)
    print("BAKE", out.rsplit("/", 1)[-1], len(o) // 1024, "KB,", kind.shape, "cells,", len(value), "runs,", len(used) - 1, "structures,", len(v), "vertices")


main(*sys.argv[sys.argv.index("--") + 1 :])
