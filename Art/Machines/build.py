"""Build machines from their sizes.

blender -b --python Art/Machines/build.py -- engine winch

Writes <name>.blend here and Assets/Machines/<name>.machine for the game. It
refuses a part that isn't a closed solid. README.md describes both files.
"""
import json
import os
import struct
import sys

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from shapes import *  # noqa: E402, F403

ASSETS = os.path.join(HERE, "..", "..", "Assets", "Machines")
KINDS = ("fixed", "turn", "slide", "link", "stretch", "free")
# Kilograms in a cubic metre and the bare colour.
MATERIALS = {"cast iron": (7200, 0x6B6A68), "steel": (7850, 0xA9ABAE), "bronze": (8800, 0xB08A45), "ceramic": (2400, 0xE9E3D3), "copper": (8960, 0xC0703F),
             "petrol": (740, 0xC79A3A), "wood": (700, 0x9A6B3C), "leather": (950, 0x6B4226), "rubber": (1200, 0x1B1B1C)}
GREEN, RED, BLACK, GREY = 0x1E3B2A, 0x6A1C16, 0x212224, 0x3B3D40


class Machine:
    def __init__(self, name):
        self.name, self.parts = name, []
        spec = json.load(open(os.path.join(HERE, name + ".json"), encoding="utf-8"))
        self.sizes, self.joints = spec["sizes"], spec["joints"]

    def __getitem__(self, size):
        return self.sizes[size]

    def at(self, joint):
        return next(j["at"] for j in self.joints if j["name"] == joint)

    def part(self, name, material, solid, joint="frame", paint=0, whole=False):
        full = tidy(solid)
        few = tidy(light(full))
        self.parts.append((name, material, joint, paint, whole, full if flaws(few.v, few.t) else few))


# The engine

BOLTS = (-0.150, -0.068, 0.068, 0.104)  # Along the joint between bed and crankcase.
WALL = (-0.182, 0.121, -0.087, 0.087)  # Outside of the crankcase.
ROOM = (-0.170, 0.109, -0.075, 0.075)  # Inside of the crankcase.
STUD = 0.058  # Head studs stand at this distance on both axes.
TAPPET = 0.058  # The cams run outside the webs of the crank.
SIDES = (1, -1)
CORNERS = [(x, z) for x in SIDES for z in SIDES]


def engine(m):
    casing(m)
    cylinder(m)
    head(m)
    plug(m)
    valves(m)
    camshaft(m)
    crankshaft(m)
    for s, name in ((1, "front"), (-1, "rear")):
        flywheel(m, s, name)
    piston(m)
    connecting_rod(m)
    carburettor(m)
    tank(m)
    exhaust(m)
    magneto(m)
    starting_handle(m)
    clutch(m)


def casing(m):
    y0, x1, y1 = m["crank height"], m["cam x"], m["cam y"]
    skin = [(0.055, 0), (0.055, 0.021, 0.004), (0.013, 0.021, 0.014), (0, 0.326, 0.003), (0.020, 0.326, 0.002), (0.020, 0.354, 0.002), (0, 0.354, 0.003),
            (0, 0.444, 0.005), (0.016, 0.448, 0.002), (0.016, 0.462, 0.0015), (-0.02, 0.462)]
    shell = molding(WALL, skin, 0.022, 5)
    outside = [boss(0.046, 0.087 * s, 0.124 * s, 0.012, 0.002, at=(0, y0, 0), axis=Z) for s in SIDES]
    outside += [boss(0.021, 0.087 * s, 0.101 * s, 0.006, 0.0012, at=(x1, y1, 0), axis=Z) for s in SIDES]
    outside += [boss(0.0155, 0.462, 0.474, 0.005, 0.0012, at=(x1, 0, TAPPET * s)) for s in SIDES]
    outside += [boss(0.010, 0.087, 0.1012, 0.003, at=(x1 + 0.0335 * s, y1, 0), axis=Z) for s in SIDES]
    outside += [boss(0.0095, y0 + 0.0455, y0 + 0.050, 0.002, at=(0, 0, 0.108 * s)) for s in SIDES]
    outside += [boss(0.015, 0.124, 0.134, 0.005, at=(0, 0.250, 0), axis=X)]
    room = molding(ROOM, [(-0.066, 0.229), (0, 0.229, 0.065), (0, 0.446, 0.006), (-0.03, 0.446)], 0.016, 5, 15)
    under = molding(ROOM, [(0.026, -0.01), (0.002, 0.040, 0.03), (0, 0.212, 0.060), (-0.066, 0.212)], 0.016, 5, 15)
    inside = [boss(0.040, 0.075 * s, 0.068 * s, 0.004, 0.001, at=(0, y0, 0), axis=Z) for s in SIDES]
    inside += [boss(0.0135, 0.446, 0.431, 0.004, 0.001, at=(STUD * a, 0, STUD * b)) for a, b in CORNERS]
    bolts = [(x, 0.0975 * s) for x in BOLTS for s in SIDES] + [(x, 0.045 * s) for x in (0.1315, -0.1925) for s in SIDES]
    feet = [(x, 0.1095 * s) for x in (-0.2045, 0.1435) for s in SIDES]
    tools = [rod(0.028, -0.2, 0.2, (0, y0, 0), Z), rod(0.0145, -0.2, 0.2, (x1, y1, 0), Z), rod(0.0667, 0.44, 0.48, n=96)]
    tools += [rod(0.011, 0.43, 0.48, (x1, 0, TAPPET * s)) for s in SIDES]
    tools += [rod(0.006, 0.438, 0.48, (STUD * a, 0, STUD * b)) for a, b in CORNERS]
    tools += [rod(0.004, 0.3, 0.37, (x, 0, z)) for x, z in bolts] + [rod(0.006, -0.01, 0.05, (x, 0, z)) for x, z in feet]
    tools += [rod(0.009, 0.1, 0.15, (0, 0.250, 0), X), prism(oblong(0.381, 0.421, -0.040, 0.040, 0.010), -0.2, -0.16, X)]
    tools += [rod(0.003, -0.2, -0.17, (0, y, z), X) for y, z in DOOR] + [rod(0.004, 0.11, 0.13, (0, y, z), X) for y, z in SHELF]
    tools += [rod(0.003, 0.08, 0.11, (x1 + 0.0335 * s, y1, 0), Z) for s in SIDES]
    oil = [rod(0.0035, y0 + 0.02, y0 + 0.055, (0, 0, 0.108 * s)) for s in SIDES]
    whole = cut(join(cut(join(shell, *outside), room, under), *inside), *tools, *oil)
    m.part("bed", "cast iron", ground(whole, -1, y0), paint=GREEN)
    m.part("crankcase", "cast iron", ground(whole, y0, 1), paint=GREEN)
    m.part("crankcase bolts", "steel", together(*[bolt(0.004, 0.0370, 0.013, nut_at=0.028).moved(x, 0.354, z) for x, z in bolts]))
    m.part("holding-down bolts", "steel", together(*[nutted(0.006, 0.021, 0.026, 0.019, 0.0125).moved(x, 0.021, z) for x, z in feet]))
    for s, name in ((1, "front"), (-1, "rear")):
        ends = sorted((0.0665 * s, 0.1255 * s))
        bush = cut(rod(0.028, *ends, (0, y0, 0), Z, edge=0.0008, hole=m["journal radius"] + 5e-5), oil[SIDES.index(s)])
        for half, a, b in (("lower", -1, y0), ("upper", y0, 1)):
            m.part(f"{name} main bearing, {half} half", "bronze", ground(bush, a, b))
        ends = sorted((0.0752 * s, 0.1008 * s))
        m.part(f"{name} cam bearing", "bronze", rod(0.0145, *ends, (x1, y1, 0), Z, edge=0.0005, hole=0.01105))
        cup = lathe([(0.0014, 0.042), (0.0035, 0.042), (0.0035, 0.050), (0.0065, 0.050), (0.0065, 0.054), (0.0105, 0.056, 0.001), (0.0105, 0.076, 0.001), (0.0092, 0.076), (0.0092, 0.0575, 0.001), (0.0014, 0.056)], (0, y0, 0.108 * s))
        lid = lathe([(0, 0.0745), (0.0090, 0.0745), (0.0090, 0.0762), (0.0112, 0.0762, 0.0005), (0.0112, 0.0790, 0.001), (0.0030, 0.0810, 0.002), (0.0030, 0.0840, 0.001), (0, 0.0840)], (0, y0, 0.108 * s))
        m.part(f"{name} oil cup", "bronze", cup)
        m.part(f"{name} oil cup lid", "bronze", lid)
        m.part(f"{'exhaust' if s < 0 else 'intake'} tappet guide", "bronze", rod(0.011, 0.439, 0.482, (x1, 0, TAPPET * s), edge=0.0008, hole=0.0076))
    m.part("drain plug", "steel", (rod(0.009, 0.112, 0.1355) + nut(0.017, 0.008).moved(y=0.1345)).laid((0, 0.250, 0), X))
    door = prism(oblong(0.366, 0.436, -0.058, 0.058, 0.010), -0.1905, -0.1822, X, edge=0.0015)
    door = cut(door + boss(0.012, -0.1905, -0.195, 0.003, at=(0, 0.401, 0), axis=X), rod(0.0055, -0.2, -0.18, (0, 0.401, 0), X), *[rod(0.003, -0.2, -0.18, (0, y, z), X) for y, z in DOOR])
    m.part("cam cover", "cast iron", door, paint=GREEN)
    m.part("cam cover screws", "steel", together(*[bolt(0.003, 0.016, 0.010).laid((-0.1905, y, z), -X) for y, z in DOOR]))
    breather = lathe([(0.0040, 0.1830), (0.0055, 0.1830), (0.0055, 0.2080), (0.0125, 0.2080, 0.001), (0.0125, 0.2150), (0.0140, 0.2150), (0.0140, 0.2180, 0.004), (0.0100, 0.2215, 0.002), (0, 0.2215), (0, 0.2195), (0.0095, 0.2195), (0.0112, 0.2165), (0.0112, 0.2095), (0.0040, 0.2095)], (0, 0.401, 0), -X)
    m.part("breather", "bronze", breather)


DOOR = [(0.401 + 0.028 * a, 0.050 * b) for a, b in CORNERS]
SHELF = [(0.401 + 0.027 * a, 0.042 * b) for a, b in CORNERS]


def fins(inner, outer, low, high, count, root=0.0040, tip=0.0024):
    """Points of cooling fins along a barrel, from below."""
    out, pitch = [], (high - low) / count
    for k in range(count):
        y = low + pitch * (k + 0.5)
        out += [(inner, y - root / 2, 0.003), (outer, y - tip / 2), (outer, y + tip / 2), (inner, y + root / 2, 0.003)]
    return out


def cylinder(m):
    r, deck, wall, fin = m["bore"] / 2, m["deck height"], m["liner wall"], m["fin radius"]
    out, body = r + wall, r + wall + m["barrel wall"]
    skin = [(out, 0.4465), (0.0665, 0.4465, 0.001), (0.0665, 0.4622), (fin, 0.4622, 0.001), (fin, 0.4770, 0.003), (body, 0.4800, 0.005)]
    skin += fins(body, fin, 0.4860, 0.6800, 12)
    skin += [(body, 0.6850, 0.004), (fin, 0.6865, 0.002), (fin, deck, 0.001), (out + 0.004, deck), (out + 0.004, deck - 0.008), (out, deck - 0.008)]
    holes = [rod(0.0066, 0.4, 0.9, (STUD * a, 0, STUD * b), n=12) for a, b in CORNERS]
    m.part("barrel", "cast iron", cut(lathe(skin, n=48), *holes), paint=GREY)
    m.part("liner", "cast iron", lathe([(r + 0.0015, 0.4490), (out, 0.4490), (out, deck - 0.008), (out + 0.004, deck - 0.008), (out + 0.004, deck), (r, deck), (r, 0.4535)], n=96))
    gasket = [(r + 0.0008, deck), (fin - 0.001, deck), (fin - 0.001, deck + 0.0015), (r + 0.0008, deck + 0.0015)]
    m.part("head gasket", "copper", cut(lathe(gasket, n=96), *holes))
    top = deck + 0.100
    bars = nutted(0.006, 0.361, 0.024, 0.019, 0.0125).moved(y=top)
    m.part("head studs", "steel", together(*[bars.moved(STUD * a, 0, STUD * b) for a, b in CORNERS]))


