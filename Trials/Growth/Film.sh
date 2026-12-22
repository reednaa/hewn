#!/bin/bash
# Run from the root with bash Trials/Growth/Film.sh. Rendered input is BGRA.
set -euo pipefail
dir=build/Growth
out=Output/Field
mkdir -p "$dir" "$out"

record() {
    local name=$1 shot=$2 scene=$3 frames=$4 fps=$5
    shift 5
    ./build/subw --shot "$shot" --scene "$scene" --size 1280x720 --aa ultra \
        --frames "$frames" --fps "$fps" "$@" --raw - 2> "$dir/$name.capture.log" |
    ffmpeg -v error -f rawvideo -pixel_format bgra -video_size 1280x720 -framerate 30 \
        -i pipe:0 -an -c:v libx264 -threads 4 -preset fast -crf 15 -pix_fmt yuv420p \
        -movflags +faststart -y "$dir/$name.mp4"
    test "$(ffprobe -v error -select_streams v:0 -show_entries stream=nb_frames -of csv=p=0 "$dir/$name.mp4")" = "$frames"
}

if [[ ${1:-} != --edit ]]; then
    make all
    record coast walk 0 92 30 --time 0 --end .56
    record boughTilt bough 0 126 60
    record meadowwalk meadowwalk 0 100 30
    record grasscutTilt grasscut 0 96 60
    record mowside mowside 0 168 30
    record mowfront mow 0 168 30
    record leafwalk leafwalk 1 126 45
    record sunset walk 2 86 30 --time .26 --end .87
fi

# Cut between synchronised viewpoints on the same mowing pass. Hold the
# final lane so the shorter stems and individual clippings remain visible.
meta="$dir/chapters.txt"
printf ';FFMETADATA1\ntitle=Subw | Grass and leaves\n' > "$meta"
frames=0
chapter() {
    local end=$((frames+$1))
    printf '[CHAPTER]\nTIMEBASE=1/30\nSTART=%d\nEND=%d\ntitle=%s\n' "$frames" "$end" "$2" >> "$meta"
    frames=$end
}
chapter 92 'The cove'
chapter 126 'Shearing a low pine'
chapter 100 'Walking through the meadow'
chapter 96 'A low swing'
chapter 172 'The mower and its cut'
chapter 126 'Fallen leaves'
chapter 86 'The tarn'

ffmpeg -v error -i "$dir/coast.mp4" -i "$dir/boughTilt.mp4" \
    -i "$dir/meadowwalk.mp4" -i "$dir/grasscutTilt.mp4" \
    -i "$dir/mowside.mp4" -i "$dir/mowfront.mp4" \
    -i "$dir/leafwalk.mp4" -i "$dir/sunset.mp4" -f ffmetadata -i "$meta" \
    -filter_complex '
        [0:v]fade=in:s=0:n=9[a];
        [4:v]trim=end_frame=67,setpts=PTS-STARTPTS[side];
        [5:v]split[p][q];
        [p]trim=start_frame=67:end_frame=124,setpts=PTS-STARTPTS[front];
        [q]trim=start_frame=164,setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop=44[lane];
        [7:v]fade=out:s=68:n=17[b];
        [a][1:v][2:v][3:v][side][front][lane][6:v][b]concat=n=9:v=1:a=0[v]
    ' -map '[v]' -map_metadata 8 -map_chapters 8 -an -r 30 \
    -c:v libx264 -threads 5 -preset medium -crf 17 -pix_fmt yuv420p -movflags +faststart \
    -y "$out/Growth.mp4"
test "$(ffprobe -v error -select_streams v:0 -show_entries stream=nb_frames -of csv=p=0 "$out/Growth.mp4")" = "$frames"
ffmpeg -v error -xerror -i "$out/Growth.mp4" -f null -
