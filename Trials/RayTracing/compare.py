#!/usr/bin/env python3
"""Run the frozen cove lighting experiment with no optional dependencies."""
import argparse
import csv
import gzip
import re
import subprocess
from collections import defaultdict
from pathlib import Path
from statistics import median


def summarize(data):
    def describe(prefix, values):
        a = sorted(values)
        if a:
            # Match the engine's nearest-index convention.
            at = lambda f: round(a[min(len(a)-1, int(f*len(a)))], 3)
            return {prefix + '_p50': at(.50), prefix + '_p95': at(.95),
                    prefix + '_p99': at(.99), prefix + '_max': at(1)}
        return {prefix + suffix: '' for suffix in ('_p50', '_p95', '_p99', '_max')}

    for key, runs in data.items():
        frames = [row for _, rows in runs for row in rows]
        edits = [f for f in frames if f['as_ms'] > 0]
        def typical(k):
            return round(median(info[k] for info, _ in runs), 3)
        report = dict(zip(('resolution','shot','mode'), key))
        report.update(runs=len(runs), frames=len(frames), metal_MiB=typical('alloc'),
                      casters=int(typical('casters')), partition_ms=typical('partition'),
                      first_gpu_as_ms=typical('initial'), updates=len(edits),
                      builds=int(sum(f['builds'] for f in frames)),
                      refits=int(sum(f['refits'] for f in frames)))
        for label in ('cpu', 'gpu', 'wall'):
            report.update(describe(label, [row[label+'_ms'] for row in frames]))
        report.update(describe('as_update', [f['as_ms'] for f in edits]))
        yield report


def run(case, index, size, shot, mode, work):
    name = f'{size}-{shot}-{mode}-{index}'
    path = work/(name+'.csv')
    cmd = ['./build/probe', '--scene', '0', '--size', size, '--shot', shot,
           '--fps', '30', '--sun-mode', mode, '--bench', str(case), '--report', str(path)]
    result = subprocess.run(cmd, capture_output=True, text=True)
    text = result.stderr
    (work/(name+'.log')).write_text(text)
    if result.returncode:
        raise SystemExit(text)
    start = re.search(r'Partition ([\d.]+) ms, first hierarchy ([\d.]+) ms GPU', text)
    ready = re.search(r'Ready: (\d+) caster triangles, ([\d.]+) MiB', text)
    metadata = dict(zip(('partition','initial','casters','alloc'), map(float, start.groups()+ready.groups())))
    with path.open() as f:
        rows = [{k: float(v) for k,v in row.items()} for row in csv.DictReader(f)]
    if len(rows) != case or any(r['gpu_ms'] <= 0 or r['gpu_ms'] > r['wall_ms']+0.25 for r in rows):
        raise SystemExit(f'Check timing data in {path}')
    print(f'{name:28s}  GPU median {median(f["gpu_ms"] for f in rows):6.2f} ms', flush=True)
    return metadata,rows


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--full', action='store_true', help='Three rotations plus 1280x720 stress tests')
    args = p.parse_args()
    modes = ['raster', 'whole', 'tiles', 'contact', 'local', 'split']
    work = Path('build/full' if args.full else 'build/quick')
    work.mkdir(exist_ok=True, parents=True)
    gpu = subprocess.run(['./build/probe'], check=True, capture_output=True, text=True).stderr
    (work/'device.txt').write_text(gpu)
    print(gpu.strip())
    if 'supportsRaytracing 1' not in gpu or 'supportsRaytracingFromRender 1' not in gpu:
        raise SystemExit('Full comparison requires Metal ray tracing from render shaders.')
    data = defaultdict(list)
    for i in range(3 if args.full else 1):
        for k, shot in enumerate(('walk', 'dig', 'mow')):
            start = (2*i+k)%len(modes)
            order = modes[start:]+modes[:start]
            for mode in order:
                key = '800x450', shot, mode
                data[key].append(run(180, i, *key, work))
    if args.full:
        for mode in ['raster','tiles','local','split']:
            key = '1280x720','walk',mode
            data[key].append(run(180, 0, *key, work))
    summary = sorted(summarize(data),key=lambda r: (r['resolution']!='800x450',r['shot'],modes.index(r['mode'])))
    with (work/'summary.csv').open('w', newline='') as f:
        writer=csv.DictWriter(f,fieldnames=summary[0].keys())
        writer.writeheader()
        writer.writerows(summary)
    with gzip.open(work/'frames.csv.gz','wt',newline='') as f:
        writer=csv.writer(f)
        writer.writerow(['resolution','shot','mode','rotation','frame','cpu_ms','gpu_ms','wall_ms','as_ms','builds','refits'])
        for key, series in data.items():
            for rotation, (_, frames) in enumerate(series):
                for i, frame in enumerate(frames):
                    writer.writerow([*key,rotation,i,*frame.values()])
    print('Saved', work/'summary.csv', 'and',work/'frames.csv.gz')


if __name__ == '__main__':
    main()