def spark_line(m):
    """The middle of the spark gap and the direction out along the plug."""
    return np.array([m["spark x"], m["spark y"], 0]), np.array([-math.cos(0.36), math.sin(0.36), 0])


def seat_radius(m):
    return m["valve radius"] - 0.003


def port(m, x, to):
    """The way of the gas from a valve to the outside."""
    roof = m["deck height"] + m["chamber height"]
    path = bend([(x, roof - 0.004, 0), (x, 0.760, 0), to], 0.024, 11)
    # A little wider at the valve, so that the stem costs no flow.
    far = np.clip(np.linalg.norm(path - path[0], axis=1) / 0.04, 0, 1)
    return tube(path, seat_radius(m) * (1 - far) + m["port radius"] * far, n=36)


def head(m):
    r, deck, fin = m["bore"] / 2, m["deck height"] + 0.0015, m["fin radius"]
    roof, top, body = m["deck height"] + m["chamber height"], m["deck height"] + 0.100, 0.073
    a, b, seat = m["intake valve x"], m["exhaust valve x"], seat_radius(m)
    skin = [(r, deck), (fin, deck, 0.001), (fin, deck + 0.0125, 0.002), (body, deck + 0.0140, 0.004)]
    skin += fins(body, fin, 0.7185, 0.7845, 5)
    skin += [(body, 0.7870, 0.004), (fin, 0.7885, 0.002), (fin, top, 0.002), (0, top), (0, roof), (r, roof, 0.0025)]
    spot, out = spark_line(m)
    more = [rod(0.0245, 0.05, 0.1015, (0, 0.760, 0), X), prism(FLANGE + (0.760, 0), 0.0985, 0.1100, X, edge=0.0012)]
    more += [rod(0.0245, 0.04, 0.1015, (b, 0.760, 0), -Z), prism(FLANGE[:, ::-1] + (b, 0.760), -0.1100, -0.0985, Z, edge=0.0012)]
    # The boss for the plug ends above the joint with the barrel.
    more += [cut(rod(0.0185, 0.016, 0.0265, spot, out, edge=0.001), rod(0.13, 0.6, deck + 0.0006))]
    tools = [port(m, a, (0.13, 0.760, 0)), port(m, b, (b, 0.760, -0.13))]
    for x in (a, b):
        tools += [rod(0.0225, roof - 0.01, roof + 0.010, (x, 0, 0)), rod(0.0075, 0.75, 0.82, (x, 0, 0))]
    tools += [rod(0.0066, 0.69, 0.81, (STUD * p, 0, STUD * q)) for p, q in CORNERS]
    tools += [rod(0.007, 0.002, 0.03, spot, out), rod(0.0155, 0.0265, 0.09, spot, out)]
    tools += [rod(0.004, top - 0.018, top + 0.01, (m["rocker shaft x"], 0, 0.021 * s)) for s in SIDES]
    tools += [rod(0.004, 0.0975, 0.12, (0, 0.760, 0.034 * s), X) for s in SIDES] + [rod(0.004, 0.0975, 0.12, (b + 0.034 * s, 0.760, 0), -Z) for s in SIDES]
    m.part("head", "cast iron", cut(join(lathe(skin, n=48), *more), *tools), paint=GREY)
    for x, name in ((a, "intake"), (b, "exhaust")):
        lip = roof + 0.02032
        m.part(f"{name} valve seat", "bronze", lathe([(0.0225, roof), (0.0225, roof + 0.010), (seat, roof + 0.010), (seat, lip - seat), (0.02032, roof)], (x, 0, 0)))
        m.part(f"{name} valve guide", "bronze", lathe([(0.00408, 0.7640), (0.0058, 0.7640), (0.0075, 0.7690), (0.0075, 0.8125), (0.0060, 0.8145), (0.00408, 0.8145)], (x, 0, 0)))


FLANGE = hull([(0, 0, 0.026), (0, 0.034, 0.0095), (0, -0.034, 0.0095)])  # Two bolts on either side of a port.


def plug(m):
    spot, out = spark_line(m)
    lay = lambda s: s.laid(spot, out, -Y)
    shell = lathe([(0.0056, 0.0065), (0.0064, 0.0065), *[q for k in range(9) for q in ((0.0070, 0.0075 + 0.0019 * k), (0.0063, 0.00845 + 0.0019 * k))], (0.0063, 0.0282), (0.0125, 0.0282),
                   (0.0125, 0.0300, 0.0005), (0.0108, 0.0300), (0.0108, 0.0405), (0.0102, 0.0440, 0.001), (0.0084, 0.0445), (0.0084, 0.0320), (0.0056, 0.0285)])
    ring = cut(nut(0.0215, 0.0095), rod(0.0095, -0.01, 0.02)).moved(y=0.0295)
    strap = [q for q in bend([(0.0060, 0.0085, 0), (0.0060, -0.0010, 0), (-0.0014, -0.0010, 0)], 0.0020, 20)]
    strap = loft(sweep(strap, oblong(-0.0013, 0.0013, -0.0006, 0.0006, 0.0003, 2), Z))
    m.part("spark plug shell", "steel", lay(join(shell, ring, strap)))
    m.part("spark plug gasket", "copper", lay(rod(0.0118, 0.0265, 0.0282, edge=0.0004, hole=0.0070)))
    ribs = [q for k in range(4) for q in ((0.0079, 0.0500 + 0.0048 * k, 0.0008), (0.0066, 0.0524 + 0.0048 * k, 0.0010))]
    porcelain = [(0.00125, 0.0045), (0.0026, 0.0045, 0.0006), (0.0046, 0.0230), (0.0054, 0.0285), (0.0082, 0.0320), (0.0082, 0.0442), (0.0079, 0.0470, 0.001), *ribs, (0.0052, 0.0745, 0.002), (0.0050, 0.0780, 0.0006), (0.00125, 0.0780)]
    m.part("spark plug insulator", "ceramic", lay(lathe(porcelain)))
    m.part("centre electrode", "steel", lay(rod(0.00125, 0.0004, 0.0860, edge=0.0002)))
    m.part("spark plug terminal", "bronze", lay(lathe([(0.00125, 0.0780), (0.0045, 0.0780), (0.0045, 0.0800), (0.0030, 0.0805), (0.0030, 0.0860), (0.0046, 0.0865), (0.0046, 0.0915, 0.001), (0, 0.0915), (0, 0.0860), (0.00125, 0.0860)])))


def lifts(m):
    """How far each tappet rises, from the two arms of its rocker."""
    return {n: m["valve lift"] * m["rocker arm"] / (m[f"{n} valve x"] - m["rocker shaft x"]) for n in ("intake", "exhaust")}


def cam_outline(m, name, n=128):
    """What a flat tappet leaves of the cam. The support function is the lift."""
    opens, closes, lift = m[f"{name} opens"], m[f"{name} closes"], lifts(m)[name]
    # The tappet stands above the shaft and the shaft turns half as fast.
    half, mid = (closes - opens) / 4, math.pi / 2 - (opens + closes) / 4
    a = np.arange(n) * TAU / n
    d = (a - mid + math.pi) % TAU - math.pi
    on, k = np.abs(d) < half, math.pi / (2 * half)
    p = m["cam base"] + np.where(on, lift * np.cos(k * d) ** 2, 0)
    q = np.where(on, -lift * k * np.sin(2 * k * d), 0)
    bow = m["cam base"] + lift - 2 * lift * k * k
    if bow < 0.002:
        raise ValueError(f"The {name} cam comes to a point, so no flat tappet could follow it. Its nose has a radius of {bow * 1000:.1f} mm")
    return np.stack([p * np.cos(a) - q * np.sin(a), p * np.sin(a) + q * np.cos(a)], 1)


def camshaft(m):
    x, y, foot = m["cam x"], m["cam y"], m["cam y"] + m["cam base"]
    bar = [(0, -0.1555), (0.011, -0.1555, 0.001), (0.011, 0.1005, 0.0008), (0.0065, 0.1005), (0.0065, 0.1580, 0.0005), (0, 0.1580)]
    solid = [lathe(bar, (x, y, 0), Z)] + [rod(0.0145, *sorted((0.0660 * s, 0.0746 * s)), (x, y, 0), Z, edge=0.0006) for s in SIDES]
    for s, name in ((1, "intake"), (-1, "exhaust")):
        solid.append(prism(cam_outline(m, name) + (x, y), TAPPET * s - 0.007, TAPPET * s + 0.007, edge=0.0004))
        solid.append(rod(0.0165, *sorted((0.0440 * s, 0.0520 * s)), (x, y, 0), Z, edge=0.001))
    m.part("camshaft", "steel", cut(join(*solid), key(x, y + 0.011, -0.1500, -0.1290)), "cam", whole=True)
    m.part("cam gear key", "steel", key(x, y + 0.011, -0.1500, -0.1290), "cam")
    small, large, size = int(m["timing gear teeth"]), int(m["cam gear teeth"]), m["timing gear module"]
    line = math.atan2(y - m["crank height"], x)
    teeth = lambda n, a, at: turned_outline(gear(n, size, play=0.0002), a, at)
    ring = prism(teeth(large, line + math.pi + math.pi / large, (x, y)), -0.1480, -0.1320, holes=[circle(0.0660, 72, (x, y))])
    web = lathe([(0.01105, -0.1510), (0.0190, -0.1510, 0.001), (0.0190, -0.1430, 0.003), (0.0600, -0.1430, 0.003), (0.0640, -0.1465, 0.001), (0.0680, -0.1465), (0.0680, -0.1335), (0.0640, -0.1335, 0.001), (0.0600, -0.1370, 0.003), (0.0190, -0.1370, 0.003), (0.0190, -0.1290, 0.001), (0.01105, -0.1290)], (x, y, 0), Z)
    holes = [rod(0.0125, -0.16, -0.12, (x + 0.040 * math.cos(a), y + 0.040 * math.sin(a), 0), Z) for a in np.arange(5) * TAU / 5 + 0.3]
    m.part("cam gear", "bronze", cut(ring + web, key(x, y + 0.011, -0.16, -0.12), *holes), "cam")
    hub = prism(teeth(small, line, (0, m["crank height"])), -0.1480, -0.1320, holes=[circle(m["journal radius"], 64, (0, m["crank height"]))])
    m.part("timing gear", "steel", hub, "crank")
    for s, name in ((1, "intake"), (-1, "exhaust")):
        tappet = [(0, foot), (0.0155, foot, 0.0003), (0.0155, foot + 0.0045, 0.0010), (0.0075, foot + 0.0060, 0.003), (0.0075, 0.4920, 0.0008), (0.0052, 0.4920), (0.0052, 0.4840, 0.003), (0, 0.4840)]
        m.part(f"{name} tappet", "steel", lathe(tappet, (x, 0, TAPPET * s)), f"{name} tappet", whole=True)
        bar = [(0, 0.4841), (0.0030, 0.4841), (0.0050, 0.4870, 0.002), (0.0050, 0.4940, 0.001), (0.0040, 0.4970), (0.0040, 0.8500), (0.0062, 0.8545, 0.002), (0.0088, 0.8590, 0.002), (0.0088, 0.8680, 0.0006), (0.0068, 0.8680, 0.0004), (0.0068, 0.8650, 0.001), (0, 0.8650)]
        m.part(f"{name} pushrod", "steel", lathe(bar, (x, 0, TAPPET * s)), f"{name} tappet", whole=True)


def key(x, y, lo, hi, wide=0.004, deep=0.002, high=0.002):
    """A square key half in a shaft, whose top is at y."""
    return box((x - wide / 2, y - deep, min(lo, hi)), (x + wide / 2, y + high, max(lo, hi)))


