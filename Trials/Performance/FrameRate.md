# Native Metal frame throughput

See [generated valleys](Valley.md#simulation-and-rendering-together)
for frame intervals with the physics and rendering changes combined,
including the opening seconds as the fallen trees settle.

## Rust terrain and water

The release trials compared the renderer in `17f3e4e` with the terrain,
water, visibility and shader changes, keeping the simulation and page
generation fixed. Each build ran from its own source root with its own
shaders. The Apple M1 Pro rendered at 2560 × 1440 with 4× MSAA, look 3,
and the field HUD. The generated shots use seed 560137. Each pair
lists reference → optimized.

### One frame in flight

With one command at a time, GPU work on successive frames cannot overlap.
Metal timestamps show **9.8% less median GPU time** in the generated
valley and **9.7% less** when turning through a full circle. Each shot
ran four 180-frame blocks per build. The first round ran optimized,
reference, reference, optimized. The second reversed that order.

| Shot | Median GPU time (ms) | Mean completion interval (ms) | p95 interval (ms) |
| --- | ---: | ---: | ---: |
| valley | 7.331 → 6.611 | 9.559 → 8.496 | 12.382 → 10.173 |
| spin | 8.262 → 7.459 | 12.143 → 11.161 | 19.252 → 19.363 |
| idle | 9.026 → 8.331 | 11.575 → 11.906 | 19.821 → 20.694 |

The idle cove interval increased slightly despite the shorter GPU time.
The CPU step and encode costs rose from a combined 0.929 to 1.290 ms.

### Two frames in flight

| Shot | Frames per build | Mean interval (ms) | p95 interval (ms) |
| --- | ---: | ---: | ---: |
| valley | 960 | 7.148 → 5.823 | 14.311 → 8.075 |
| spin | 960 | 7.162 → 6.676 | 15.587 → 11.093 |
| idle | 960 | 6.791 → 6.679 | 8.517 → 7.889 |
| walk | 960 | 6.829 → 6.292 | 8.793 → 7.244 |
| ground | 960 | 5.658 → 5.684 | 6.551 → 6.579 |
| cutaway | 1,720 | 7.790 → 7.729 | 14.064 → 13.890 |

The interval measures time between consecutive offscreen Metal completions.
It includes simulation and submission gaps and excludes presentation,
display synchronization and the first 30 warmup frames. The order was
reference, optimized, optimized, reference, followed by the reverse.
Pool four runs per build and take the observation at rank
`ceil(0.95 × count)` for p95.

Host load varied substantially. The unchanged simulation in `valley`
averaged 1.174 and 0.792 ms. In the second round with less contention,
the mean completion interval for that shot was 5.602 → 5.252 ms.
The ground-level camera was slightly slower overall.

### Terrain and Metal allocations

The renderer reuses the six corners of each intact hexagonal valley cell
and keeps one normal per triangle. Edited panels use separate bounds.
Water projections can share an upload until the level changes. The cove
keeps nearby detailed meshes for backtracking and drops distant copies of
unedited patches. The CPU retains the original triangles.

The separate `--residency` trial samples `MTLDevice.currentAllocatedSize`
after draining each command and reading the image. Across 44 cove views,
including the return to the start, the largest sample fell from **416.1 to
217.2 MiB**. After switching to generated seed 7 it fell from **722.1 to
474.9 MiB**. All 45 raw BGRA image hashes matched. These are sampled
Metal allocations and exclude CPU mesh storage.

An independent comparison linked both renderers into the same trial,
loaded each version's shaders and alternated submission order for the
same world and camera. All **2,360 frames** matched byte for byte across
21 sequences covering all seven AA modes, digging, mowing, cutaways,
practice shots, wireframe and five generated seeds.

### Reproduce on macOS

Run from the source root on a Mac with Metal. The reference build needs
the current `Trials/Performance/frame_rate.rs` for `--residency`. Its
timed path is unchanged. Run timing trials with validation disabled.

```sh
cargo build --locked --release --example frame_rate --example render_pair
target/release/examples/frame_rate 240 valley 2560 2 2 1 > valley.csv
target/release/examples/frame_rate 180 spin 2560 2 1 1 > spin-serial.csv
target/release/examples/frame_rate 430 cutaway 2560 2 2 1 > cutaway.csv
target/release/examples/frame_rate --residency > allocation.csv
MTL_DEBUG_LAYER=1 HEWN_TRIAL_SEED=7 target/release/examples/render_pair 90 spin 1281 2 > spin-check.csv
MTL_DEBUG_LAYER=1 cargo test --locked --profile checked --test display_metal -- --save-dir build/DisplayTest
```

Replace `valley` with `spin`, `idle`, `walk` or `ground` for the other
240-frame shots. For serial trials use 180 frames and one of `valley`,
`spin` or `idle`. The fifth positional argument sets the number of
frames in flight. `render_pair` compares the optimized path to the
unculled triangle stream in the same build. `display_metal` also checks
edited ground and compares a drained queue with six queued frames
across three water levels and two projections.

## Earlier C++ renderer

On an M1 Pro at 2560 × 1440 with 4× MSAA and a visible field HUD, the
stationary camera averaged **148.7 completions/s in two short runs** and
**121.3 completions/s over 9,000 frames**. The longer run missed the
8.33 ms interval for 120 Hz in 2,455 frames. The world kept stepping at
1/120 s, including the walker, foliage and water.

### Measurements

The reference uses the rendering files from `db75091`. The changes through
`dfc1707` ran with the same simulation and world data in the isolated
rendering worktree. Both use the coast, Voronoi bed, painted look 3 and
two command buffers in flight. Each cell below lists reference → optimized.

| Run | Frames per version | Mean interval (ms) | p95 interval (ms) | Completions/s |
| --- | ---: | ---: | ---: | ---: |
| Standing | 720 | 7.171 → 6.725 | 8.327 → 7.788 | 139.5 → 148.7 |
| Walk | 240 | 6.589 → 6.481 | 7.747 → 7.685 | 151.8 → 154.3 |
| Cutaway | 860 | 8.583 → 7.965 | 17.883 → 15.076 | 116.5 → 125.6 |

The short standing runs used two blocks of 360 frames per renderer in
reference, optimized, optimized, reference order. The reference exceeded
8.33 ms in 36 intervals. The longest optimized interval was 8.024 ms in
this sample. The walk moves the camera along the exhibit path.

The cutaway used two 430-frame blocks per renderer in the same order.
It advances the physics and shader clocks by 1/60 s per frame. Mean CPU
encoding and commit fell from **1.581 to 0.650 ms**. At frame 334, where
both the rock surface and settled debris change, the two runs took 10.90
and 11.54 ms on the reference and 3.50 and 2.92 ms with the changes.
The simulation step alone took 32–36 ms on this frame. Across the replay,
47 reference intervals and 37 optimized intervals exceeded 16.67 ms.
These figures exclude concurrent physics work on other branches.

Other 240-frame standing checks measured 141.8 completions/s in scene 1
and 178.7 in scene 2. Scene 1 had a p95 of 8.706 ms, so some frames missed
the 120 Hz budget. On the coast, serial submission with the HUD enabled
averaged 86.5 completions/s. Allowing two frames in flight matters.

### Sustained load

The optimized coast run lasted 74.18 seconds. The mean interval was
8.242 ms and p95 was 11.226 ms. Of the 9,000 intervals, 52 exceeded
16.67 ms. The first 600 frames averaged 142.2 completions/s and the last
600 averaged 121.2.

The 9,000-frame reference run immediately afterward averaged 74.4
completions/s. Its individual 600-frame blocks varied from 58.0 to
122.3 completions/s. System load and temperatures were uncontrolled,
so the long runs characterize variability. Use the shorter alternating
runs above for comparisons.

The trial renders into private offscreen textures. It uses the time between
consecutive Metal command completions, including any gaps from simulation
and submission. It excludes startup, 30 warmup frames, drawable acquisition,
presentation and display synchronization. This measures available throughput.
The actual refresh rate and thermal conditions can affect delivered frames.

### What changed

- A Metal depth pass and SIMD reduction find the possible water samples
  after the camera settles. The GPU returns four integers asynchronously.
  Only land and the editable bed occlude the query. The reflection still
  animates every frame within bounds padded for ripples and filtering.
  Camera changes, bed edits and resize discard stale results. Temporal AA
  continues to render the full reflection for its jittered projections.
- On direct and spatial AA paths, the final render encoder draws the HUD
  while pixels are still on the GPU tile. The temporal path keeps its
  separate overlay to preserve history. Identical HUD vertices reuse an
  immutable Metal buffer.
- The field prompt reuses target intersections while the camera, held tool
  and relevant solids are unchanged. It still checks the inventory and
  produces live text each frame.
- A parallel stable counting sort writes edited props directly into the
  two Metal buffers. Large debris uploads copy independent ranges in
  parallel. A generation change can reuse an allocation after its last
  GPU reader finishes. Appends touch only the new suffix.

### Reproduce on macOS

> These measurements compare versions of the engine from before it was ported to Rust. Check out commit `67dd062`, the last one in C++, to run the commands below.

Run from the source root with Xcode command line tools and a Metal device.
If the reference commit is unavailable, pass a matching source directory
to `BuildRendering.sh` as its only argument.

```sh
sh Trials/Performance/BuildRendering.sh
./build/frame-rate-base 360 idle > build/idle-base-1.csv
./build/frame-rate 360 idle > build/idle-new-1.csv
./build/frame-rate 360 idle > build/idle-new-2.csv
./build/frame-rate-base 360 idle > build/idle-base-2.csv
./build/frame-rate-base 240 walk > build/walk-base.csv
./build/frame-rate 240 walk > build/walk-new.csv
./build/frame-rate-base 430 cutaway > build/cut-base-1.csv
./build/frame-rate 430 cutaway > build/cut-new-1.csv
./build/frame-rate 430 cutaway > build/cut-new-2.csv
./build/frame-rate-base 430 cutaway > build/cut-base-2.csv
./build/frame-rate 9000 idle > build/idle-long.csv
./build/frame-rate-base 9000 idle > build/idle-long-base.csv
./build/frame-rate 240 idle 2560 2 1 > build/idle-serial.csv
./build/frame-rate 240 idle 2560 2 2 1 1 > build/idle-scene1.csv
./build/frame-rate 240 idle 2560 2 2 1 2 > build/idle-scene2.csv
```

Both frame-rate binaries accept frame count, shot, width, AA mode, frames
in flight, HUD mode and scene in that order. Defaults are
`240 idle 2560 2 2 1 0`. HUD modes 0 through 3 select hidden, locked field
view, unlocked field view and inventory. The CSV includes CPU step and encode times,
individual GPU duration and the completion interval in milliseconds.
Command durations overlap when multiple frames are queued. For multiple
runs, pool the intervals, sort them, and take the observation at rank
`ceil(0.95 × count)` for p95. Divide 1,000 by the mean interval for
completions per second.

### Pixel checks

All **1,400 frames** in these paired runs matched byte for byte across
6,371,150,400 BGRA bytes. The trial sends the same world and camera to
both renderers, alternates their submission order and checks every output
byte after completion. It exits with a failure if any frame differs.
The hover sequence moves between fixed views and changes HUD panels.

```sh
./build/render-pair 130 idle 2560 2 > build/paired-idle.csv
./build/render-pair 430 cutaway 1280 2 > build/paired-cutaway.csv
./build/render-pair 130 hover 1281 2 > build/paired-hover.csv
./build/render-pair 120 dig 1280 2 > build/paired-dig.csv
./build/render-pair 120 mow 1280 2 > build/paired-mow.csv
./build/render-pair 100 hover 961 1 1 > build/paired-fxaa.csv
./build/render-pair 100 hover 960 5 2 > build/paired-hybrid.csv
./build/render-pair 100 ground 1600 2 > build/paired-ground.csv
./build/render-pair 70 walk 960 0 2 1 > build/paired-wire.csv
./build/render-pair 100 buck 1280 2 > build/paired-buck.csv
```

With one command at a time, median GPU duration in the 1440p standing
test fell from 10.358 to 9.948 ms. Median CPU encoding and commit in the
720p cutaway fell from 0.853 to 0.458 ms. Run timing tests with Metal
validation disabled.

The checks below use API validation. The upload test compares the order
of 35,003 interleaved triangles, keeps outstanding readers during a debris
append and a replacement, then checks that the idle buffer gets reused.
It also checks 15 queued frames with three reusable upload slots. The
culling trial checks every surviving index in 120 camera and shadow passes.

```sh
MTL_DEBUG_LAYER=1 ./build/frame-upload
MTL_DEBUG_LAYER=1 ./build/debris-culling
MTL_DEBUG_LAYER=1 ./build/render-pair 80 hover 1281 2 > build/validation-hud.csv
MTL_DEBUG_LAYER=1 ./build/render-pair 45 cutaway 960 2 > build/validation-cut.csv
MTL_DEBUG_LAYER=1 ./build/render-pair 55 ground 960 0 > build/validation-ground.csv
```
