#!/usr/bin/env python3
"""Compare two frame_rate Metal System Trace recordings, using exported tables when available."""
import argparse
from collections import Counter, defaultdict
import csv
from pathlib import Path
import re
import subprocess
from xml.etree import ElementTree


def rows(trace, table):
    path = trace.with_name(f"{trace.stem}-{table}.xml")
    if not path.exists():
        subprocess.run(["xcrun", "xctrace", "export", "--input", trace, "--xpath",
                        f'/trace-toc/run[@number="1"]/data/table[@schema="{table}"]',
                        "--output", path], check=True)
    root = ElementTree.parse(path)
    ids = {e.get("id"): e for e in root.iter() if e.get("id")}
    for row in root.findall(".//row"):
        yield [ids.get(e.get("ref"), e) for e in row]


def cpu(trace, label):
    cores = Counter()
    threads = Counter()
    times = []
    processes = set()
    for time, thread, process, core, state, weight, *_ in rows(trace, "time-profile"):
        if state.get("fmt") != "Running":
            continue
        processes.add(process.get("fmt"))
        times.append(int(time.text))
        ms = int(weight.text) / 1e6
        cores[int(core.text), core.get("fmt")] += ms
        threads[thread.get("fmt").split(" (")[0]] += ms
    if len(processes) != 1 or len(times) < 2:
        raise ValueError(f"{trace} needs samples from one launched process")
    duration = (max(times) - min(times)) / 1e6
    output = []
    for (n, desc), ms in sorted(cores.items()):
        kind = re.search(r"\(([PE]) Core\)", desc)
        output.append([label, n, kind[1] if kind else "unknown", round(duration, 2),
                       round(ms, 2), round(100 * ms / duration, 2)])
    print(label, duration, "ms", sum(cores.values()), "CPU ms", threads.most_common(12))
    return processes.pop(), output


def union_ms(intervals):
    end = busy = 0
    for lo, hi in sorted(intervals):
        busy += max(0, hi - max(lo, end))
        end = max(end, hi)
    return busy / 1e6


def gpu(trace, process):
    # The process column is a sentinel for unlabelled system activity.
    intervals = []
    for row in rows(trace, "metal-gpu-intervals"):
        if row[7].get("fmt") == "Active":
            start = int(row[0].text)
            intervals.append((start, start + int(row[1].text), row[2].get("fmt"), row[10].get("fmt", "")))
    trial = [(lo, hi) for lo, hi, _, owner in intervals if owner == process]
    if not trial:
        raise ValueError(f"No GPU intervals owned by {process} in {trace}")
    start, end = min(lo for lo, _ in trial), max(hi for _, hi in trial)
    channels = defaultdict(list)
    for lo, hi, channel, owner in intervals:
        if lo >= end or hi <= start:
            continue
        span = max(lo, start), min(hi, end)
        channels["all"].append(span)
        if owner == process:
            channels["trial"].append(span)
            channels[channel].append(span)
        else:
            channels["other"].append(span)
            if owner.startswith("hewn ("):
                channels["concurrent_hewn"].append(span)
    duration = (end - start) / 1e6
    for channel, spans in sorted(channels.items()):
        busy = union_ms(spans)
        yield [process.split(" (")[0], channel, round(duration, 2), round(busy, 2), round(100 * busy / duration, 2)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--output", type=Path, default=Path("build/adaptive"))
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    cores = [["build", "core", "class", "sample_span_ms", "time_ms", "sampled_cpu_percent"]]
    channels = [["executable", "channel", "gpu_span_ms", "active_ms", "active_percent"]]
    for label, trace in [("baseline", args.before), ("updated", args.after)]:
        process, data = cpu(trace, label)
        cores.extend(data)
        channels.extend(gpu(trace, process))
    for name, data in [("cores", cores), ("gpu", channels)]:
        with (args.output / f"adaptive-{name}.csv").open("w", newline="") as stream:
            csv.writer(stream, lineterminator="\n").writerows(data)


if __name__ == "__main__":
    main()