def valves(m):
    px, py, roof = m["rocker shaft x"], m.at("intake rocker")[1], m["deck height"] + m["chamber height"]
    rv, rs, lift = m["valve radius"], m["valve stem radius"], m["valve lift"]
    top = roof + 0.070
    post = prism(hull([(px, py, 0.0150), (px - 0.013, top + 0.008, 0.007), (px + 0.013, top + 0.008, 0.007)]), -0.0060, 0.0060, edge=0.0012, steps=2)
    foot = block((px - 0.0225, top, -0.031), (px + 0.0225, top + 0.0085, 0.031), 0.007, 0.0012)
    stand = cut(join(post, foot), rod(0.008, -0.02, 0.02, (px, py, 0), Z), *[rod(0.004, top - 0.01, top + 0.02, (px, 0, 0.021 * s)) for s in SIDES])
    m.part("rocker pedestal", "cast iron", stand, paint=GREEN)
    m.part("rocker pedestal bolts", "steel", together(*[bolt(0.004, 0.0265, 0.013).moved(px, top + 0.0085, 0.021 * s) for s in SIDES]))
    shaft = join(rod(0.008, -0.0735, 0.0735, (px, py, 0), Z, edge=0.0008), *[rod(0.0125, *sorted((0.0664 * s, 0.0690 * s)), (px, py, 0), Z, edge=0.0005) for s in SIDES], rod(0.0014, -0.0125, 0.0125, (px, py, 0.0712), Y), rod(0.0014, -0.0125, 0.0125, (px, py, -0.0712), Y))
    m.part("rocker shaft", "steel", shaft)
    for s, name in ((1, "intake"), (-1, "exhaust")):
        x, valve, spring_, rocker = m[f"{name} valve x"], f"{name} valve", f"{name} spring", f"{name} rocker"
        body = [(0, roof - 0.0015), (rv - 0.0004, roof - 0.0015), (rv, roof - 0.0011), (rv, roof + 0.0002), (rv - 0.0028, roof + 0.0030), (0.0125, roof + 0.0046, 0.004), (rs, roof + 0.0150, 0.012), (rs, 0.8516), (0.0033, 0.8516), (0.0033, 0.8534), (rs, 0.8534), (rs, py - 0.008, 0.0006), (0, py - 0.008)]
        m.part(valve, "steel", lathe(body, (x, 0, 0), step=18), valve, whole=True)
        collar = [(0.0059, 0.8460), (0.0096, 0.8460, 0.0005), (0.0096, 0.8500), (0.0164, 0.8500, 0.0004), (0.0164, 0.8532, 0.0008), (0.0106, 0.8545, 0.002), (0.0106, 0.8572, 0.0006), (0.0072, 0.8572)]
        m.part(f"{name} spring collar", "steel", lathe(collar, (x, 0, 0)), valve)
        wedge = lathe([(rs + 5e-5, 0.8470), (0.0058, 0.8470), (0.00715, 0.8575), (rs + 5e-5, 0.8575), (rs + 5e-5, 0.8533), (0.00335, 0.8533), (0.00335, 0.8517), (rs + 5e-5, 0.8517)], (x, 0, 0))
        m.part(f"{name} cotter", "bronze", wedge - box((x - 0.0004, 0.8, -0.1), (x + 0.0004, 0.9, 0.1)), valve)
        lo, hi = m.at(spring_)[1], next(j["end"][1] for j in m.joints if j["name"] == spring_)
        m.part(spring_, "steel", spring(0.0122, 0.0017, lo, hi, 7, (x, 0)), spring_)
        m.part(rocker, "steel", rocker_arm(m, s, x), rocker, whole=True)
        q = [(0, -0.0050), (0.0030, -0.0040, 0.003), (0.0049, -0.0006, 0.004), (0.0042, 0.0030, 0.002), (0.0030, 0.0046), (0.0030, 0.0330, 0.0005), (0, 0.0330)]
        screw = lathe(q, (m["cam x"], py, TAPPET * s), step=20) + nut(0.011, 0.0048).moved(m["cam x"], py + 0.0213, TAPPET * s)
        m.part(f"{name} rocker screw", "steel", screw, rocker, whole=True)


def rocker_arm(m, s, x):
    """The hub lies along the shaft, with one arm over the pushrod and one over the valve."""
    px, py, cx = m["rocker shaft x"], m.at("intake rocker")[1], m["cam x"]
    hub = rod(0.0138, *sorted((0.0072 * s, 0.0662 * s)), (px, py, 0), Z, edge=0.0010)
    path = curve([(px + 0.002, py + 0.001, TAPPET * s), (px - 0.014, py + 0.0055, TAPPET * s), (px - 0.030, py + 0.0120, TAPPET * s), (cx, py + 0.0145, TAPPET * s)], 4)
    back = loft(sweep(path, tapered(len(path), (0.0070, 0.0062), (0.0096, 0.0062)), Z))
    eye = rod(0.0088, py + 0.0078, py + 0.0212, (cx, 0, TAPPET * s), edge=0.0010)
    if s > 0:
        # Past the tip of the other valve.
        way = [(px + 0.002, py + 0.002, 0.0165), (px + 0.018, py + 0.0045, 0.0172), (px + 0.043, py + 0.0060, 0.0176), (px + 0.066, py + 0.0056, 0.0135), (px + 0.084, py + 0.0040, 0.0045), (x, py + 0.0022, 0)]
    else:
        way = [(px + 0.002, py + 0.002, -0.0165), (px + 0.014, py + 0.0040, -0.0160), (px + 0.028, py + 0.0045, -0.0080), (x, py + 0.0022, 0)]
    path = curve(way, 5)
    front = loft(sweep(path, tapered(len(path), (0.0052, 0.0050), (0.0098, 0.0058)), Z))
    pad = lathe([(0, -0.0062), (0.0080, -0.0062, 0.0008), (0.0080, 0.0062, 0.0008), (0, 0.0062)], (x, py, 0), Z)
    return cut(join(hub, back, eye, front, pad), rod(0.00805, -0.1, 0.1, (px, py, 0), Z), rod(0.0030, py, py + 0.03, (cx, 0, TAPPET * s)))


def tapered(count, wide, high, flare=0.25):
    """Sections of a forged arm. It grows towards its root."""
    u = np.linspace(0, 1, count)
    root = np.clip(1 - u / flare, 0, 1) ** 2 * 0.0035
    return np.array([oblong(-w, w, -h, h, 0.0022, 2) for w, h in zip(wide[0] + (wide[1] - wide[0]) * u + root * 0.3, high[0] + (high[1] - high[0]) * u + root)])


def crankshaft(m):
    y0, throw, rj, rp = m["crank height"], m["stroke"] / 2, m["journal radius"], m["pin radius"]
    axis = (0, y0, 0)
    front = lathe([(0, 0.034), (0.029, 0.034), (0.029, 0.0475, 0.001), (rj, 0.0475, 0.002), (rj, 0.2640, 0.0008), (0.018, 0.2640), (0.018, 0.3000, 0.0015), (0, 0.3000)], axis, Z)
    rear = lathe([(0, -0.034), (0.029, -0.034), (0.029, -0.0475, 0.001), (rj, -0.0475, 0.002), (rj, -0.2740, 0.0010), (0, -0.2740)], axis, Z)
    pin = lathe([(0, -0.03), (0.0255, -0.03), (0.0255, -0.0202, 0.0004), (rp, -0.0202, 0.0010), (rp, 0.0202, 0.0010), (0.0255, 0.0202, 0.0004), (0.0255, 0.03), (0, 0.03)], (0, y0 + throw, 0), Z)
    solid = [front, rear, pin]
    sector = [(0.097 * math.cos(a), 0.097 * math.sin(a)) for a in np.linspace(math.radians(-150), math.radians(-30), 25)]
    sector = [(*sector[0], 0.008), *sector[1:-1], (*sector[-1], 0.008), (0.040, -0.004, 0.02), (0.020, 0.016), (-0.020, 0.016), (-0.040, -0.004, 0.02)]
    for s in SIDES:
        solid.append(prism(hull([(0, y0 + throw, 0.0290), (0, y0, 0.0345)], 7.5), *sorted((0.0208 * s, 0.0445 * s)), edge=0.0022, steps=2))
        solid.append(prism(rounded(sector) + (0, y0), *sorted((0.0214 * s, 0.0439 * s)), edge=0.0022, steps=2))
    slots = [key(0, y0 + rj, *k, 0.008, 0.004, 0.0035) for k in KEYS]
    tools = [rod(0.0125, -0.28, -0.250, axis, Z), rod(0.004, y0 - 0.03, y0 + 0.03, (0, 0, 0.284))]
    m.part("crankshaft", "steel", cut(join(*solid), *tools, *slots), "crank", whole=True)
    m.part("crankshaft keys", "steel", together(*[key(0, y0 + rj, *k, 0.008, 0.004, 0.0034) for k in KEYS]), "crank")
    m.part("pilot bush", "bronze", rod(0.0125, -0.2735, -0.2505, axis, Z, edge=0.0005, hole=0.0095 + 5e-5), "crank")
    m.part("starting pin", "steel", rod(0.004, y0 - 0.0255, y0 + 0.0255, (0, 0, 0.284), edge=0.0008), "crank")


KEYS = ((0.1640, 0.2480), (-0.2430, -0.1640), (-0.2725, -0.2510))


def flywheel(m, s, name):
    y0, out, wide, rj = m["crank height"], m["flywheel radius"], m["flywheel width"] / 2, m["journal radius"]
    # The paint ends on a thin ring just inside the bare rim.
    seam, inside, at = out - 0.050, out - m["flywheel rim"], (0, y0, m["flywheel offset"] * s)
    rim = [(seam, -wide), (out, -wide, 0.0035), (out, wide, 0.0035), (seam, wide)]
    m.part(f"{name} flywheel rim", "cast iron", lathe(rim, at, Z, 128), "crank")
    ring = lathe([(inside, -wide + 0.004, 0.003), (seam, -wide + 0.0016), (seam, wide - 0.0016), (inside, wide - 0.004, 0.003)], at, Z, 128)
    hub = lathe([(0, -0.0365), (0.0450, -0.0365, 0.003), (0.0450, 0.0365, 0.003), (0, 0.0365)], at, Z)
    r = np.array([0.030, 0.0385, 0.0405, 0.0430, 0.0465, 0.054, 0.070, 0.088, 0.107, 0.127, 0.147, 0.167, 0.186, 0.204, 0.220, 0.2325, 0.2395, inside + 0.0022])
    u = (r - r[0]) / (r[-1] - r[0])
    # Cast fillets where the arm leaves the hub and enters the rim. The hub is round, so it falls away under the arm's sides.
    fillet = lambda near, f: f - np.sqrt(np.maximum(0, f * f - np.maximum(0, f - np.maximum(near, 0)) ** 2))
    side, face = (np.where(u < 0.5, fillet(r - hub_at, 0.0065), fillet(inside - r, 0.012)) for hub_at in (0.0395, 0.0450))
    section = np.array([ellipse(0.0100 - 0.0018 * q + 0.6 * g, 0.0165 - 0.0045 * q + h, 12) for q, g, h in zip(u, face, side)])
    spokes = []
    for k in range(6):
        # The arms leave the hub and meet the rim squarely, with a bow between.
        a = TAU * k / 6 + 0.42 * (u - np.sin(TAU * u) / TAU) * s
        path = np.stack([r * np.cos(a), r * np.sin(a), 0 * r], 1) + at
        spokes.append(loft(sweep(path, section, Z)))
    wheel = cut(join(hub, ring, *spokes), rod(rj, -0.3, 0.3, (0, y0, 0), Z), key(0, y0 + rj, 0.15 * s, 0.26 * s, 0.008, 0.004, 0.0035))
    m.part(f"{name} flywheel", "cast iron", wheel, "crank", RED)


