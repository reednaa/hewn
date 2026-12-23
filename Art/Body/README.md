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
| `fit.py`, `atlas.py`, `bake.py` | Fit the atlas arm to our bodies and bake the tissue of the arm prototype |
