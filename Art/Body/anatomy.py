"""Collect every part of BodyParts3D 4.0 in named, editable Blender files.

blender -b --python Art/Body/anatomy.py -- <folder of the unpacked atlas> <output folder>

One mesh per part, named in English, in metres, facing -Y. Meshes that both
halves of the atlas share are stored once. Parts in `Edits` replace the
originals. The parts are sorted into files so
that none is too large for GitHub.
"""
import glob
import os
import re
import sys
from collections import defaultdict

import bpy
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from atlas import edited  # noqa: E402
from edits import mark  # noqa: E402

KINDS = (("nerves", r"nerve|brain|gyrus|cereb|spinal cord|ventric|thalam|nucle|pons|medulla|retina|optic|eyeball|lens|cornea|sclera|iris|lobule|cortex|callosum|hippocamp|fornix|insula|putamen|pallid"),
         ("vessels", r"arter|vein|aort|vena|venous|sinus|atri|ventricle|valve|heart|vascular|trunk"),
         ("muscles", r"muscle|tendon|ligament|fascia|flexor|extensor|abductor|adductor|biceps|triceps|gluteus|head of|part of|oblique|rectus|aponeuro|membrane|interosse|lumbric|levator|pronator|supinator|bursa|soleus|vastus|psoas|deltoid|trapezius|serratus|scalen|rhomboid|pectoral|teres|spinatus|constrictor|digastric|pterygoid|masseter|temporalis"),
         ("bones", r"bone|vertebra|rib|phalanx|femur|tibia|fibula|humerus|radius|ulna|scapula|clavicle|sternum|sacrum|patella|cartilage|disk|disc|maxilla|mandible|tooth|incisor|molar|canine|skull|talus|calcaneus|cuboid|cuneiform|navicular|metacarp|metatars|hamate|lunate|capitate|pisiform|scaphoid|trapezi|triquetr|sesamoid|coccy|concha|vomer|palatine|manubrium|xiphoid"))


def names(folder):
    """The most specific English name of every element file."""
    size, of = defaultdict(int), defaultdict(list)
    for path in glob.glob(os.path.join(folder, "*_element_parts.txt")):
        for line in open(path, encoding="utf-8").read().splitlines()[1:]:
            concept, name, file = line.split("\t")[:3]
            size[concept] += 1
            of[file].append((concept, name))
    return {f: min(c, key=lambda c: (size[c[0]], len(c[1])))[1] for f, c in of.items()}


def main(folder, out):
    name = names(folder)
    files = {}
    for path in glob.glob(os.path.join(folder, "x", "*", "*.obj")) + glob.glob(os.path.join(folder, "x", "*", "*", "*.obj")):
        files.setdefault(os.path.basename(path)[:-4], path)
    for f, (path, n) in edited().items():
        if path is None:
            files.pop(f, None)
        else:
            files[f] = path
            if n:
                name[f] = n
    groups = defaultdict(list)
    for f in sorted(files):
        n = name.get(f, f)
        kind = next((k for k, r in KINDS if re.search(r, n)), "organs")
        groups[kind].append((f, n))
    print("ATLAS", {k: len(v) for k, v in groups.items()}, "unnamed", sum(f not in name for f in files))
    os.makedirs(out, exist_ok=True)
    for kind, parts in sorted(groups.items()):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        home = bpy.data.collections.new(kind)
        bpy.context.scene.collection.children.link(home)
        skin = bpy.data.materials.new(kind)
        skin.diffuse_color = {"nerves": (0.86, 0.72, 0.35, 1), "vessels": (0.55, 0.07, 0.08, 1), "muscles": (0.45, 0.11, 0.09, 1), "bones": (0.8, 0.73, 0.56, 1)}.get(kind, (0.62, 0.32, 0.25, 1))
        points = 0
        for f, n in parts:
            v, t = [], []
            for line in open(files[f], encoding="ascii", errors="replace"):
                if line.startswith("v "):
                    v.append([float(x) for x in line.split()[1:4]])
                elif line.startswith("f "):
                    t.append([int(x.split("/")[0]) - 1 for x in line.split()[1:]])
            v = np.array(v)
            # Triangles in the source share no corners. Weld them.
            u, back = np.unique(v.round(4), axis=0, return_inverse=True)
            back = back.ravel()
            t = [q for q in ([int(back[i]) for i in f] for f in t) if len(set(q)) == len(q)]
            m = bpy.data.meshes.new(f"{n} [{f}]"[:63])
            m.from_pydata((u / 1000).tolist(), [], t)
            m.materials.append(skin)
            m.polygons.foreach_set("use_smooth", [True] * len(m.polygons))
            o = bpy.data.objects.new(m.name, m)
            o["atlas_file"], o["atlas_name"] = f, n
            home.objects.link(o)
            points += len(u)
            o["made"], o["made_as"], o["made_name"] = mark(o), o.name, n
        bpy.context.scene["parts"] = ",".join(f for f, _ in parts)
        path = os.path.join(out, f"{kind}.blend")
        bpy.ops.wm.save_as_mainfile(filepath=path, compress=True)
        print("SAVED", kind, len(parts), "parts,", points, "vertices,", os.path.getsize(path) >> 20, "MB")


main(*sys.argv[sys.argv.index("--") + 1 :])