def piston(m):
    r, y = m["bore"] / 2, m.at("piston")[1]
    out, crown, deep = r - 0.00015, y + m["crown height"], r - 0.0046
    grooves = [(crown - 0.0125, 0.0030), (crown - 0.0205, 0.0030), (crown - 0.0300, 0.0050)]
    skin = [(0, crown), (out, crown, 0.0010)]
    for h, high in grooves:
        skin += [(out, h), (deep, h), (deep, h - high), (out, h - high)]
    skin += [(out, y - 0.0620, 0.0010), (0, y - 0.0620)]
    hollow = [(0, y - 0.0700), (0.0486, y - 0.0700), (0.0486, y + 0.0060, 0.02), (0.0440, y + 0.0180, 0.02), (0.0440, crown - 0.0090, 0.012), (0, crown - 0.0090)]
    gudgeon = m["gudgeon radius"]
    bosses = [rod(0.0185, *sorted((0.0180 * s, 0.0472 * s)), (0, y, 0), Z, edge=0.0012) for s in SIDES]
    ribs = [block((-0.003, y, 0.0215), (0.003, crown - 0.004, 0.0470), 0.002, 0.0008), block((-0.003, y, -0.0470), (0.003, crown - 0.004, -0.0215), 0.002, 0.0008)]
    drains = [rod(0.0015, 0.040, 0.0515, (0, crown - 0.0325, 0), np.array([math.cos(a), 0, math.sin(a)]), 10) for a in np.arange(8) * TAU / 8 + TAU / 16]
    m.part("piston", "cast iron", cut(join(cut(lathe(skin, n=96), lathe(hollow, n=56)), *bosses, *ribs), rod(gudgeon, -0.06, 0.06, (0, y, 0), Z), *drains), "piston")
    for k, (h, high) in enumerate(grooves):
        a, b, i = h - 0.00008, h - high + 0.00008, deep + 0.0004
        name = ("upper compression ring", "lower compression ring", "oil ring")[k]
        shape = [(i, b), (r, b, 0.0002), (r, a, 0.0002), (i, a)] if k < 2 else [(i, b), (r, b), (r, b + 0.0014), (r - 0.0012, b + 0.0017), (r - 0.0012, a - 0.0017), (r, a - 0.0014), (r, a), (i, a)]
        # The gaps are turned away from each other, as when a careful hand fits them.
        side = 0.9 + k * TAU / 3
        gap = prism(np.array([(-0.0004, -0.01), (0.0004, -0.01), (0.0044, 0.01), (0.0036, 0.01)]), 0.04, 0.06, Z).moved(-0.002, (a + b) / 2, 0).turned(side, Y)
        m.part(name, "steel", lathe(shape, n=96) - gap, "piston")
    m.part("gudgeon pin", "steel", lathe([(0.0062, -0.0480), (gudgeon, -0.0480, 0.0010), (gudgeon, 0.0480, 0.0010), (0.0062, 0.0480)], (0, y, 0), Z, 44), "piston")


def connecting_rod(m):
    y0, y1, rp, rg = m.at("rod")[1], m.at("piston")[1], m["pin radius"], m["gudgeon radius"]
    shell = rp + 0.0035
    big = join(rod(0.0345, -0.0190, 0.0190, (0, y0, 0), Z, edge=0.0015), block((-0.0385, y0 - 0.0150, -0.0150), (0.0385, y0 + 0.0150, 0.0150), 0.0035, 0.0012, X))
    small = rod(0.0190, -0.0165, 0.0165, (0, y1, 0), Z, 44, edge=0.0015)
    shank = [(-0.0300, y0 + 0.008), (-0.0165, y0 + 0.052, 0.05), (-0.0112, y1 - 0.030, 0.05), (-0.0150, y1 - 0.004), (0.0150, y1 - 0.004), (0.0112, y1 - 0.030, 0.05), (0.0165, y0 + 0.052, 0.05), (0.0300, y0 + 0.008)]
    blade = prism(rounded(shank, True, 8), -0.0095, 0.0095, edge=0.0015, steps=2)
    # The pockets leave a thin web between two flanges.
    pocket = rounded([(-0.0122, y0 + 0.054, 0.006), (-0.0072, y1 - 0.034, 0.004), (0.0072, y1 - 0.034, 0.004), (0.0122, y0 + 0.054, 0.006)])
    pockets = [prism(pocket, *sorted((0.0026 * s, 0.03 * s)), edge=0.0020, steps=2) for s in SIDES]
    whole = cut(join(big, small, blade), rod(shell, -0.03, 0.03, (0, y0, 0), Z), rod(rg + 0.0025, -0.03, 0.03, (0, y1, 0), Z, 44), *pockets, *[rod(0.0041, y0 - 0.03, y0 + 0.03, (0.0310 * s, 0, 0)) for s in SIDES], rod(0.0015, y1 + 0.005, y1 + 0.03))
    # Flat seats for the bolts.
    seats = [block((min(0.0232 * s, 0.06 * s), y0 + min(0.0150 * e, 0.0275 * e), -0.0085), (max(0.0232 * s, 0.06 * s), y0 + max(0.0150 * e, 0.0275 * e), 0.0085), 0.002, 0.0005) for s, e in CORNERS]
    whole = cut(whole, *seats)
    m.part("connecting rod", "steel", ground(whole, y0 + 0.0001, 1), "rod", whole=True)
    m.part("connecting rod cap", "steel", ground(whole, -1, y0 - 0.0001), "rod", whole=True)
    bolts = [bolt(0.004, 0.0390, 0.013, nut_at=0.0300).moved(0.0310 * s, y0 + 0.0150, 0) for s in SIDES]
    m.part("connecting rod bolts", "steel", together(*bolts), "rod", whole=True)
    bush = rod(shell, -0.0189, 0.0189, (0, y0, 0), Z, edge=0.0006, hole=rp + 3e-5)
    m.part("big end bearing, upper half", "bronze", ground(bush, y0, 1), "rod", whole=True)
    m.part("big end bearing, lower half", "bronze", ground(bush, -1, y0), "rod", whole=True)
    m.part("small end bush", "bronze", rod(rg + 0.0025, -0.0168, 0.0168, (0, y1, 0), Z, 44, edge=0.0004, hole=rg + 3e-5), "rod", whole=True)


def carburettor(m):
    y, r, throat, tx = 0.760, m["port radius"], m["throat radius"], m.at("throttle")[0]
    neck = tx + 0.047  # The narrowest place, where the jet stands.
    inner = [(r, 0.1102), (r, tx + 0.020), (r - 0.0012, tx + 0.026, 0.01), (throat, neck - 0.003, 0.012), (throat, neck + 0.004, 0.006), (0.0185, neck + 0.020, 0.012), (0.0205, neck + 0.030, 0.02), (0.0285, neck + 0.046, 0.004)]
    outer = [(0.0305, neck + 0.0455, 0.0012), (0.0235, neck + 0.030, 0.015), (0.0225, neck + 0.012, 0.01), (0.0225, neck - 0.012, 0.01), (0.0215, tx + 0.017, 0.006), (0.0215, tx - 0.017, 0.006), (0.0200, tx - 0.024, 0.006), (0.0200, 0.1102)]
    body = lathe(inner + outer, (0, y, 0), X, step=15)
    flange = prism(FLANGE + (y, 0), 0.1102, 0.1190, X, holes=[circle(0.0195, 64, (y, 0))], edge=0.0010)
    shafts = [rod(0.0075, *sorted((0.0185 * s, 0.0300 * s)), (tx, y, 0), Z, edge=0.0008) for s in SIDES]
    foot = lathe([(0, 0.0150), (0.0095, 0.0150), (0.0095, 0.0400, 0.001), (0, 0.0400)], (neck, y, 0), -Y)
    side = rod(0.0068, 0.004, 0.0150, (neck, y - 0.0335, 0), X, edge=0.0008)
    # Fuel comes in from the side, round the needle and up the jet.
    drills = [rod(0.0033, 0.0175, 0.045, (neck, y, 0), -Y), rod(0.0024, 0.0060, 0.020, (neck, y, 0), -Y), rod(0.0016, 0, 0.02, (neck, y - 0.0335, 0), X), rod(0.00245, 0.0074, 0.02, (neck, y - 0.0335, 0), X)]
    drills += [rod(0.0035, -0.04, 0.04, (tx, y, 0), Z)] + [rod(0.004, 0.10, 0.13, (0, y, 0.034 * s), X) for s in SIDES]
    solid = cut(join(body, flange, *shafts, foot, side), *drills)
    m.part("carburettor", "bronze", solid)
    gasket = prism(FLANGE + (y, 0), 0.1100, 0.1102, X, holes=[circle(r, 64, (y, 0)), circle(0.004, 16, (y, 0.034)), circle(0.004, 16, (y, -0.034))])
    m.part("carburettor gasket", "leather", gasket)
    m.part("carburettor bolts", "steel", together(*[bolt(0.004, 0.0200, 0.013, thread=0.006).laid((0.1190, y, 0.034 * s), X) for s in SIDES]))
    jet = lathe([(m["jet radius"], y - 0.0185), (0.0024, y - 0.0185), (0.0024, y - 0.0030), (0.0016, y + 0.0010), (m["jet radius"], y + 0.0010)], (neck, 0, 0))
    m.part("jet", "copper", jet)
    needle = lathe([(0, y - 0.0195), (0.0007, y - 0.0215), (0.0018, y - 0.0250), (0.0018, y - 0.0385), (0.0033, y - 0.0385), (0.0033, y - 0.0500), (0, y - 0.0500)], (neck, 0, 0))
    a = np.arange(48) * TAU / 48
    knob = np.stack([neck + (0.0098 + 0.0005 * np.cos(12 * a)) * np.cos(a), (0.0098 + 0.0005 * np.cos(12 * a)) * np.sin(a)], 1)
    m.part("needle valve", "steel", needle + prism(knob, y - 0.0540, y - 0.0470, Y, edge=0.0006))
    # Shut at rest. It opens as the joint turns by a quarter.
    plate = rod(r - 0.0002, -0.0008, 0.0008, (tx, y, 0), X, edge=0.0003)
    m.part("throttle", "bronze", plate + rod(0.0034, -0.0365, 0.0365, (tx, y, 0), Z, edge=0.0004), "throttle")
    lever = prism(hull([(tx, y, 0.0062), (tx - 0.004, y + 0.040, 0.0042)]), -0.0355, -0.0315, holes=[circle(0.0034, 24, (tx, y)), circle(0.0016, 12, (tx - 0.004, y + 0.040))], edge=0.0006)
    m.part("throttle lever", "steel", lever, "throttle")


def tank(m):
    x, y, r, wall = 0.305, 0.530, 0.0765, 0.0012
    neck, line = m.at("throttle")[0] + 0.047, 0.7265
    dish = lambda q, h, e: [(0, -h - 0.016 * q), (q * 0.55, -h - 0.0125 * q, 0.05), (q, -h + 0.003, e), (q, h - 0.003, e), (q * 0.55, h + 0.0125 * q, 0.05), (0, h + 0.016 * q)]
    # As long as it takes to hold the right amount.
    room = lambda h: lathe(dish(r - wall, h, 0.012), (x, y, 0), Z, step=30)
    a, b = room(0.09).volume, room(0.11).volume
    half = 0.09 + 0.02 * (m["tank litres"] / 1000 - a) / (b - a)
    assert abs(room(half).volume * 1000 - m["tank litres"]) < 0.01
    skin = lathe(dish(r, half + 0.0002, 0.013), (x, y, 0), Z, step=30)
    dip, fill_ = (0.285, 0), (x, -0.028)
    skin = join(skin, rod(0.0085, y + r - 0.004, y + r + 0.006, (dip[0], 0, dip[1]), edge=0.0006), rod(0.0190, y + r - 0.008, y + r + 0.016, (fill_[0], 0, fill_[1]), edge=0.0004))
    m.part("tank", "steel", cut(skin, room(half), rod(0.0024, y + r - 0.02, y + r + 0.02, (dip[0], 0, dip[1])), rod(0.0175, y + r - 0.02, y + r + 0.03, (fill_[0], 0, fill_[1]))), paint=RED)
    cap = lathe([(0, 0.0162), (0.0190, 0.0162), (0.0190, 0.0080), (0.0212, 0.0080, 0.0005), (0.0212, 0.0190, 0.002), (0.0060, 0.0205, 0.003), (0.0060, 0.0270, 0.0015), (0, 0.0270)], (fill_[0], y + r, fill_[1]))
    m.part("tank cap", "bronze", cap)
    path = [q for q in bend([(neck + 0.0075, line, 0), (dip[0], line, 0), (dip[0], y - 0.058, 0)], 0.018, 12)]
    pipe = tube(path, 0.0024, 0.0015, 12)
    m.part("petrol pipe", "copper", pipe)
    m.part("petrol in the pipe", "petrol", tube(path, 0.0015, n=12))
    level = m["petrol level"]
    m.part("petrol", "petrol", cut(ground(room(half), 0, level), rod(0.0024, 0.4, 0.7, (dip[0], 0, dip[1]))))
    m.part("pipe nuts", "bronze", together(cut(nut(0.0135, 0.009), rod(0.0024, -0.01, 0.02)).laid((neck + 0.0150, line, 0), X), cut(nut(0.0135, 0.008), rod(0.0024, -0.01, 0.02)).moved(dip[0], y + r + 0.006, dip[1])))
    arms = []
    cradle = r + 0.0016
    bowl = [(x + (cradle + 0.0006) * math.cos(a), y + (cradle + 0.0006) * math.sin(a)) for a in np.radians(np.linspace(-72, -160, 11))]
    side = [(0.1240, 0.3690, 0.002), (0.1500, 0.3690, 0.03), (0.2150, 0.4180, 0.06), (x + 0.0290, 0.4440, 0.010)] + bowl + [(0.2150, 0.4900, 0.012), (0.1500, 0.4330, 0.03), (0.1240, 0.4330, 0.002)]
    for s in SIDES:
        arms.append(prism(rounded(side), *sorted((0.0590 * s, 0.0670 * s)), edge=0.0012))
        rib = [(q[0], q[1]) for q in rounded(side[:4], False)]
        arms.append(loft(sweep(np.array([(px, py, 0.063 * s) for px, py in rib]) + (0, 0.004, 0), oblong(-0.0095, 0.0095, -0.0032, 0.0032, 0.0015, 2), Z)))
    plate = prism(oblong(0.3635, 0.4385, -0.0750, 0.0750, 0.010), 0.1213, 0.1300, X, edge=0.0012)
    shelf = cut(join(plate, *arms), *[rod(0.004, 0.11, 0.14, (0, a, b), X) for a, b in SHELF])
    m.part("tank bracket", "cast iron", shelf, paint=GREEN)
    m.part("tank bracket bolts", "steel", together(*[bolt(0.004, 0.0195, 0.013).laid((0.1300, a, b), X) for a, b in SHELF]))
    for s, name in ((1, "front"), (-1, "rear")):
        band = [(r + 0.0001, 0.063 * s - 0.0075), (r + 0.0015, 0.063 * s - 0.0075), (r + 0.0015, 0.063 * s + 0.0075), (r + 0.0001, 0.063 * s + 0.0075)]
        m.part(f"{name} tank strap", "steel", lathe(band, (x, y, 0), Z), paint=BLACK)


