# Apple silicon physics measurements

The [generated valley trials](Valley.md) cover simultaneous tree contacts,
walking and terrain streaming. The cutaway below isolates fracture and
debris in the fixed cove.

## Rust cutaway, 23 December 2026

The physics pass groups neighbouring fracture faces in the grass contact
grid and reuses unchanged branch geometry and mass integrals. Shorter work
ranges spread the thick end of a taper across workers. Settled chips skip
distant terrain edits unless a supporting rock could have moved.

We alternated two Rust 1.100.1 release builds on an Apple M1 Pro for
[seven pairs](PhysicsRustRuns.csv). Both used the same inputs and save
format. The optimized copy included only the physics changes and the
terrain edit query. Timings cover simulation and CPU mesh generation for
frames 1–429. Frame 0 stages the fall. Metal drawing and presentation
are separate.

| Median of seven runs | Before | After |
| --- | ---: | ---: |
| Mean CPU frame, ms | 2.914 | 2.282 |
| Median CPU frame, ms | 1.170 | 1.142 |
| 95th percentile, ms | 8.897 | 5.903 |
| 99th percentile, ms | 12.894 | 8.932 |
| Maximum, ms | 20.219 | 12.315 |
| Mean of the 13 frames with branch breaks, ms | 12.115 | 7.091 |
| Frames over 16.67 ms, out of 429 | 2 | 0 |

System load varied. The ratio of mean times within each pair ranged from
1.26× to 1.49×, with a median of 1.29×. Mean time and the 95th percentile
fell in all seven pairs. Median frame time fell in three. The branch
break row includes frames where the cumulative branch count increased.

All six simulation counters matched on every frame. In a separate
[replay](physics_replay.rs), the saved world, moving mesh and landed mesh
also matched in length and Rust `DefaultHasher` digest on all 430 frames.
Use the [timing script](Physics.py) with a matching reference checkout.
Run the same replay source and toolchain in both trees and compare CSV
output. Omit `--every-frame` for the six standard checkpoints.

```sh
python3 Trials/Performance/Physics.py /path/to/reference --runs 7
cargo run --release --example physics_replay -- --every-frame
```

## Earlier C++ cutaway

The headless cutaway runs the same 430 inputs at 60 Hz with a joined soil
bed. Frame zero stages 22 earlier axe strokes. The remaining 429 frames
include simulation and CPU mesh generation. Metal drawing and presentation
are measured separately in [Rendering.md](Rendering.md).

On an Apple M1 Pro running macOS 27.3 with Apple Clang 21 and `-O3`,
the **median paired speedup was 3.06×**. This divides the mean frame
time of the original engine by the mean for the optimized engine within
each pair, then takes the median of those ratios. The five ratios ranged
from 2.62× to 3.50×. All 430 frames matched on all six simulation counters
in every run.

| Metric, median of five runs | Original | Optimized |
| --- | ---: | ---: |
| Staging, ms | 4,662 | 1,480 |
| Mean CPU frame, ms | 17.155 | 5.238 |
| Median CPU frame, ms | 6.630 | 2.802 |
| 95th percentile, ms | 57.518 | 21.418 |
| 99th percentile, ms | 155.961 | 48.170 |
| Maximum, ms | 228.391 | 59.117 |
| Frames over 16.67 ms, out of 429 | 103 | 28 |

The [paired results](PhysicsRuns.csv) include runs during other builds
and tests on this Mac. System load varied substantially. In the last pair
the mean fell from 13.746 to 5.238 ms. The heaviest fracture frames still
exceeded the CPU budget for 60 Hz. These figures do not predict display FPS.

## What changed

- The CPU keeps a compact array of soil sites. On Apple silicon, paired
  ARM64 `FADDP` instructions reduce eight neighbour distances and preserve
  the scalar search's tie order. Boundary sites retain the scalar search.
