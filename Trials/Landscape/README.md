# Valley field checks

Use **Game → New Valley…** and enter **7** for the [riverbank](../../Docs/Images/Valley/River.png). Save with **⌘S**. **Game → Continue Last Saved Valley** returns to the most recently saved valley.

The recordings are local files under `Output/Valley/`. The repository includes the stills and measurements below.

| Recording | How it was made |
| --- | --- |
| River walk (`Walk.mp4`) | The ordinary walker moved 25.76 m from spawn. The renderer streamed 15 detail pages. |
| First axe (`FirstAxe.mp4`) | A route planner knew the natural cluster positions, walked 10.55 m and used normal targeting, pickup and crafting actions at three sites. |
| Place and recover (`Place.mp4`) | The fixture put an actual generated stick in hand. The builder embedded it, recovered the same identity and moved it. |
| Flood (`Flood.mp4`) | The test set up a channel, a headpond and twelve members with real timber and cord. Water and structural physics took over. Eleven members released. Downstream depth rose from 8 cm to 34 cm by 6.5 seconds. |

The [twenty views](../../Docs/Images/Valley/Starts.png) show seeds 0–19 in row order during development. They precede the final canopy and tint adjustments. The [100-seed run](Seeds.csv) checks empty hands, safe footing, forward travel and water balance. It makes no claim that all starts can supply an axe.

On an M1 Pro the packaged seed 7 walk with native 2560 × 1440 and 4× MSAA measured 15.49 ms median, 18.27 ms p95 and 49.60 ms worst in [100 timed frames](Bench.csv). The offscreen benchmark waits for every frame. It covers a short camera path and excludes window presentation.

## Reproduce

Run from the repository root on an Apple Silicon Mac.

```sh
make test ONLY="generated valley_fall"
make test-seeds test-expedition
make build/landscape-field
build/landscape-field --seed 7 --shot dam --frames 210 --aa msaa --size 1280x720 --png build/dam
build/landscape-field --seed 7 --shot slots --size 960x540 --png build/slots --save-dir build/SlotTest
```

The [field harness](field.rs) also accepts `explore`, `expedition` and `build`. Add `--hud` to show controls. PNG output samples one frame per second. Use `--raw -` for BGRA at 30 frames per second.

[generated.rs](../../Tests/generated.rs) checks site adjacency, distant contact, bank diversion, gaps, pressure, timber, swimming and a cross-page save with reversed site activation. [valley_fall.rs](../../Tests/valley_fall.rs) uses the axe from the walking test, stages the cutting position by a distant tree and compares the next 40 simulation steps after a mid-fall reload.
