# Body models

Everything here opens in Blender 5.3 or later.

| File | What it holds |
| --- | --- |
| `people.blend` | Both bodies: skin with three levels of sculpting detail, eyes, painted skin tone, materials, a 49-bone rig with weights, and a hidden reference skeleton for each |
| `Atlas/bones.blend`, `muscles.blend`, `vessels.blend`, `nerves.blend`, `organs.blend` | The whole BodyParts3D atlas, 2,234 parts of one adult man, each a named object in metres. Parts are sorted by name, so a few may sit in the wrong file |

## Change a body

1. Edit `people.blend`. Sculpt on the Multires modifier, repaint the `tone` colours, or adjust joints and weights.
2. Run `blender -b Art/Body/people.blend --python Art/Body/export.py -- Assets/Body`.
3. Start the game. `--body man` and `--body woman` choose a body from the command line.

The game reads the vertex colours, not the materials. Keep the bone names, the `tone` colours and the object names, because the exporter looks for them.

## Scripts

| Script | Purpose |
| --- | --- |
| `export.py` | Writes `Assets/Body/man.skin` and `woman.skin` from `people.blend` |
| `people.py` | Built the first `people.blend`. Running it again replaces hand edits |
| `anatomy.py` | Built the files in `Atlas` |
| `whole.py` | Fits the whole atlas to a body and writes `Assets/Body/man.tissue` or `woman.tissue` |
| `parts.py` | Says what tissue each part of the atlas is, and corrects its odd names |
| `fit.py`, `atlas.py`, `bake.py` | Fit the atlas arm for the separate arm exhibit. `whole.py` shares their joints and helpers |

## Change the insides

The insides follow the skin, so run this again after a change to a body's shape:

```
HRA_FEMALE=<folder with the female .glb files> blender -b --python Art/Body/whole.py -- <BodyParts3D folder> <joints from fit.py> Assets/Body/woman.skin female Assets/Body/woman.tissue
```

`HRA_FEMALE` is only needed for the woman. Set `ATLAS_CACHE` to a file to skip reading the atlas again, and delete that file after changing `parts.py`. Then run `make test ONLY=body`.

`.tissue` starts with `HTIS`, a version and the list of parts, each with its tissue and name. Then come the lowest cell and the size of the grid, and runs of equal cells. The low 11 bits of a cell name its part and the high 5 bits its section of the body.
