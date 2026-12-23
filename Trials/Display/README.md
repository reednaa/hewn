# Native display and workshop controls

[Download Hewn](https://github.com/reednaa/hewn/releases/latest) · [Compare the old and new picture](../../Docs/Images/Display/Prompt.png) · [Record the workshop](#regression-checks)

## What the player sees

The old 1280 × 720 window always received a 1280 × 720 image. On this Mac it covered 2560 × 1440 backing pixels. Ultra rendered four times as many pixels internally and then discarded that extra detail before the interface was drawn. The window enlarged the result.

The default now presents 2560 × 1440 pixels in the same window, with four coverage samples per pixel for the world. The display size follows the window, including changes in backing scale. The interface uses 110% of its original layout size. **View** shows the actual presentation resolution. Use **⌘+**, **⌘−** and **⌘0** to adjust or reset the interface. Use **⌃⌘F** for full screen.

In the [grass comparison](../../Docs/Images/Display/BeforeAfter.png) and [interaction prompt comparison](../../Docs/Images/Display/Prompt.png), the left crop is a 720p capture from the previous app enlarged 2× with bilinear filtering. The right crop is from the same scene in the new build at native size. Both pictures have the same camera. The interface layout has also changed.

[First view](../../Docs/Images/Display/Arrival.png) · [Practice](../../Docs/Images/Display/Practice.png) · [Inventory](../../Docs/Images/Display/Inventory.png) · [Recipes](../../Docs/Images/Display/Recipes.png) · [Workbench](../../Docs/Images/Display/Workshop.png) · [Basket](../../Docs/Images/Display/Storage.png)

## Timing

The cove walk ran with the interface visible on an Apple M1 Pro. The 1512 × 982 point screen has 3024 × 1964 backing pixels. The [extracted 0.12.0 release](release12.csv) presented a 2560 × 1440 picture. Over 360 measured frames the interval was **16.67 ms at the median**, 17.57 ms at the 95th percentile and 17.67 ms at the 99th. The slowest frame took 41.58 ms. Median GPU time was 9.74 ms. Earlier runs in the [development window](liveRetina.csv) and [first packaged Retina build](packaged.csv) measured median frame intervals of 16.67 and 16.55 ms.

The following measurements are offscreen GPU times in milliseconds from the initial display experiments, before the later physics and render upload changes. Each run had 30 warm-up frames and 150 measured frames. The full-display tests used the dimensions of the panel. They exclude window presentation and do not measure the refresh rate.

| Capture | World setting | Median | 95th percentile |
| --- | --- | ---: | ---: |
| [Previous 1280 × 720](baseWindow.csv) | Ultra | 9.16 | 10.88 |
| [Previous renderer at 2560 × 1440](baseNative.csv) | 4× MSAA | 9.21 | 10.86 |
| [Updated 2560 × 1440](native.csv) | 4× MSAA | 9.16 | 10.86 |
| [Previous renderer at 3024 × 1964](baseFullUltra.csv) | Ultra | 34.61 | 35.67 |
| [Previous renderer at 3024 × 1964](baseFull.csv) | 4× MSAA | 12.08 | 13.66 |
| [Updated 3024 × 1964](full.csv) | 4× MSAA | 11.79 | 13.29 |
| [Same output at 85%](full85.csv) | 4× MSAA | 10.01 | 11.61 |
| [Same output at 70%](full70.csv) | 4× MSAA | 7.99 | 9.79 |

These results cover one machine and one route. Dense debris and other displays can change frame time. Choose 85% or 70% world resolution to reduce the cost of the scenery. Ultra remains available for captures. It doubles both scene dimensions before multisampling.

## Regression checks

Run these commands individually from the project root. The last two need a local Mac graphics session. The control test briefly opens a self-closing game window.

```sh
make test
make test-display
make test-controls
```

- [display.rs](../../Tests/display.rs) covers point conversion, odd sizes, 1× and 2× windows, portrait and ultrawide layouts.
- [display_metal.rs](../../Tests/display_metal.rs) exercises all seven AA choices and changes resolution with command buffers still in flight. The solid workshop interior contained 2,929,696 identical pixels across the native, 85%, 70% and 50% world settings. Its 12 preview tiles used a 1219 × 598 texture. The test also checks Unicode labels, ellipses, hover text and unchanged world bytes.
- [panels.rs](../../Tests/panels.rs) exercises the panel actions and archived pocket layout. [interaction.rs](interaction.rs) sends local mouse events to the shipping AppKit view. It moves and swaps objects, cancels a drag during zoom, moves stock in both directions between a basket and pack, and clicks through the visual controls.
- The axe run starts empty, uses the gathering actions on three natural sources and then follows the stone, cord and axe recipes. It checks all four component references, pins and equips the assembled axe, then unlashes it and verifies recovery of the selected pieces. Total carried mass stayed at 2,518,000 mg.
- A version 12 practice landscape from 0.11.0 loaded with its bow and axe intact. Saving added slot data. A second load and save produced byte-identical landscape data and the same game image. Use 0.12.0 to reopen the updated saves.

## Reproduce the captures

Offscreen captures retain explicit output sizes. An ordinary window uses the screen backing scale. For a live test leave out `--size` to exercise automatic resizing. A window benchmark with an explicit size fixes the output for reproducibility.

```sh
make all
./build/hewn --shot walk --window-test 390 --fps 60 --hud --report build/live-window.csv
./build/hewn --shot walk --bench 150 --fps 60 --hud --size 3024x1964 --aa msaa --ui-scale 110 --render-scale 85 --report build/display-85.csv
./build/hewn --shot workshop --hud --size 3024x1964 --aa msaa --ui-scale 110 --png build/workshop.png
```

The 38-second recording generated below uses the same AppKit event handlers as play. The recording begins when **Practice → Inventory and Crafting** opens with gathered materials. The control test uses the same menu selector, including returning to Survival and checking both archived states. A cursor and a press indicator are drawn into the recorded frames because the system cursor is outside Metal. The recording ends with the assembled axe. The control test also checks disassembly and window changes.

```sh
make build/interaction
./build/interaction --shot workshop --size 2560x1440 --aa msaa --ui-scale 110 --save-dir build/DisplayTest --raw - | \
  ffmpeg -f rawvideo -pixel_format bgra -video_size 2560x1440 -framerate 30 -i pipe:0 -an \
  -vf scale=in_range=full:out_range=tv:out_color_matrix=bt709 -c:v libx264 -preset veryfast -crf 16 \
  -pix_fmt yuv420p -colorspace bt709 -color_primaries bt709 -color_trc bt709 -movflags +faststart build/crafting.mp4
```
