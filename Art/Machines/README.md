# Machines

One script builds every machine from its list of sizes. Blender 5.3 or later.

```
blender -b --python Art/Machines/build.py -- engine winch
blender -b --python Art/Machines/check.py -- engine winch
blender -b --python Art/Machines/look.py -- <folder> whole cut-top winch
```

| File | What it holds |
| --- | --- |
| `engine.json`, `winch.json` | Sizes and joints. The model and the simulation both read them |
| `build.py` | Writes `<name>.blend` here and `Assets/Machines/<name>.machine` for the game |
| `check.py` | Reads the `.machine` files on its own, compares them with the `.blend`, and moves every joint to find parts that run into each other. Takes one to two minutes |
| `look.py` | Renders pictures. Its views are listed at the top |
| `shapes.py` | Solids that any machine can use, such as gears, springs, studs and lathed profiles |
| `<name>.blend` | The model, to look at or to edit. Every part is a named object |

Every part is a complete closed solid. A cylinder has its bore, a pipe has its inside and a bolt fills its hole, because the game can slice a machine anywhere and shows what is really there. No two parts share the same space, and the clearances are real: 0.15 mm round the piston, 0.05 mm in a bearing.

## Add a machine

1. Write `<name>.json` with sizes and joints.
2. Add a function that builds its parts to `build.py`.
3. Run the script. It refuses a part that isn't closed. A joint may only build on a joint above it in the list. Where a joint repeats a size, add the pair to `FITS`, so that the two can't drift apart.
4. Add its motion to `cycles` in `check.py` and run the check.
5. Load it with `engine::machine::Model::load("<name>")` and give each joint its angle or distance.

## Axes

Game axes are X right, Y up and +Z towards the viewer. Blender (x, y, z) becomes (x, z, -y).

## How the engine moves

A machine is modelled at rest, with every joint at 0. For the engine that is top dead centre at the start of the power stroke, with both valves shut, the clutch in and the starting handle engaged. The crank has turned by `q`, and four strokes take 4π.

| Joint | Value |
| --- | --- |
| `crank` | `q` |
| `cam` | `q / 2`. The gear turns it the other way, and its axis says so |
| `piston` | `r cos q + √(l² − r² sin² q) − r − l`, with half the stroke `r` and the rod length `l`. Never above 0 |
| `intake tappet`, `exhaust tappet` | `lift · cos²(π (q − m) / (closes − opens))` while the valve is open, else 0. `lift` is `intake tappet lift` or `exhaust tappet lift`, and `m` is midway between `opens` and `closes` |
| `intake rocker`, `exhaust rocker` | `asin(tappet / rocker arm)` |
| `intake valve`, `exhaust valve` | `sin(rocker) · (valve x − rocker shaft x)`. Both reach `valve lift` |
| `throttle` | 0 is shut, π/2 is open |
| `handle reach` | 0 is engaged, `handle travel` is free. The claw has a slope that throws the handle out when the engine runs faster than the hand |
| `handle` | As `crank` while it is engaged |
| `clutch reach` | 0 grips, `-clutch travel` lets go |
| `clutch lever` | `asin(clutch reach / 0.24)`, as the crank lies 0.24 above its pivot |
| `output`, `clutch plate` | One angle for both, since the plate slides on a key. As `crank` while the clutch grips |

The rod and the springs follow the joints they link. The cams are the exact shape that gives this lift under a flat tappet. That needs a base circle of 0.038: on a smaller one the exhaust cam would come to a point, and `build.py` refuses it. The cams, tappets and pushrods stand at z = ±0.058, intake in front, because the big end of the rod sweeps the space between. Long rocker hubs bring the motion back to the valves at z = 0.

The section at z = 0 shows the bore, both valves, the intake, the plug, the jet and the tank. The exhaust leaves towards -Z, behind the section. The tank holds 4 litres. The petrol is a part of its own and is modelled up to `petrol level`, which makes 2.95 litres.

## How the winch moves

| Joint | Value |
| --- | --- |
| `input` | As the engine's `output` |
| `counter` | `input · 15 / 60` |
| `drum` | `counter · 14 / 56` |
| `near sheave`, `far sheave` | `-drum`. Rope that winds onto the drum turns them the other way round, and their radii are equal |
| `brake` | 0 is on, `-brake travel` is off. The lever moves with the shoe |
| `hook` | The rope ends at the joint. The collar of the eye bolt sits `eye bolt seat` below it, on top of the load, and its shank goes 0.110 deeper |

The engine and the winch share one origin. Their couplings meet at z = -0.357.

## `.machine`

Little-endian. Text is one length byte and then UTF-8. `u32` and `f32` are four bytes, and a point is three `f32` in metres.

1. `HMCH`, version `u32` = 1.
2. Sizes: count `u32`, then for each one its name and value `f32`.
3. Joints: count `u32`, then for each one its name, kind `u8`, parent `u8`, `from` `u8`, `to` `u8`, and the points `at`, `axis` and `end`. 255 means none.
4. Parts: count `u32`, then for each one its name, material, joint `u8`, flags `u8`, colour `u32`, point count `u32`, triangle count `u32`, the points, and for each triangle three `u32` point numbers and three `u32` corner normals.

Triangles face outwards, counterclockwise. Corner normals keep rounded edges smooth and are packed as `Vertex::encode` does: each axis is `n * 127 + 127.5` rounded down, x in the low byte, then y, then z.

| Kind | Name | Motion |
| ---: | --- | --- |
| 0 | `fixed` | None |
| 1 | `turn` | Turns about `axis` through `at`. The axis is one long |
| 2 | `slide` | Moves along `axis`. The axis is one long |
| 3 | `link` | Joins `at` on `from` to `end` on `to` |
| 4 | `stretch` | As `link`, and its length changes with the distance |
| 5 | `free` | The game places it |

A joint with a parent moves with it. Flag 1 keeps a part whole when someone looks inside. Flag 2 marks a part that is only drawn, without mass.

Colour 0 means the bare material. Any other colour is paint on the outside, so a cut through the part still shows its material.

Materials are `cast iron`, `steel`, `bronze`, `ceramic`, `copper`, `petrol`, `wood`, `leather` and `rubber`.
