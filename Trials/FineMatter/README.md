# Fine wood and stone

A 4 mm wood lattice on the trial pine has **19,115,061 addressable sites**. After its first axe strike the grid holds 268,534 bytes of payload. The dense grid required 38,230,122 bytes. Median time to activate and cut the same pine fell from 56.22 ms to 6.10 ms. The first strike released exactly the same 1,755 source atoms in the same 261 fragments under both layouts.

The current build uses 4 mm for wood and stone. Smaller pitches are useful for experiments. At 2.5 mm the median wood strike alone cost 15.72 ms. A 1.25 mm lattice still fits in memory here, but the number of exposed faces, active bonds and independently moving chips makes frequent cuts expensive.

## Reproduce

> These measurements compare versions of the engine from before it was ported to Rust. Check out commit `67dd062`, the last one in C++, to run the commands below.

Run from the repository root on an Apple Silicon Mac with the Xcode command line tools and Python 3.

```sh
# Print the saved results without recompiling.
python3 Trials/FineMatter/report.py Trials/FineMatter/results

# Run both layouts and compare against a separate dense bond graph.
bash Trials/FineMatter/run.sh

# Include the sparse-only pitches below 2.5 mm.
REPEATS=7 bash Trials/FineMatter/run.sh extra

# Include the real world, forest, house, landing and archive tests.
REPEATS=7 bash Trials/FineMatter/run.sh full
```

The Rust engine keeps the correctness checks. `make build/verify build/cliff build/coverage` builds [verify.rs](verify.rs), [cliff.rs](cliff.rs) and [coverage.rs](coverage.rs).

The script creates a fresh directory under `build/`, prints its path and operates only on copies. `Fine.patch` contains the 4 mm wood changes and integration tests. The script applies it to the legacy layout or reverses it on a copy of the integrated source for the dense comparison. Benchmark copies alone expose a runtime pitch switch. All world tests use the native build constants. Stone already used a sparse representation and the same stone kernel runs on both sides. `Cliff.patch` extends the mineral address space for large outcrops. Both patches are already integrated in the live source.

## Measurements

Apple M1 Pro, arm64, Apple Clang 21.0.0, C++20, `-O3`. Each cell below reports the median first impact from seven independently constructed specimens. The [dense](results/dense.csv), [sparse](results/sparse.csv) and [finer](results/extra.csv) logs include all three strikes per specimen. Peak memory and timing vary with hardware and other workloads.

| Wood pitch | Sites in pine | Dense bytes | Sparse bytes | Dense init + impact, ms | Sparse init + impact, ms | Atoms | Pieces | Wood, g |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 mm | 1,283,745 | 2,567,490 | 48,390 | 3.235 + 1.629 | 0.087 + 0.973 | 303 | 78 | 107 |
| 5 mm | 10,087,649 | 20,175,298 | 174,774 | 23.081 + 7.271 | 0.331 + 3.546 | 1,143 | 174 | 54 |
| 4 mm | 19,115,061 | 38,230,122 | 268,534 | 43.452 + 12.768 | 0.414 + 5.685 | 1,755 | 261 | 43 |
| 2.5 mm | 78,712,738 | 157,425,476 | 714,246 | 168.772 + 43.244 | 1.399 + 15.719 | 4,425 | 387 | 27 |
| 2 mm | 151,895,898 | — | 1,132,518 | — | 1.718 + 27.148 | 6,877 | 535 | 22 |
| 1.5 mm | 361,870,264 | — | 2,170,790 | — | 3.145 + 53.887 | 12,102 | 818 | 16 |
| 1.25 mm | 621,596,875 | — | 3,249,990 | — | 5.767 + 84.186 | 17,400 | 1,033 | 14 |

| Stone pitch | Pick impact, ms | Atoms | Pieces | Stone, g |
|---:|---:|---:|---:|---:|
| 8 mm | 0.369 | 44 | 23 | 41.786 |
| 5 mm | 0.744 | 136 | 56 | 34.154 |
| 4 mm | 1.050 | 201 | 63 | 27.751 |
| 2.5 mm | 2.788 | 616 | 164 | 22.060 |
| 2 mm | 4.370 | 1,007 | 228 | 19.010 |
| 1.5 mm | 6.877 | 1,826 | 384 | 14.844 |
| 1.25 mm | 10.297 | 2,713 | 555 | 13.056 |

