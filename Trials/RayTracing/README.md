# Sunlight on Apple M1 Pro

**Use the split raster maps during play.** They recover contact shadows under pebbles and small plants at almost the original walk cost. Tiled triangle tracing is useful for evaluating light leaks, comparing shadow bias and making stills. A full direct-light ray per visible surface fragment missed a 16.7 ms GPU budget at the 95th percentile on this walk.

The [source archive](probe.tar.gz) preserves an independent snapshot of the native cove renderer and simulation from before the survival, art, antialiasing and visibility changes. The same 1,116,226 starting triangles, 41,171 grass stems, cameras, sun and shader treatment are used across variants. The playable engine can evolve without changing these baselines.

## What changed on screen

Open each sheet at full resolution. **Top left** is the original raster map, **top right** is tiled direct sunlight, **bottom left** is local ray tracing and **bottom right** is split raster.

[Walk to the cove](Results/rgb-000.png) · [Pebbles and flowers](Results/rgb-004.png) · [Direct visibility alone](Results/mask-004.png)

![Four shadow methods on the shore](Results/rgb-004.png)

The center pebbles almost float in the original. The hard ray test catches thin blades and individual petals. The split maps retain a softer contact edge. Across all six survey views the whole-scene and tiled ray visibility images matched byte for byte. In the pebble view the mean absolute difference from the tiled visibility mask fell from 31.08 to 19.33 on a 0–255 scale with split maps. Local rays reached 23.48. These are differences from a single hard ray, which has its own bias and aliasing.

## Measured GPU time

Apple M1 Pro, macOS 27.3. These figures come from the original C++ build of the probe with Apple clang 21. Metal reported both `supportsRaytracing` and `supportsRaytracingFromRender`. These flags establish API availability. No assumptions about dedicated hardware are needed.

Each cell gives median / 95th percentile in milliseconds including hierarchy updates. MiB is the device's allocated Metal memory after warm-up on the walk. It excludes ordinary CPU allocations.

| Method | Walk 800×450 | Dig 800×450 | Mow 800×450 | Walk 1280×720 | MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| raster | 4.23 / 4.59 | 3.49 / 5.76 | 5.03 / 7.70 | 5.16 / 5.45 | 109.5 |
| whole | 12.09 / 22.66 | 7.85 / 58.00 | 19.54 / 27.57 | — | 336.4 |
| tiles | 12.00 / 23.58 | 8.55 / 10.17 | 19.06 / 28.13 | 15.89 / 28.47 | 319.9 |
| contact | 5.21 / 8.35 | 7.69 / 9.42 | 8.95 / 10.14 | — | 319.9 |
| local | 4.61 / 6.15 | 6.13 / 7.64 | 7.11 / 11.46 | 5.42 / 6.88 | 235.5 |
| split | 4.25 / 4.57 | 3.56 / 4.40 | 5.39 / 8.49 | 5.24 / 5.50 | 109.9 |

At 800×450 each method and shot ran three times in rotating order. Each run discarded 30 warm-up frames and measured 180 frames at 30 simulation steps per second. Each larger walk ran once. Total measured frames were 10,440. The host was shared with other development work. Small differences may be noise. Mowing is a useful warning that the split pass does not win every workload.

The benchmark serializes frames and omits readback. CPU time covers step and command submission. GPU time spans the first command buffer's GPU start to the render buffer's GPU end. Consecutive command buffers can have overlapping timestamps. The hierarchy interval is reported separately and already included in that span. Wall time includes the CPU wait through GPU completion. The [summary](Results/summary.csv) includes tail timings, startup costs and build counts. The [raw frames](Results/frames.csv.gz) retain all samples.

## What each path does

* `raster` caches a single 3072² directional depth texture until an edit.
* `whole` packs the original terrain, editable surface, props and actual blade triangles in one bottom-level acceleration structure. A Metal fragment intersector accepts the first opaque hit on an 80 m ray toward the sun. The minimum ray distance is 2.5 mm.
* `tiles` uses the same ray with one fixed structure and 128 editable structures. A changed triangle count triggers a rebuild. Fixed topology permits an in-place refit. Changed geometry and grass lengths flow through the same support offsets and blade curve as rendering. An instance structure is rebuilt on edits.
* `contact` keeps the raster map and adds rays up to 36 cm long within 5 m of the viewer, where the map reports some sun.
* `local` keeps only the 613,066 editable caster triangles. It traces up to 24 cm for nearby sun-facing soil and stone receivers, fading out between 3.8 and 5 m.
* `split` uses a 2304² static map and a 2016² editable map projected over a 24 m square. Only the latter is refreshed after digging or mowing. Volumetric sunlight samples the static map.

All ray variants replace or supplement the directly visible surface's sun test. Reflections, water, fog and moving equipment retain their existing raster passes. They still incur the original map refresh on edits. Wind is sampled when the relevant caster data is built. It does not force a refit every frame, so exact moving leaf shadows can lag the visible geometry. The results concern direct sunlight in this scene and do not measure path tracing or global illumination.

On frames with a terrain edit the median GPU hierarchy cost dropped from 42.80 ms for the single structure to 0.94 ms for tiles. For mowing it dropped from 3.47 to 0.55 ms. Initial construction during walk warm-up took 71.97 ms, 105.02 ms and 45.50 ms for whole, tiles and local respectively.

## Reproduce on macOS

Use a local Metal session with a stable Rust toolchain. The archive contains the probe, shaders, build scripts, Cargo.lock and matching vector math from commit `eb8874e20f3b5807251f3c4a1ed93344cd949a98`. Run these commands from the repository root to unpack the sources in a temporary directory.

```sh
work=$(mktemp -d)
tar -xzf Trials/RayTracing/probe.tar.gz -C "$work"
cd "$work/Trials/RayTracing"
make
./build/probe
./build/probe --scene 0 --sun-mode tiles --size 800x450 --shot survey --frames 6 --png build/survey
./build/probe --sun-mode local --shot dig --bench 180 --report build/dig.csv
python3 compare.py --full
sh compare-frames.sh
```

A bare probe prints device support. Python 3 uses only the standard library. Omitting `--full` runs one rotation at 800×450. Fresh measurements go under `build/full` or `build/quick`. The optional frame script uses FFmpeg to stack unscaled captures and check the masks under `build/frames`. It reuses existing captures in that directory. Pass `--inspect 4` to the probe for raw sun visibility.

In the extracted probe, see `Engine/ray_sun.rs` for hierarchy construction, `Shaders/RaySun.metal` for triangle intersection, `Shaders/World.metal` for shading and `Engine/renderer.rs` for command submission.
