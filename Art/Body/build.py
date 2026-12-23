#!/usr/bin/env python3
"""Fetch what the bodies are made from and build them again.

python3 Art/Body/build.py [step ...]

fetch     download the sources, about 265 MB, and check them
fit       fit the reference skeleton in both base bodies
atlas     write the medical atlas as Blender files in Art/Body/Atlas
skin      write the skins from people.blend
insides   fill both bodies with the atlas and any edited parts
check     look for gaps and stray parts in the insides
edits     save parts changed by hand in Art/Body/Atlas

Without a step it runs fetch, fit, insides and check. Finished downloads and
fits are kept. Needs Blender 5.3; set BLENDER if it is not on the path. Set
BODY_SOURCES to keep the sources elsewhere than .local-archive/body.
"""
import hashlib
import os
import shutil
import subprocess
import sys
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SOURCES = os.path.abspath(os.environ.get("BODY_SOURCES") or os.path.join(ROOT, ".local-archive", "body"))
ASSETS = os.path.join(ROOT, "Assets", "Body")
BODIES = (("man", "male"), ("woman", "female"))
KINDS = ("bones", "muscles", "nerves", "organs", "vessels")

ATLAS = "https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST/"
ORGANS = "https://cdn.humanatlas.io/digital-objects/ref-organ/"
FILES = [
    ("bodyparts3d/isa_BP3D_4.0_obj_99.zip", ATLAS + "isa_BP3D_4.0_obj_99.zip", "ac7d9ab0b3d75b4c75445f0f39e3782f309bbb321d2191f449773107ae504793"),
    ("bodyparts3d/partof_BP3D_4.0_obj_99.zip", ATLAS + "partof_BP3D_4.0_obj_99.zip", "1fba9424c85fafa28ccebf939fd4a6b36cce216f51ae5936f790b0419cccee11"),
    ("bodyparts3d/isa_element_parts.txt", ATLAS + "isa_element_parts.txt", "a3de74423f943b0d724ae8f59b3a817f87c423a544f8db98113b1980817cbeaf"),
    ("bodyparts3d/partof_element_parts.txt", ATLAS + "partof_element_parts.txt", "3f5f6df1028eb122b30de77c711597b6bb8e5541658e5985859fd228adbf88ea"),
    ("hbm/bundle.zip", "https://download.blender.org/demo/asset-bundles/human-base-meshes/human-base-meshes-bundle-v1.4.1.zip", "811f43accbb31a88266d932f8f5563b2d13586fca0ba2693aad1f5fe582b3515"),
    ("hra-female/3d-vh-f-fallopian-tube-l.glb", ORGANS + "fallopian-tube-female-left/v1.2/assets/3d-vh-f-fallopian-tube-l.glb", "34817c498e038b599b338f8a35e6c1b3cbda576255c4f2ecca6d9efdebac6c15"),
    ("hra-female/3d-vh-f-fallopian-tube-r.glb", ORGANS + "fallopian-tube-female-right/v1.2/assets/3d-vh-f-fallopian-tube-r.glb", "eec911de07307d1a27cfe27c939e3f3562590e5c419e27decaf3b1d7b13ab038"),
    ("hra-female/3d-vh-f-ovary-l.glb", ORGANS + "ovary-female-left/v1.3/assets/3d-vh-f-ovary-l.glb", "defd5cdc4b053b4e92193c5864bab2abae1807864ffde8bde7a7cb57f4736609"),
    ("hra-female/3d-vh-f-ovary-r.glb", ORGANS + "ovary-female-right/v1.3/assets/3d-vh-f-ovary-r.glb", "381df741bf3d2511716e68db3ff70d94c0eda770d28a503af2d9fcb7b65113f8"),
    ("hra-female/3d-vh-f-pelvis.glb", ORGANS + "pelvis-female/v1.3/assets/3d-vh-f-pelvis.glb", "6ef3436e42b7203afcdfa075e57098e97c4e1aaaec08cfdacf6300ba3d5a551d"),
    ("hra-female/3d-vh-f-urinary-bladder.glb", ORGANS + "urinary-bladder-female/v1.2/assets/3d-vh-f-urinary-bladder.glb", "4bec5fdc117cbc4247a7d16f22f320717264f0fe7cae75fcb2e06432e1ab1a3c"),
    ("hra-female/3d-vh-f-uterus.glb", ORGANS + "uterus-female/v1.2/assets/3d-vh-f-uterus.glb", "41014d2b222c2dbbe8d1cc38206b0099ce76d79659a9fdea9f28b8c7d669b864"),
]
BUNDLE = "hbm/x/human-base-meshes-bundle-v1.4.1/human_base_meshes_bundle.blend"
UNPACK = [("bodyparts3d/isa_BP3D_4.0_obj_99.zip", "bodyparts3d/x", "bodyparts3d/x/isa_BP3D_4.0_obj_99"),
          ("bodyparts3d/partof_BP3D_4.0_obj_99.zip", "bodyparts3d/x", "bodyparts3d/x/partof_BP3D_4.0_obj_99"),
          ("hbm/bundle.zip", "hbm/x", BUNDLE)]


