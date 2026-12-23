# Adaptive engine verification

**Release blocked on frame time.** Two of ten scenes met the 16.67 ms p95 target on the [latest measured build](#release-profile-rerun). Seed 7 took 26.74 ms and seed 560137 took 16.98 ms. Both new Metal paths are opt-in.

| Acceptance check | Evidence | Status |
| --- | --- | --- |
| Full-quality frame time | 2560 × 1440, 4× MSAA, HUD, unchanged spawn, two passes | Failed |
| AppKit work | Draw callback at most 0.025 ms p95 excluding drawable acquisition during idle input | Passed for this trial |
| One additional frame | Single outstanding render job, pixel comparison across two submissions | Queue bounded, physical input latency unverified |
| 4 mm resolution and reduced motion error | Existing material grid, conservative clearance and exact fallback, differential replays | Global motion bound unverified |
| Determinism | Five execution modes, save and resume, different presentation cadences | Passed on tested trajectories |
| CPU fallback | Both optional Metal paths off during the ordinary CPU runs | Passed on tested trajectories |
| Memory | Bounded queues, tracked CPU and Metal allocations, three simulated minutes per seed | Longer isolated run needed |

The timing tables describe development builds from a shared checkout. The isolated engine change excludes concurrent work on fracture, impact previews, the inspection tool and branch removal. The timings have not been remeasured on the isolated commit.

## Reproduce on Apple Silicon

Use an otherwise idle M1 Pro on power. Keep the window visible for AppKit trials. Run from the repository root. The timing driver renders at 2560 × 1440 with 4× MSAA, the normal HUD and two targets. It advances the world by 1/60 second per sample and includes the very first playable frame. The two seed runs start with all the generated timber. The opening covers frames 0–119. Sustained results start at frame 120. No samples are trimmed from the combined result.

```sh
cargo build --release --bin hewn --example frame_rate --example physics_replay --example valley_step
python3 Scripts/adaptive.py scaling
python3 Scripts/adaptive.py replay
python3 Scripts/adaptive.py compare --modes pool metal-geometry metal-pairs dispatch
python3 Scripts/adaptive.py scenes --rounds 1 --require-60
python3 Scripts/adaptive.py scenes --rounds 1 --scene explore --frames 3600 --monitor --output build/adaptive/endurance
python3 Scripts/adaptive.py thermal --rounds 1 --frames 10800 --monitor
HEWN_PROFILE=1 target/release/hewn --window-test 300 --seed 7 --size 2560x1440 --fps 60 --aa msaa --hud --shot idle --save-dir build/adaptive/Window --report build/adaptive/window.csv
```

With `--require-60` the timing driver records the complete suite and returns a failure if any combined p95 exceeds 16.67 ms. The default output directory is `build/adaptive`. Each invocation records per-frame samples and stderr counters. Keep a copy of the pre-change instrumented executable to pass via `compare --before PATH`. The second round reverses the order of the first. Replay compares archives and geometry. The optional Metal backend can fall back to CPU on a headless host, so run the device tests separately.

```sh
python3 Scripts/test.py --jobs 3
cargo test --profile checked --lib
HEWN_BACKEND=metal-geometry MTL_DEBUG_LAYER=1 cargo test --profile checked --lib -- --ignored
make test-display
make test-controls
RUSTFLAGS="-Zsanitizer=thread" cargo +nightly-2026-08-21 run -Zbuild-std --target aarch64-apple-darwin --profile checked --example valley_step -- 7
```

### Reading the measurements

- Completion intervals use successive Metal GPU end timestamps. The first interval starts at the CPU's monotonic clock before frame zero. Command execution durations can overlap. The reported GPU time is the command's duration, which can exceed its completion interval.
- In pipeline mode `encode_ms` measures preparation and handoff on the coordinator. The `encode` phase measures actual encoding on the renderer. In synchronous mode `encode_ms` includes both.
- `HEWN_PROFILE=1` emits phase name, sample count, inclusive elapsed milliseconds and an upper bound on p95 to 25 µs precision. Worker samples sum across threads. The last histogram bucket overflows above 204.8 ms. Counts for `accepted` and `gpu_pairs` describe successful speculative solves and same-version GPU masks used.
- The window measures AppKit draw callbacks, waits, collection-to-command-commit latency and the age of the oldest marked pending input at commit. The `app` counter excludes drawable acquisition and callbacks that find a busy coordinator. These appear as `drawable` and `busy`. A scripted run cannot measure physical device-to-display latency.
- Set `HEWN_ALLOCATIONS=1` on a separate frame-rate run to count requested Rust allocations, reallocations and bytes. Metal residency is sampled after draining the queue. Neither quantity measures DRAM bandwidth.

### Backend selection

`HEWN_BACKEND=serial` executes the same ranges on the caller. `dispatch` selects libdispatch. `pool` selects the persistent work-stealing pool. `HEWN_WORKERS` controls the pool width. The default is six on the ten-core M1 Pro. `HEWN_REFERENCE=1` uses the ordered timber solver, full contact iterations, whole water rows, serial grass recovery and full section evaluation. Existing material bounds, fixed clocks and gameplay rules still apply.

`metal-pairs` adds a versioned swept-bound rejection mask. Only the completed mask for the current pass can remove candidates. The CPU tests the exact axes, joints and fresh poses before committing impulses. `metal-geometry` expands uncut flower heads from resident templates into the upload slot ahead of culling. `metal` requests both prototypes. All use the ordinary renderer. Terrain cap generation and the existing render kernels remain available independently.

### Workloads

In addition to the two generated openings, the scene driver uses the live felling and mining exhibits and the same shovel and mower paths as capture. The generated stress fixtures add a measured volume of water, release 96 unsupported members, launch the individual material fragments from a 4 mm timber cut, and walk through the generated valley. These tests keep the simultaneous spawn falls active. The thermal mode repeats the two opening views for a longer duration. `--frames` and `--rounds` control sample count and repetition.

## Measurements on 23 December 2026

Apple M1 Pro, eight performance and two efficiency cores, 16 GiB. The Mac was shared and the GPU was also serving the desktop. Load varied between rounds. These results do not qualify the release for 60 FPS.

### Completion intervals in milliseconds

The first 480-frame tests used the six-worker pool. A combined p95 at or below 16.67 ms passed in four of ten scenes. The [full distributions](adaptive-scenes.csv) include p50, p99, CPU preparation, GPU duration and final Metal allocation.

| Workload | Opening p95 | Sustained p95 | Combined p95 | Mean step | Mean GPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Seed 7 | 31.95 | 18.03 | 24.73 | 5.93 | 19.37 |
| Seed 560137 | 16.66 | 14.27 | 15.58 | 4.01 | 15.60 |
| Felling | 16.02 | 18.29 | 18.06 | 4.53 | 15.92 |
| Mining | 12.54 | 12.38 | 12.41 | 1.83 | 12.22 |
| Digging | 14.18 | 14.16 | 14.18 | 0.40 | 19.23 |
| Mowing | 16.59 | 15.81 | 15.94 | 1.90 | 19.84 |
| Flooding | 35.49 | 22.18 | 24.48 | 6.50 | 25.11 |
| Collapse | 33.05 | 19.65 | 24.18 | 7.30 | 19.52 |
| Dense debris | 33.24 | 18.89 | 24.62 | 6.32 | 19.99 |
| Exploration | 32.55 | 20.41 | 25.02 | 6.59 | 22.66 |

The simultaneous impacts put simulation on the critical path during opening spikes. In the generated seed 7 trial, the timber phase took 1.48 s of 2.83 s of simulation. The collapse fixture raised that to 2.25 s. Much of sustained play is GPU-limited. In digging, the average simulation ran in 0.40 ms while the average command spanned 19.23 ms.

### Release-profile rerun

The second [480-frame pass](adaptive-verified.csv) includes the final submission ownership checks, AppKit counters and projectile changes. All ten scenes used the same render settings as the first pass. A second Hewn process was running at the start of the tests. Two of ten scenes met the combined frame budget. The following opening, sustained and combined columns give p95 intervals in milliseconds. [Phase timings](adaptive-phases.csv) include both passes, the earlier alternating trials and the longer walk. Phase costs are inclusive milliseconds per frame. Parallel phases sum worker time and can exceed wall time. A blank means the counter was absent.

| Workload | Opening | Sustained | Combined | Mean step | Mean GPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Seed 7 | 31.07 | 25.66 | 26.74 | 5.84 | 25.29 |
| Seed 560137 | 16.49 | 17.09 | 16.98 | 2.96 | 16.75 |
| Felling | 20.34 | 20.42 | 20.42 | 3.98 | 20.29 |
| Mining | 15.40 | 14.12 | 14.49 | 1.70 | 12.83 |
| Digging | 14.10 | 13.51 | 13.68 | 1.54 | 13.81 |
| Mowing | 18.35 | 19.59 | 19.12 | 2.41 | 21.11 |
| Flooding | 35.24 | 33.16 | 33.65 | 4.87 | 36.15 |
| Collapse | 36.97 | 37.19 | 37.19 | 11.84 | 22.16 |
| Dense debris | 98.62 | 33.60 | 66.57 | 15.37 | 23.56 |
| Exploration | 57.99 | 26.51 | 34.83 | 8.01 | 26.62 |

Mining and digging met the target on both passes. On the rerun, the dense debris case took 58.07 ms p95 for the CPU step alone. Of 7.35 s in simulation, 5.11 s went to timber and 1.41 s to debris. The collapse case spent 4.00 s of its 5.66 s simulation time in timber. In flooding the mean CPU step was 4.87 ms while the GPU command duration averaged 36.15 ms. GPU contention alone cannot account for the CPU spikes.

A separate [3,600-frame walk](adaptive-exploration.csv) changed direction every 480 frames. Over one simulated minute it measured 35.06 ms p95 during opening, 26.56 ms sustained and 26.83 ms combined. Whole-device GPU usage averaged 98.91%. Process RSS peaked at 1,154 MiB, then ranged from 422 to 468 MiB over the final 15 samples.

The measured executables predate the completion of concurrent branch-removal changes in the shared checkout. I repeated the compilation, CPU and Metal library checks and full integration suite with those changes present. The timing results apply to the measured executables. No release was packaged.

### Comparisons

The [alternating trials](adaptive-compare.csv) used 300 samples per run. Seed 7 p95 changed from 39.93 and 39.06 ms on the saved pre-change executable to 26.99 and 41.37 ms on the pool. The second pool run was slower than the original. Seed 560137 changed from 25.04 and 25.88 ms to 17.50 and 18.11 ms. Preserve both rounds when comparing changes. Source edits were also being made in the workspace during the evaluation. The baseline and rebuilt executable should be treated as separate builds.

The two rounds averaged together show where CPU time moved. Values are milliseconds per frame. The timber phase includes the collision and leaf jobs. Worker time includes the participant on the caller and can overlap other phases. The fork timer includes execution and joins. It cannot isolate queue administration.

| Seed and build | Simulation | Timber | Geometry | Upload | Worker time | Mean completion interval |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7 baseline | 11.78 | 8.95 | 0.96 | 0.70 | 2.86 | 18.68 |
| 7 pool | 8.87 | 5.76 | 1.06 | 0.88 | 10.09 | 17.59 |
| 560137 baseline | 8.89 | 6.96 | 0.81 | 0.63 | 2.59 | 14.38 |
| 560137 pool | 5.16 | 3.03 | 0.85 | 0.72 | 7.78 | 12.16 |

The GPU collision mask arrived in time on 18 of 1,670 attempts. The geometry prototype reduced CPU transformation work in some runs, but on seed 560137 its mean frame times of 12.01 and 12.75 ms were both slower than the pool's 11.80 and 12.52 ms. Neither prototype passed the combined workload, frame time and regression gates. Both remain opt-in.

CPU-only scaling used two 480-step walks per configuration in reverse order on the second pass. The table gives the mean of the two p95 values in milliseconds. This tuning run preceded the final peer-response and debris-order changes.

| Execution | Seed 7 | Seed 560137 |
| --- | ---: | ---: |
| Serial | 33.39 | 22.43 |
| Dispatch | 22.36 | 13.79 |
| Pool 2 | 26.05 | 16.79 |
| Pool 4 | 22.49 | 13.86 |
| Pool 6 | 22.15 | 13.21 |
| Pool 8 | 22.51 | 13.30 |

Six lanes were fastest on seed 7 and within 0.1 ms of eight lanes on seed 560137. The pool leaves room for the coordinator, rendering and the OS. It gives bounded concurrency independent of libdispatch scheduling.

### Correctness

The shared checkout passed all 43 integration programs, six CPU library tests and three Metal tests under API validation. The earlier 42-program suite also passed before the branch-removal test was added. Display validation, AppKit controls and a 480-frame seed 7 walk under ThreadSanitizer passed during the overhaul. The replay suite compared five modes for both seeds and six felling checkpoints. A separate test resumed halfway through 64 fixed ticks and compared archives, moving vertices and landed vertices against the uninterrupted reference every eight ticks. A discovered difference in landing order was fixed by rebuilding the changed suffix in chip order.

The final generated walks retained their original save, moving and scenery digests. The earlier felling executable produced different hashes from the final build, including a different save length at frame zero. All final backends agreed with the final reference on this workload. The earlier felling trajectory is therefore not a demonstrated match. The disposable caches need no extra save fields.

The cadence test publishes geometry every one, two or six ticks during the simultaneous falls. It compares the archive, moving mesh and landed mesh at every common presentation boundary through 48 ticks. The slab test checks the initial projectile sweep and release after removing the support. The three Metal API validation tests cover agreement of the pair mask with the CPU, rejection of outdated results, live and cut flower vertices, and pixel equality while the world advances during encoding. A separate 90-frame AppKit run used the Metal validation layer.

### Instruments and processor time

The [per-core samples](adaptive-cores.csv) and [GPU activity intervals](adaptive-gpu.csv) come from Instruments Metal System Trace. Both runs used 480 seed 7 frames. The offscreen main thread coordinates simulation. It has different responsibilities from the AppKit thread in a window. Process CPU time sums the weights of running samples. Each core percentage divides its contribution by the interval from the first to the last sample.

| Measurement | Baseline | Updated |
| --- | ---: | ---: |
| CPU sample span, ms | 6,262 | 7,681 |
| Total process CPU, ms | 6,009 | 6,718 |
| Trial main thread, ms | 4,362 | 2,795 |
| Other threads, ms | 1,647 | 3,923 |
| Trial GPU active | 71.06% | 67.58% |
| Device GPU active | 71.18% | 97.39% |
| Concurrent Hewn window GPU active | 0% | 59.61% |
| Device thermal state | Nominal | Fair |

The six pool threads accounted for 3,247 ms, the render thread for 297 ms and the utility workers for 20 ms. GPU activity is the union of each channel's active intervals, clipped to the trial's first and last GPU work. Channels and processes overlap. The simultaneous window in the second trace materially changes the comparison. Its work cannot be subtracted to estimate isolated performance. The hardware counter export returned no samples for shader occupancy or DRAM bandwidth.

To repeat the traces, save the original instrumented executable as `build/adaptive/baseline`, use fresh trace filenames, and run the following commands. The summary script reuses matching XML exports next to each trace if present.

```sh
xcrun xctrace record --template 'Metal System Trace' --time-limit 9s --output build/adaptive/before.trace --env HEWN_TRIAL_SEED=7 --env HEWN_OPENING=1 --launch -- "$PWD/build/adaptive/baseline" 480 valley 2560 2 2 1 0
xcrun xctrace record --template 'Metal System Trace' --time-limit 9s --output build/adaptive/after.trace --env HEWN_TRIAL_SEED=7 --env HEWN_OPENING=1 --env HEWN_PIPELINE=1 --launch -- "$PWD/target/release/examples/frame_rate" 480 valley 2560 2 2 1 0
python3 Scripts/adaptive_trace.py build/adaptive/before.trace build/adaptive/after.trace
```

### Window and pipeline

A 300-interval native window run with seed 7 recorded 301 delivered frames and 107 callbacks with the coordinator busy. The first submitted frame has no preceding display interval. The AppKit draw callback consumed 2.643 ms total with p95 at most 0.025 ms after excluding drawable acquisition. Acquisition alone took 4.625 ms p95. The render credit wait took 0.208 ms total. Collection to Metal commit took 25.925 ms p95. Intervals between frame requests measured 16.85 ms median, 34.21 ms p95 and 53.73 ms p99. The callback meets the application budget in this idle input trial. The display misses the frame budget.

A single renderer can be in transit. A second publication waits for the previous command to be committed. The coordinator retains tick debt while busy. This limits the number of queued snapshots. It does not establish a physical input latency bound. No interactive input occurred during the timed window run. Menu barriers, input handlers, display scanout and a before/after hardware latency measurement remain outside these numbers.

### Endurance and memory

The [endurance samples](adaptive-thermal.csv) contain 10,800 frames per seed, three simulated minutes apiece. The sampler read process RSS and CPU and whole-device GPU usage about once per second. The table skips the first process creation sample. The final column reports Metal allocation after draining the queue.

| Seed | Opening p95, ms | Sustained p95, ms | Combined p95, ms | Last sample, s | CPU mean | Device GPU mean | Peak RSS, MiB | Final 30 s RSS, MiB | Metal, MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 7 | 35.28 | 19.89 | 20.03 | 144.85 | 28.72% | 99.20% | 1,114.84 | 238.98–239.23 | 559.27 |
| 560137 | 21.42 | 15.75 | 15.82 | 114.62 | 36.65% | 99.32% | 895.47 | 222.59–360.17 | 520.34 |

There was no sustained upward RSS trend during these runs. The second trial's RSS dropped near the end. CPU builds overlapped part of the first run. The system reported no thermal or performance warning before or after the runs. Longer tests on an otherwise idle machine are needed for thermal qualification. CPU residency and Metal allocation can overlap on unified memory.

A separate 300-frame seed 7 run counted 218,272 Rust allocations and reallocations requesting 717,889,851 bytes, with 567.62 MiB of Metal allocation after drain. Requested bytes include repeated allocations. A matching allocator baseline was unavailable.

### Remaining release checks

The full 4 mm material data stays authoritative. Reduced flight paths retain the original drift and rotation boundaries. Conservative rejection skips contact work only with a valid clearance bound. Otherwise the existing solver runs. These cases and the replay tests do not certify a 4 mm maximum over every deformation, rotation, stress and contact history. Large coupled interactions and invalidated predictions still rely on ordered CPU solves. The reference shares the engine's underlying material and contact implementations.

The GPU experiments covered flower transforms and timber pair rejection. Further work includes other moving geometry, water, blade and foliage dynamics, debris, fracture, terrain and structure kernels. Water carries double-precision conserved depths and signed face fluxes. Any GPU version needs to preserve paired updates and donor limits across tile edges. Fracture and structural passes must preserve the existing tie order, component identity and load transfer. No new gameplay result currently depends on a GPU readback.