def exhaust(m):
    x, y, r, z = m["exhaust valve x"], 0.760, m["exhaust pipe radius"], -0.150
    # A bend takes at most half of a leg, so the first one starts early and is cut to length.
    path = bend([(x, y, -0.094), (x, y, z), (x, y + 0.060, z)], 0.027, 15)
    path[0] = (x, y, -0.1102)
    elbow = tube(path, r + 0.0055, 0, 28)
    collar = lathe([(0, y + 0.040), (r + 0.0055, y + 0.040), (r + 0.0100, y + 0.046, 0.003), (r + 0.0100, y + 0.066, 0.0012), (0, y + 0.066)], (x, 0, z))
    flange = prism(FLANGE[:, ::-1] + (x, y), -0.1190, -0.1102, Z, edge=0.0010)
    inside = tube(np.vstack([[path[0] + (0, 0, 0.01)], path[:-1], [(x, y + 0.052, z)]]), np.r_[0.0162, np.linspace(0.0162, r, len(path))], 0, 28)
    solid = cut(join(elbow, collar, flange), inside, rod(r + 0.0035, y + 0.050, y + 0.08, (x, 0, z)), *[rod(0.004, 0.10, 0.13, (x + 0.034 * s, y, 0), -Z) for s in SIDES])
    m.part("exhaust elbow", "cast iron", solid, paint=BLACK)
    m.part("exhaust gasket", "copper", prism(FLANGE[:, ::-1] + (x, y), -0.1102, -0.1100, Z, holes=[circle(0.0162, 40, (x, y)), circle(0.004, 16, (x + 0.034, y)), circle(0.004, 16, (x - 0.034, y))]))
    m.part("exhaust elbow bolts", "steel", together(*[bolt(0.004, 0.0200, 0.013, thread=0.006).laid((x + 0.034 * s, y, -0.1190), -Z) for s in SIDES]))
    m.part("exhaust pipe", "steel", rod(r + 0.0035, y + 0.050, 1.005, (x, 0, z), hole=r), paint=BLACK)
    # Two chambers with a pierced plate between them.
    big, wall, low, high = 0.043, 0.002, 0.975, 1.210
    skin = [(r + 0.0035, low), (r + 0.0075, low, 0.001), (r + 0.0075, low + 0.008, 0.003), (big, low + 0.022, 0.012), (big, high - 0.022, 0.012), (r + 0.0065, high - 0.006, 0.004), (r + 0.0065, 1.250), (r + 0.0040, 1.250),
            (r + 0.0040, high - 0.0035, 0.003), (big - wall, high - 0.022 - 0.0008, 0.011), (big - wall, low + 0.0228, 0.011), (r + 0.0035, low + 0.0095)]
    m.part("silencer", "steel", lathe(skin, (x, 0, z)), paint=BLACK)
    holes = [circle(0.0055, 8, (x + q * math.cos(a), z + q * math.sin(a))) for q, n in ((0.014, 5), (0.030, 10)) for a in np.arange(n) * TAU / n]
    m.part("silencer plate", "steel", prism(circle(big - wall, 56, (x, z)), 1.090, 1.093, Y, holes=holes))


def magneto(m):
    x, y = m["cam x"], m["cam y"]
    lobes = hull([(x - 0.0335, y, 0.0095), (x + 0.0335, y, 0.0095), (x, y, 0.0188)])
    body = [(0.0180, 0.1014), (0.0180, 0.1085), (0.0265, 0.1085, 0.001), (0.0265, 0.1610), (0.0195, 0.1610), (0.0195, 0.1120), (0.0080, 0.1120), (0.0080, 0.1014)]
    base = join(lathe(body, (x, y, 0), Z), prism(lobes, 0.1014, 0.1080, holes=[circle(0.0170, 48, (x, y))], edge=0.0008))
    base = cut(base, *[rod(0.003, 0.09, 0.12, (x + 0.0335 * s, y, 0), Z) for s in SIDES])
    m.part("magneto body", "cast iron", base, paint=BLACK)
    m.part("magneto screws", "steel", together(*[bolt(0.003, 0.018, 0.010, 0.0035).laid((x + 0.0335 * s, y, 0.1080), Z) for s in SIDES]))
    a = np.linspace(0, math.pi, 17)
    arch = lambda q, h: [(q * math.cos(w), h + q * math.sin(w)) for w in a]
    bow = np.array(arch(0.0385, 0.030) + [(-0.0385, -0.014), (-0.0268, -0.014)] + arch(0.0268, 0.030)[::-1] + [(0.0268, -0.014), (0.0385, -0.014)])
    magnets = [prism(bow + (x, y), z, z + 0.0125, edge=0.0008) for z in (0.1155, 0.1290, 0.1425)]
    m.part("magnets", "steel", together(*magnets), paint=RED)
    cover = [(0, 0.1612), (0.0265, 0.1612), (0.0265, 0.1690, 0.002), (0.0150, 0.1725, 0.004), (0, 0.1725)]
    post = rod(0.0062, 0.018, 0.0330, (x, y, 0.1677), Y, edge=0.0008)
    cap = cut(lathe(cover, (x, y, 0), Z) + post, rod(0.0068, 0.15, 0.1660, (x, y, 0), Z), rod(0.0022, 0.003, 0.05, (x, y, 0.1677), Y))
    m.part("magneto cap", "rubber", cap)
    m.part("magneto terminal", "bronze", lathe([(0, 0.0072), (0.0022, 0.0072), (0.0022, 0.0332), (0.0048, 0.0332), (0.0048, 0.0375, 0.0008), (0.0020, 0.0385), (0.0020, 0.0430, 0.0005), (0, 0.0430)], (x, y, 0.1677)))
    slots = [box((x - 0.0070, y + min(0.0085 * s, 0.03 * s), 0.1235), (x + 0.0070, y + max(0.0085 * s, 0.03 * s), 0.1495)) for s in SIDES]
    coil = [box((x - 0.0068, y + min(0.0087 * s, 0.03 * s), 0.1237), (x + 0.0068, y + max(0.0087 * s, 0.03 * s), 0.1493)) for s in SIDES]
    drum = rod(0.0186, 0.1180, 0.1550, (x, y, 0), Z, edge=0.0006, hole=0.0065)
    m.part("magneto armature", "steel", cut(drum, *slots), "cam")
    m.part("magneto winding", "copper", together(*[rod(0.0176, 0.1, 0.16, (x, y, 0), Z) & c for c in coil]), "cam")
    spot, out = spark_line(m)
    tip = spot + out * 0.0915
    way = curve([(x, y + 0.0434, 0.1677), (x, y + 0.056, 0.1670), (x - 0.010, 0.475, 0.153), (x - 0.028, 0.530, 0.130), (x - 0.037, 0.600, 0.103), (x - 0.041, 0.670, 0.070), (x - 0.045, 0.722, 0.034), tuple(tip + out * 0.022 + (0, 0, 0.006)), tuple(tip + out * 0.0046)], 5)
    m.part("ignition lead", "rubber", tube(way, 0.0034, 0.0013, 8))
    m.part("ignition wire", "copper", tube(way, 0.0013, n=8))
    m.part("ignition lead clip", "bronze", lathe([(0, 0.0917), (0.0052, 0.0917, 0.0006), (0.0052, 0.0950, 0.0006), (0, 0.0950)], spot, out))


def starting_handle(m):
    y0, z0 = m["crank height"], m.at("handle")[2]
    at, a = (0, y0, 0), math.radians(-128)
    reach = np.array([math.cos(a), math.sin(a)]) * 0.175
    sleeve = lathe([(0.0182, 0.2745), (0.0265, 0.2745, 0.0008), (0.0265, 0.3060, 0.004), (0.0300, 0.3100), (0.0300, 0.3240, 0.002), (0, 0.3240), (0, 0.3030), (0.0182, 0.3030)], at, Z)
    arm = prism(hull([(0, 0, 0.0190), (*reach, 0.0115)]) + (0, y0), 0.3110, 0.3220, edge=0.0025, steps=2)
    # The pin bears on the steep side. When the engine runs faster it climbs the slope and throws the handle out.
    claw = np.array([(-0.0042, 0.27), (0.0165, 0.27), (0.0042, 0.2884), (-0.0042, 0.2884)])
    bite = prism(np.stack([claw[:, 0], claw[:, 1]], 1), 0.0, 0.04, Z)
    bite = Solid(np.stack([bite.v[:, 0], bite.v[:, 2], bite.v[:, 1]], 1), bite.t)
    bites = [s.moved(y=y0) for s in (bite, bite.turned(math.pi, Z))]
    grip_at = (reach[0], y0 + reach[1], 0)
    m.part("starting handle", "steel", join(cut(join(sleeve, arm), *bites), rod(0.0075, 0.3120, 0.4520, grip_at, Z, edge=0.0010), lathe([(0, 0.32), (0.0120, 0.32), (0.0120, 0.3280, 0.001), (0, 0.3280)], grip_at, Z)), "handle")
    grip = [(0.0077, 0.3295), (0.0125, 0.3295, 0.002), (0.0170, 0.3700, 0.06), (0.0165, 0.4100, 0.06), (0.0125, 0.4390, 0.003), (0.0077, 0.4390)]
    m.part("handle grip", "wood", lathe(grip, grip_at, Z, step=20), "handle")
    m.part("handle washer", "bronze", rod(0.0110, 0.4400, 0.4430, grip_at, Z, edge=0.0005, hole=0.0076), "handle")


