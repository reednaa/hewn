#!/usr/bin/env python3
"""Reproducible full-quality timing and differential replay for the native engine."""
import argparse
import csv
import os
from pathlib import Path
from statistics import mean
import subprocess
import re
import time

activities = ["fell", "mine", "dig", "mow", "flood", "collapse", "debris", "explore"]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("task", choices=["scaling", "compare", "scenes", "thermal", "replay"])
parser.add_argument("--output", type=Path, default=Path("build/adaptive"))
parser.add_argument("--frame", type=Path, default=Path("target/release/examples/frame_rate"))
parser.add_argument("--walk", type=Path, default=Path("target/release/examples/valley_step"))
parser.add_argument("--replay", type=Path, default=Path("target/release/examples/physics_replay"))
parser.add_argument("--before", type=Path, help="Instrumented frame_rate binary saved before engine changes")
parser.add_argument("--frames", type=int)
parser.add_argument("--rounds", type=int, default=2)
parser.add_argument("--workers", type=int, default=6)
parser.add_argument("--backend", default="pool")
parser.add_argument("--scene", choices=["valley", *activities], help="Run a single workload in scenes mode")
parser.add_argument("--require-60", action="store_true", help="Fail after recording any run with combined p95 above 16.67 ms")
parser.add_argument("--modes", nargs="+", default=["pool", "metal-geometry", "metal-pairs"])
parser.add_argument("--monitor", action="store_true", help="Sample system GPU activity and the trial process RSS once a second")
args = parser.parse_args()
if args.scene and args.task != "scenes":
    parser.error("--scene requires scenes")
if args.require_60 and args.task in ("scaling", "replay"):
    parser.error("--require-60 requires frame timing")
if min(args.workers, args.rounds, args.frames if args.frames is not None else 1) < 1:
    parser.error("workers, rounds and frames must be positive")
args.output.mkdir(exist_ok=True, parents=True)
env = {k: v for k, v in os.environ.items() if not k.startswith("HEWN_")}
seeds = [7, 560137]


def monitor(proc, path):
    # AGX reports whole-device busy percentages, including the compositor.
    # Never conflate these counters with per-kernel occupancy.
    start = time.monotonic()
    fields = ["Device Utilization %", "Renderer Utilization %", "Tiler Utilization %"]
    with path.open("w") as stream:
        out = csv.writer(stream)
        out.writerow(["elapsed_s", "rss_kib", "cpu_percent", *fields])
        while proc.poll() is None:
            stats = subprocess.run(["ps", "-p", str(proc.pid), "-o", "rss=,%cpu="], text=True, capture_output=True)
            if stats.returncode == 0 and len(stats.stdout.split()) == 2:
                counters = subprocess.check_output(["ioreg", "-r", "-c", "AGXAccelerator", "-d", "1"], text=True)
                gpu = dict(re.findall(r'"([^"]+ Utilization %)"=(\d+)', counters))
                out.writerow([round(time.monotonic() - start, 3), *stats.stdout.split(), *[gpu.get(k, "") for k in fields]])
                stream.flush()
            try:
                proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                pass


def run(binary, flags, name, mode, workers, **options):
    settings = dict(env, HEWN_BACKEND=mode, HEWN_WORKERS=str(workers), **options)
    path = args.output / (name + ".csv")
    with path.open("w") as output, path.with_suffix(".log").open("w") as log:
        command = [binary, *map(str, flags)]
        with subprocess.Popen(command, env=settings, stdout=output, stderr=log) as proc:
            if args.monitor:
                monitor(proc, path.with_suffix(".samples.csv"))
            if proc.wait():
                raise subprocess.CalledProcessError(proc.returncode, command)
    return path


def alternate(choices):
    for i in range(args.rounds):
        for case in choices[::1 if i % 2 == 0 else -1]:
            yield i, case


