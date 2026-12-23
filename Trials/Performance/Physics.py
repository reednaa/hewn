"""Alternate two builds of the same cutaway replay and compare every counter."""

import argparse
import csv
import shutil
import statistics
import subprocess
from pathlib import Path


def run(executable, csv_path):
    with csv_path.open("wb") as out:
        subprocess.run([executable], stdout=out, check=True)
    with csv_path.open(newline="") as data:
        rows = list(csv.reader(data))[1:]
    if [int(row[0]) for row in rows] != list(range(430)):
        raise ValueError(f"Incomplete replay in {csv_path}")
    # Frame zero plays back the earlier axe strokes to stage the fall.
    times = sorted(float(row[1]) for row in rows[1:])
    metrics = [
        float(rows[0][1]),
        statistics.mean(times),
        statistics.median(times),
        times[len(times) * 95 // 100],
        times[len(times) * 99 // 100],
        times[-1],
        sum(t > 1000 / 60 for t in times),
    ]
    return metrics, [row[2:] for row in rows]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="Folder with a reference checkout of the Rust engine")
    parser.add_argument("--runs", type=int, default=5)
    args = parser.parse_args()
    if args.runs < 1 or not any((args.reference / p).is_file() for p in ("Game/world.rs", "Engine/world.rs")):
        parser.error("Expected a reference source tree and a positive run count")
    root = Path(__file__).resolve().parents[2]
    out = root / "build/physics-replay"
    out.mkdir(exist_ok=True, parents=True)
    for name, source in [("before", args.reference), ("after", root)]:
        target = out / f"{name}-target"
        subprocess.run([
            "cargo", "build", "--release", "--example", "time",
            "--manifest-path", source / "Cargo.toml", "--target-dir", target,
        ], check=True)
        shutil.copy2(target / "release/examples/time", out / name)

    results = {"before": [], "after": []}
    reference = None
    print("run,engine,stage_ms,mean_ms,median_ms,p95_ms,p99_ms,max_ms,over_60Hz")
    for n in range(1, args.runs + 1):
        for name in (results if n % 2 else reversed(results)):
            metrics, counters = run(out / name, out / f"{name}-{n}.csv")
            if reference is None:
                reference = counters
            for i, (actual, expected) in enumerate(zip(counters, reference)):
                if actual != expected:
                    raise ValueError(f"{name} run {n}, frame {i}, {actual} differs from {expected}")
            results[name].append(metrics)
            print(n, name, *(round(x, 3) for x in metrics), sep=",", flush=True)
    for name, runs in results.items():
        print("median", name, *(round(statistics.median(v), 3) for v in zip(*runs)), sep=",")


if __name__ == "__main__":
    main()