def clutch(m):
    y0, rj = m["crank height"], m["journal radius"]
    at = (0, y0, 0)
    driver = [(rj, -0.2495), (0.0360, -0.2495, 0.0008), (0.0360, -0.2540), (0.0680, -0.2560, 0.003), (0.0820, -0.2620, 0.005), (0.0820, -0.2905, 0.0008), (0.0745, -0.2905), (0.0685, -0.2645), (0.0340, -0.2640), (0.0340, -0.2735, 0.0008), (rj, -0.2735)]
    m.part("clutch cup", "cast iron", cut(lathe(driver, at, Z), key(0, y0 + rj, -0.28, -0.24, 0.008, 0.004, 0.0035)), "crank", BLACK)
    # The leather fills the cone, with a hair of air so that the two surfaces never cross.
    cone = lambda z, d: 0.0745 - (z + 0.2905) * 0.006 / 0.026 - d
    a, b = -0.2890, -0.2670
    face = [(cone(b, 0.0002), b), (cone(a, 0.0002), a), (cone(a, 0.0035), a), (cone(b, 0.0035), b)]
    m.part("clutch leather", "leather", lathe(face, at, Z), "clutch plate")
    plate = [(0.0134, -0.2790), (0.0300, -0.2790, 0.0008), (0.0300, -0.2800), (0.0560, -0.2800, 0.003), (cone(b, 0.0036), b), (cone(a, 0.0036), a), (0.0600, -0.2890, 0.003), (0.0330, -0.2880, 0.003), (0.0330, -0.3170, 0.0008), (0.0245, -0.3170), (0.0245, -0.3270), (0.0330, -0.3270, 0.0008), (0.0330, -0.3360, 0.0008), (0.0134, -0.3360)]
    holes = [rod(0.0080, -0.3, -0.27, (0.045 * math.cos(q), y0 + 0.045 * math.sin(q), 0), Z) for q in np.arange(6) * TAU / 6]
    m.part("clutch plate", "cast iron", cut(lathe(plate, at, Z), key(0, y0 + 0.013, -0.35, -0.26, 0.0054, 0.003, 0.0028), *holes), "clutch plate", GREEN)
    shaft = lathe([(0, -0.2530), (0.0095, -0.2530, 0.0010), (0.0095, -0.2745), (0.0130, -0.2745, 0.0008), (0.0130, -0.3470, 0.002), (0.0340, -0.3470, 0.0010), (0.0340, -0.3570, 0.0005), (0, -0.3570)], at, Z)
    bolts = [(0.0245 * math.cos(q), 0.0245 * math.sin(q)) for q in np.arange(4) * TAU / 4 + 0.4]
    m.part("output shaft", "steel", cut(shaft, key(0, y0 + 0.013, -0.3440, -0.2790, 0.005, 0.0026, 0.0025), *[rod(0.0025, -0.36, -0.34, (a, y0 + b, 0), Z) for a, b in bolts]), "output")
    m.part("output shaft key", "steel", key(0, y0 + 0.013, -0.3440, -0.2790, 0.005, 0.0026, 0.0025), "output")
    m.part("coupling bolts", "steel", together(*[bolt(0.0025, 0.0098, 0.008, 0.0035).laid((a, y0 + b, -0.3470), Z) for a, b in bolts]), "output")
    px, py, pz = m.at("clutch lever")
    way = curve([(px, py, pz), (px, 0.170, -0.3040), (px, 0.260, -0.3170), (px, y0, -0.3220), (px + 0.004, 0.430, -0.3260), (px + 0.016, 0.540, -0.3300), (px + 0.024, 0.640, -0.3300)], 5)
    wide = np.linspace(0.0105, 0.0080, len(way))
    bar = loft(sweep(way, np.array([oblong(-0.0045, 0.0045, -w, w, 0.0025, 2) for w in wide]), Z))
    # The bar ends in a tang that the grip is driven on to.
    bar = ground(bar, 0, 0.6297) + rod(0.0042, 0.6050, 0.7000, (px + 0.024, 0, -0.3300), edge=0.0008)
    eye = lathe([(0, -0.0110), (0.0175, -0.0110, 0.0012), (0.0175, 0.0110, 0.0012), (0, 0.0110)], (px, py, pz), X)
    arm = rod(0.0060, 0.0400, 0.0905, (0, y0, -0.3220), X)
    knuckle = lathe([(0, px - 0.0135), (0.0115, px - 0.0135, 0.002), (0.0115, px + 0.0100, 0.002), (0, px + 0.0100)], (0, y0, -0.3220), X)
    pommel = [(0.0043, 0.630), (0.0085, 0.630, 0.002), (0.0125, 0.665, 0.03), (0.0120, 0.715, 0.03), (0.0080, 0.738, 0.004), (0, 0.738), (0, 0.7004), (0.0043, 0.7004)]
    m.part("clutch lever", "steel", cut(join(bar, eye, arm, knuckle), rod(0.0081, 0, 0.2, (0, py, pz), X)), "clutch lever")
    m.part("clutch lever grip", "wood", lathe(pommel, (px + 0.024, 0, -0.3300), step=20), "clutch lever")
    shoe = prism(rounded([(0.0262, y0 - 0.0100, 0.001), (0.0400, y0 - 0.0100, 0.003), (0.0440, y0, 0.004), (0.0400, y0 + 0.0100, 0.003), (0.0262, y0 + 0.0100, 0.001)]), -0.3262, -0.3178, edge=0.0008)
    m.part("clutch shoe", "bronze", cut(shoe, rod(0.0060, 0.0400, 0.09, (0, y0, -0.3220), X)), "clutch lever")
    stand = [block((px + 0.0150, 0, pz - 0.0400), (px + 0.0950, 0.0140, pz + 0.0400), 0.008, 0.0015)]
    post = hull([(py, pz, 0.0180), (0.010, pz - 0.022, 0.008), (0.010, pz + 0.022, 0.008)])
    stand.append(prism(post, px + 0.0220, px + 0.0340, X, edge=0.0015))
    stand.append(rod(0.0180, px + 0.0170, px + 0.0400, (0, py, pz), X, edge=0.0012))
    stand.append(prism(rounded([(px + 0.030, 0.008), (px + 0.088, 0.008), (px + 0.080, 0.0165, 0.006), (px + 0.046, 0.040, 0.03), (px + 0.036, 0.085, 0.01), (px + 0.030, 0.085)]), pz - 0.0050, pz + 0.0050, edge=0.0012))
    spots = [(px + 0.066, pz + 0.027 * s) for s in SIDES]
    stand = cut(join(*stand), rod(0.0080, 0, 0.3, (0, py, pz), X), *[rod(0.005, -0.01, 0.03, (a, 0, b)) for a, b in spots])
    m.part("clutch lever stand", "cast iron", stand, paint=GREEN)
    m.part("clutch lever stand bolts", "steel", together(*[nutted(0.005, 0.014, 0.020, 0.015).moved(a, 0.014, b) for a, b in spots]))
    pivot = lathe([(0, px - 0.0165), (0.0120, px - 0.0165, 0.001), (0.0120, px - 0.0112), (0.0080, px - 0.0112), (0.0080, px + 0.0405), (0, px + 0.0405)], (0, py, pz), X)
    m.part("clutch lever pivot", "steel", pivot + nut(0.0190, 0.0080).laid((px + 0.0402, py, pz), X))


# The winch


def winch(m):
    y0, z0 = m["input height"], m["drum z"]
    xc, xd = m["counter x"], m["drum x"]
    frame_(m, "front", -0.3825, (0, xc, xd))
    frame_(m, "rear", -0.8400, (xc, xd))
    ties = [(-0.062, 0.110), (0.398, 0.110), (-0.040, 0.292)]
    # A bar with a nut at either end and a shoulder against each frame.
    a, b = -0.8530 + 0.3695, -0.8270 + 0.3695
    bar = hexagons([(0.005, a - 0.013), (0.006, a - 0.012), (0.006, a - 0.010), (0.0089, a - 0.010), (0.019, a - 0.010, 1), (0.019, a, 0), (0.006, a), (0.006, b), (0.009, b), (0.009, -0.026), (0.006, -0.026), (0.006, 0), (0.019, 0, 0), (0.019, 0.010, -1), (0.0089, 0.010), (0.006, 0.010), (0.006, 0.012), (0.005, 0.013)])
    m.part("tie rods", "steel", together(*[bar.laid((x, y, -0.3695), Z) for x, y in ties]))
    first, second = m["first module"], m["second module"]
    # Small wheels get taller teeth, or their roots would be cut away.
    grow = 0.25
    line = 0.0
    small, large = int(m["first pinion teeth"]), int(m["first wheel teeth"])
    outline = lambda n, size, shift, a, x: turned_outline(gear(n, size, shift, 0.0003, 3), a, (x, y0))
    shaft = join(lathe([(0, -0.4420), (0.0140, -0.4420, 0.0010), (0.0140, -0.3672, 0.001), (0.0340, -0.3672, 0.0010), (0.0340, -0.3572, 0.0005), (0, -0.3572)], (0, y0, 0), Z), rod(0.0185, -0.4045, -0.4002, (0, y0, 0), Z, edge=0.0006))
    m.part("input shaft", "steel", cut(shaft, key(0, y0 + 0.014, -0.4370, -0.4050, 0.005, 0.0026, 0.0025), *[rod(0.0025, -0.37, -0.35, (0.0245 * math.cos(q), y0 + 0.0245 * math.sin(q), 0), Z) for q in np.arange(4) * TAU / 4 + 0.4]), "input")
    m.part("input key", "steel", key(0, y0 + 0.014, -0.4370, -0.4050, 0.005, 0.0026, 0.0025), "input")
    pinion = prism(outline(small, first, grow, line, 0), -0.4350, -0.4050, holes=[circle(0.0140, 48, (0, y0))], edge=0.0004)
    m.part("input pinion", "steel", cut(pinion, key(0, y0 + 0.014, -0.45, -0.39, 0.005, 0.0026, 0.0025)), "input")
    wheel(m, "first wheel", "counter", xc, -0.4340, -0.4060, outline(large, first, -grow, math.pi + math.pi / large, xc), 0.1050, 0.0150, 5)
    shaft = join(rod(0.0150, -0.8560, -0.3660, (xc, y0, 0), Z, edge=0.0010), rod(0.0205, -0.4030, -0.4002, (xc, y0, 0), Z, edge=0.0006), rod(0.0205, -0.8220, -0.8190, (xc, y0, 0), Z, edge=0.0006))
    slots = [key(xc, y0 + 0.015, *k, 0.005, 0.0026, 0.0025) for k in ((-0.4370, -0.4030), (-0.4900, -0.4500))]
    m.part("counter shaft", "steel", cut(shaft, *slots), "counter")
    m.part("counter keys", "steel", together(*slots), "counter")
    small, large = int(m["second pinion teeth"]), int(m["second wheel teeth"])
    # The pinion may stand at any angle on its shaft, so it takes the one that meets the wheel.
    pinion = prism(outline(small, second, grow, line, xc), -0.4890, -0.4510, holes=[circle(0.0150, 48, (xc, y0))], edge=0.0005)
    m.part("second pinion", "steel", cut(pinion, key(xc, y0 + 0.015, -0.5, -0.44, 0.005, 0.0026, 0.0025)), "counter")
    wheel(m, "second wheel", "drum", xd, -0.4880, -0.4520, outline(large, second, -grow, math.pi + math.pi / large, xd), 0.1200, 0.0190, 6)
    slots = [key(xd, y0 + 0.019, *k, 0.006, 0.003, 0.003) for k in ((-0.4930, -0.4470), (-0.7650, -0.5150), (-0.8170, -0.7830))]
    shaft = join(rod(0.0190, -0.8580, -0.3640, (xd, y0, 0), Z, edge=0.0012), rod(0.0250, -0.4030, -0.4002, (xd, y0, 0), Z, edge=0.0006), rod(0.0250, -0.8220, -0.8190, (xd, y0, 0), Z, edge=0.0006))
    m.part("drum shaft", "steel", cut(shaft, *slots), "drum")
    m.part("drum keys", "steel", together(*slots), "drum")
    drum(m, xd, y0, z0)
    brake(m, xd, y0)
    for name in ("near", "far"):
        sheave(m, name)
    hook(m)