def compare_replays():
    modes = [("serial", 1), ("pool", 2), ("pool", args.workers), ("dispatch", 8), ("metal", args.workers)]
    for binary, flags, label in [(args.replay, [], "fell"), (args.walk, seeds, "walk")]:
        expected = None
        for i, (mode, workers) in enumerate(modes):
            options = {"HEWN_REFERENCE": "1"} if i == 0 else {}
            path = run(binary, flags, f"{label}-{mode}-{workers}", mode, workers, **options)
            with path.open() as f:
                rows = list(csv.DictReader(f))
            # Exclude timing columns, include every physical and mesh digest.
            if label == "walk":
                rows = [[r[k] for k in ("seed", "metres", "route", "save", "moving", "scenery")] for r in rows]
            if expected is None:
                expected = rows
            if not rows or rows != expected:
                raise SystemExit(f"Divergent replay in {path}")
            print(path, "verified", flush=True)


def scaling():
    choices = [("serial", 1), ("dispatch", 8), *[("pool", n) for n in (2, 4, 6, 8)]]
    expected = None
    for i, (mode, workers) in alternate(choices):
        path = run(args.walk, seeds, f"cpu-{i}-{mode}-{workers}", mode, workers)
        with path.open() as f:
            rows = list(csv.DictReader(f))
        hashes = [(r["save"], r["moving"], r["scenery"]) for r in rows]
        if expected is None:
            expected = hashes
        if hashes != expected or len(hashes) != 2:
            raise SystemExit(f"Replay changed at {path}")
        print(i, mode, workers, *(f'{float(r["p95_us"])/1000:.3f}' for r in rows), flush=True)


def summarize(samples):
    gaps = sorted(float(s["interval_ms"]) for s in samples)
    pct = lambda n: round(gaps[(len(gaps)*n-1)//100], 3)
    return [len(gaps), pct(50), pct(95), pct(99), round(mean(gaps), 3),
            *(round(mean(float(s[k]) for s in samples), 3) for k in ("step_ms", "encode_ms", "gpu_ms"))]


def render():
    cases = [("valley", seed) for seed in seeds]
    if args.task == "scenes":
        cases += [(s, 7) for s in activities]
        if args.scene:
            cases = [case for case in cases if case[0] == args.scene]
    misses = []
    thermal = args.task == "thermal"
    modes = args.modes if args.task == "compare" else [args.backend]
    if args.before and args.task == "compare":
        modes = ["before", *modes]
    with (args.output / (args.task+".csv")).open("w") as results:
        writer = csv.writer(results)
        writer.writerow(["trial", "part", "frames", "p50", "p95", "p99", "mean", "step", "prepare", "gpu"])
        for shot, seed in cases:
            for i, mode in alternate(modes):
                name = f"{args.task}-{shot}-{seed}-{i}-{mode}"
                options = dict(HEWN_TRIAL_SEED=str(seed), HEWN_OPENING="1", HEWN_PROFILE="1")
                if mode != "before":
                    options["HEWN_PIPELINE"] = "1"
                n = args.frames or (36000 if thermal else 480 if args.task == "scenes" else 300)
                binary = args.before if mode == "before" else args.frame
                path = run(binary, [n, shot, 2560, 2, 2, 1, 0], name, mode, args.workers, **options)
                with path.open() as f:
                    rows = list(csv.DictReader(f))
                if len(rows) != n:
                    raise SystemExit(f"Incomplete run in {path}")
                for part, sample in [("opening", rows[:120]), ("sustained", rows[120:]), ("all", rows)]:
                    if sample:
                        record = [name, part, *summarize(sample)]
                        writer.writerow(record)
                        if part == "all":
                            print(*record, flush=True)
                            if sum(float(s["interval_ms"]) > 16.67 for s in sample) * 100 > 5 * len(sample):
                                misses.append(name)
                results.flush()
    if misses and args.require_60:
        raise SystemExit("Combined p95 exceeded 16.67 ms in " + ", ".join(misses))


if __name__ == "__main__":
    {"scaling": scaling, "replay": compare_replays}.get(args.task, render)()
