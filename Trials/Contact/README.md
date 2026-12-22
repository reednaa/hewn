# Replaying contact

The [film generated below](#reproduction) records a native Metal render. Its cameras move between locations. The field route gathers and assembles each tool, positions the player and triggers the ordinary input actions. The pine sequence begins after 22 swings. The last angle replays the fall at the rock. Timing labels in the [interactive map](../../Output/Field/Ground.html) measure simulated time from release. The film uses slow motion.

## Reproduction

Run these commands from the project root. They use the Apple toolchain. The film needs FFmpeg, the map needs Node, and exporting the optional still needs librsvg.

```sh
make -j4 app test
make bench
bash Scripts/Film.sh
sh Trials/Contact/build.sh
node Trials/Contact/Check.cjs
rsvg-convert -w 1500 build/Ground.svg -o Output/Field/Ground.png
```

The map records the load, the deformed axes of surviving wood, attached leaf positions within 5 mm of support and changes to the soil. The exporter fails if a leaf lies more than 1 mm below support or if displaced volume fails to balance. The Node test runs the actual map script against a canvas recorder, uses every jump button, replays the timeline, toggles the layers and exercises a narrow screen layout.

## Practice starts

```sh
xcrun clang++ -std=c++20 -O3 -IEngine Trials/Contact/Practice.cpp -o build/lessons
./build/lessons
```

This generates six starts under `Output/Field`. Run `make app` to use them with the optional launchers in `Output`. Each is reloaded into a newly generated world and checked for exact archive equality. The check advances normal player movement for a second, crouching at the quarry. It then finds the actual contacted face and verifies the first swing releases material. [Recorded results](../Performance/v9-practice.txt) include initial contact energy. Personal saves are separate.

## CPU replay

```sh
xcrun clang++ -std=c++20 -O3 -IEngine Trials/Contact/Time.cpp -o build/frame-time
./build/frame-time > build/timing.csv
```

Each row contains CPU time for one call to the native simulation at 60 Hz. Row zero includes acquisition of tools and preparation of the existing cut. Across [run 1](../Performance/v9-timing-1.csv), [run 2](../Performance/v9-timing-2.csv) and [run 3](../Performance/v9-timing-3.csv), the remaining 1,287 frames have a median of 1.78 ms, p95 of 15.19 ms and maximum of 31.75 ms. 53 frames exceeded 16.67 ms. Metal drawing and display timing are excluded. Work to reduce the slow fracture frames remains.

The forestry regression advances the soil at 120 Hz. It records 1.9786 L transferred. The 60 Hz film route records 1.9182 L. Both conserve the total. This is a known dependence on the soil update cadence. The [suite log](../Performance/world9.txt) includes the three landscapes, archive validation, impact tests and complete survival routes.