def frame_(m, name, z, shafts):
    """A cast side frame, open between its legs, with a bush for each shaft."""
    y0, x1 = m["input height"], m["drum x"]
    s = 1 if z > -0.6 else -1
    skin = [(-0.118, 0), (-0.045, 0), (0.005, 0.150, 0.05), (0.330, 0.150, 0.05), (0.380, 0), (0.453, 0), (0.392, 0.372, 0.045), (-0.048, 0.372, 0.040)]
    outer = rounded(skin, True, 15)
    inner = inset(outer, 0.013)
    web = prism(outer, z - 0.0045, z + 0.0045)
    ring = prism(outer, z - 0.0110, z + 0.0110, holes=[inner[::-1]], edge=0.0020)
    radius = {0: 0.0290, m["counter x"]: 0.0300, x1: 0.0360}
    bore = {0: (0.0140, 0.0180), m["counter x"]: (0.0150, 0.0190), x1: (0.0190, 0.0235)}
    ends = sorted((z - 0.0165 * s, z + 0.0140 * s))
    w = 0.0043
    pads = [lathe([(0, ends[0]), (radius[x], ends[0], 0.0015), (radius[x], z - w, 0.007), (radius[x] + 0.008, z - w), (radius[x] + 0.008, z + w), (radius[x], z + w, 0.007), (radius[x], ends[1], 0.0015), (0, ends[1])], (x, y0, 0), Z) for x in shafts]
    feet = [block((x - 0.0480, 0, z - 0.0360), (x + 0.0480, 0.0150, z + 0.0360), 0.010, 0.0015) for x in (-0.078, 0.413)]
    spots = [(x, z + 0.0240 * q) for x in (-0.078, 0.413) for q in SIDES]
    ties = [rod(0.0150, z - 0.0130, z + 0.0130, (x, y, 0), Z, edge=0.0012) for x, y in ((-0.062, 0.110), (0.398, 0.110), (-0.040, 0.292))]
    windows = [prism(rounded(w), z - 0.02, z + 0.02) for w in ([(0.052, 0.190, 0.012), (0.110, 0.190, 0.012), (0.095, 0.290, 0.02), (0.052, 0.310, 0.015)], [(0.200, 0.190, 0.012), (0.280, 0.190, 0.012), (0.268, 0.300, 0.02), (0.212, 0.300, 0.02)])]
    holes = [rod(bore[x][1], z - 0.05, z + 0.05, (x, y0, 0), Z) for x in shafts] + [rod(0.0055, -0.01, 0.03, (x, 0, q)) for x, q in spots]
    holes += [rod(0.0060, z - 0.05, z + 0.05, (x, y, 0), Z) for x, y in ((-0.062, 0.110), (0.398, 0.110), (-0.040, 0.292))]
    m.part(f"{name} frame", "cast iron", cut(join(cut(web, *windows), ring, *pads, *feet, *ties), *holes), paint=GREEN)
    ends = sorted((z - 0.0172 * s, z + 0.0146 * s))
    m.part(f"{name} bushes", "bronze", together(*[rod(bore[x][1], *ends, (x, y0, 0), Z, edge=0.0006, hole=bore[x][0] + 5e-5) for x in shafts]))
    m.part(f"{name} frame bolts", "steel", together(*[nutted(0.0055, 0.015, 0.013, 0.017, thread=False).moved(x, 0.015, q) for x, q in spots]))


def wheel(m, name, joint, x, lo, hi, teeth, inside, bore, spokes):
    """A gear with a rim, flat tapered arms and a hub."""
    y0, mid = m["input height"], (lo + hi) / 2
    ring = prism(teeth, lo, hi, holes=[circle(inside, 64, (x, y0))], edge=0.0004)
    hub = rod(bore * 2.1, lo - 0.002, hi + 0.002, (x, y0, 0), Z, edge=0.0015)
    arms = []
    for k in range(spokes):
        a = TAU * k / spokes + 0.35
        u = np.array([0, 0.08, 0.2, 0.5, 0.8, 0.92, 1])
        r = bore * 1.6 + (inside + 0.002 - bore * 1.6) * u
        flare = 0.007 * np.abs(2 * u - 1) ** 5
        path = np.stack([x + r * np.cos(a), y0 + r * np.sin(a), 0 * r + mid], 1)
        arms.append(loft(sweep(path, np.array([oblong(-0.0050, 0.0050, -w, w, 0.003, 2) for w in 0.0125 - 0.004 * u + flare]), Z)))
    slot = 0.006 if bore > 0.018 else 0.005
    deep = (0.003, 0.003) if bore > 0.018 else (0.0026, 0.0025)
    m.part(name, "cast iron", cut(join(ring, hub, *arms), rod(bore, lo - 0.02, hi + 0.02, (x, y0, 0), Z, 56 if bore > 0.018 else 48), key(x, y0 + bore, lo - 0.02, hi + 0.02, slot, *deep)), joint, 0)


def drum(m, x, y0, z0):
    r, half, side = m["drum radius"], m["drum length"] / 2, m["flange radius"]
    a, b = z0 - half, z0 + half
    skin = [(0.0190, a - 0.0060), (0.0360, a - 0.0060), (0.0360, a - 0.0020), (side - 0.004, a - 0.0095), (side, a - 0.0095, 0.002), (side, a, 0.002), (r, a, 0.004), (r, b, 0.004), (side, b, 0.002), (side, b + 0.0095, 0.002), (side - 0.004, b + 0.0095),
            (0.0360, b + 0.0020), (0.0360, b + 0.0060), (0.0190, b + 0.0060), (0.0190, b - 0.030), (0.0340, b - 0.030), (0.0340, b - 0.0080), (r - 0.011, b - 0.0080, 0.004), (r - 0.011, a + 0.0080, 0.004), (0.0340, a + 0.0080), (0.0340, a + 0.030), (0.0190, a + 0.030)]
    holes = [rod(0.0150, a - 0.02, b + 0.02, (x + 0.058 * math.cos(q), y0 + 0.058 * math.sin(q), 0), Z) for q in np.arange(5) * TAU / 5 + 0.2]
    # The rope goes in here and is clamped inside.
    way = np.array([math.cos(2.4), math.sin(2.4), 0])
    holes += [rod(m["rope radius"] + 0.0008, 0.05, 0.12, (x, y0, b - 0.012 - m["rope radius"]), way)]
    m.part("drum", "cast iron", cut(lathe(skin, (x, y0, 0), Z, 64), *holes, key(x, y0 + 0.019, a - 0.02, b + 0.02, 0.006, 0.003, 0.003)), "drum", GREEN)


def brake(m, x, y0):
    r, z = m["brake radius"], m.at("brake")[2]
    skin = [(0.0190, z - 0.0170), (0.0340, z - 0.0170), (0.0340, z - 0.0050), (r - 0.010, z - 0.0050), (r - 0.010, z - 0.0150), (r - 0.0008, z - 0.0150), (r, z - 0.0142), (r, z + 0.0142), (r - 0.0008, z + 0.0150), (r - 0.010, z + 0.0150), (r - 0.010, z + 0.0030), (0.0340, z + 0.0030), (0.0340, z + 0.0170), (0.0190, z + 0.0170)]
    holes = [rod(0.0170, z - 0.03, z + 0.03, (x + 0.074 * math.cos(q), y0 + 0.074 * math.sin(q), 0), Z) for q in np.arange(5) * TAU / 5]
    m.part("brake drum", "cast iron", cut(lathe(skin, (x, y0, 0), Z, 64), key(x, y0 + 0.019, z - 0.03, z + 0.03, 0.006, 0.003, 0.003), *holes), "drum")
    a = np.radians(np.linspace(-126, -54, 25))
    arc_ = lambda q, w: np.stack([x + q * np.cos(w), y0 + q * np.sin(w)], 1)
    lining = np.vstack([arc_(r + 0.0002, a[::-1]), arc_(r + 0.0050, a)])
    m.part("brake lining", "leather", prism(lining, z - 0.0125, z + 0.0125, edge=0.0004), "brake")
    b = np.radians(np.linspace(-128, -52, 25))
    shoe = prism(np.vstack([arc_(r + 0.0050, b[::-1]), arc_(r + 0.0150, b)]), z - 0.0130, z + 0.0130, edge=0.0012)
    lug = prism(rounded([(x - 0.030, y0 - r - 0.0100), (x - 0.022, y0 - r - 0.0420, 0.008), (x + 0.022, y0 - r - 0.0420, 0.008), (x + 0.030, y0 - r - 0.0100)]), z - 0.0100, z + 0.0100, edge=0.0015)
    y1 = y0 - r - 0.0300
    m.part("brake shoe", "cast iron", cut(join(shoe, lug), rod(0.0060, z - 0.03, z + 0.03, (x, y1, 0), Z), box((x - 0.05, y1 - 0.03, z - 0.0046), (x + 0.05, y1 + 0.0148, z + 0.0046))), "brake", BLACK)
    # One end rides in a slot, so that the hand has a long lever.
    bar = np.vstack([hull([(x - 0.190, y1, 0.0120), (x, y1, 0.0145)])])
    way = curve([(x, y1, z), (x + 0.120, y1 + 0.001, z), (x + 0.220, y1 + 0.022, z), (x + 0.290, y1 + 0.100, z), (x + 0.330, y1 + 0.230, z)], 6)
    wide = np.linspace(0.0125, 0.0065, len(way))
    far = loft(sweep(way, np.array([oblong(-0.0040, 0.0040, -w, w, 0.0025, 2) for w in wide]), Z))
    slot = [(x - 0.190 + p, y1 + q) for p, q in hull([(0, 0.0055, 0.0056), (0, -0.0025, 0.0056)])]
    lean = unit(np.subtract((x + 0.330, y1 + 0.230, z), way[-3]))
    lever = join(prism(bar, z - 0.0040, z + 0.0040, edge=0.0010), far, rod(0.0050, -0.012, 0.0900, (x + 0.330, y1 + 0.230, z), lean, edge=0.0008))
    m.part("brake lever", "steel", cut(lever, prism(np.array(slot), z - 0.02, z + 0.02), rod(0.0060, z - 0.03, z + 0.03, (x, y1, 0), Z)), "brake")
    m.part("brake pin", "steel", rod(0.0060, z - 0.0125, z + 0.0125, (x, y1, 0), Z, edge=0.0008), "brake")
    m.part("brake grip", "wood", lathe([(0.0050, 0.0040), (0.0095, 0.0040, 0.002), (0.0135, 0.040, 0.03), (0.0125, 0.085, 0.03), (0.0085, 0.105, 0.004), (0, 0.105), (0, 0.0900), (0.0050, 0.0900)], (x + 0.330, y1 + 0.230, z), lean, step=24), "brake")
    # A post on the footing carries the still end.
    post = [block((x - 0.232, 0, z - 0.0300), (x - 0.148, 0.0120, z + 0.0200), 0.008, 0.0012), prism(hull([(x - 0.190, y1 + 0.002, 0.0150), (x - 0.206, 0.010, 0.008), (x - 0.174, 0.010, 0.008)]), z - 0.0190, z - 0.0090, edge=0.0012)]
    m.part("brake post", "cast iron", cut(join(*post), rod(0.0052, z - 0.05, z + 0.05, (x - 0.190, y1 + 0.002, 0), Z)), paint=GREEN)
    m.part("brake post pin", "steel", rod(0.0052, z - 0.0200, z + 0.0075, (x - 0.190, y1 + 0.002, 0), Z, edge=0.0006) + rod(0.0095, z + 0.0055, z + 0.0080, (x - 0.190, y1 + 0.002, 0), Z, edge=0.0005))


def sheave(m, name):
    x, y, _ = m.at(f"{name} sheave")
    z, r, w = m["drum z"], m["sheave radius"], m["rope radius"] + 0.0008
    # A round groove that the rope lies in, opening outwards.
    a = np.radians(np.linspace(-65, 65, 6))
    groove = [(r + w - w * math.cos(q), w * math.sin(q)) for q in a]
    half = [(0.0155, 0.0150), (0.0270, 0.0150), (0.0270, 0.0040), (r - 0.015, 0.0040), (r - 0.009, 0.0125, 0.004), (0.1130, 0.0142), (0.1142, 0.0130), (0.1130, 0.0110)]
    skin = [(p, -q, *c) for p, q, *c in half] + groove + half[::-1]
    holes = [rod(0.0145, z - 0.05, z + 0.05, (x + 0.050 * math.cos(q), y + 0.050 * math.sin(q), 0), Z) for q in np.arange(5) * TAU / 5 + 0.3]
    m.part(f"{name} sheave", "cast iron", cut(lathe(skin, (x, y, z), Z, 64), *holes), f"{name} sheave", RED)
    m.part(f"{name} sheave bush", "bronze", rod(0.0155, z - 0.0155, z + 0.0155, (x, y, 0), Z, edge=0.0005, hole=0.01105), f"{name} sheave")
    top = y + 0.15
    cheek = rounded([(x - 0.055, top - 0.006), (x - 0.0450, top - 0.040, 0.03), *[(x + 0.0260 * math.cos(q), y + 0.0260 * math.sin(q)) for q in np.radians(np.linspace(-170, -10, 15))], (x + 0.0450, top - 0.040, 0.03), (x + 0.055, top - 0.006)])
    plates = [prism(cheek, *sorted((z + 0.0170 * s, z + 0.0250 * s)), edge=0.0012) for s in SIDES]
    head_ = block((x - 0.0700, top - 0.0120, z - 0.0620), (x + 0.0700, top, z + 0.0620), 0.010, 0.0012)
    ribs = [block((x - 0.0040, top - 0.045, min(z + 0.0230 * s, z + 0.0480 * s)), (x + 0.0040, top - 0.006, max(z + 0.0230 * s, z + 0.0480 * s)), 0.002, 0.0008, Y) for s in SIDES]
    spots = [(x + 0.0520 * a_, z + 0.0440 * b_) for a_, b_ in CORNERS]
    solid = cut(join(head_, *plates, *ribs), rod(0.0110, z - 0.05, z + 0.05, (x, y, 0), Z), *[rod(0.005, top - 0.05, top + 0.05, (a_, 0, b_)) for a_, b_ in spots])
    m.part(f"{name} sheave bracket", "cast iron", solid, paint=GREEN)
    pin = join(rod(0.0110, z - 0.0330, z + 0.0265, (x, y, 0), Z, edge=0.0008), rod(0.0165, z + 0.0253, z + 0.0310, (x, y, 0), Z, edge=0.0010), rod(0.0018, -0.0165, 0.0165, (x, y, z - 0.0292), Y))
    m.part(f"{name} sheave pin", "steel", pin)
    m.part(f"{name} sheave bracket bolts", "steel", together(*[bolt(0.005, 0.0120, 0.016).laid((a_, top - 0.0120, b_), -Y) for a_, b_ in spots]))


