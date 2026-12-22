# Grass and leaves

[Build the frame viewer, film and Mac kit](#reproduce). Open `Output/Field/Growth.html` to replay the film or unpack `Output/Hewn-Field-11.zip` to use the kit.

The viewer runs offline. Keep `Growth.mp4`, `Meadow.png` and `Growth.csv` beside the HTML file. Choose a chapter, pause and use the arrow keys to inspect individual frames. The readout comes from [a second simulation run](Measure.cpp) with the same inputs. It counts material in the whole scene, including pieces outside the camera. Each chapter starts a fresh world. A second replay produced an identical CSV across all 798 frames. The packaging script writes checksums for the archives and film to `Trials/Growth/SHA256.txt`.

## What to look for

- **Pine** shows an axe crossing the plates under a low bough. Seven fragments entered flight, with a total of 3.416 g. The camera tilts down after contact. The cut does not consume the entire leaf by default.
- **Footsteps** follows two feet through the cove. The simulation starts with 5,594 bend records from material already bearing on the grass. This walk brings another 1,060 stems into the contact solver. A record can persist while the blade is pinned or recovering.
- **Axe** cuts eight blades weighing 0.573 g in total. This film starts the camera low. The live practice asks you to crouch. Its test gets 15 cuts because the posture, time and wind differ.
- **Mower** follows the same pass from two directions. At frame 504, 587 strips were airborne and 3,831 had landed. The final cut contains 5,122 strips weighing 150.105965 g. The rotor leaves each rooted interval where the moving edge passed. The count peaks at 682 loose strips in flight. Watch the final view for the difference between the cut lane and the taller growth beside it.
- **Litter** follows the walker down the autumn path. Of 3,673 leaves, 27 ended more than a centimetre from their initial position. Up to 16 were airborne at once. A small displacement can be hidden by another leaf.

The film runs at 30 frames per second. Both axe shots run at half simulation speed. The walk through the autumn leaves runs at two thirds of normal speed. The edit switches viewpoints during mowing and holds the final view for 44 extra frames. The [frame log](measure.csv) indexes the film and the source from zero. The viewer starts at one. To inspect the end of a motion, use the final frame before the next chapter.

## Contact and identity

[All 29 test programs](results.log) passed. [Vegetation](../../Tests/Vegetation.cpp) checks two cuts on one leaf and a miss through the opening. It tests conservation of area and mass, a neighbouring limb's triangle references, flower transport and a loose grass strip cut a second and third time. The two new pieces must still meet at the same seam. After reloading a scene, a further 120 updates reproduce the same archive byte for byte.

[Meadow](../../Tests/Meadow.cpp) drives the rotor through a strip of 6,223 stems. The unpowered pass leaves them intact. A powered pass cuts 3,937 stems, the same and higher passes cut none, and lowering the rotor creates another 3,937 clippings. Source intervals tile each blade without duplication or loss. [Trample](../../Tests/Trample.cpp) checks contact, recovery, permanent set and the release of a pin after lifting the wood.

[Voronoi](../../Tests/Voronoi.cpp) checks 5,768 reciprocal faces and 20,000 nearest-site queries. Wood and mineral cells are layered prisms. The terrain remains a field of polygonal columns. Grass and leaves have a line of material sites and flexible surface geometry. Individual needles, independently tearing petals, unrestricted volumetric soil and collisions among every loose particle remain open. The mower is a practice device. Its rotor is driven directly and it uses four height samples for its support plane.

## Measurements

Apple M1 Pro, 1280 × 720, Ultra AA. In the [packaged app](window.csv), the 105 measured intervals after 30 warm-up frames had a median of 16.67 ms, a 95th percentile of 17.26 ms and a maximum of 17.66 ms. The median GPU time was 11.43 ms. This was a short scripted meadow walk.

A separate [mower pass in the unzipped kit](mower-window.csv) recorded 306 intervals. Median frame time was 16.67 ms, p95 was 17.55 ms and the slowest interval was 32.25 ms. GPU time reached 21.09 ms at p95. There are still frames that miss a 60 Hz budget.

The following offscreen runs wait for each GPU submission. Their wall times exclude presentation. The GPU times include the whole view. The cove walk had one large stall. These measurements do not establish a frame-rate guarantee.

| Run | Frames | CPU median | GPU median | Wall median | Wall p95 | Wall max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Cove walk](walk.csv) | 180 | 0.81 | 11.11 | 12.72 | 17.19 | 91.08 |
| [Mowing](mow.csv) | 168 | 2.25 | 11.82 | 15.56 | 18.45 | 26.90 |
| [Low pine](bough.csv) | 126 | 1.00 | 8.41 | 11.01 | 14.69 | 25.20 |
| [Grass cut](grasscut.csv) | 96 | 0.78 | 7.66 | 9.35 | 11.91 | 24.73 |

All times are in milliseconds. A comparison of [4× MSAA](mow-msaa.csv) and [MSAA with temporal accumulation](mow-hybrid.csv) brought median GPU time on the same mowing pass down to 8.84 and 9.59 ms respectively, from 11.82 ms on Ultra. Neither improved the wall time at p95 on this run. All three yielded the same 5,122 cuts. **K** cycles these modes in the game.

## Reproduce

Run from the project root with Xcode command line tools, FFmpeg, FFprobe and Node available.

```sh
make -j5 all test
make package
bash Trials/Growth/Film.sh
xcrun clang++ -std=c++20 -O3 -IEngine Trials/Growth/Measure.cpp -o build/Growth/Measure
./build/Growth/Measure > Trials/Growth/measure.csv
node Trials/Growth/Review.mjs
bash Trials/Growth/Pack.sh
./build/hewn --shot mow --bench 168 --fps 30 --size 1280x720 --report build/Growth/mow.csv
./Output/Hewn.app/Contents/MacOS/hewn --shot meadowwalk --window-test 135 --fps 60 --size 1280x720 --report build/Growth/window.csv
./Output/Hewn.app/Contents/MacOS/hewn --shot mow --window-test 336 --fps 60 --size 1280x720 --report build/Growth/mower-window.csv
```

[Practice checks](practice.log) also tested the six hand-tool starting files. The app stages its practice worlds internally and keeps them independent from survival. The separate [play mode checks](../../Tests/PlayModes.cpp) include the powered equipment sandbox.