`Bench.cpp` uses the crafted flint axe, the sampled edge sweep from the game and a 5.9 m procedurally grown pine with seed 42. The stone case uses a generated boulder with seed 10942 and a re-traced 32 J pick strike. The original comparison point is 10 mm wood and 8 mm stone. The same swing is repeated on the changed surface.

Wood initialization measures `wood::activate`. Impact time covers the work from `wood::fracture` through the released meshes and remaining skin, including the actual bond solve. Stone timing covers `StoneDamage::strike`, including local reconstruction, publication and chip launch. Both exclude scene-wide reindexing, subsequent body dynamics and GPU work. These are CPU kernel timings. Grid bytes count vector capacities, row descriptors, transverse column data and allocated pages. The totals exclude allocator bookkeeping, reference-count control blocks, the original tree mesh, transient work arrays and detached debris.

## How the representation preserves material

* A monotone polygonal taper has a contiguous occupied interval in each transverse column. Its thickness and shared extents with the two positive lateral neighbours encode undeformed occupancy and bonds exactly. Integer addresses stay fixed in the original grain frame.
* A modified layer allocates only touched 128-site runs. Snapshots and both sides of a cut share read-only data. Subsequent edits copy the touched pages. Child row masks preserve source indices and sever the links through the cut.
* The axe projects the bevel into each column, tests the full contact expression in the reachable interval and orders candidate bands by work and stable source ID. The section solver streams actual longitudinal bonds. Partial cells retain their clipped cross sections.
* The support flood works inside a rectangle enclosing changed sites and bonds, plus a one-site collar. A column outside this rectangle is unchanged and continuous to the thick end of the active band. A damaged physical edge never gains artificial support.
* Save data stores the source taper, retained axial interval, removed addresses and additional broken links between live sites. A saved pitch guard rejects a differing lattice. The current unreleased v9 layout includes these guards.
* A blunt timber contact needs sufficient energy to compress the bark at its contact patch. The bearing area has a 100 mm² minimum independent of lattice pitch. A resting contact then produces no spurious fragments as resolution increases.

`Verify.cpp` compares 4,608,318 sites across 36 straight, narrowing and flared rods with five rounds of removals and cuts. A separate explicit six-neighbour graph floods the full affected height band. State, every positive bond, released IDs, snapshot isolation, child masks and archive reconstruction must agree. The trial also ran under AddressSanitizer and UndefinedBehaviorSanitizer.

## Large outcrops

`Coverage.cpp` constructs all three joined landscapes and scans tree limbs and nearby visible stone components. Ten of 3,612 stone bodies have more possible lattice sites than a signed 32-bit integer can address directly. Nine occur in the cove and one in the third landscape. Two triangles of an open riverbank surface fall outside the walking boundary at Z below −2.24 m. The mineral solver requires a closed shell to assign volume.

For an oversized rock the upper bits of each compact chip ID identify an immutable entry in a table of touched 16 × 16 × 16 tiles. The lower 12 bits select a site in that tile. A tile's three source coordinates are stored once. The number of entries scales with the damaged region. Fracture properties use the original coordinates and the source rock identity. Duplicate, out-of-range and high-bit alias entries are rejected by the loader.

`Cliff.cpp` selects the largest rock in the cove, with 6,897,007,899 possible lattice sites. Five direct 32 J pick contacts at triangle centroids released 1,161 sites across 29 touched tiles. The test checks the same source ID on each chip, exact integer mass, address uniqueness and byte-identical surface reconstruction before and after a subsequent strike. It also checks malformed mineral records. Direct triangle contacts exercise the material kernel independently of player reach.

The saved timing logs predate the oversized-rock address extension. A subsequent single-run check of the integrated extension reproduced every released group digest and mass in the common-pitch comparison.

## Limits

Changing pitch changes the number and area of bonds broken per unit volume. The tables show different penetration, mass and fragment counts across pitches. Exact equivalence is tested between representations at the **same** pitch. Wood still rounds the released total to whole grams, then distributes it across milligram chips. Very small cuts inherit this quantization. Mineral mass uses a separate cumulative calculation. A single oversized boulder supports up to 524,288 touched tiles, or 2,147,483,648 compact site addresses. Tree columns use 16-bit row counts.

The 2, 1.5 and 1.25 mm results are isolated sparse specimen runs. The 4 mm setting is the target for the integrated world tests. Debris remains individually identified after settlement, so memory and drawing cost continue to grow under repeated destructive work.