- The app starts a Metal Voronoi clipping pass while the CPU prepares the
  outer landscape. A shared input buffer supplies the same sites to both
  processors. The shader uses explicit fused interpolation and a corrected
  quotient. The CPU handles non-unified devices, missing kernels, failed
  dispatches and overflowing polygons. The site array costs 3.91 MiB for
  512,000 cells. The two temporary Metal buffers total 78.13 MiB, and the
  engine releases them before generating the soil patch meshes.
- Dense stone bins contain ordered neighbourhoods for short contacts.
  Ray queries skip bounded runs of faces while keeping the original face
  order. Runs spanning multiple moving anchors use horizontal bounds only.
- The grain solver uses NEON deinterleaving loads and packed comparisons
  to recover eight wood columns at a time before applying edited pages.
  A stress solve keeps the clipped outlines it needs for its second pass.
  Refits carry forward bounds only for an unchanged material frame, taper,
  profile and row range. Affected rows are checked again.
- Debris support queries skip repeated corners while the friction solver
  retains their original order and multiplicity. A refit compares all the
  vertices of an old scar before reusing its contact samples. Large batches
  of rigid transforms write disjoint portions of the final vertex array
  in parallel. Every field is filled before the renderer sees the array.

## Verification

The reference, CPU and Metal runs agreed on all six snapshots at frames
0, 180, 320, 335, 360 and 429. Each snapshot records the byte count and
SHA-256 of the entire saved world, moving vertex array and landed vertex
array separately. The 798 rows of the growth and mowing trace matched.
The M1 Pro produced all 512,000 polygons with the same ordered neighbours
and corner coordinates as the CPU, without an overflow fallback.

The separate grain test streams 342 layers of 49 × 49 columns, including
a masked range and sparse page edits. It checks every output against an
individual field lookup before timing nine batches. On this run the median
bond layer fell from 6.18 to 0.82 microseconds. A solid occupancy layer
fell from 2.03 to 0.51 microseconds. These are isolated kernel measurements.

## Reproduction

> These measurements compare versions of the engine from before it was ported to Rust. Check out commit `67dd062`, the last one in C++, to run the commands below.

Use a macOS shell in the source root with Apple Clang and Python 3.
The reference directory can also be an existing copy of the original
source. Both builds must use matching simulation inputs and archive format.

```sh
mkdir -p build/physics-reference
git archive c11c678 Engine | tar -x -C build/physics-reference
python3 Trials/Performance/Physics.py build/physics-reference --runs 5
make -j4 test
make bench
make test-metal-bed
xcrun clang++ -std=c++20 -O3 -Ibuild/physics-reference/Engine Trials/Performance/Grain.cpp -o build/grain-before
xcrun clang++ -std=c++20 -O3 -IEngine Trials/Performance/Grain.cpp -o build/grain-after
./build/grain-before
./build/grain-after
```

The Python driver alternates which engine goes first and checks all six
physics counters at each frame. It writes individual frame timings under
`build/physics-replay`. Avoid concurrent builds when collecting timings.
The separate Metal check needs access to a GPU. If the current checkout
also includes other archive changes, use a matching source tree from
immediately before the optimization for the following comparison. The
`perf/combined` branch and `c11c678` use matching archive formats.

```sh
build_replay() {
    xcrun clang++ -std=c++20 -O3 -fobjc-arc -I"$1/Engine" \
        -DSW_METAL_BED="$2" Trials/Performance/PhysicsReplay.mm \
        -framework Foundation -framework Metal -o "build/replay-$3"
    "build/replay-$3" > "build/replay-$3.csv"
}
build_replay build/physics-reference 0 reference
build_replay . 0 cpu
build_replay . 1 metal
cmp build/replay-reference.csv build/replay-cpu.csv
cmp build/replay-reference.csv build/replay-metal.csv
```

To compare the growth trace, compile `Trials/Growth/Measure.cpp` with
`-std=c++20 -O3` once with each engine include path and compare stdout.
The targeted checks in `Tests/PhysicsKernels.cpp` and
`Tests/BranchStrain.cpp` also run under AddressSanitizer and
UndefinedBehaviorSanitizer with `-O1 -fsanitize=address,undefined`.
