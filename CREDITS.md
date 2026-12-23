# Credits

## Bodies

| Source | Used for | Licence |
| --- | --- | --- |
| [Human Base Meshes](https://www.blender.org/download/demo-files/) 1.4.1, realistic male and female bodies by Dan Ulrich | Skin of both bodies | CC0 |
| Human Base Meshes 1.4.1, realistic skeleton by Paul Kotelevets | Joint positions, and the reference skeleton in `Art/Body/people.blend` | CC0 |
| [BodyParts3D](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/) 4.0 | Bones, muscles, tendons, vessels, nerves and organs of both bodies. `Art/Body/build.py` downloads the whole atlas | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Human Reference Atlas](https://humanatlas.io/) 3D reference organs, uterus 1.2, ovaries 1.3 and fallopian tubes 1.2 of the Visible Human female | Uterus, ovaries and tubes of the woman. Her pelvis was used to place them | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |

BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International.

**Changes to BodyParts3D:** the parts were warped to fit our two bodies, turned into 2 mm tissue, and grown or thinned to meet the skin. The source is one adult man, so the woman's organs, apart from those named above, are his, fitted to her.

**Changes to the Human Reference Atlas:** the organs were scaled to our pelvis, the uterus was enlarged by 35%, and all were turned into 2 mm tissue.

**Our own approximations, in neither source:**
- Muscles: rectus abdominis, internal oblique, transversus abdominis, latissimus dorsi, multifidus, masseter, both pterygoids and temporalis.
- Nerves of the arms and legs, the spinal cord below the head, and the cauda equina.
- Lung tissue between the airways, fat, and skin thickness.
- The carotid arteries and jugular veins through the middle of the neck, where the atlas has a gap.

The copies it writes to `Art/Body/Atlas` keep the original shapes, apart from any parts in `Art/Body/Edits`. Shared corners were joined, units changed to metres, and each part named after its entry in the atlas.
