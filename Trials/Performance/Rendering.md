# Metal rendering measurements

[Native resolution and HUD measurements](FrameRate.md) cover the current
renderer and include the commands for the current build script.

## Earlier rendering pass

Use the trial scripts from `db75091` to reproduce the historical
measurements below.

On an Apple M1 Pro, the median time from starting the renderer to Metal
completion fell **32.2%** on the 430-frame cutaway. All **1,045** measured
frames across seven runs matched the reference byte for byte.

## Results

Each pair gives the reference and optimized medians in milliseconds from
one interleaved run. CPU time includes encoding and commit. GPU time comes
from the command buffer timestamps. Elapsed time includes the wait for GPU
completion. These intervals can overlap.

| Run | Frames | CPU | GPU | Elapsed |
| --- | ---: | ---: | ---: | ---: |
| Cutaway | 430 | 1.073 → 0.453 | 8.933 → 6.237 | 10.613 → 7.193 |
| Walk | 120 | 0.459 → 0.336 | 5.751 → 5.707 | 6.898 → 6.576 |
| Mow | 120 | 1.052 → 0.404 | 7.683 → 6.504 | 9.669 → 7.505 |
| Dig | 120 | 0.907 → 0.398 | 6.752 → 5.703 | 8.212 → 6.757 |
| Bough | 120 | 0.461 → 0.234 | 6.069 → 5.638 | 7.055 → 6.412 |
| Leaf walk | 75 | 1.048 → 0.388 | 7.048 → 5.850 | 9.042 → 6.957 |
| Wireframe | 60 | 0.392 → 0.264 | 4.074 → 2.211 | 4.990 → 2.858 |

Cutaway elapsed time at the 95th percentile fell from 18.626 to 11.262 ms.
The first five runs used 1280 × 720 and 4× MSAA. Leaf walk used 960 × 540
and hybrid AA. Wireframe used 800 × 450 with AA off. All runs used look 3.

Both renderers received the same world state and camera each frame. The
trial alternated submission order, waited for each command, then compared
all four channels. It excluded ten warmup frames, simulation, readback,
the interface and presentation. Interactive play can overlap CPU and GPU
work. Timing varies with system load, particularly for small differences
such as walk GPU time.

## Reproduce on macOS

> These measurements compare versions of the engine from before it was ported to Rust. Check out commit `67dd062`, the last one in C++, to run the commands below.

Run from the source root with Xcode command line tools and a local Metal
device. The script uses `c11c678` and `8b8efc0` to reverse the rendering
changes in a scratch copy under `build/render-reference`. It keeps the
display settings, MSAA composition path and temporal resolve common to
both versions. This matters because changing the final resolve can alter
pixel rounding. If those commits are unavailable, pass the path to a
matching pre-optimization source tree to the build script.

```sh
sh Trials/Performance/BuildRendering.sh
MTL_DEBUG_LAYER=1 ./build/frame-upload
MTL_DEBUG_LAYER=1 ./build/debris-culling
MTL_DEBUG_LAYER=1 ./build/render-pair 32 cutaway 640 2 > build/render-validation.csv
```

The upload check holds five commands before committing them to exercise
overflow of the three cached frame slots. It checks 15 frames of terrain,
anchors, cut and bent grass, and moving vertices. The culling check compares
120 camera and shadow passes with a CPU reference, including the order of
every surviving index, empty draws and partial final groups.

Run timings with Metal API validation disabled. Each command writes
per-frame durations and the number of changed color bytes to CSV and
returns a failure status if any frame differs.

```sh
./build/render-pair > build/render-cutaway.csv
./build/render-pair 120 walk > build/render-walk.csv
./build/render-pair 120 mow > build/render-mow.csv
./build/render-pair 120 dig > build/render-dig.csv
./build/render-pair 120 bough > build/render-bough.csv
./build/render-pair 75 leafwalk 960 5 1 > build/render-leaf.csv
./build/render-pair 60 walk 800 0 2 1 > build/render-wire.csv
```

## Where the time went

- Frame uploads reuse shared Metal buffers after completion. Each slot
  tracks terrain revisions, old bends and cut fractions independently.
- Four frustum planes fit in one Apple silicon SIMD vector. The editable
  sun map skips terrain and grass batches outside its light projection.
- Indexed grass reuses the endpoints shared by each pair of triangles.
  Wireframe keeps distinct barycentric coordinates and skips the unused
  reflection pass.
- At 196,608 vertices and above, Metal bounds 32 triangles at a time.
  The settled stream only rebuilds changed bounds. Moving geometry also
  receives a local shadow pass. SIMD prefix sums retain triangle order
  in 16-bit index ranges for each view. Smaller meshes and unsupported
  devices use the direct draw path.
