# Generated valleys on Apple silicon

## Results

We compared release builds on an Apple M1 Pro, macOS 27.3 and Rust
1.100.1. Each pair used the same gameplay, with and without the performance
changes. For the CPU walks we alternated which version ran first and
report medians across runs. [Individual measurements and hashes](ValleyRuns.csv)
include the order within each pair.

The default world at `17f3e4e` and in this optimization change starts
with [resting logs](#resting-logs-at-spawn). We also tested a separate
gameplay build with moving pines to measure many simultaneous contacts.
The moving-pine results below, including the combined rendering trial,
apply to that build. The optimization preserves the existing spawn rules.

### Moving pines at spawn

Seed 7 starts with 31 fallen trees. Simulating their contact with the
ground, branches and grass dominates the first seconds of play. Across
three pairs per seed the mean step time fell by 41% and 47%. The p95
still exceeds the 16.67 ms budget for 60 Hz while the trees settle.

| Seed and region | Build before, ms | Build after, ms | Mean step before, ms | Mean step after, ms | p95 before, ms | p95 after, ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7 Reach | 341 | 158 | 11.37 | 6.66 | 45.38 | 30.79 |
| 560137 Islands | 278 | 125 | 9.58 | 5.10 | 32.03 | 20.47 |

Each moving trunk contributes only the meadow bins within reach of its
branches and leaves. Sorting and deduplicating those bins preserves the
original order when two crowns overlap. A bounding box for each piece
of timber rules out distant neighbors. Each integration step refreshes
the box of the body that moved.

### Simulation and rendering together

At 2560 × 1440 with 4× MSAA, the field HUD and two frames in flight,
the mean interval between completed frames fell by 36% on seed 7 and
42% on seed 560137. The table shows before → after. On seed 7 one
in five intervals still exceeded the 60 Hz budget during the opening.

| View | Frames per build | Mean interval, ms | p95 interval, ms | Intervals over 16.67 ms |
| --- | ---: | ---: | ---: | ---: |
| 7 Reach | 720 | 18.41 → 11.74 | 33.17 → 22.00 | 377 → 144 |
| 560137 Islands | 720 | 15.26 → 8.88 | 25.19 → 14.79 | 301 → 1 |
| Idle cove | 600 | 6.06 → 5.99 | 6.09 → 6.01 | 0 → 0 |

The camera stayed at spawn. Each frame advanced the simulation by
1/120 s. We ran optimized, reference, reference, optimized, discarding
30 warmup frames per run and pooling the two runs per build for each
view. The p95 is the observation at rank `ceil(0.95 × count)`.
The [individual runs](ValleyFrames.csv) include CPU and GPU times.
Work overlaps across frames. The interval includes submission gaps
and excludes presentation and display synchronization.

Moving vertex counts matched on every timed frame. In a separate
allocation run all 45 image hashes matched. The largest Metal sample
over the 44 cove views fell from 416.1 to 217.2 MiB. After switching
to seed 7 with moving pines it fell from 720.7 to 494.6 MiB.

With Metal validation enabled, we also compared the optimized renderer
to the full triangle stream in the same build. All 1,000 images matched
byte for byte across the valley, a camera rotation, the cutaway, digging,
mowing and HUD changes. The last four used an odd width of 1,025 pixels.

### Resting logs at spawn

The gameplay from `17f3e4e` starts with resting logs. This second trial
covers all six regions in five pairs per seed. Step times here are in
microseconds.

| Seed and region | Build before, ms | Build after, ms | Mean step before, µs | Mean step after, µs | p95 before, µs | p95 after, µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7 Reach | 317 | 137 | 464 | 361 | 868 | 688 |
| 0 Islands | 256 | 115 | 809 | 304 | 1,361 | 499 |
| 560137 Islands | 258 | 106 | 556 | 269 | 1,314 | 541 |
| 4 Heath | 261 | 110 | 266 | 185 | 1,322 | 424 |
| 12 Estuary | 249 | 108 | 434 | 339 | 1,233 | 595 |
| 1 Highlands | 142 | 62 | 210 | 176 | 457 | 325 |
| 5 Overlook | 233 | 99 | 435 | 360 | 733 | 637 |

All 41 walk pairs across the two scenes matched on route size, travel
distance and the three hashes. Across 100 seeds the separate start
check matched on every non-timing column. The 430-frame cutaway also
kept all six simulation counters unchanged. In five alternating pairs,
the median of the mean CPU frame times after staging fell from 2.900
to 2.096 ms and the median p95 fell from 8.732 to 5.500 ms. These
timings exclude drawing and presentation. System load and temperature
varied during the measurements.

## Reproduce

Run from the source root on a Mac with Apple silicon. The walk runs without
a window. The streaming and upload trials need a Metal device. The commands
use the checkout's spawn rules. Reproducing the moving-pine measurements
requires the separate gameplay changes in both comparison builds.

```sh
cargo build --release --example valley_step --example valley_seeds --example frame_upload --example frame_rate
target/release/examples/valley_step 7 0 560137 4 12 1 5
target/release/examples/valley_step --every-frame 7 560137 > walks.csv
target/release/examples/valley_step --stream
target/release/examples/valley_seeds 100
HEWN_TRIAL_SEED=7 target/release/examples/frame_rate 360 valley 2560 2 2 1 0
HEWN_TRIAL_SEED=560137 target/release/examples/frame_rate 360 valley 2560 2 2 1 0
target/release/examples/frame_rate 300 idle 2560 2 2 1 0
target/release/examples/frame_rate --residency
MTL_DEBUG_LAYER=1 target/release/examples/frame_upload
```

To compare with an earlier version, copy `Trials/Performance/valley_step.rs`
and its `[[example]]` entry from `Cargo.toml` into that source tree. Use the
same `frame_rate.rs` for both builds. Run each binary from its own source
root so it loads its own shaders. Use the same Rust toolchain, alternate
which executable runs first and compare the non-timing columns before
interpreting the timings. The hashes are intended for comparisons within
a toolchain.

## Walking

The first timer covers generating the field, building the world and
starting the player. The second covers 480 forward steps at 60 Hz, each
including the walker, simulation and moving geometry. Saving and hashing
are outside the timed sections. The trial hashes the initial terrain,
props and resources, the moving vertices once per second and the final
save. It checks water conservation after the walk.

With `--every-frame` the trial prints hashes of the save, moving mesh and
settled debris for every step. It omits timings because hashing the meshes
changes cache use. On the moving-pine builds, both 480-step walks matched
at every step. A separate walk through each of the seven seeds above also
matched on the route size, distance and all three standard hashes.

The game assigns tree, resource and root IDs in scatter order. Workers
grow crowns, shade rocks, gather resources and plant the meadow while
preserving that order. Soil edits carry revision numbers so a resource
can check all the tiles supporting it before resampling the ground.
Each in-flight upload slot tracks which support blocks it has seen.

On islands, a level sea with zero flow stays at rest. A changed bed,
depth or discharge brings the affected rows back into the solver, with
one extra row per substep for wave travel. Rivers with a spring still
advance the full active front. The generated-world test checks a
disturbed sea against the same solver forced to visit every wet row.

## Streaming

The streaming trial jumps between ten disjoint neighborhoods on seed 7.
It polls every two milliseconds until the nine nearby detailed pages
arrive. `ready_ms` includes worker time and polling delays.
`all_focus_ms` sums time on the calling thread, including eviction.
`slowest_delivery_ms` is the longest call at a location that increased
the number of resident pages. No draws are submitted during this trial.

The page workers compute panel bounds while emitting the triangles and
copy one panel at a time into the final Metal buffer. The calling thread
receives the completed buffer and its visibility ranges. Subsequent soil
edits replace the affected panels, including the cut faces along edges.
The upload trial compares every panel against the CPU vertices and a
separate scan of their bounds.

In three alternating pairs, the median of the 30 slowest delivery calls
per build fell from 3.544 to 0.155 ms. Total calling-thread time per
location fell from 17.27 to 3.57 ms. Median time until all nine pages
arrived fell from 42.44 to 35.35 ms. These timings include no Metal
validation overhead. They isolate the terrain changes from shader work.

See [rendering](FrameRate.md) for offscreen GPU measurements and
[physics](Physics.md) for the cutaway replay.