def hook(m):
    x, y, z = m.at("hook")
    at = np.array([x, y, z])
    # The rope ends at the joint, round a thimble in this eye.
    eye = lathe([(0.0110 + 0.0060 - 0.0060 * math.cos(q), 0.0060 * math.sin(q)) for q in np.arange(10) * TAU / 10], at + (0, -0.0150, 0), Z, 28)
    way = curve([(0, -0.030, 0), (0.0040, -0.046, 0), (0.0210, -0.066, 0), (0.0280, -0.090, 0), (0.0190, -0.114, 0), (-0.0020, -0.1235, 0), (-0.0220, -0.114, 0), (-0.0310, -0.094, 0), (-0.0320, -0.078, 0)], 4) + at
    t = np.linspace(0, 1, 9)
    thick = np.interp(np.linspace(0, 1, len(way)), t, [0.0072, 0.0080, 0.0098, 0.0115, 0.0122, 0.0118, 0.0092, 0.0062, 0.0040])
    bend_ = loft(sweep(way, np.array([ellipse(0.88 * q, q, 16) for q in thick]), Z))
    ball = lathe([(0.0042 * math.sin(q), 0.0042 * math.cos(q)) for q in np.linspace(0, math.pi, 9)], way[-1], unit(way[-1] - way[-2]))
    neck = rod(0.0078, -0.036, -0.024, at, Y, edge=0.0012)
    m.part("hook", "steel", join(eye, neck, bend_, ball), "hook")
    a = np.linspace(0, math.pi, 15)
    # The shackle hangs in the hook and the eye bolt hangs on its pin.
    crest = -0.1235 + 0.0118 + 0.0052
    bow = [(-0.0020, crest - 0.0190 + 0.0190 * math.sin(q), -0.0190 * math.cos(q)) for q in a]
    legs = [(-0.0020, crest - 0.0520, -0.0190), (-0.0020, crest - 0.0350, -0.0190)] + bow + [(-0.0020, crest - 0.0350, 0.0190), (-0.0020, crest - 0.0520, 0.0190)]
    pin_y = crest - 0.0500
    ears = [rod(0.0105, *sorted((0.0145 * s, 0.0240 * s)), at + (-0.0020, pin_y, 0), Z, edge=0.0012) for s in SIDES]
    m.part("shackle", "steel", cut(join(tube(np.array(legs) + at, 0.0050, start=X), *ears), rod(0.0052, -0.05, 0.05, at + (-0.0020, pin_y, 0), Z)), "hook")
    m.part("shackle pin", "steel", rod(0.0052, -0.0275, 0.0250, at + (-0.0020, pin_y, 0), Z, edge=0.0006) + nut(0.0150, 0.0060).laid(at + (-0.0020, pin_y, 0.0242), Z), "hook")
    seat = -m["eye bolt seat"]
    middle = pin_y - 0.0120 + 0.0053
    ring = lathe([(0.0120 + 0.0062 - 0.0062 * math.cos(q), 0.0062 * math.sin(q)) for q in np.arange(10) * TAU / 10], at + (-0.0020, middle, 0), Z, 28)
    foot = lathe([(0, seat - 0.110), (0.0062, seat - 0.110, 0.001), (0.0085, seat - 0.090), (0.0085, seat - 0.0010), (0.0180, seat), (0.0180, seat + 0.0050, 0.0015), (0.0085, seat + 0.0070, 0.004), (0.0070, middle - 0.0160), (0, middle - 0.0160)], at + (-0.0020, 0, 0), Y)
    m.part("eye bolt", "steel", ring + foot, "hook")


# Files


def packed(n):
    """The same bytes as `Vertex::encode`."""
    q = (n * 127 + 127.5).astype(np.uint32)
    return q[..., 0] | q[..., 1] << 8 | q[..., 2] << 16


def write(m):
    text = lambda s: bytes([len(s.encode())]) + s.encode()
    names = [j["name"] for j in m.joints]
    out = bytearray(b"HMCH" + struct.pack("<II", 1, len(m.sizes)))
    for name, value in m.sizes.items():
        out += text(name) + struct.pack("<f", value)
    out += struct.pack("<I", len(names))
    for j in m.joints:
        links = [names.index(j[k]) if k in j else 255 for k in ("parent", "from", "to")]
        out += text(j["name"]) + bytes([KINDS.index(j["kind"]), *links]) + struct.pack("<9f", *j.get("at", (0, 0, 0)), *j.get("axis", (0, 0, 0)), *j.get("end", (0, 0, 0)))
    out += struct.pack("<I", len(m.parts))
    for name, material, joint, paint, whole, s in m.parts:
        out += text(name) + text(material) + struct.pack("<BBIII", names.index(joint), int(whole), paint, len(s.v), len(s.t))
        out += s.v.astype("<f4").tobytes() + np.hstack([s.t.astype("<u4"), packed(s.n).astype("<u4")]).tobytes()
    os.makedirs(ASSETS, exist_ok=True)
    path = os.path.abspath(os.path.join(ASSETS, m.name + ".machine"))
    open(path, "wb").write(out)
    return path


# Which sizes put a joint where it is: the joint, its axis, and the sizes with a factor.
FITS = {
    "engine": [
        ("crank", 1, {"crank height": 1}), ("rod", 1, {"crank height": 1, "stroke": 0.5}), ("piston", 1, {"crank height": 1, "stroke": 0.5, "rod length": 1}),
        ("cam", 0, {"cam x": 1}), ("cam", 1, {"cam y": 1}), ("intake tappet", 1, {"cam y": 1, "cam base": 1}), ("exhaust tappet", 1, {"cam y": 1, "cam base": 1}),
        ("intake rocker", 0, {"rocker shaft x": 1}), ("exhaust rocker", 0, {"rocker shaft x": 1}), ("intake valve", 0, {"intake valve x": 1}), ("exhaust valve", 0, {"exhaust valve x": 1}),
        ("handle", 1, {"crank height": 1}), ("output", 1, {"crank height": 1}), ("clutch plate", 1, {"crank height": 1}),
    ],
    "winch": [
        ("input", 1, {"input height": 1}), ("counter", 0, {"counter x": 1}), ("drum", 0, {"drum x": 1}), ("drum", 2, {"drum z": 1}),
        ("near sheave", 0, {"near sheave x": 1}), ("near sheave", 1, {"sheave height": 1}), ("far sheave", 0, {"far sheave x": 1}), ("far sheave", 1, {"sheave height": 1}),
    ],
}


def refuse(m):
    """Say what is wrong with a machine before anything is written."""
    names, out = [j["name"] for j in m.joints], []
    for name, value in m.sizes.items():
        if not np.isfinite(np.float32(value)):
            out.append(f"the size {name} isn't finite")
    for i, j in enumerate(m.joints):
        if j["kind"] not in KINDS or any(j.get(k, names[0]) not in names[: max(1, i)] for k in ("parent", "from", "to")):
            out.append(f"the joint {j['name']} has an unknown kind or builds on a later joint")
        if not np.isfinite([*j.get("at", ()), *j.get("axis", ()), *j.get("end", ())]).all():
            out.append(f"the joint {j['name']} isn't finite")
    # Joints and sizes repeat some measures, and the simulation reads the sizes.
    where = {j["name"]: j.get("at", (0, 0, 0)) for j in m.joints}
    for name, axis, sizes in FITS.get(m.name, ()):
        want = sum(m.sizes[s] * k for s, k in sizes.items())
        if abs(where[name][axis] - want) > 1e-6:
            out.append(f"the joint {name} stands at {where[name][axis]:g} and not at {want:g}, which is {' + '.join(sizes)}")
    if len({p[0] for p in m.parts}) < len(m.parts):
        out.append("two parts share a name")
    for name, material, joint, _, _, s in m.parts:
        faults = flaws(s.v, s.t)
        if joint not in names:
            faults.append(f"an unknown joint, {joint}")
        if material not in MATERIALS:
            faults.append(f"an unknown material, {material}")
        if not np.isfinite(s.n).all():
            faults.append("a normal that isn't finite")
        out += [f"{name} has {f}" for f in faults]
    return out


def save(m):
    """One named object for each part, sorted into a collection for each joint."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.preferences.filepaths.save_version = 0
    homes, looks = {}, {}
    for j in m.joints:
        homes[j["name"]] = bpy.data.collections.new(j["name"])
        bpy.context.scene.collection.children.link(homes[j["name"]])
        mark = bpy.data.objects.new(f"joint {j['name']}", None)
        a = j.get("at", (0, 0, 0))
        mark.location, mark.empty_display_size, mark.hide_render = (a[0], -a[2], a[1]), 0.03, True
        homes[j["name"]].objects.link(mark)
    for name, material, joint, paint, whole, s in m.parts:
        mesh = bpy.data.meshes.new(name)
        # Game axes to Blender: (x, y, z) becomes (x, -z, y).
        mesh.from_pydata((s.v * (1, 1, -1))[:, [0, 2, 1]].tolist(), [], s.t.tolist())
        mesh.normals_split_custom_set((s.n * (1, 1, -1))[..., [0, 2, 1]].reshape(-1, 3).tolist())
        if (material, paint) not in looks:
            looks[material, paint] = look(material, paint)
        mesh.materials.append(looks[material, paint])
        o = bpy.data.objects.new(name, mesh)
        o["material"], o["paint"], o["whole"], o["joint"] = material, f"{paint:06x}" if paint else "", whole, joint
        homes[joint].objects.link(o)
    path = os.path.join(HERE, m.name + ".blend")
    bpy.ops.wm.save_as_mainfile(filepath=path, compress=True)
    return path


def look(material, paint):
    k = bpy.data.materials.new(f"{material}, painted {paint:06x}" if paint else material)
    k.use_nodes = True
    colour = paint or MATERIALS[material][1]
    tone = [((colour >> s & 255) / 255) ** 2.2 for s in (16, 8, 0)] + [1]
    k.diffuse_color = tone
    b = next(n for n in k.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value = tone
    metal = not paint and material in ("cast iron", "steel", "bronze", "copper")
    b.inputs["Metallic"].default_value = float(metal)
    b.inputs["Roughness"].default_value = 0.32 if paint else {"cast iron": 0.48, "steel": 0.28, "bronze": 0.3, "copper": 0.28, "ceramic": 0.15, "petrol": 0.05}.get(material, 0.7)
    return k


def report(m):
    total, faces = 0, 0
    for joint in dict.fromkeys(p[2] for p in m.parts):
        of = [p for p in m.parts if p[2] == joint]
        kg, count = sum(p[5].volume * MATERIALS[p[1]][0] for p in of), sum(len(p[5].t) for p in of)
        total, faces = total + kg, faces + count
        print(f"  {joint}: {len(of)} parts, {kg:.3f} kg, {count} triangles")
    print(f"{m.name}: {len(m.parts)} parts, {total:.1f} kg, {faces} triangles")
    print("most triangles:", ", ".join(f"{p[0]} {len(p[5].t)}" for p in sorted(m.parts, key=lambda p: -len(p[5].t))[:8]))


BUILDERS = {"engine": engine, "winch": winch}

if __name__ == "__main__":
    chosen = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else list(BUILDERS)
    for name in chosen:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        machine = Machine(name)
        BUILDERS[name](machine)
        faults = refuse(machine)
        report(machine)
        if faults:
            print("REFUSED\n  " + "\n  ".join(faults))
            sys.exit(1)
        print("wrote", write(machine), "and", save(machine))
