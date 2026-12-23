"""Look for broken vessels and stray or missing parts in the insides.

blender -b --python Art/Body/check.py -- <Assets/Body> [folder for pictures]

With a folder it also writes cross-sections through each body, one colour for
each tissue.
"""
import os
import struct
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from parts import TISSUES  # noqa: E402

SECTIONS = "head neck chest belly hips l_arm r_arm l_fore r_fore l_hand r_hand l_thigh r_thigh l_calf r_calf l_foot r_foot".split()
CELL, EYE = 0.002, 1.58
TRUNK = (0, -0.122, -0.288, -0.509, -0.688)  # Middle of each trunk section below the eye.
SPACED = 5  # Rows of one centimetre.
COLOURS = dict(skin=(230, 180, 150), fat=(245, 215, 140), muscle=(170, 60, 55), tendon=(120, 220, 190), artery=(255, 30, 40), bone=(255, 250, 225), nerve=(255, 240, 0),
               spinal=(255, 200, 0), brain=(235, 150, 150), airway=(150, 200, 180), heart=(225, 40, 60), liver=(140, 60, 50), stomach=(240, 170, 130), spleen=(150, 70, 110),
               bowel=(210, 130, 90), bladder=(220, 175, 100), vein=(70, 70, 255), womb=(201, 105, 124))


def read(path):
    b = open(path, "rb").read()
    assert b[:4] == b"HTIS" and struct.unpack_from("<I", b, 4)[0] == 1, path
    count, o, names, kinds = struct.unpack_from("<I", b, 8)[0], 12, ["none"], [0]
    for _ in range(count):
        kinds.append(b[o]), names.append(b[o + 2 : o + 2 + b[o + 1]].decode())
        o += 2 + b[o + 1]
    low, size, runs = struct.unpack_from("<3i", b, o), struct.unpack_from("<3I", b, o + 12), struct.unpack_from("<I", b, o + 24)[0]
    length, value = np.frombuffer(b, "<u2", runs, o + 28), np.frombuffer(b, "<u2", runs, o + 28 + 2 * runs)
    return names, np.array(kinds), np.array(low), np.repeat(value, length).reshape(size)


def picture(path, image):
    import bpy

    h, w = image.shape[:2]
    p = np.ones((h, w, 4), "f4")
    p[..., :3] = image[::-1] / 255
    i = bpy.data.images.new("slice", w, h)
    i.pixels.foreach_set(p.ravel())
    i.filepath_raw, i.file_format = path, "PNG"
    i.save()


def main(folder, pictures=None):
    faults = 0
    for who in ("man", "woman"):
        names, kinds, low, cells = read(os.path.join(folder, who + ".tissue"))
        x, y, z = np.nonzero(cells)
        value = cells[x, y, z]
        part, piece = value >> 11, value & 2047
        row = y // SPACED
        print(who, len(names) - 1, "parts,", len(value), "cells")
        # Main vessels run the length of the neck and every long limb section.
        # One empty row is only the slant where two sections meet.
        for kind in ("artery", "vein"):
            on = kinds[piece] == TISSUES.index(kind)
            for s in (1, 5, 6, 7, 8, 11, 12, 13, 14):
                mine = part == s
                have = np.unique(row[mine & on])
                if len(have) == 0 or (np.diff(have) > 2).any():
                    faults += 1
                    print(who, "GAP", kind, SECTIONS[s], have.tolist())
        # Nothing of the trunk lies far from its section.
        high = (y + low[1]) * CELL - EYE
        for s, middle in enumerate(TRUNK):
            far = (part == s) & (np.abs(high - middle) > 0.25)
            for i in np.unique(piece[far]):
                faults += 1
                print(who, "STRAY", names[i], "in", SECTIONS[s], int((far & (piece == i)).sum()), "cells")
        volume = np.bincount(kinds[piece], minlength=len(TISSUES)) * CELL**3 * 1e6
        for i, k in enumerate(TISSUES):
            if i and volume[i] == 0 and (k != "womb" or who == "woman"):
                faults += 1
                print(who, "MISSING", k)
        print(who, "ml:", ", ".join(f"{k} {v:.0f}" for k, v in zip(TISSUES, volume) if v))
        if pictures:
            os.makedirs(pictures, exist_ok=True)
            colour = np.array([COLOURS.get(k, (0, 0, 0) if k == "air" else (190, 120, 170)) for k in TISSUES], "u1")
            for h in (1.50, 1.40, 1.27, 1.10, 0.92, 0.70, 0.30):
                picture(os.path.join(pictures, f"{who}-{h:.2f}.png"), colour[kinds[cells[:, round(h / CELL) - low[1], :] & 2047]].transpose(1, 0, 2))
    if faults:
        raise SystemExit(f"{faults} faults")


main(*sys.argv[sys.argv.index("--") + 1 :])
