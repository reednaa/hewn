"""Save the parts of an open atlas file that were changed by hand.

blender -b Art/Body/Atlas/<kind>.blend --python Art/Body/edits.py

The atlas files are too large for the repository and can be built again. So
only changed parts are kept, one small file each in `Art/Body/Edits`, in the
atlas's own millimetres. A copied object becomes a new part, named after the
object, and a deleted one is left out. To rename an original, change its
`atlas_name` property. To undo an edit, delete its file and build the atlas again.
"""
import hashlib
import os
import re

import bpy
import numpy as np

FOLDER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "Edits")


def shape(o):
    """Corners in atlas millimetres, and triangles."""
    m = o.data
    m.calc_loop_triangles()
    v, t = np.empty(len(m.vertices) * 3, "f4"), np.empty(len(m.loop_triangles) * 3, "i4")
    m.vertices.foreach_get("co", v)
    m.loop_triangles.foreach_get("vertices", t)
    w = np.array(o.matrix_world)
    return (v.reshape(-1, 3) @ w[:3, :3].T + w[:3, 3]) * 1000, t.reshape(-1, 3)


def mark(o):
    """A fingerprint that changes when the shape or the name does."""
    v, t = shape(o)
    return hashlib.sha256(np.round(v, 3).astype("<f4").tobytes() + t.astype("<i4").tobytes() + o.get("atlas_name", "").encode()).hexdigest()


def main():
    if not bpy.context.scene.get("parts"):
        raise SystemExit("This atlas file was not written by build.py, so its changes cannot be told apart. Build the atlas again")
    bpy.context.view_layer.update()
    os.makedirs(FOLDER, exist_ok=True)
    seen, saved = set(), []
    parts = [o for o in bpy.data.objects if o.type == "MESH" and o.users_scene]
    # A copy carries the same marks, but only the original keeps its name.
    for o in sorted(parts, key=lambda o: (o.name != o.get("made_as"), o.name)):
        f, name = o.get("atlas_file"), o.get("atlas_name")
        head = "# shape"
        if f and f not in seen:
            seen.add(f)
            if o.get("made") == mark(o):
                continue
            # Parts that an earlier edit added have no name anywhere else.
            if name != o.get("made_name") or f.startswith("new-"):
                head = f"# name {name}"
        else:
            if not name or name == o.get("made_name"):
                name = re.sub(r"( \[[^\]]*\])?(\.\d+)?$", "", o.name)
            head = f"# name {name}"
            f = "new-" + re.sub(r"[^a-z0-9]+", "-", o.name.lower()).strip("-")
            if f in seen:
                raise SystemExit(f"Two new parts are both named {o.name}")
            seen.add(f)
        v, t = shape(o)
        if len(t) == 0:
            raise SystemExit(f"{o.name} has no faces. Delete it to leave it out")
        lo, hi = v.min(0), v.max(0)
        with open(os.path.join(FOLDER, f + ".obj"), "w", encoding="utf-8") as out:
            out.write(head + "\n")
            out.write("# Bounds " + " ".join(f"{x:.6f}" for x in (*lo, *hi)) + "\n")
            out.writelines("v %.4f %.4f %.4f\n" % tuple(p) for p in v.tolist())
            out.writelines("f %d %d %d\n" % tuple(q) for q in (t + 1).tolist())
        saved.append(name)
    gone = [f for f in bpy.context.scene.get("parts", "").split(",") if f and f not in seen]
    for f in gone:
        with open(os.path.join(FOLDER, f + ".obj"), "w", encoding="utf-8") as out:
            out.write("# removed\n")
    print("EDITS saved", saved, "removed", gone)


if __name__ == "__main__":
    main()
