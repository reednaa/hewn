# Body models

Everything here opens in Blender 5.3 or later.

| File | What it holds |
| --- | --- |
| `people.blend` | Both bodies: skin with three levels of sculpting detail, eyes, painted skin tone, materials, a 49-bone rig with weights, and a hidden reference skeleton for each |
| `Atlas/*.blend` | The whole BodyParts3D atlas, 2,234 parts of one adult man, each a named object in metres. Too large to commit, so build it with `build.py atlas` |
| `Edits/*.obj` | Parts of the atlas changed by hand. They replace the originals |

## Change a body

1. Edit `people.blend`. Sculpt on the Multires modifier, repaint the `tone` colours, or adjust joints and weights.
2. Run `blender -b Art/Body/people.blend --python Art/Body/export.py -- Assets/Body`.
3. Start the game. `--body man` and `--body woman` choose a body from the command line.

The game reads the vertex colours, not the materials. Keep the bone names, the `tone` colours and the object names, because the exporter looks for them.

## Change the insides

```
python3 Art/Body/build.py fetch atlas     # once: download the sources, write the Blender files
python3 Art/Body/build.py edits           # after editing Atlas/*.blend: save the changed parts
python3 Art/Body/build.py                 # fit the insides to both bodies and check them
make test ONLY=body
```

- **Edit a part** in `Atlas/*.blend` and save the file, then run `edits`. A copied object becomes a new part, named after the object, and a deleted one is left out. To rename an original, change its `atlas_name` property. Commit `Edits` and `Assets/Body`.
- **Names decide what a part does.** `parts.py` picks its tissue from its name, and `Game/body_plan.rs` finds muscles, nerves and bones by name.
- **Undo an edit** by deleting its file in `Edits`, moving `Atlas` away and running `atlas` again.
- **After changing the skin**, run the plain build again, so the insides follow it. Large changes to a body's proportions also need new joints: `fit.py` measures them on the original base bodies, not on `people.blend`.

The sources are about 265 MB to download and 1.2 GB unpacked, in `.local-archive/body`. Every download is checked against the version these bodies were made from. If a site goes away, put copies from another computer in that folder.

`.tissue` starts with `HTIS`, a version and the list of parts, each with its tissue and name. Then come the lowest cell and the size of the grid, and runs of equal cells. The low 11 bits of a cell name its part and the high 5 bits its section of the body.

## Scripts

| Script | Purpose |
| --- | --- |
| `build.py` | Runs all the others: downloads, fits, builds and checks |
| `edits.py` | Saves the parts changed by hand in `Atlas` |
| `check.py` | Looks for broken vessels and stray or missing parts. Can draw cross-sections |
| `export.py` | Writes `Assets/Body/man.skin` and `woman.skin` from `people.blend` |
| `people.py` | Built the first `people.blend`. Running it again replaces hand edits |
| `anatomy.py` | Built the files in `Atlas` |
| `whole.py` | Fits the whole atlas to a body and writes `Assets/Body/man.tissue` or `woman.tissue` |
| `parts.py` | Says what tissue each part of the atlas is, and corrects its odd names |
| `fit.py`, `atlas.py`, `bake.py` | Fit the atlas arm for the separate arm exhibit. `whole.py` shares their joints and helpers |
