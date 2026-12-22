"""Compare runs at equal pitch, then summarize first-hit medians."""
import csv
import statistics as stats
import sys
from collections import defaultdict
from pathlib import Path

folder = Path(sys.argv[1])
table = {}
for layout in ('dense', 'sparse'):
    by_hit = defaultdict(list)
    with (folder / (layout + '.csv')).open() as stream:
        for row in csv.DictReader(stream):
            by_hit[(row['material'], row['pitch_mm'], int(row['hit']))].append(row)
    table[layout] = by_hit

assert len(table['dense']) == 24 and table['dense'].keys() == table['sparse'].keys()
print('material pitch  layout     grid B   init ms   hit ms   atoms  pieces   mg')
for key, dense in table['dense'].items():
    sparse = table['sparse'][key]
    assert len(dense) == len(sparse)
    for name in ['atoms', 'fragments', 'mass_mg', 'depth_mm', 'sites', 'wood_digest_or_rock_residual_m3']:
        assert len({r[name] for r in dense + sparse}) == 1, (key, name, dense[0], sparse[0])
    material, pitch, hit = key
    if hit:
        continue
    for kind, rows in [('dense', dense), ('sparse', sparse)]:
        if material == 'stone' and kind == 'dense':
            continue
        row = rows[0]
        ms = lambda name: stats.median(float(r[name]) for r in rows)
        print(f"{material:8} {pitch:>5}  {kind:6} {row['grid_bytes']:>10} {ms('activation_ms'):9.3f}"
              f" {ms('impact_ms'):8.3f} {row['atoms']:>7} {row['fragments']:>7} {row['mass_mg']:>7}")
print('All three successive impacts at every measured pitch agree on mass, count, depth and wood fragment identity.')

if (folder / 'extra.csv').is_file():
    print('Sparse-only pitches')
    grouped = defaultdict(list)
    with (folder / 'extra.csv').open() as stream:
        for row in csv.DictReader(stream):
            grouped[row['material'], row['pitch_mm'], int(row['hit'])].append(row)
    assert len(grouped) == 18
    for (material, pitch, hit), rows in grouped.items():
        assert len({r['wood_digest_or_rock_residual_m3'] for r in rows}) == 1
        if hit:
            continue
        row = rows[0]
        ms = lambda name: stats.median(float(r[name]) for r in rows)
        print(f"{material:8} {pitch:>5}  sparse {row['grid_bytes']:>10} {ms('activation_ms'):9.3f}"
              f" {ms('impact_ms'):8.3f} {row['atoms']:>7} {row['fragments']:>7} {row['mass_mg']:>7}")