def source(path):
    return os.path.join(SOURCES, *path.split("/"))


def fingerprint(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def get(item):
    path, url, want = item
    out = source(path)
    if os.path.exists(out):
        if fingerprint(out) != want:
            sys.exit(f"{out} is not the version these bodies were made from. Move it away and fetch again")
        return
    os.makedirs(os.path.dirname(out), exist_ok=True)
    part = out + ".part"
    print("fetching", url, flush=True)
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"}), timeout=60) as r, open(part, "wb") as f:
        shutil.copyfileobj(r, f, 1 << 20)
    if fingerprint(part) != want:
        os.remove(part)
        sys.exit(f"{url} has changed since these bodies were made")
    os.replace(part, out)


def fetch():
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(get, FILES))
    for archive, folder, made in UNPACK:
        done = source(archive) + ".unpacked"
        if not (os.path.exists(done) and os.path.exists(source(made))):
            print("unpacking", archive, flush=True)
            with zipfile.ZipFile(source(archive)) as z:
                z.extractall(source(folder))
            open(done, "w").close()
    print("sources ready in", SOURCES)


def blender(log, *args, **env):
    """Run Blender without the user's own settings, and keep what it says."""
    app = os.environ.get("BLENDER") or shutil.which("blender") or "/Applications/Blender.app/Contents/MacOS/Blender"
    path = source(f"logs/{log}.log")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        r = subprocess.run([app, "--factory-startup", "-t", "3", "-b", "-Y", "--python-exit-code", "1", *args], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT, env={**os.environ, **env})
    if r.returncode:
        with open(path) as f:
            sys.exit(f"{log} failed, see {path}\n" + "".join(f.readlines()[-15:]))
    print("done", log, flush=True)
    return path


def script(name):
    return os.path.join(HERE, name)


def both(run):
    with ThreadPoolExecutor(2) as pool:
        list(pool.map(lambda b: run(*b), BODIES))


def joints(sex):
    return source(f"fits/fit_{sex}.npz")


def fit():
    os.makedirs(source("fits"), exist_ok=True)

    def one(_, sex):
        # Written under another name first, so a stopped run leaves no half file.
        if not os.path.exists(joints(sex)):
            part = source(f"fits/part_{sex}.npz")
            blender(f"fit-{sex}", source(BUNDLE), "--python", script("fit.py"), "--", sex, part)
            os.replace(part, joints(sex))
    both(one)


def atlas():
    out = os.path.join(HERE, "Atlas")
    kept = [k for k in KINDS if os.path.exists(os.path.join(out, k + ".blend"))]
    if kept:
        sys.exit("Art/Body/Atlas already exists and may hold your changes. Run the edits step, then move it away")
    blender("atlas", "--python", script("anatomy.py"), "--", source("bodyparts3d"), out)


def edits():
    for kind in KINDS:
        path = os.path.join(HERE, "Atlas", kind + ".blend")
        if os.path.exists(path):
            with open(blender(f"edits-{kind}", path, "--python", script("edits.py"))) as f:
                print("".join(line for line in f if line.startswith("EDITS")), end="")


def skin():
    blender("skin", script("people.blend"), "--python", script("export.py"), "--", ASSETS)


def insides():
    def one(who, sex):
        out = os.path.join(ASSETS, who + ".tissue")
        blender(f"insides-{who}", "--python", script("whole.py"), "--", source("bodyparts3d"), joints(sex), os.path.join(ASSETS, who + ".skin"), sex, out + ".part",
                HRA_FEMALE=source("hra-female"))
        os.replace(out + ".part", out)
    both(one)


def check():
    with open(blender("check", "--python", script("check.py"), "--", ASSETS)) as f:
        print("".join(line for line in f if line.startswith(("man", "woman"))), end="")


STEPS = dict(fetch=fetch, fit=fit, atlas=atlas, skin=skin, insides=insides, check=check, edits=edits)
if __name__ == "__main__":
    wanted = sys.argv[1:] or ["fetch", "fit", "insides", "check"]
    if any(w not in STEPS for w in wanted):
        sys.exit(__doc__)
    for w in wanted:
        STEPS[w]()
