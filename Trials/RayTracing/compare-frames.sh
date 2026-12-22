#!/bin/sh
set -eu
# Build contact sheets from four framebuffers without changing their scale.
mkdir -p build/frames
for mode in raster tiles local split whole; do
    for group in rgb mask; do
        if [ ! -f "build/frames/$group-$mode-005.png" ]; then
            inspect=0
            if [ "$group" = mask ]; then inspect=4; fi
            ./build/probe --sun-mode "$mode" --inspect "$inspect" --shot survey --frames 6 --png "build/frames/$group-$mode"
        fi
    done
done
cd build/frames
for pair in rgb-000 rgb-004 mask-004; do
    prefix=${pair%-*}
    frame=${pair#*-}
    ffmpeg -loglevel error -y -i "$prefix-raster-$frame.png" -i "$prefix-tiles-$frame.png" \
        -i "$prefix-local-$frame.png" -i "$prefix-split-$frame.png" \
        -filter_complex '[0][1]hstack[top];[2][3]hstack[bottom];[top][bottom]vstack' \
        -frames:v 1 -update 1 "$pair.png"
done
python3 - <<'PY'
import subprocess

def data(name):
    return subprocess.check_output(['ffmpeg','-loglevel','error','-i',name,'-frames:v','1',
                                    '-f','rawvideo','-pix_fmt','rgb24','-'])

for n in range(6):
    whole = data(f'mask-whole-{n:03}.png')
    tiles = data(f'mask-tiles-{n:03}.png')
    print(f'Survey {n}  Whole and tiled mask bytes differing: {sum(a!=b for a,b in zip(whole,tiles))}')
for n in [0,4]:
    for prefix in ['mask','rgb']:
        tiles = data(f'{prefix}-tiles-{n:03}.png')
        for mode in ['raster','local','split']:
            frame = data(f'{prefix}-{mode}-{n:03}.png')
            score = sum(abs(a-b) for a,b in zip(tiles,frame))/len(tiles)
            print(f'Survey {n}  {prefix:4s}  {mode:6s}  Mean absolute difference from tiles: {score:5.2f}/255')
PY
