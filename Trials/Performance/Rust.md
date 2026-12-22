# From C++ to Rust

Medians on an Apple M1 Pro, 23 December 2026, alternating the last C++ build
(`67dd062`, `-O3`) with the Rust release. Each build used its own
shaders. C++ kept its
`assert` checks in that build. Rust compiles debug assertions out of releases.

| Measurement | C++ | Rust |
|---|---:|---:|
| First picture, cove, wall time | 452 ms | 366 ms |
| First picture, generated valley, wall time | 549 ms | 472 ms |
| Cutaway replay, mean step | 3.15 ms | 2.99 ms |
| Cutaway replay, p95 step | 9.90 ms | 9.12 ms |
| Cutaway replay, p99 step | 16.41 ms | 13.21 ms |
| Cutaway replay, CPU time | 6.69 s | 5.66 s |
| Dig with a shovel, mean step | 0.320 ms | 0.258 ms |
| Pour and settle, mean step | 0.329 ms | 0.246 ms |
| Remove or replace a tree, scene 0 | 205 us | 152 us |
| Mow, mean step | 0.434 ms | 0.448 ms |
| Calm walk, median step | 0.101 ms | 0.111 ms |
| GPU time per frame, idle at 2560 x 1440 | 13.27 ms | 11.39 ms |
| GPU time per frame, walk | 12.82 ms | 10.98 ms |
| GPU time per frame, cutaway | 11.81 ms | 10.40 ms |
| Interval between frames, walk | 6.78 ms | 5.85 ms |
| Peak memory, cutaway replay | 854 MB | 898 MB |
| Clean build of the game | 29.7 s | 53.7 s |
| Rebuild after one change | 28.9 s | 45.3 s |
| Engine code without comments | 32,798 lines | 34,329 lines |

The replay runs `Trials/Contact/time.rs` nine times per build. Kernels run
`make bench` five times and frames run `Trials/Performance/frame_rate.rs` five
times. Falling trees are chaotic, so the two builds break slightly different
branches in the replay. Across 48 varied starts of the landing test the
distributions showed no significant difference.
