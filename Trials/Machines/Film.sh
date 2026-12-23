#!/bin/bash
# Film the engine at work. Run from the root with
#   bash Trials/Machines/Film.sh [binary] [size] [fps] [blur]
# Every frame gathers up to `blur` moments, so fast wheels smear as on film.
set -euo pipefail
binary=${1:-./build/hewn}
size=${2:-1920x1080}
fps=${3:-60}
blur=${4:-12}
out=Output/Machines
frames=$((45 * fps))
mkdir -p "$out"

"$binary" --shot engine --scene 0 --hud --size "$size" --aa ultra --frames "$frames" --fps "$fps" \
    --blur "$blur" --time 0 --end 1 --raw - 2> "$out/Engine.log" |
ffmpeg -v error -f rawvideo -pixel_format bgra -video_size "$size" -framerate "$fps" -i pipe:0 \
    -an -vf "fade=in:s=0:n=$((fps / 4)),fade=out:s=$((frames - fps / 2)):n=$((fps / 2))" \
    -c:v libx264 -threads 4 -preset medium -crf 16 -pix_fmt yuv420p -movflags +faststart -y "$out/Engine.mp4"
test "$(ffprobe -v error -select_streams v:0 -show_entries stream=nb_frames -of csv=p=0 "$out/Engine.mp4")" = "$frames"
echo "$out/Engine.mp4"
